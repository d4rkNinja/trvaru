//! Shared leaf-operation adapters for credential routes.
//!
//! Each `run_*` function is the single handler body for every CLI route that
//! maps to the same [`CredentialService`] operation (for example `trvaru ls`,
//! `trvaru list`, and `trvaru credential list`). They only collect interface
//! input, invoke the service, map typed errors, and format output.

use std::fmt::Write as _;
use std::io::IsTerminal;

use clap::ArgMatches;
use serde_json::json;

use super::credential::{
    self, confirm_interactive, credential_error, details_for, details_json, details_text, explicit,
    field_updates_from_json, field_value_from_frame, field_value_from_json, fields_from_json, flag,
    has_arg, json_outcome, json_requested, name_reference, parse_field_type, primary_secret_key,
    reject_json_reveal, reveal, status_json, structured_reference, summary_json, summary_text,
    text_outcome, unlock, unlocked_service,
};
use crate::core::context::AppContext;
use crate::core::contracts::{CommandInvocation, CommandOutcome};
use crate::core::errors::AppError;
use crate::modules::credential::domain::{
    CredentialSort, FieldValueState, MAX_CREDENTIAL_FIELDS, MaskedUpdate, SortDirection, TagMatch,
    ValidationConstraints,
};
use crate::modules::credential::history::{
    HistoryListRequest, HistoryRestoreRequest, HistoryVersionMetadata, HistoryVersionRequest,
};
use crate::modules::credential::service::{
    AddFieldRequest, CopyFieldRequest, CreateCredentialRequest, CredentialReference,
    CustomFieldInput, DuplicateCredentialRequest, ListCredentialsRequest, RemoveCredentialRequest,
    RemoveFieldRequest, RenameCredentialRequest, UpdateCredentialRequest,
    UpdateCustomFieldLabelRequest, UpdateFieldRequest,
};
const KNOWN_DEFINITION_KEYS: &[&str] = &[
    "name",
    "description",
    "tags",
    "expiresAt",
    "values",
    "customFields",
];

fn usage(message: impl Into<String>) -> AppError {
    AppError::usage(message)
}

fn flat_route(invocation: &CommandInvocation, name: &str) -> bool {
    invocation.path().segments() == [name]
}

fn non_tty_stdout() -> bool {
    !std::io::stdout().is_terminal()
}

/// Parses the optional `--offset` page-start for list routes. Absent means
/// the first page (0). Unlike `--limit`, any non-negative whole number is
/// accepted at the adapter; the service still bounds the page size.
fn usize_offset(matches: &ArgMatches) -> Result<usize, AppError> {
    match explicit(matches, "offset") {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| usage("--offset expects a whole number")),
        None => Ok(0),
    }
}

fn usize_limit(
    matches: &ArgMatches,
    id: &str,
    default: usize,
    maximum: usize,
) -> Result<usize, AppError> {
    let value = match explicit(matches, id) {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| usage(format!("--{id} expects a whole number")))?,
        None => default,
    };
    if value == 0 || value > maximum {
        return Err(usage(format!("--{id} must be 1-{maximum}")));
    }
    Ok(value)
}

fn positional<'a>(matches: &'a ArgMatches, ids: &[&str]) -> Option<&'a str> {
    ids.iter()
        .find(|id| has_arg(matches, id))
        .and_then(|id| matches.get_one::<String>(id).map(String::as_str))
}

fn vault_opt(matches: &ArgMatches) -> Option<String> {
    explicit(matches, "vault")
}

fn count_command_frames(matches: &ArgMatches, ids: &[&str]) -> usize {
    ids.iter().filter(|id| flag(matches, id)).count()
}

/// `trvaru ls [pattern]`, `trvaru list [pattern]`, `trvaru credential list`,
/// `trvaru item list`.
pub(crate) fn run_list(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let service = unlocked_service(matches, context)?;
    let limit = usize_limit(matches, "limit", 50, 100)?;
    let offset = usize_offset(matches)?;
    let query = positional(matches, &["pattern", "query"]).map(str::to_owned);
    let page = service
        .list_credentials(&ListCredentialsRequest {
            vault_id: vault_opt(matches),
            case_sensitive: flag(matches, "case-sensitive"),
            query,
            tags: if has_arg(matches, "tag") {
                matches
                    .get_many::<String>("tag")
                    .map(|values| values.cloned().collect())
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
            tag_match: if flag(matches, "match-any") {
                TagMatch::Any
            } else {
                TagMatch::All
            },
            without_tags: flag(matches, "without-tags"),
            folder: explicit(matches, "folder"),
            unfiled: flag(matches, "unfiled"),
            include_descendants: flag(matches, "include-descendants"),
            include_removed: flag(matches, "include-removed"),
            sort: match explicit(matches, "sort").as_deref() {
                None | Some("name") => CredentialSort::Name,
                Some("created" | "createdAt") => CredentialSort::CreatedAt,
                Some("updated" | "updatedAt") => CredentialSort::UpdatedAt,
                Some("template") => CredentialSort::Template,
                Some(_) => {
                    return Err(usage("sort must be name, template, created, or updated"));
                }
            },
            direction: if flag(matches, "desc") {
                SortDirection::Descending
            } else {
                SortDirection::Ascending
            },
            offset,
            limit,
        })
        .map_err(credential_error)?;
    // Continuation is explicit in every output shape: a page that does not
    // reach the total reports hasMore/nextOffset instead of truncating
    // silently. nextOffset is null on the final page.
    let returned_end = page.offset.saturating_add(page.items.len());
    let has_more = returned_end < page.total;
    let next_offset = has_more.then_some(returned_end);
    // Case-insensitive matching is the default, so --ignore-case needs no
    // extra handling; --case-sensitive is carried into the list request.
    let machine_output = json_requested(matches, invocation.json_requested())
        || ((flat_route(invocation, "ls") || flat_route(invocation, "list")) && non_tty_stdout());
    if machine_output {
        if flat_route(invocation, "ls") {
            json_outcome(&json!({
                "revision": page.vault_revision,
                "names": page
                    .items
                    .iter()
                    .map(|item| crate::presentation::terminal::sanitize_control_text(&item.name))
                    .collect::<Vec<_>>(),
                "total": page.total,
                "offset": page.offset,
                "limit": page.limit,
                "hasMore": has_more,
                "nextOffset": next_offset,
            }))
        } else {
            json_outcome(&json!({
                "items": page.items.iter().map(summary_json).collect::<Vec<_>>(),
                "total": page.total,
                "offset": page.offset,
                "limit": page.limit,
                "hasMore": has_more,
                "nextOffset": next_offset,
                "vaultRevision": page.vault_revision,
            }))
        }
    } else {
        let mut output = summary_text(&page.items);
        if has_more {
            use std::fmt::Write as _;
            let _ = writeln!(
                output,
                "... and {} more (showing {} of {}); run again with --offset {} to continue.",
                page.total - returned_end,
                returned_end,
                page.total,
                returned_end,
            );
        }
        Ok(text_outcome(output))
    }
}

/// `trvaru get <name>` / `trvaru credential show <name>` / `trvaru item show`.
pub(crate) fn run_show(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    reference: &CredentialReference,
) -> Result<CommandOutcome, AppError> {
    // JSON is a redacted-only output contract. Rejecting the combination
    // before unlock or reveal keeps an explicit JSON invocation from ever
    // degrading to a raw plaintext stdout stream.
    reject_json_reveal(matches, invocation.json_requested())?;
    let service = unlocked_service(matches, context)?;
    let details = details_for(&service, matches, reference)?;
    if flag(matches, "reveal") || flag(matches, "reveal-base64") {
        let key = match explicit(matches, "key") {
            Some(key) => key,
            None => primary_secret_key(&details)?,
        };
        return reveal(
            &service,
            matches,
            reference,
            &key,
            flag(matches, "reveal-base64"),
        );
    }
    let machine_output = json_requested(matches, invocation.json_requested())
        || (flat_route(invocation, "get") && non_tty_stdout());
    if machine_output {
        if flat_route(invocation, "get")
            && let Ok(primary_key) = primary_secret_key(&details)
        {
            let primary = details
                .fields
                .iter()
                .find(|field| field.key.as_str() == primary_key);
            let masked = primary.is_some_and(|field| {
                matches!(
                    field.value_state,
                    FieldValueState::Present { .. } | FieldValueState::Empty
                )
            });
            return json_outcome(&json!({
                "name": crate::presentation::terminal::sanitize_control_text(&details.name),
                "value": masked.then_some("[REDACTED]"),
                "revision": details.revision,
            }));
        }
        json_outcome(&details_json(&details))
    } else {
        Ok(text_outcome(details_text(&details)))
    }
}

/// `trvaru has <name>`.
pub(crate) fn run_has(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let name = positional(matches, &["name"])
        .ok_or_else(|| usage("a credential name is required"))?
        .to_owned();
    let service = unlocked_service(matches, context)?;
    let matches_found = service
        .duplicate_name_report(vault_opt(matches).as_deref(), &name)
        .map_err(credential_error)?;
    let exists = !matches_found.is_empty();
    if json_requested(matches, invocation.json_requested()) {
        json_outcome(&json!({"exists": exists}))
    } else {
        Ok(text_outcome(if exists { "true" } else { "false" }))
    }
}

/// `trvaru mv` / `trvaru credential rename` / `trvaru item rename`.
pub(crate) fn run_rename(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    reference: CredentialReference,
    new_name: &str,
) -> Result<CommandOutcome, AppError> {
    let service = unlocked_service(matches, context)?;
    let details = details_for(&service, matches, &reference)?;
    let receipt = service
        .rename_credential(RenameCredentialRequest {
            vault_id: vault_opt(matches),
            reference,
            expected_revision: details.revision,
            new_name: new_name.to_owned(),
        })
        .map_err(credential_error)?;
    if json_requested(matches, invocation.json_requested()) || flat_route(invocation, "mv") {
        json_outcome(&json!({
            "id": receipt.credential_id,
            "name": new_name,
            "revision": receipt.credential_revision,
            "vaultRevision": receipt.vault_revision,
        }))
    } else {
        Ok(text_outcome(format!(
            "Renamed to {}.",
            crate::presentation::terminal::sanitize_control_text(new_name)
        )))
    }
}

/// `trvaru rm` / `trvaru remove` / `trvaru credential remove` /
/// `trvaru item remove`.
pub(crate) fn run_remove(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    reference: CredentialReference,
    name: &str,
) -> Result<CommandOutcome, AppError> {
    let confirmed_flag = flag(matches, "yes") || flag(matches, "confirm");
    if !confirmed_flag {
        let prompt = format!(
            "Remove credential '{}'?",
            crate::presentation::terminal::sanitize_control_text(name)
        );
        if !confirm_interactive(&prompt, &["--yes", "--confirm"])? {
            return Err(AppError::new(
                crate::core::errors::ErrorCode::ConfirmationRequired,
                "removal was declined",
            ));
        }
    }
    let service = unlocked_service(matches, context)?;
    let details = details_for(&service, matches, &reference)?;
    let receipt = service
        .remove_credential(&RemoveCredentialRequest {
            vault_id: vault_opt(matches),
            reference,
            expected_revision: details.revision,
            confirmation_name: details.name.clone(),
        })
        .map_err(credential_error)?;
    if json_requested(matches, invocation.json_requested()) || flat_route(invocation, "rm") {
        json_outcome(&json!({
            "id": receipt.credential_id,
            "name": details.name,
            "removed": true,
            "revision": receipt.credential_revision,
            "vaultRevision": receipt.vault_revision,
        }))
    } else {
        Ok(text_outcome(format!(
            "Removed {}.",
            crate::presentation::terminal::sanitize_control_text(&details.name)
        )))
    }
}

/// `trvaru view` — secret-free status plus a compact credential list.
pub(crate) fn run_view(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let service = unlocked_service(matches, context)?;
    let status = service.status().map_err(credential_error)?;
    let page = service
        .list_credentials(&ListCredentialsRequest {
            vault_id: vault_opt(matches),
            case_sensitive: false,
            query: None,
            tags: if has_arg(matches, "tag") {
                matches
                    .get_many::<String>("tag")
                    .map(|values| values.cloned().collect())
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
            tag_match: if flag(matches, "match-any") {
                TagMatch::Any
            } else {
                TagMatch::All
            },
            without_tags: flag(matches, "without-tags"),
            folder: explicit(matches, "folder"),
            unfiled: flag(matches, "unfiled"),
            include_descendants: flag(matches, "include-descendants"),
            include_removed: false,
            sort: CredentialSort::Name,
            direction: SortDirection::Ascending,
            offset: 0,
            limit: 20,
        })
        .map_err(credential_error)?;
    if json_requested(matches, invocation.json_requested()) {
        json_outcome(&json!({
            "status": status_json(&status, None),
            "credentials": page.items.iter().map(summary_json).collect::<Vec<_>>(),
            "total": page.total,
        }))
    } else {
        let mut output = String::new();
        let _ = writeln!(
            output,
            "Profile: {}\nDatabase: {}\nVault: {}\nCredentials: {}",
            status.profile_id.unwrap_or_default(),
            status.database_id.unwrap_or_default(),
            status.vault_id.unwrap_or_default(),
            page.total,
        );
        output.push_str(&summary_text(&page.items));
        Ok(text_outcome(output))
    }
}

/// `trvaru credential duplicate` (requires `--authorized`).
pub(crate) fn run_duplicate(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let name = positional(matches, &["name"])
        .ok_or_else(|| usage("a credential name is required"))?
        .to_owned();
    let new_name = positional(matches, &["new-name", "new_name"])
        .ok_or_else(|| usage("a new credential name is required"))?
        .to_owned();
    let service = unlocked_service(matches, context)?;
    let receipt = service
        .duplicate_credential(&DuplicateCredentialRequest {
            vault_id: vault_opt(matches),
            reference: name_reference(&name, explicit(matches, "id")),
            new_name,
            explicitly_authorized: flag(matches, "authorized"),
        })
        .map_err(credential_error)?;
    if json_requested(matches, invocation.json_requested()) {
        json_outcome(&json!({
            "id": receipt.credential_id,
            "revision": receipt.credential_revision,
            "vaultRevision": receipt.vault_revision,
        }))
    } else {
        Ok(text_outcome("Duplicated."))
    }
}

/// `trvaru credential field list <name>` / `trvaru field list`.
pub(crate) fn run_field_list(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    reference: &CredentialReference,
) -> Result<CommandOutcome, AppError> {
    let service = unlocked_service(matches, context)?;
    let details = details_for(&service, matches, reference)?;
    if json_requested(matches, invocation.json_requested()) {
        json_outcome(&details_json(&details))
    } else {
        let mut output = String::new();
        for field in &details.fields {
            let _ = writeln!(
                output,
                "{}\t{}\t{}\t{}",
                field.key.as_str(),
                field.field_type.legacy_wire_name(),
                if field.sensitive {
                    "sensitive"
                } else {
                    "public"
                },
                match field.value_state {
                    crate::modules::credential::domain::FieldValueState::Present { .. } =>
                        "present",
                    crate::modules::credential::domain::FieldValueState::Empty => "empty",
                    crate::modules::credential::domain::FieldValueState::Missing => "missing",
                    crate::modules::credential::domain::FieldValueState::Inapplicable =>
                        "inapplicable",
                    crate::modules::credential::domain::FieldValueState::Unreadable => "unreadable",
                },
            );
        }
        Ok(text_outcome(output))
    }
}

/// Copies one field to the OS clipboard through the shared service. The
/// adapter collects the confirmation; the service enforces the copy policy.
fn run_field_copy(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    reference: CredentialReference,
    key: &str,
) -> Result<CommandOutcome, AppError> {
    let service = unlocked_service(matches, context)?;
    // Clipboard exposure of a sensitive or confirm-policy field requires an
    // explicit operator confirmation distinct from the copy request itself,
    // matching the TUI/desktop interaction contract. The confirmation is
    // collected here in the adapter; the service re-enforces the policy.
    let details = details_for(&service, matches, &reference)?;
    let field = details
        .fields
        .iter()
        .find(|field| field.key.as_str() == key)
        .ok_or_else(|| {
            credential_error(crate::modules::credential::domain::CredentialError::NotFound)
        })?;
    let needs_confirmation = field.sensitive
        || field.copy_policy == crate::modules::credential::domain::CopyPolicy::Confirm;
    if needs_confirmation {
        let confirmed_flag = flag(matches, "yes") || flag(matches, "confirm");
        if !confirmed_flag {
            let prompt = format!(
                "Copy sensitive field '{}' to the OS clipboard? Other applications may read it.",
                crate::presentation::terminal::sanitize_control_text(key)
            );
            if !confirm_interactive(&prompt, &["--yes", "--confirm"])? {
                return Err(AppError::new(
                    crate::core::errors::ErrorCode::ConfirmationRequired,
                    "clipboard copy was declined",
                ));
            }
        }
    }
    service
        .copy_field(&CopyFieldRequest {
            vault_id: vault_opt(matches),
            reference,
            field_key: key.to_owned(),
            confirmed: true,
            auto_clear_seconds: None,
        })
        .map_err(credential_error)?;
    if json_requested(matches, invocation.json_requested()) {
        json_outcome(&json!({"copied": true}))
    } else {
        Ok(text_outcome("Copied field value to the clipboard."))
    }
}

/// `trvaru credential field get` / `trvaru field get`.
pub(crate) fn run_field_get(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    reference: CredentialReference,
) -> Result<CommandOutcome, AppError> {
    let key = positional(matches, &["key", "name"])
        .map(str::to_owned)
        .or_else(|| explicit(matches, "key"))
        .ok_or_else(|| usage("a field key is required"))?;
    reject_json_reveal(matches, invocation.json_requested())?;
    if flag(matches, "copy") {
        return run_field_copy(matches, invocation, context, reference, &key);
    }
    if flag(matches, "reveal") || flag(matches, "reveal-base64") {
        let service = unlocked_service(matches, context)?;
        return reveal(
            &service,
            matches,
            &reference,
            &key,
            flag(matches, "reveal-base64"),
        );
    }
    let service = unlocked_service(matches, context)?;
    let details = details_for(&service, matches, &reference)?;
    let field = details
        .fields
        .iter()
        .find(|field| field.key.as_str() == key)
        .ok_or_else(|| {
            credential_error(crate::modules::credential::domain::CredentialError::NotFound)
        })?;
    if json_requested(matches, invocation.json_requested()) {
        json_outcome(&json!({
            "id": field.id,
            "key": field.key.as_str(),
            "label": crate::presentation::terminal::sanitize_control_text(&field.label),
            "type": field.field_type.legacy_wire_name(),
            "sensitive": field.sensitive,
            "value": match field.value_state {
                crate::modules::credential::domain::FieldValueState::Missing =>
                    json!({"state": "missing"}),
                crate::modules::credential::domain::FieldValueState::Empty =>
                    json!({"state": "empty"}),
                crate::modules::credential::domain::FieldValueState::Inapplicable =>
                    json!({"state": "inapplicable"}),
                crate::modules::credential::domain::FieldValueState::Unreadable =>
                    json!({"state": "unreadable"}),
                crate::modules::credential::domain::FieldValueState::Present {
                    redacted,
                    element_count,
                } => json!({
                    "state": "present",
                    "redacted": redacted,
                    "elementCount": element_count,
                }),
            },
        }))
    } else {
        Ok(text_outcome(format!(
            "{} ({}): {}\n",
            field.key.as_str(),
            field.field_type.legacy_wire_name(),
            if field.sensitive {
                "redacted"
            } else {
                "stored"
            },
        )))
    }
}

/// Shared field-value update (`field set`, `credential field edit`).
///
/// `--label` performs a metadata-only relabel through
/// [`CredentialService::update_custom_field_label`]; it is mutually exclusive
/// with every value-mutation flag so one invocation performs one atomic change.
pub(crate) fn run_field_update(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    reference: CredentialReference,
    field_key: &str,
) -> Result<CommandOutcome, AppError> {
    // Exactly one secret-input or clear action may be selected; mixing frames
    // would silently discard input the operator supplied. `--label` is itself
    // a mutation action, so it cannot be combined with any value-update flag.
    // The check runs before unlock so no protected stdin frame is consumed.
    let input_actions = ["clear", "value-stdin", "value-stdin-base64", "values-stdin"]
        .iter()
        .filter(|id| flag(matches, id))
        .count();
    if input_actions > 1 {
        return Err(usage(
            "--clear, --value-stdin, --value-stdin-base64, and --values-stdin are mutually exclusive",
        ));
    }
    if let Some(new_label) = explicit(matches, "label") {
        if input_actions > 0 {
            return Err(usage(
                "--label is mutually exclusive with --clear, --value-stdin, --value-stdin-base64, and --values-stdin",
            ));
        }
        let service = unlocked_service(matches, context)?;
        let details = details_for(&service, matches, &reference)?;
        let receipt = service
            .update_custom_field_label(&UpdateCustomFieldLabelRequest {
                vault_id: vault_opt(matches),
                reference,
                expected_revision: details.revision,
                field_key: field_key.to_owned(),
                new_label,
            })
            .map_err(credential_error)?;
        return mutation_outcome(matches, invocation, &receipt);
    }
    let frames_needed = count_command_frames(
        matches,
        &["value-stdin", "value-stdin-base64", "values-stdin"],
    );
    let (service, mut frames) = unlock(matches, context, frames_needed)?;
    let details = details_for(&service, matches, &reference)?;
    let value = if flag(matches, "clear") {
        MaskedUpdate::Clear
    } else if flag(matches, "value-stdin-base64") {
        let frame = frames
            .pop_front()
            .ok_or_else(|| usage("missing base64 value frame"))?;
        let field = details
            .fields
            .iter()
            .find(|field| field.key.as_str() == field_key)
            .ok_or_else(|| usage(format!("unknown field key '{field_key}'")))?;
        MaskedUpdate::Replace(field_value_from_frame(
            field.field_type,
            field.sensitive,
            &credential::decode_base64_frame(&frame)?,
        ))
    } else if flag(matches, "value-stdin") {
        let frame = frames
            .pop_front()
            .ok_or_else(|| usage("missing value frame"))?;
        let field = details
            .fields
            .iter()
            .find(|field| field.key.as_str() == field_key)
            .ok_or_else(|| usage(format!("unknown field key '{field_key}'")))?;
        MaskedUpdate::Replace(field_value_from_frame(
            field.field_type,
            field.sensitive,
            frame.expose_secret(),
        ))
    } else if flag(matches, "values-stdin") {
        let raw = frames
            .pop_front()
            .ok_or_else(|| usage("missing values frame"))?;
        let updates = field_updates_from_json(&details, raw.expose_secret())?;
        let receipt = service
            .update_credential(UpdateCredentialRequest {
                vault_id: vault_opt(matches),
                reference: reference.clone(),
                expected_revision: details.revision,
                name: MaskedUpdate::Keep,
                description: MaskedUpdate::Keep,
                tags: MaskedUpdate::Keep,
                expires_at: MaskedUpdate::Keep,
                rotation_interval_days: MaskedUpdate::Keep,
                field_updates: updates,
            })
            .map_err(credential_error)?;
        return mutation_outcome(matches, invocation, &receipt);
    } else {
        return Err(usage(
            "a new value requires --value-stdin, --value-stdin-base64, --values-stdin, or --clear; secrets are never accepted as arguments",
        ));
    };
    let receipt = service
        .update_field(UpdateFieldRequest {
            vault_id: vault_opt(matches),
            reference,
            expected_revision: details.revision,
            field_key: field_key.to_owned(),
            value,
        })
        .map_err(credential_error)?;
    mutation_outcome(matches, invocation, &receipt)
}

fn legacy_add_mutation_outcome(
    name: &str,
    receipt: &crate::modules::credential::service::CredentialMutationReceipt,
) -> Result<CommandOutcome, AppError> {
    json_outcome(&json!({
        "saved": true,
        "name": name,
        "id": receipt.credential_id,
        "revision": receipt.credential_revision,
        "vaultRevision": receipt.vault_revision,
    }))
}

fn mutation_outcome(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    receipt: &crate::modules::credential::service::CredentialMutationReceipt,
) -> Result<CommandOutcome, AppError> {
    if json_requested(matches, invocation.json_requested()) {
        json_outcome(&json!({
            "id": receipt.credential_id,
            "revision": receipt.credential_revision,
            "vaultRevision": receipt.vault_revision,
        }))
    } else {
        Ok(CommandOutcome::silent())
    }
}

/// `trvaru credential field add`.
pub(crate) fn run_field_add(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    reference: CredentialReference,
) -> Result<CommandOutcome, AppError> {
    let key = explicit(matches, "key").ok_or_else(|| usage("--key is required"))?;
    let label = explicit(matches, "label").ok_or_else(|| usage("--label is required"))?;
    let field_type =
        parse_field_type(&explicit(matches, "type").ok_or_else(|| usage("--type is required"))?)?;
    let frames_needed = usize::from(flag(matches, "value-stdin"));
    let (service, mut frames) = unlock(matches, context, frames_needed)?;
    let details = details_for(&service, matches, &reference)?;
    let sensitive = if flag(matches, "no-sensitive") {
        Some(false)
    } else if flag(matches, "sensitive") {
        Some(true)
    } else {
        None
    };
    let value = if flag(matches, "value-stdin") {
        let frame = frames
            .pop_front()
            .ok_or_else(|| usage("missing value frame"))?;
        Some(field_value_from_frame(
            field_type,
            sensitive.unwrap_or_else(|| field_type.inherently_sensitive()),
            frame.expose_secret(),
        ))
    } else {
        None
    };
    let receipt = service
        .add_field(AddFieldRequest {
            vault_id: vault_opt(matches),
            reference,
            expected_revision: details.revision,
            field: CustomFieldInput {
                key,
                label,
                description: None,
                field_type,
                required: flag(matches, "required"),
                repeatable: false,
                sensitive,
                validation: ValidationConstraints::default(),
                value,
            },
        })
        .map_err(credential_error)?;
    mutation_outcome(matches, invocation, &receipt)
}

/// `trvaru credential field remove` / `trvaru field remove`.
pub(crate) fn run_field_remove(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    reference: CredentialReference,
    field_key: &str,
) -> Result<CommandOutcome, AppError> {
    let confirmed_flag = flag(matches, "yes") || flag(matches, "confirm");
    if !confirmed_flag
        && !confirm_interactive(
            &format!(
                "Remove field '{}'?",
                crate::presentation::terminal::sanitize_control_text(field_key)
            ),
            &["--yes", "--confirm"],
        )?
    {
        return Err(AppError::new(
            crate::core::errors::ErrorCode::ConfirmationRequired,
            "removal was declined",
        ));
    }
    let service = unlocked_service(matches, context)?;
    let details = details_for(&service, matches, &reference)?;
    let receipt = service
        .remove_field(&RemoveFieldRequest {
            vault_id: vault_opt(matches),
            reference,
            expected_revision: details.revision,
            field_key: field_key.to_owned(),
            confirmed: true,
        })
        .map_err(credential_error)?;
    mutation_outcome(matches, invocation, &receipt)
}

/// `trvaru edit` / `trvaru credential edit`.
pub(crate) fn run_edit(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    reference: CredentialReference,
) -> Result<CommandOutcome, AppError> {
    if flag(matches, "clear-description") && explicit(matches, "description").is_some() {
        return Err(usage(
            "--description and --clear-description are mutually exclusive",
        ));
    }
    if flag(matches, "clear-expires-at") && explicit(matches, "expires-at").is_some() {
        return Err(usage(
            "--expires-at and --clear-expires-at are mutually exclusive",
        ));
    }
    let frames_needed = usize::from(flag(matches, "values-stdin"));
    let (service, mut frames) = unlock(matches, context, frames_needed)?;
    let details = details_for(&service, matches, &reference)?;
    let description = if flag(matches, "clear-description") {
        MaskedUpdate::Clear
    } else {
        explicit(matches, "description")
            .map(MaskedUpdate::Replace)
            .unwrap_or_default()
    };
    let expires_at = if flag(matches, "clear-expires-at") {
        MaskedUpdate::Clear
    } else {
        explicit(matches, "expires-at")
            .map(MaskedUpdate::Replace)
            .unwrap_or_default()
    };
    let rotation = explicit(matches, "rotate-days")
        .map(|raw| {
            raw.parse::<u32>()
                .map_err(|_| usage("--rotate-days expects a whole number"))
        })
        .transpose()?
        .map(MaskedUpdate::Replace)
        .unwrap_or_default();
    let field_updates = if flag(matches, "values-stdin") {
        let raw = frames
            .pop_front()
            .ok_or_else(|| usage("missing values frame"))?;
        field_updates_from_json(&details, raw.expose_secret())?
    } else {
        Vec::new()
    };
    let receipt = service
        .update_credential(UpdateCredentialRequest {
            vault_id: vault_opt(matches),
            reference,
            expected_revision: details.revision,
            name: MaskedUpdate::Keep,
            description,
            tags: MaskedUpdate::Keep,
            expires_at,
            rotation_interval_days: rotation,
            field_updates,
        })
        .map_err(credential_error)?;
    mutation_outcome(matches, invocation, &receipt)
}

/// Prompts for one inline secret field on an interactive terminal.
fn interactive_value() -> Result<CustomFieldInput, AppError> {
    let text = dialoguer::Password::new()
        .with_prompt("Value")
        .interact()
        .map_err(|_| usage("interactive input failed"))?;
    Ok(CustomFieldInput {
        key: "value".to_owned(),
        label: "Value".to_owned(),
        description: None,
        field_type: crate::modules::credential::domain::CredentialFieldType::Secret,
        required: true,
        repeatable: false,
        sensitive: Some(true),
        validation: ValidationConstraints::default(),
        value: Some(field_value_from_frame(
            crate::modules::credential::domain::CredentialFieldType::Secret,
            true,
            &text,
        )),
    })
}

/// Shared create adapter for `trvaru add`, `trvaru credential create`, and
/// `trvaru item create`. Credentials are composed of inline fields only.
#[allow(clippy::too_many_lines)] // Single sequential create flow; splitting harms readability.
pub(crate) fn run_create(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
    name: Option<String>,
) -> Result<CommandOutcome, AppError> {
    // Exactly one secret-input channel may be selected; mixing frames would
    // silently discard input the operator supplied.
    let input_channels = [
        "value-stdin",
        "value-stdin-base64",
        "values-stdin",
        "definition-stdin",
    ]
    .iter()
    .filter(|id| flag(matches, id))
    .count();
    if input_channels > 1 {
        return Err(usage(
            "--value-stdin, --value-stdin-base64, --values-stdin, and --definition-stdin are mutually exclusive",
        ));
    }
    let frames_needed = count_command_frames(
        matches,
        &[
            "value-stdin",
            "value-stdin-base64",
            "values-stdin",
            "definition-stdin",
        ],
    );
    let stdin_flags = frames_needed > 0;
    let (service, mut frames) = unlock(matches, context, frames_needed)?;

    let interactive =
        !stdin_flags && std::io::stdin().is_terminal() && std::io::stdout().is_terminal();

    // Resolve the credential name.
    let name = match (name, positional(matches, &["name", "title"])) {
        (Some(name), _) => name,
        (None, Some(name)) => name.to_owned(),
        (None, None) if interactive => dialoguer::Input::new()
            .with_prompt("Credential name")
            .interact_text()
            .map_err(|_| usage("name input failed"))?,
        (None, None) => return Err(usage("a credential name is required")),
    };

    // Full-definition stdin frame wins over per-field inputs.
    let mut description = explicit(matches, "description");
    let mut tags: Vec<String> = if has_arg(matches, "tag") {
        matches
            .get_many::<String>("tag")
            .map(|values| values.cloned().collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut expires_at = explicit(matches, "expires-at");
    let mut custom_fields: Vec<CustomFieldInput> = Vec::new();

    if flag(matches, "definition-stdin") {
        let raw = frames
            .pop_front()
            .ok_or_else(|| usage("missing definition frame"))?;
        let parsed = parse_definition_frame(raw.expose_secret())?;
        if let Some(value) = parsed.description {
            description = Some(value);
        }
        if !parsed.tags.is_empty() {
            tags = parsed.tags;
        }
        if parsed.expires_at.is_some() {
            expires_at = parsed.expires_at;
        }
        if let Some(values) = parsed.values {
            custom_fields.extend(values);
        }
        custom_fields.extend(parsed.custom_fields);
    } else if flag(matches, "values-stdin") {
        let raw = frames
            .pop_front()
            .ok_or_else(|| usage("missing values frame"))?;
        custom_fields = fields_from_json(raw.expose_secret())?;
    } else if flag(matches, "value-stdin") || flag(matches, "value-stdin-base64") {
        let frame = frames
            .pop_front()
            .ok_or_else(|| usage("missing value frame"))?;
        let text = if flag(matches, "value-stdin-base64") {
            credential::decode_base64_frame(&frame)?
        } else {
            frame.expose_secret().to_owned()
        };
        custom_fields.push(CustomFieldInput {
            key: "value".to_owned(),
            label: "Value".to_owned(),
            description: None,
            field_type: crate::modules::credential::domain::CredentialFieldType::Secret,
            required: true,
            repeatable: false,
            sensitive: Some(true),
            validation: ValidationConstraints::default(),
            value: Some(field_value_from_frame(
                crate::modules::credential::domain::CredentialFieldType::Secret,
                true,
                &text,
            )),
        });
    } else if interactive {
        custom_fields.push(interactive_value()?);
    } else {
        return Err(usage(
            "non-interactive creation requires --value-stdin, --values-stdin, or --definition-stdin",
        ));
    }

    // --overwrite: replace the primary value of an existing same-name
    // credential when exactly one field was supplied.
    if flag(matches, "overwrite") {
        if custom_fields.len() != 1 {
            return Err(usage("--overwrite requires exactly one field value"));
        }
        let reference = CredentialReference::Name(name.clone());
        let existing = details_for(&service, matches, &reference)?;
        let update = custom_fields.remove(0);
        let receipt = service
            .update_field(UpdateFieldRequest {
                vault_id: vault_opt(matches),
                reference,
                expected_revision: existing.revision,
                field_key: update.key,
                value: MaskedUpdate::Replace(
                    update
                        .value
                        .ok_or_else(|| usage("--overwrite requires a field value"))?,
                ),
            })
            .map_err(credential_error)?;
        return if flat_route(invocation, "add") {
            legacy_add_mutation_outcome(&name, &receipt)
        } else {
            mutation_outcome(matches, invocation, &receipt)
        };
    }

    let legacy_add_name = flat_route(invocation, "add").then(|| name.clone());
    let receipt = service
        .create_credential(CreateCredentialRequest {
            vault_id: vault_opt(matches),
            name,
            description,
            folder: explicit(matches, "folder"),
            tags,
            expires_at,
            rotation_interval_days: None,
            custom_fields,
        })
        .map_err(credential_error)?;
    if let Some(name) = legacy_add_name {
        legacy_add_mutation_outcome(&name, &receipt)
    } else {
        mutation_outcome(matches, invocation, &receipt)
    }
}

/// `trvaru generate [name]`.
///
/// With `--reveal` the generated value is printed and nothing is stored; a
/// name together with `--reveal` is a usage error. Without `--reveal` the
/// value is stored as the credential's primary secret field (creating the
/// credential, or replacing its value with `--overwrite`) and is never
/// printed. Length range and format validation run in the credential
/// engine; this adapter only collects arguments and maps outcomes.
pub(crate) fn run_generate(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    use crate::modules::credential::generate::{GenerateFormat, GenerateOptions};

    let length = usize_limit(matches, "length", 32, usize::MAX)?;
    let format =
        GenerateFormat::parse(explicit(matches, "format").as_deref().unwrap_or("password"))
            .map_err(credential_error)?;
    let options = GenerateOptions {
        length,
        format,
        lowercase: !flag(matches, "no-lowercase"),
        uppercase: !flag(matches, "no-uppercase"),
        digits: !flag(matches, "no-digits"),
        symbols: !flag(matches, "no-symbols"),
        exclude_ambiguous: flag(matches, "exclude-ambiguous"),
    };
    let name = positional(matches, &["name"]);

    if flag(matches, "reveal") {
        if name.is_some() {
            return Err(usage(
                "a credential name cannot be combined with --reveal (nothing is stored in reveal mode)",
            ));
        }
        // Reveal mode reads no secret input and opens no vault: generation
        // needs only the service's random source.
        let service = credential::service(context)?;
        let value = service.generate_value(&options).map_err(credential_error)?;
        return if json_requested(matches, invocation.json_requested()) {
            json_outcome(&json!({ "value": value.expose_secret() }))
        } else {
            Ok(text_outcome(format!("{}\n", value.expose_secret())))
        };
    }

    let Some(name) = name.map(str::to_owned) else {
        return Err(usage(
            "a credential name is required to store a generated secret (or use --reveal to print one without storing)",
        ));
    };
    let (service, _frames) = unlock(matches, context, 0)?;
    let value = service.generate_value(&options).map_err(credential_error)?;
    let field_value = field_value_from_frame(
        crate::modules::credential::domain::CredentialFieldType::Secret,
        true,
        value.expose_secret(),
    );

    if flag(matches, "overwrite") {
        let reference = CredentialReference::Name(name.clone());
        let existing = details_for(&service, matches, &reference)?;
        let receipt = service
            .update_field(UpdateFieldRequest {
                vault_id: vault_opt(matches),
                reference,
                expected_revision: existing.revision,
                field_key: "value".to_owned(),
                value: MaskedUpdate::Replace(field_value),
            })
            .map_err(credential_error)?;
        return mutation_outcome(matches, invocation, &receipt);
    }

    let receipt = service
        .create_credential(CreateCredentialRequest {
            vault_id: vault_opt(matches),
            name,
            description: None,
            folder: None,
            tags: Vec::new(),
            expires_at: None,
            rotation_interval_days: None,
            custom_fields: vec![CustomFieldInput {
                key: "value".to_owned(),
                label: "Value".to_owned(),
                description: None,
                field_type: crate::modules::credential::domain::CredentialFieldType::Secret,
                required: true,
                repeatable: false,
                sensitive: Some(true),
                validation: ValidationConstraints::default(),
                value: Some(field_value),
            }],
        })
        .map_err(credential_error)?;
    mutation_outcome(matches, invocation, &receipt)
}

struct DefinitionFrame {
    description: Option<String>,
    tags: Vec<String>,
    expires_at: Option<String>,
    values: Option<Vec<CustomFieldInput>>,
    custom_fields: Vec<CustomFieldInput>,
}

fn definition_optional_string(
    map: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<Option<String>, AppError> {
    match map.get(key) {
        None => Ok(None),
        Some(value) => Ok(Some(
            value
                .as_str()
                .ok_or_else(|| usage(format!("'{key}' must be a string")))?
                .to_owned(),
        )),
    }
}

fn parse_definition_custom_field(entry: &serde_json::Value) -> Result<CustomFieldInput, AppError> {
    let serde_json::Value::Object(entry) = entry else {
        return Err(usage("custom field entries must be objects"));
    };
    let get = |key: &str| entry.get(key).and_then(serde_json::Value::as_str);
    let field_type =
        parse_field_type(get("type").ok_or_else(|| usage("custom field 'type' is required"))?)?;
    let sensitive = match entry.get("sensitive") {
        None => None,
        Some(value) => Some(
            value
                .as_bool()
                .ok_or_else(|| usage("custom field 'sensitive' must be a boolean"))?,
        ),
    };
    let required = match entry.get("required") {
        None => false,
        Some(value) => value
            .as_bool()
            .ok_or_else(|| usage("custom field 'required' must be a boolean"))?,
    };
    let value = entry
        .get("value")
        .map(|raw| {
            field_value_from_json(
                field_type,
                sensitive.unwrap_or_else(|| field_type.inherently_sensitive()),
                raw,
            )
        })
        .transpose()?;
    Ok(CustomFieldInput {
        key: get("key")
            .ok_or_else(|| usage("custom field 'key' is required"))?
            .to_owned(),
        label: get("label")
            .ok_or_else(|| usage("custom field 'label' is required"))?
            .to_owned(),
        description: get("description").map(str::to_owned),
        field_type,
        required,
        repeatable: false,
        sensitive,
        validation: ValidationConstraints::default(),
        value,
    })
}

fn parse_definition_custom_fields(
    map: &serde_json::Map<String, serde_json::Value>,
) -> Result<Vec<CustomFieldInput>, AppError> {
    let mut custom_fields = Vec::new();
    let Some(entries) = map.get("customFields") else {
        return Ok(custom_fields);
    };
    let serde_json::Value::Array(entries) = entries else {
        return Err(usage("'customFields' must be an array"));
    };
    if entries.len() > MAX_CREDENTIAL_FIELDS {
        return Err(usage(format!(
            "'customFields' must contain at most {MAX_CREDENTIAL_FIELDS} entries"
        )));
    }
    for entry in entries {
        custom_fields.push(parse_definition_custom_field(entry)?);
    }
    Ok(custom_fields)
}

fn parse_definition_tags(
    map: &serde_json::Map<String, serde_json::Value>,
) -> Result<Vec<String>, AppError> {
    match map.get("tags") {
        None => Ok(Vec::new()),
        Some(serde_json::Value::Array(values)) => values
            .iter()
            .map(|tag| {
                tag.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| usage("'tags' entries must be strings"))
            })
            .collect(),
        Some(_) => Err(usage("'tags' must be an array of strings")),
    }
}

/// Parses a bounded `--definition-stdin` JSON document. The `values` object
/// maps field keys to inferred inline fields (same inference as
/// `--values-stdin`); `customFields` carries full field definitions.
fn parse_definition_frame(raw: &str) -> Result<DefinitionFrame, AppError> {
    const MAX_DEFINITION_BYTES: usize = 1_048_576;
    if raw.len() > MAX_DEFINITION_BYTES {
        return Err(usage("the --definition-stdin frame exceeds 1 MiB"));
    }
    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|_| usage("the --definition-stdin frame is not valid JSON"))?;
    let serde_json::Value::Object(map) = value else {
        return Err(usage("the --definition-stdin frame must be a JSON object"));
    };
    for key in map.keys() {
        if !KNOWN_DEFINITION_KEYS.contains(&key.as_str()) {
            return Err(usage(format!("unknown definition key '{key}'")));
        }
    }
    let values = match map.get("values") {
        Some(values_value) => Some(fields_from_json(&values_value.to_string())?),
        None => None,
    };
    Ok(DefinitionFrame {
        description: definition_optional_string(&map, "description")?,
        tags: parse_definition_tags(&map)?,
        expires_at: definition_optional_string(&map, "expiresAt")?,
        values,
        custom_fields: parse_definition_custom_fields(&map)?,
    })
}
/// `trvaru item history list`.
pub(crate) fn run_history_list(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let reference = structured_reference(matches)?;
    let limit = match explicit(matches, "limit") {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| usage("--limit must be a positive number"))?,
        None => 50,
    };
    let service = unlocked_service(matches, context)?;
    let (entries, total) = service
        .history_list(&HistoryListRequest {
            vault_id: vault_opt(matches),
            reference,
            offset: 0,
            limit,
        })
        .map_err(credential_error)?;
    if json_requested(matches, invocation.json_requested()) {
        json_outcome(&json!({
            "items": entries.iter().map(history_json).collect::<Vec<_>>(),
            "total": total,
        }))
    } else {
        Ok(text_outcome(history_list_text(&entries, total)))
    }
}

/// `trvaru item history show`.
pub(crate) fn run_history_show(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let reference = structured_reference(matches)?;
    let version_id = positional(matches, &["version"])
        .ok_or_else(|| usage("a history version id is required"))?
        .to_owned();
    let service = unlocked_service(matches, context)?;
    let entry = service
        .history_get_metadata(&HistoryVersionRequest {
            vault_id: vault_opt(matches),
            reference,
            version_id,
        })
        .map_err(credential_error)?;
    if json_requested(matches, invocation.json_requested()) {
        json_outcome(&history_json(&entry))
    } else {
        Ok(text_outcome(history_entry_text(&entry)))
    }
}

/// `trvaru item history restore`.
pub(crate) fn run_history_restore(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let reference = structured_reference(matches)?;
    let version_id = positional(matches, &["version"])
        .ok_or_else(|| usage("a history version id is required"))?
        .to_owned();
    let mut confirmed = flag(matches, "yes");
    if !confirmed {
        confirmed = confirm_interactive(
            "Restore this history version as a new revision?",
            &["--yes"],
        )?;
    }
    if !confirmed {
        return Err(AppError::new(
            crate::core::errors::ErrorCode::ConfirmationRequired,
            "restore was declined",
        ));
    }
    let service = unlocked_service(matches, context)?;
    // Restoration is an optimistic-concurrency mutation: the adapter reads
    // the current revision as its precondition, exactly like rename/remove.
    let details = details_for(&service, matches, &reference)?;
    let receipt = service
        .history_restore(&HistoryRestoreRequest {
            vault_id: vault_opt(matches),
            reference,
            version_id: version_id.clone(),
            expected_revision: details.revision,
            confirmed: true,
        })
        .map_err(credential_error)?;
    if json_requested(matches, invocation.json_requested()) {
        json_outcome(&json!({
            "id": receipt.credential_id,
            "revision": receipt.credential_revision,
            "vaultRevision": receipt.vault_revision,
        }))
    } else {
        Ok(text_outcome(format!(
            "Restored {} as revision {}.\n",
            crate::presentation::terminal::sanitize_control_text(&version_id),
            receipt.credential_revision
        )))
    }
}

fn history_json(entry: &HistoryVersionMetadata) -> serde_json::Value {
    json!({
        "versionId": entry.version_id,
        "credentialId": entry.credential_id,
        "vaultId": entry.vault_id,
        "sourceRevision": entry.source_revision,
        "createdAt": entry.created_at,
        "changeCategory": entry.change_category,
        "changeSummary": entry.change_summary,
        "changedFields": entry.changed_fields,
        "restoredFromVersion": entry.restored_from_version,
        "historicalSchemaVersion": entry.historical_schema_version,
        "restorable": entry.restorable,
        "metadataOnly": entry.metadata_only,
    })
}

fn history_list_text(entries: &[HistoryVersionMetadata], total: usize) -> String {
    if entries.is_empty() {
        return "No history versions.\n".to_owned();
    }
    let mut output = format!("History versions ({total} total):\n");
    for entry in entries {
        let _ = writeln!(output, "{}", history_entry_text(entry).trim_end());
    }
    output
}

fn history_entry_text(entry: &HistoryVersionMetadata) -> String {
    let mut output = format!(
        "{}  revision {}  {}  {}{}\n",
        crate::presentation::terminal::sanitize_control_text(&entry.version_id),
        entry.source_revision,
        crate::presentation::terminal::sanitize_control_text(&entry.created_at),
        crate::presentation::terminal::sanitize_control_text(&entry.change_summary),
        if entry.restorable {
            ""
        } else if entry.metadata_only {
            " [metadata only]"
        } else {
            " [not restorable]"
        }
    );
    if !entry.changed_fields.is_empty() {
        let _ = writeln!(
            output,
            "  changed fields: {}",
            crate::presentation::terminal::sanitize_control_text(&entry.changed_fields.join(", "))
        );
    }
    output
}
