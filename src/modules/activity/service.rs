//! Usage/execution observability queries and append-only encrypted event recording.

use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::modules::activity::model::{
    ExecutionRecord, MAX_EXECUTION_RECORDS, MAX_USAGE_EVENTS, UsageEventRecord,
};
use crate::modules::credential::domain::CredentialError;
use crate::modules::credential::legacy::StructuredVaultPayload;
use crate::modules::credential::service::CredentialService;
use crate::security::crypto::CryptoPrimitives;
use crate::shared::identifiers::prefixed_uuid4_from_bytes;

pub(crate) type UsageError = CredentialError;

fn mutate_observability<T, F, Op>(
    credential: &CredentialService,
    vault_id: Option<&str>,
    factory: F,
) -> Result<T, UsageError>
where
    F: FnMut() -> Op,
    Op: FnOnce(&mut StructuredVaultPayload, &str, &dyn CryptoPrimitives) -> Result<T, UsageError>,
{
    // Cross-process vault locks are intentionally non-blocking and the lock
    // port has no wait primitive, so observability writes retry through the
    // credential service's own contention loop: each attempt re-reads and
    // re-applies the operation against the latest committed revision within
    // one bounded time budget (sized to cover several serialized
    // encrypted-vault commits on slow Windows filesystems/ACL paths).
    // Validation, corruption, lockout, and ambiguous-storage errors still
    // fail immediately and are never retried into a duplicate write.
    let (output, _) = credential.mutate_retrying(vault_id, None, factory)?;
    Ok(output)
}

#[derive(Debug, Clone, Default)]
pub(crate) struct UsageListRequest {
    pub vault_id: Option<String>,
    pub project_id: Option<String>,
    pub environment_id: Option<String>,
    pub credential_id: Option<String>,
    pub execution_id: Option<String>,
    pub agent_id: Option<String>,
    pub event_type: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub cursor: Option<String>,
    pub limit: usize,
    /// Execution-only lifecycle-status filter. Applied before paging so
    /// `total` counts the same filtered set the page is drawn from;
    /// ignored by the event listing (events keep their post-page retain).
    pub status: Option<String>,
    /// Execution-only: list non-terminal (unfinished) executions only.
    /// Applied before paging for the same total/cursor integrity.
    pub active_only: bool,
}

fn valid_usage_timestamp(value: &str) -> bool {
    crate::shared::time::is_canonical_timestamp(value)
        && OffsetDateTime::parse(value, &Rfc3339).is_ok()
}

/// Sorts events into the stable listing order: timestamp descending, with
/// the unique event id descending as tie-breaker. Burst writes share
/// timestamps, so the id tie-breaker is what makes page boundaries
/// deterministic regardless of page size.
fn sort_events_descending(rows: &mut [&UsageEventRecord]) {
    rows.sort_by(|left, right| {
        right
            .timestamp
            .cmp(&left.timestamp)
            .then(right.id.cmp(&left.id))
    });
}

/// Drops every row up to and including the cursor row in the stable
/// descending order. The comparison is the composite `(timestamp, id)` key
/// (descending), so same-timestamp successors of the cursor row survive —
/// draining by id alone used to skip the row after every page boundary
/// whenever the boundary fell inside a shared-timestamp group. An unknown
/// cursor is a validation error, never an silently empty page.
fn apply_event_cursor<'a>(
    events: &[&'a UsageEventRecord],
    cursor: Option<&str>,
) -> Result<Vec<&'a UsageEventRecord>, UsageError> {
    let Some(cursor) = cursor else {
        return Ok(events.to_vec());
    };
    let Some(cursor_row) = events.iter().find(|event| event.id == cursor) else {
        return Err(CredentialError::Validation(
            "usage cursor is invalid or expired".into(),
        ));
    };
    let (cursor_ts, cursor_id) = (cursor_row.timestamp.as_str(), cursor_row.id.as_str());
    let start = events.partition_point(|event| {
        (event.timestamp.as_str(), event.id.as_str()) >= (cursor_ts, cursor_id)
    });
    Ok(events[start..].to_vec())
}

/// One page of the stable event listing. `next_cursor` is the id of the
/// last event on this page (present only when more rows remain), so the
/// following page resumes strictly after it and every event is returned
/// exactly once at any page size.
fn event_page(
    events: &[&UsageEventRecord],
    request: &UsageListRequest,
) -> Result<UsageListPage, UsageError> {
    let mut rows = events.to_vec();
    sort_events_descending(&mut rows);
    let rows = apply_event_cursor(&rows, request.cursor.as_deref())?;
    let next_cursor = rows
        .get(request.limit - 1)
        .filter(|_| rows.len() > request.limit)
        .map(|event| event.id.clone());
    let events = rows
        .into_iter()
        .take(request.limit)
        .map(UsageEventOutput::from)
        .collect();
    Ok(UsageListPage {
        events,
        next_cursor,
    })
}

fn validate_list_request(request: &UsageListRequest) -> Result<(), UsageError> {
    if request.limit == 0 || request.limit > 200 {
        return Err(CredentialError::Validation(
            "usage limit must be 1-200".into(),
        ));
    }
    for (field, value) in [("since", &request.since), ("until", &request.until)] {
        if let Some(value) = value
            && !valid_usage_timestamp(value)
        {
            return Err(CredentialError::Validation(format!(
                "usage {field} filter must be a canonical UTC timestamp"
            )));
        }
    }
    if let (Some(since), Some(until)) = (&request.since, &request.until)
        && since > until
    {
        return Err(CredentialError::Validation(
            "usage time range must not start after it ends".into(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageEventOutput {
    pub id: String,
    pub execution_id: Option<String>,
    pub sequence: u32,
    pub event_type: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub project_id: Option<String>,
    pub environment_id: Option<String>,
    pub credential_id: Option<String>,
    pub vault_id: String,
    pub profile_id: Option<String>,
    pub agent_id: Option<String>,
    pub status: String,
    pub timestamp: String,
    pub metadata: Option<Value>,
}

impl From<&UsageEventRecord> for UsageEventOutput {
    fn from(value: &UsageEventRecord) -> Self {
        Self {
            id: value.id.clone(),
            execution_id: value.execution_id.clone(),
            sequence: value.sequence,
            event_type: value.event_type.clone(),
            resource_type: value.resource_type.clone(),
            resource_id: value.resource_id.clone(),
            project_id: value.project_id.clone(),
            environment_id: value.environment_id.clone(),
            credential_id: value.credential_id.clone(),
            vault_id: value.vault_id.clone(),
            profile_id: value.profile_id.clone(),
            agent_id: value.agent_id.clone(),
            status: value.status.clone(),
            timestamp: value.timestamp.clone(),
            metadata: value.metadata.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UsageListPage {
    pub events: Vec<UsageEventOutput>,
    pub next_cursor: Option<String>,
}

/// One page of the stable execution listing. `total` is the count of rows
/// matching every filter (independent of page length); `next_cursor` is
/// the id of the last execution on this page (present only when more rows
/// remain), so the following page resumes strictly after it and every
/// execution is returned exactly once at any page size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UsageExecutionPage {
    pub items: Vec<UsageExecutionSummary>,
    pub total: usize,
    pub next_cursor: Option<String>,
}

/// Sorts executions into the stable listing order: requested-at descending,
/// with the unique execution id descending as tie-breaker. Burst runs
/// share requested-at timestamps, so the id tie-breaker is what makes page
/// boundaries deterministic regardless of page size (same contract as the
/// event listing).
fn sort_executions_descending(rows: &mut [&ExecutionRecord]) {
    rows.sort_by(|left, right| {
        right
            .requested_at
            .cmp(&left.requested_at)
            .then(right.id.cmp(&left.id))
    });
}

/// Drops every row up to and including the cursor row in the stable
/// descending order, using the composite `(requested_at, id)` key. An
/// unknown cursor is a validation error, never a silently empty page.
fn apply_execution_cursor<'a>(
    executions: &[&'a ExecutionRecord],
    cursor: Option<&str>,
) -> Result<Vec<&'a ExecutionRecord>, UsageError> {
    let Some(cursor) = cursor else {
        return Ok(executions.to_vec());
    };
    let Some(cursor_row) = executions.iter().find(|row| row.id == cursor) else {
        return Err(CredentialError::Validation(
            "usage cursor is invalid or expired".into(),
        ));
    };
    let (cursor_ts, cursor_id) = (cursor_row.requested_at.as_str(), cursor_row.id.as_str());
    let start = executions.partition_point(|row| {
        (row.requested_at.as_str(), row.id.as_str()) >= (cursor_ts, cursor_id)
    });
    Ok(executions[start..].to_vec())
}

/// Applies status/active filters before sorting, cursor seek, and paging.
/// Keeping this step inside the pure page builder guarantees `total` and
/// `next_cursor` describe the same fully filtered set (the prior CLI-side
/// post-filter applied after `take(limit)`, producing short pages and a
/// page-length total).
fn execution_page(
    executions: &[&ExecutionRecord],
    request: &UsageListRequest,
) -> Result<UsageExecutionPage, UsageError> {
    let mut rows = executions
        .iter()
        .copied()
        .filter(|execution| {
            request
                .status
                .as_deref()
                .is_none_or(|status| execution.status == status)
                && (!request.active_only
                    || !super::model::terminal_execution_status(&execution.status))
        })
        .collect::<Vec<_>>();
    sort_executions_descending(&mut rows);
    let total = rows.len();
    let rows = apply_execution_cursor(&rows, request.cursor.as_deref())?;
    let next_cursor = rows
        .get(request.limit - 1)
        .filter(|_| rows.len() > request.limit)
        .map(|row| row.id.clone());
    let items = rows
        .into_iter()
        .take(request.limit)
        .map(execution_summary)
        .collect();
    Ok(UsageExecutionPage {
        items,
        total,
        next_cursor,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UsageExecutionSummary {
    pub id: String,
    pub correlation_id: String,
    pub project_id: String,
    pub project_name: String,
    pub environment_names: Vec<String>,
    pub executable: String,
    pub status: String,
    pub requested_at: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub duration_ms: Option<u64>,
    pub exit_code: Option<i32>,
    pub failure_classification: Option<String>,
    pub profile_id: Option<String>,
    pub agent_id: Option<String>,
    pub request_source: String,
    pub run_configuration_id: Option<String>,
    pub run_configuration_name: Option<String>,
    pub conflict_strategy: Option<String>,
    pub overridden_variable_count: usize,
    pub authorized_variable_count: usize,
    pub delivered_variable_count: usize,
    pub credential_reference_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UsageExecutionDetails {
    pub summary: UsageExecutionSummary,
    pub arguments: Vec<String>,
    pub working_directory: String,
    pub environment_ids: Vec<String>,
    pub environment_revisions: Vec<u64>,
    pub credential_references: Vec<(String, u64, String)>,
    pub authorized_variable_count: usize,
    pub delivered_variable_count: usize,
    pub termination_reason: Option<String>,
    pub cleanup_outcome: Option<String>,
    pub process_id: Option<u32>,
    pub runner_process_id: u32,
    pub timeline: Vec<UsageEventOutput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UsageStatistics {
    pub total_events: usize,
    pub total_executions: usize,
    /// Dimension associations for execution records plus independent
    /// non-execution events. Execution lifecycle events are represented by
    /// their execution record rather than counted repeatedly.
    pub by_project: Vec<(String, usize)>,
    pub by_environment: Vec<(String, usize)>,
    pub by_credential: Vec<(String, usize)>,
    /// Status counts for execution records plus independent non-execution events.
    pub by_status: Vec<(String, usize)>,
    pub first_event_at: Option<String>,
    pub last_event_at: Option<String>,
}

pub(crate) struct UsageService {
    credential: Arc<CredentialService>,
}

fn execution_summary(record: &ExecutionRecord) -> UsageExecutionSummary {
    UsageExecutionSummary {
        id: record.id.clone(),
        correlation_id: record.correlation_id.clone(),
        project_id: record.project_id.clone(),
        project_name: record.project_name.clone(),
        environment_names: record.environment_names.clone(),
        executable: record.executable.clone(),
        status: record.status.clone(),
        requested_at: record.requested_at.clone(),
        started_at: record.started_at.clone(),
        completed_at: record.completed_at.clone(),
        duration_ms: record.duration_ms,
        exit_code: record.exit_code,
        failure_classification: record.failure_classification.clone(),
        profile_id: record.profile_id.clone(),
        agent_id: record.agent_id.clone(),
        request_source: record.request_source.clone(),
        run_configuration_id: record.run_configuration_id.clone(),
        run_configuration_name: record.run_configuration_name.clone(),
        conflict_strategy: record.conflict_strategy.clone(),
        overridden_variable_count: record.overridden_variable_count,
        authorized_variable_count: record.authorized_variable_count,
        delivered_variable_count: record.delivered_variable_count,
        credential_reference_count: record.credential_references.len(),
    }
}

impl UsageService {
    pub(crate) fn new(credential: Arc<CredentialService>) -> Self {
        Self { credential }
    }

    /// Builds the Credentials dashboard from the authorized vault payload.
    /// Read-only: no event or execution is appended by analytics.
    pub(crate) fn credentials_dashboard(
        &self,
        vault_id: Option<&str>,
        request: &super::analytics::AnalyticsRequest,
    ) -> Result<super::analytics::CredentialsDashboard, CredentialError> {
        let now_ms = super::analytics::now_millis();
        self.credential.read_payload(vault_id, |payload| {
            super::analytics::credentials_dashboard(payload, request, now_ms)
        })
    }

    /// Builds the Projects dashboard from the authorized vault payload.
    pub(crate) fn projects_dashboard(
        &self,
        vault_id: Option<&str>,
        request: &super::analytics::AnalyticsRequest,
    ) -> Result<super::analytics::ProjectsDashboard, CredentialError> {
        let now_ms = super::analytics::now_millis();
        self.credential.read_payload(vault_id, |payload| {
            super::analytics::projects_dashboard(payload, request, now_ms)
        })
    }

    pub(crate) fn list_events(
        &self,
        request: &UsageListRequest,
    ) -> Result<UsageListPage, UsageError> {
        validate_list_request(request)?;
        self.credential
            .read_payload(request.vault_id.as_deref(), |payload| {
                let rows =
                    payload
                        .usage_events
                        .iter()
                        .filter(|event| {
                            request
                                .project_id
                                .as_deref()
                                .is_none_or(|value| event.project_id.as_deref() == Some(value))
                                && request.environment_id.as_deref().is_none_or(|value| {
                                    event.environment_id.as_deref() == Some(value)
                                })
                                && request.credential_id.as_deref().is_none_or(|value| {
                                    event.credential_id.as_deref() == Some(value)
                                })
                                && request.execution_id.as_deref().is_none_or(|value| {
                                    event.execution_id.as_deref() == Some(value)
                                })
                                && request
                                    .agent_id
                                    .as_deref()
                                    .is_none_or(|value| event.agent_id.as_deref() == Some(value))
                                && request
                                    .event_type
                                    .as_deref()
                                    .is_none_or(|value| event.event_type == value)
                                && request
                                    .since
                                    .as_deref()
                                    .is_none_or(|since| event.timestamp.as_str() >= since)
                                && request
                                    .until
                                    .as_deref()
                                    .is_none_or(|until| event.timestamp.as_str() <= until)
                        })
                        .collect::<Vec<_>>();
                event_page(&rows, request)
            })
    }

    pub(crate) fn list_executions(
        &self,
        request: &UsageListRequest,
    ) -> Result<UsageExecutionPage, UsageError> {
        validate_list_request(request)?;
        self.credential
            .read_payload(request.vault_id.as_deref(), |payload| {
                let rows = payload
                    .executions
                    .iter()
                    .filter(|execution| {
                        request
                            .project_id
                            .as_deref()
                            .is_none_or(|value| execution.project_id == value)
                            && request.environment_id.as_deref().is_none_or(|value| {
                                execution.environment_ids.iter().any(|id| id == value)
                            })
                            && request.credential_id.as_deref().is_none_or(|value| {
                                execution
                                    .credential_references
                                    .iter()
                                    .any(|r| r.credential_id == value)
                            })
                            && request
                                .agent_id
                                .as_deref()
                                .is_none_or(|value| execution.agent_id.as_deref() == Some(value))
                            && request
                                .since
                                .as_deref()
                                .is_none_or(|since| execution.requested_at.as_str() >= since)
                            && request
                                .until
                                .as_deref()
                                .is_none_or(|until| execution.requested_at.as_str() <= until)
                    })
                    .collect::<Vec<_>>();
                execution_page(&rows, request)
            })
    }

    pub(crate) fn get_execution(
        &self,
        vault_id: Option<&str>,
        execution_id: &str,
    ) -> Result<UsageExecutionDetails, UsageError> {
        self.credential.read_payload(vault_id, |payload| {
            let execution = payload
                .executions
                .iter()
                .find(|execution| execution.id == execution_id)
                .ok_or(CredentialError::NotFound)?;
            let mut timeline = payload
                .usage_events
                .iter()
                .filter(|event| event.execution_id.as_deref() == Some(execution_id))
                .map(UsageEventOutput::from)
                .collect::<Vec<_>>();
            timeline.sort_by_key(|event| event.sequence);
            Ok(UsageExecutionDetails {
                summary: execution_summary(execution),
                arguments: execution.arguments.clone(),
                working_directory: execution.working_directory.clone(),
                environment_ids: execution.environment_ids.clone(),
                environment_revisions: execution.environment_revisions.clone(),
                credential_references: execution
                    .credential_references
                    .iter()
                    .map(|r| {
                        (
                            r.credential_id.clone(),
                            r.credential_revision,
                            r.field_key.clone(),
                        )
                    })
                    .collect(),
                authorized_variable_count: execution.authorized_variable_count,
                delivered_variable_count: execution.delivered_variable_count,
                termination_reason: execution.termination_reason.clone(),
                cleanup_outcome: execution.cleanup_outcome.clone(),
                process_id: execution.process_id,
                runner_process_id: execution.runner_process_id,
                timeline,
            })
        })
    }

    pub(crate) fn statistics(&self, vault_id: Option<&str>) -> Result<UsageStatistics, UsageError> {
        self.credential.read_payload(vault_id, |payload| {
            let mut by_project = std::collections::BTreeMap::new();
            let mut by_environment = std::collections::BTreeMap::new();
            let mut by_credential = std::collections::BTreeMap::new();
            let mut by_status = std::collections::BTreeMap::new();
            for execution in &payload.executions {
                *by_project
                    .entry(execution.project_id.clone())
                    .or_insert(0usize) += 1;
                for id in &execution.environment_ids {
                    *by_environment.entry(id.clone()).or_insert(0usize) += 1;
                }
                for reference in &execution.credential_references {
                    *by_credential
                        .entry(reference.credential_id.clone())
                        .or_insert(0usize) += 1;
                }
                *by_status.entry(execution.status.clone()).or_insert(0usize) += 1;
            }
            for event in payload
                .usage_events
                .iter()
                .filter(|event| event.execution_id.is_none())
            {
                if let Some(id) = &event.project_id {
                    *by_project.entry(id.clone()).or_insert(0usize) += 1;
                }
                if let Some(id) = &event.environment_id {
                    *by_environment.entry(id.clone()).or_insert(0usize) += 1;
                }
                if let Some(id) = &event.credential_id {
                    *by_credential.entry(id.clone()).or_insert(0usize) += 1;
                }
                *by_status.entry(event.status.clone()).or_insert(0usize) += 1;
            }
            Ok(UsageStatistics {
                total_events: payload.usage_events.len(),
                total_executions: payload.executions.len(),
                by_project: by_project.into_iter().collect(),
                by_environment: by_environment.into_iter().collect(),
                by_credential: by_credential.into_iter().collect(),
                by_status: by_status.into_iter().collect(),
                first_event_at: payload
                    .usage_events
                    .iter()
                    .map(|e| e.timestamp.as_str())
                    .min()
                    .map(str::to_owned),
                last_event_at: payload
                    .usage_events
                    .iter()
                    .map(|e| e.timestamp.as_str())
                    .max()
                    .map(str::to_owned),
            })
        })
    }

    /// Appends one already-redacted disclosure event for a successful
    /// authorized reveal or clipboard copy. Recording happens inside the
    /// shared credential/note services (not adapters), so Tauri, CLI, and TUI
    /// all record identically, and only after authorization succeeded. The
    /// event carries stable identifiers and schema field keys only, never a
    /// value. Callers treat this as best-effort observability, mirroring the
    /// execution lifecycle events: an authorized disclosure that already
    /// happened cannot be rolled back because observability storage lost a
    /// revision race.
    #[allow(dead_code)] // Public seam for future fail-closed disclosure audit decisions.
    #[allow(clippy::too_many_arguments)] // One explicit argument per recorded event dimension.
    pub(crate) fn record_disclosure_event(
        &self,
        vault_id: Option<&str>,
        event_type: &str,
        resource_type: &str,
        resource_id: String,
        credential_id: Option<String>,
        metadata: Option<Value>,
    ) -> Result<String, UsageError> {
        self.append_event(
            vault_id,
            event_type,
            resource_type,
            Some(resource_id),
            None,
            None,
            None,
            credential_id,
            "completed",
            metadata,
        )
    }

    /// Appends one already-redacted observability event and compacts oldest events
    /// deterministically. This is vault-mutation-based and returns revision conflicts
    /// rather than silently dropping observability records.
    #[allow(clippy::too_many_arguments)] // One explicit argument per recorded event dimension.
    pub(crate) fn append_event(
        &self,
        vault_id: Option<&str>,
        event_type: &str,
        resource_type: &str,
        resource_id: Option<String>,
        execution_id: Option<String>,
        project_id: Option<String>,
        environment_id: Option<String>,
        credential_id: Option<String>,
        status: &str,
        metadata: Option<Value>,
    ) -> Result<String, UsageError> {
        push_usage_event(
            &self.credential,
            vault_id,
            event_type,
            resource_type,
            resource_id,
            execution_id,
            project_id,
            environment_id,
            credential_id,
            status,
            metadata,
        )
    }
}

#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)] // Owned evidence must survive bounded conflict retries.
fn push_usage_event(
    credential: &CredentialService,
    vault_id: Option<&str>,
    event_type: &str,
    resource_type: &str,
    resource_id: Option<String>,
    execution_id: Option<String>,
    project_id: Option<String>,
    environment_id: Option<String>,
    credential_id: Option<String>,
    status: &str,
    metadata: Option<Value>,
) -> Result<String, UsageError> {
    mutate_observability(credential, vault_id, || {
        let resource_id = resource_id.clone();
        let execution_id = execution_id.clone();
        let project_id = project_id.clone();
        let environment_id = environment_id.clone();
        let credential_id = credential_id.clone();
        let metadata = metadata.clone();
        move |payload, timestamp, crypto| {
            insert_usage_event_in_payload(
                payload,
                timestamp,
                crypto,
                event_type,
                resource_type,
                resource_id,
                execution_id,
                project_id,
                environment_id,
                credential_id,
                status,
                metadata,
            )
        }
    })
}

#[allow(clippy::too_many_arguments)] // One explicit argument per recorded event dimension.
fn insert_usage_event_in_payload(
    payload: &mut StructuredVaultPayload,
    timestamp: &str,
    crypto: &dyn CryptoPrimitives,
    event_type: &str,
    resource_type: &str,
    resource_id: Option<String>,
    execution_id: Option<String>,
    project_id: Option<String>,
    environment_id: Option<String>,
    credential_id: Option<String>,
    status: &str,
    metadata: Option<Value>,
) -> Result<String, UsageError> {
    let bytes = crypto
        .random_bytes(16)
        .map_err(|_| CredentialError::Crypto)?;
    let mut raw = [0u8; 16];
    raw.copy_from_slice(bytes.expose_secret());
    let id = prefixed_uuid4_from_bytes("usage_", &raw);
    let sequence = execution_id.as_deref().map_or(1, |target| {
        let existing = payload
            .usage_events
            .iter()
            .filter(|event| event.execution_id.as_deref() == Some(target))
            .count();
        // Event validation rejects sequences beyond the per-execution cap.
        u32::try_from(existing).map_or(u32::MAX, |existing| existing.saturating_add(1))
    });
    payload.version = payload.version.max(5);
    let event = UsageEventRecord {
        id: id.clone(),
        execution_id,
        sequence,
        event_type: event_type.into(),
        resource_type: resource_type.into(),
        resource_id,
        project_id,
        environment_id,
        credential_id,
        vault_id: payload.vault_id.clone(),
        profile_id: None,
        agent_id: None,
        status: status.into(),
        timestamp: timestamp.into(),
        metadata,
    };
    // The retained events are kept in (timestamp, id) order and ids
    // are unique, so inserting at the exact position produces the
    // same total order as sorting the whole bounded vector after
    // every append.
    let position = payload.usage_events.partition_point(|existing| {
        (existing.timestamp.as_str(), existing.id.as_str())
            <= (event.timestamp.as_str(), event.id.as_str())
    });
    payload.usage_events.insert(position, event);
    // A payload written by an older build may not be ordered, so
    // repair it instead of assuming the insertion kept the
    // invariant.
    if !payload.usage_events.is_sorted_by(|left, right| {
        (left.timestamp.as_str(), left.id.as_str()) <= (right.timestamp.as_str(), right.id.as_str())
    }) {
        payload.usage_events.sort_by(|left, right| {
            left.timestamp
                .cmp(&right.timestamp)
                .then(left.id.cmp(&right.id))
        });
    }
    if payload.usage_events.len() > MAX_USAGE_EVENTS {
        let overflow = payload.usage_events.len() - MAX_USAGE_EVENTS;
        payload.usage_events.drain(..overflow);
    }
    Ok(id)
}

fn update_execution_in_payload(
    payload: &mut StructuredVaultPayload,
    execution_id: &str,
    mutate: &mut dyn FnMut(&mut ExecutionRecord),
) -> Result<(), UsageError> {
    payload.version = payload.version.max(5);
    let Some(existing) = payload
        .executions
        .iter_mut()
        .find(|execution| execution.id == execution_id)
    else {
        return Err(CredentialError::NotFound);
    };
    mutate(existing);
    existing.revision = existing
        .revision
        .checked_add(1)
        .ok_or(CredentialError::Conflict)?;
    Ok(())
}

fn upsert_execution_in_payload(
    payload: &mut StructuredVaultPayload,
    record: ExecutionRecord,
) -> Result<(), UsageError> {
    payload.version = payload.version.max(5);
    if let Some(existing) = payload
        .executions
        .iter_mut()
        .find(|execution| execution.id == record.id)
    {
        if existing.revision.checked_add(1) != Some(record.revision) {
            return Err(CredentialError::Conflict);
        }
        *existing = record;
    } else {
        if payload.executions.len() >= MAX_EXECUTION_RECORDS {
            payload
                .executions
                .sort_by(|left, right| left.requested_at.cmp(&right.requested_at));
            payload.executions.remove(0);
        }
        payload.executions.push(record);
    }
    Ok(())
}

/// One incomplete execution row as restart reconciliation sees it: identity
/// plus the runner pid and timestamps used to prove the runner is gone.
#[derive(Debug, Clone)]
pub(crate) struct IncompleteExecutionCandidate {
    pub id: String,
    pub runner_process_id: u32,
    pub requested_at: String,
    pub started_at: Option<String>,
}

impl UsageService {
    /// Incomplete rows with the runner evidence restart reconciliation
    /// needs: the recorded runner pid and the timestamps that bound the
    /// record's age. Reconciliation decides staleness from these fields
    /// without a second vault read per row.
    pub(crate) fn incomplete_execution_candidates(
        &self,
        vault_id: Option<&str>,
    ) -> Result<Vec<IncompleteExecutionCandidate>, UsageError> {
        self.credential.read_payload(vault_id, |payload| {
            Ok(payload
                .executions
                .iter()
                .filter(|execution| {
                    !crate::modules::activity::model::terminal_execution_status(&execution.status)
                        && execution.completed_at.is_none()
                })
                .map(|execution| IncompleteExecutionCandidate {
                    id: execution.id.clone(),
                    runner_process_id: execution.runner_process_id,
                    requested_at: execution.requested_at.clone(),
                    started_at: execution.started_at.clone(),
                })
                .collect())
        })
    }

    /// Mutates one execution inside the same vault revision transaction that
    /// commits it. Unlike a read-modify-write through two service calls, an
    /// unrelated concurrent vault mutation cannot make the supplied revision
    /// stale between read and write.
    pub(crate) fn update_execution(
        &self,
        vault_id: Option<&str>,
        execution_id: &str,
        mutate_record: impl FnMut(&mut ExecutionRecord),
    ) -> Result<(), UsageError> {
        let execution_id = execution_id.to_owned();
        let mut mutate_record =
            Some(Box::new(mutate_record) as Box<dyn FnMut(&mut ExecutionRecord)>);
        mutate_observability(&self.credential, vault_id, || {
            let execution_id = execution_id.clone();
            let mut mutate_record = mutate_record
                .take()
                .expect("execution mutator is consumed by its single mutation call");
            move |payload, _timestamp, _crypto| {
                update_execution_in_payload(payload, &execution_id, &mut *mutate_record)
            }
        })
    }

    /// Atomically mutates one execution and appends its lifecycle event in the
    /// same encrypted vault mutation. Either both records commit or neither does.
    #[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)] // Owned evidence must survive bounded conflict retries.
    pub(crate) fn update_execution_lifecycle_with_event(
        &self,
        vault_id: Option<&str>,
        execution_id: &str,
        project_id: &str,
        event_type: &str,
        status: &str,
        metadata: Option<Value>,
        mutate_record: impl FnMut(&mut ExecutionRecord),
    ) -> Result<String, UsageError> {
        let execution_id = execution_id.to_owned();
        let project_id = project_id.to_owned();
        let mut mutate_record =
            Some(Box::new(mutate_record) as Box<dyn FnMut(&mut ExecutionRecord)>);
        mutate_observability(&self.credential, vault_id, || {
            let execution_id = execution_id.clone();
            let project_id = project_id.clone();
            let metadata = metadata.clone();
            let mut mutate_record = mutate_record
                .take()
                .expect("execution mutator is consumed by its single mutation call");
            move |payload, timestamp, crypto| {
                update_execution_in_payload(payload, &execution_id, &mut *mutate_record)?;
                insert_usage_event_in_payload(
                    payload,
                    timestamp,
                    crypto,
                    event_type,
                    "execution",
                    Some(execution_id.clone()),
                    Some(execution_id.clone()),
                    Some(project_id),
                    None,
                    None,
                    status,
                    metadata,
                )
            }
        })
    }

    /// Atomically inserts or updates one execution record and its first timeline
    /// event in the same encrypted vault mutation. Either both records commit
    /// or neither does.
    #[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)] // Owned evidence must survive bounded conflict retries.
    pub(crate) fn upsert_execution_with_event(
        &self,
        vault_id: Option<&str>,
        record: ExecutionRecord,
        event_type: &str,
        resource_type: &str,
        resource_id: Option<String>,
        execution_id: Option<String>,
        project_id: Option<String>,
        environment_id: Option<String>,
        credential_id: Option<String>,
        status: &str,
        metadata: Option<Value>,
    ) -> Result<String, UsageError> {
        mutate_observability(&self.credential, vault_id, || {
            let record = record.clone();
            let resource_id = resource_id.clone();
            let execution_id = execution_id.clone();
            let project_id = project_id.clone();
            let environment_id = environment_id.clone();
            let credential_id = credential_id.clone();
            let metadata = metadata.clone();
            move |payload, timestamp, crypto| {
                upsert_execution_in_payload(payload, record)?;
                insert_usage_event_in_payload(
                    payload,
                    timestamp,
                    crypto,
                    event_type,
                    resource_type,
                    resource_id,
                    execution_id,
                    project_id,
                    environment_id,
                    credential_id,
                    status,
                    metadata,
                )
            }
        })
    }
}

impl CredentialService {
    /// Best-effort recording of one successful authorized disclosure. Uses
    /// the same append path as execution observability events; failures are
    /// ignored by design (see `UsageService::record_disclosure_event`).
    pub(crate) fn record_disclosure_best_effort(
        &self,
        vault_id: Option<&str>,
        event_type: &str,
        resource_type: &str,
        resource_id: &str,
        credential_id: Option<&str>,
        field_key: Option<&str>,
    ) {
        let metadata = field_key.map(|key| serde_json::json!({ "fieldKey": key }));
        let _ = push_usage_event(
            self,
            vault_id,
            event_type,
            resource_type,
            Some(resource_id.to_owned()),
            None,
            None,
            None,
            credential_id.map(str::to_owned),
            "completed",
            metadata,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{
        UsageListRequest, apply_event_cursor, apply_execution_cursor, event_page, execution_page,
    };
    use crate::modules::activity::model::{ExecutionRecord, UsageEventRecord};

    fn refs(events: &[UsageEventRecord]) -> Vec<&UsageEventRecord> {
        events.iter().collect()
    }

    fn event(id: &str, timestamp: &str) -> UsageEventRecord {
        UsageEventRecord {
            id: id.into(),
            execution_id: None,
            sequence: 1,
            event_type: "process-exited".into(),
            resource_type: "execution".into(),
            resource_id: None,
            project_id: None,
            environment_id: None,
            credential_id: None,
            vault_id: "vault-1".into(),
            profile_id: None,
            agent_id: None,
            status: "completed".into(),
            timestamp: timestamp.into(),
            metadata: None,
        }
    }

    /// The reporter fixture shape: a burst of runs whose events share few
    /// distinct timestamps, so page boundaries routinely land inside a
    /// same-timestamp group.
    fn burst_events() -> Vec<UsageEventRecord> {
        let stamps = [
            "2026-01-01T00:00:03.000Z",
            "2026-01-01T00:00:02.000Z",
            "2026-01-01T00:00:01.000Z",
            "2026-01-01T00:00:00.000Z",
        ];
        (0..228)
            .map(|index| event(&format!("usage_{index:04}"), stamps[index % stamps.len()]))
            .collect()
    }

    fn walk_ids(events: &[UsageEventRecord], limit: usize) -> Vec<String> {
        let rows = refs(events);
        let mut ids = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let request = UsageListRequest {
                limit,
                cursor: cursor.clone(),
                ..UsageListRequest::default()
            };
            let page = event_page(&rows, &request).expect("valid page request");
            ids.extend(page.events.iter().map(|event| event.id.clone()));
            let Some(next) = page.next_cursor else {
                break;
            };
            cursor = Some(next);
        }
        ids
    }

    #[test]
    fn event_pagination_returns_each_event_exactly_once_at_every_page_size() {
        let events = burst_events();
        let expected: BTreeSet<String> = events.iter().map(|event| event.id.clone()).collect();
        assert_eq!(expected.len(), 228);

        for limit in [200usize, 50, 20, 13, 11, 7, 1] {
            let ids = walk_ids(&events, limit);
            let unique: BTreeSet<String> = ids.iter().cloned().collect();
            assert_eq!(
                unique, expected,
                "limit {limit} must return every event exactly once"
            );
            assert_eq!(
                ids.len(),
                228,
                "limit {limit} must not duplicate or skip rows"
            );
        }
    }

    #[test]
    fn event_walk_order_is_timestamp_descending_then_id_descending() {
        let events = burst_events();
        let ids = walk_ids(&events, 13);
        let mut sorted = events.clone();
        sorted.sort_by(|left, right| {
            right
                .timestamp
                .cmp(&left.timestamp)
                .then(right.id.cmp(&left.id))
        });
        let expected: Vec<String> = sorted.iter().map(|event| event.id.clone()).collect();
        assert_eq!(ids, expected);
    }

    #[test]
    fn cursor_inside_a_shared_timestamp_group_loses_no_rows() {
        // Page boundary lands mid-group: the same-timestamp successors must
        // follow the cursor row instead of being drained with it.
        let events = burst_events();
        let rows = refs(&events);
        let page = event_page(
            &rows,
            &UsageListRequest {
                limit: 11,
                ..UsageListRequest::default()
            },
        )
        .expect("first page");
        let cursor = page.next_cursor.expect("more pages");
        let mut sorted = rows.clone();
        sorted.sort_by(|left, right| {
            right
                .timestamp
                .cmp(&left.timestamp)
                .then(right.id.cmp(&left.id))
        });
        let rest = apply_event_cursor(&sorted, Some(&cursor)).expect("cursor row present");
        assert_eq!(
            rest.first().map(|event| event.id.as_str()),
            Some("usage_0180")
        );
        assert_eq!(rest.len(), 228 - 11);
        assert!(
            !rest.iter().any(|event| event.id == cursor),
            "cursor row itself is not repeated"
        );
    }

    #[test]
    fn unknown_cursor_is_a_validation_error_not_an_empty_page() {
        let events = burst_events();
        let result = event_page(
            &refs(&events),
            &UsageListRequest {
                cursor: Some("usage_missing".into()),
                limit: 20,
                ..UsageListRequest::default()
            },
        );
        assert!(matches!(
            result,
            Err(crate::modules::credential::domain::CredentialError::Validation(_))
        ));
    }

    #[test]
    fn exact_page_boundary_ends_the_walk_without_a_cursor() {
        let events: Vec<UsageEventRecord> = (0..20)
            .map(|index| event(&format!("usage_{index:04}"), "2026-01-01T00:00:00.000Z"))
            .collect();
        let page = event_page(
            &refs(&events),
            &UsageListRequest {
                limit: 20,
                ..UsageListRequest::default()
            },
        )
        .expect("exact page");
        assert_eq!(page.events.len(), 20);
        assert_eq!(page.next_cursor, None);
    }

    fn execution(id: &str, requested_at: &str, status: &str) -> ExecutionRecord {
        ExecutionRecord {
            id: id.into(),
            correlation_id: format!("correlation-{id}"),
            vault_id: "vault-1".into(),
            profile_id: None,
            database_id: None,
            project_id: "project-1".into(),
            project_name: "Demo".into(),
            environment_ids: Vec::new(),
            environment_names: Vec::new(),
            environment_revisions: Vec::new(),
            credential_references: Vec::new(),
            requester: "test".into(),
            request_source: "cli".into(),
            agent_id: None,
            working_directory: ".".into(),
            executable: "echo".into(),
            arguments: Vec::new(),
            process_id: None,
            runner_process_id: 0,
            status: status.into(),
            requested_at: requested_at.into(),
            started_at: None,
            completed_at: None,
            duration_ms: None,
            authorized_variable_count: 0,
            delivered_variable_count: 0,
            run_configuration_id: None,
            run_configuration_name: None,
            overridden_variable_count: 0,
            conflict_strategy: None,
            exit_code: None,
            failure_classification: None,
            termination_reason: None,
            cleanup_outcome: None,
            revision: 1,
        }
    }

    fn burst_executions() -> Vec<ExecutionRecord> {
        let stamps = [
            "2026-01-01T00:00:03.000Z",
            "2026-01-01T00:00:02.000Z",
            "2026-01-01T00:00:01.000Z",
            "2026-01-01T00:00:00.000Z",
        ];
        (0..76)
            .map(|index| {
                execution(
                    &format!("execution_{index:04}"),
                    stamps[index % stamps.len()],
                    if index % 3 == 0 {
                        "running"
                    } else {
                        "completed"
                    },
                )
            })
            .collect()
    }

    fn execution_refs(executions: &[ExecutionRecord]) -> Vec<&ExecutionRecord> {
        executions.iter().collect()
    }

    fn walk_execution_ids(
        executions: &[ExecutionRecord],
        request: &UsageListRequest,
    ) -> (Vec<String>, Vec<usize>) {
        let rows = execution_refs(executions);
        let mut ids = Vec::new();
        let mut totals = Vec::new();
        let mut cursor = request.cursor.clone();
        loop {
            let page_request = UsageListRequest {
                cursor: cursor.clone(),
                limit: request.limit,
                status: request.status.clone(),
                active_only: request.active_only,
                ..UsageListRequest::default()
            };
            let page = execution_page(&rows, &page_request).expect("valid execution page");
            totals.push(page.total);
            ids.extend(page.items.iter().map(|item| item.id.clone()));
            let Some(next) = page.next_cursor else { break };
            cursor = Some(next);
        }
        (ids, totals)
    }

    #[test]
    fn execution_pagination_returns_each_execution_exactly_once_at_every_page_size() {
        let executions = burst_executions();
        let expected: BTreeSet<String> = executions.iter().map(|row| row.id.clone()).collect();
        assert_eq!(expected.len(), 76);

        for limit in [200usize, 50, 20, 19, 13, 11, 7, 1] {
            let request = UsageListRequest {
                limit,
                ..UsageListRequest::default()
            };
            let (ids, totals) = walk_execution_ids(&executions, &request);
            let unique: BTreeSet<String> = ids.iter().cloned().collect();
            assert_eq!(
                unique, expected,
                "limit {limit} must return every execution once"
            );
            assert_eq!(
                ids.len(),
                76,
                "limit {limit} must not duplicate or skip rows"
            );
            assert!(
                totals.iter().all(|total| *total == 76),
                "limit {limit}: total must stay at the filtered count on every page"
            );
        }
    }

    #[test]
    fn execution_total_and_cursor_use_the_status_filtered_set() {
        let executions = burst_executions();
        let request = UsageListRequest {
            limit: 13,
            status: Some("running".into()),
            ..UsageListRequest::default()
        };
        let (ids, totals) = walk_execution_ids(&executions, &request);
        let expected: BTreeSet<String> = executions
            .iter()
            .filter(|row| row.status == "running")
            .map(|row| row.id.clone())
            .collect();
        assert_eq!(expected.len(), 26);
        assert_eq!(ids.iter().cloned().collect::<BTreeSet<_>>(), expected);
        assert_eq!(ids.len(), 26);
        assert!(totals.iter().all(|total| *total == 26));
    }

    #[test]
    fn execution_active_filter_pages_only_non_terminal_records() {
        let executions = burst_executions();
        let request = UsageListRequest {
            limit: 7,
            active_only: true,
            ..UsageListRequest::default()
        };
        let (ids, totals) = walk_execution_ids(&executions, &request);
        assert_eq!(ids.len(), 26);
        assert_eq!(
            ids.iter().cloned().collect::<BTreeSet<_>>().len(),
            26,
            "active walk must not duplicate records"
        );
        assert!(totals.iter().all(|total| *total == 26));
        assert!(ids.iter().all(|id| {
            executions
                .iter()
                .find(|row| &row.id == id)
                .is_some_and(|row| row.status == "running")
        }));
    }

    #[test]
    fn execution_cursor_inside_a_shared_timestamp_group_loses_no_rows() {
        let executions = burst_executions();
        let rows = execution_refs(&executions);
        let page = execution_page(
            &rows,
            &UsageListRequest {
                limit: 11,
                ..UsageListRequest::default()
            },
        )
        .expect("first execution page");
        let cursor = page.next_cursor.expect("more execution pages");
        let mut sorted = rows.clone();
        sorted.sort_by(|left, right| {
            right
                .requested_at
                .cmp(&left.requested_at)
                .then(right.id.cmp(&left.id))
        });
        let rest = apply_execution_cursor(&sorted, Some(&cursor)).expect("cursor row present");
        assert_eq!(rest.len(), 76 - 11);
        assert!(!rest.iter().any(|row| row.id == cursor));
        assert_eq!(
            rest.first().map(|row| row.id.as_str()),
            Some("execution_0028")
        );
    }

    #[test]
    fn unknown_execution_cursor_is_a_validation_error() {
        let executions = burst_executions();
        let result = execution_page(
            &execution_refs(&executions),
            &UsageListRequest {
                cursor: Some("execution_missing".into()),
                limit: 13,
                ..UsageListRequest::default()
            },
        );
        assert!(matches!(
            result,
            Err(crate::modules::credential::domain::CredentialError::Validation(_))
        ));
    }

    #[test]
    fn execution_exact_page_boundary_ends_without_a_cursor() {
        let executions = burst_executions();
        let page = execution_page(
            &execution_refs(&executions),
            &UsageListRequest {
                limit: 19,
                ..UsageListRequest::default()
            },
        )
        .expect("first exact-boundary page");
        assert_eq!(page.total, 76);
        assert_eq!(page.items.len(), 19);
        assert!(page.next_cursor.is_some());

        let mut cursor = page.next_cursor;
        let mut pages = 1usize;
        while let Some(current) = cursor {
            let next_page = execution_page(
                &execution_refs(&executions),
                &UsageListRequest {
                    cursor: Some(current),
                    limit: 19,
                    ..UsageListRequest::default()
                },
            )
            .expect("exact-boundary page");
            pages += 1;
            cursor = next_page.next_cursor;
        }
        assert_eq!(pages, 4);
    }
}
