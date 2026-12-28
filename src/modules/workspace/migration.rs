//! Legacy installation migration into a portable workspace.
//!
//! Migration copies already-encrypted artifacts without changing their
//! encryption, identity, revisions, or history. The original installation is
//! never deleted. Work happens in a deterministic staging directory with a
//! persisted state file, so an interrupted run can resume instead of starting
//! over or corrupting a half-written workspace.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::error::{WorkspaceError, inaccessible};
use super::manifest::is_workspace_id;
use crate::security::secrets::SecretString;
use crate::shared::serialization::canonical_json;
use crate::shared::time::is_canonical_timestamp;

pub(crate) const MIGRATION_STATE_FILE: &str = "migration-state.json";
pub(crate) const MIGRATION_STATE_VERSION: u32 = 1;
pub(crate) const MIGRATION_STATE_MAX_BYTES: u64 = 64 * 1024;

/// Migration request. The remote datastore URL is operation-scoped and never stored.
pub(crate) struct MigrateWorkspaceRequest {
    pub(crate) legacy_config_dir: Option<PathBuf>,
    pub(crate) workspace_path: PathBuf,
    pub(crate) profile_id: Option<String>,
    pub(crate) database_url: Option<SecretString>,
    pub(crate) allow_insecure_transport: bool,
    pub(crate) recovery_path: Option<PathBuf>,
    pub(crate) open_after: bool,
}

/// Secret-free migration receipt.
#[allow(clippy::struct_excessive_bools)] // Independent migration facts are reported separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MigrationReceipt {
    pub(crate) workspace_id: String,
    pub(crate) path: String,
    pub(crate) profile_id: String,
    pub(crate) database_id: String,
    pub(crate) vaults: usize,
    pub(crate) key_copied: bool,
    pub(crate) anchor_copied: bool,
    pub(crate) recovery_copied: bool,
    pub(crate) backup_path: String,
    pub(crate) migrated: bool,
    pub(crate) already_migrated: bool,
    pub(crate) source_preserved: bool,
    pub(crate) opened: bool,
}

/// Persisted staging state that makes a migration resumable and idempotent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MigrationState {
    pub(crate) workspace_id: String,
    pub(crate) source_database_id: String,
    pub(crate) source_profile_id: String,
    pub(crate) source_description: String,
    pub(crate) started_at: String,
}

impl MigrationState {
    pub(crate) fn new(
        workspace_id: String,
        source_database_id: String,
        source_profile_id: String,
        source_description: String,
        started_at: String,
    ) -> Result<Self, WorkspaceError> {
        let state = Self {
            workspace_id,
            source_database_id,
            source_profile_id,
            source_description,
            started_at,
        };
        state.validate()?;
        Ok(state)
    }

    fn validate(&self) -> Result<(), WorkspaceError> {
        if !is_workspace_id(&self.workspace_id)
            || !is_canonical_timestamp(&self.started_at)
            || self.source_profile_id.is_empty()
            || self.source_database_id.is_empty()
            || self.source_description.is_empty()
            || self.source_description.len() > 4096
            || self.source_description.chars().any(char::is_control)
        {
            return Err(inaccessible("migration state is invalid"));
        }
        Ok(())
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut out = canonical_json(&json!({
            "version": MIGRATION_STATE_VERSION,
            "workspaceId": self.workspace_id,
            "sourceDatabaseId": self.source_database_id,
            "sourceProfileId": self.source_profile_id,
            "sourceDescription": self.source_description,
            "startedAt": self.started_at,
        }))
        .unwrap_or_default();
        out.push('\n');
        out.into_bytes()
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<Self, WorkspaceError> {
        if bytes.is_empty() || bytes.len() as u64 > MIGRATION_STATE_MAX_BYTES {
            return Err(inaccessible("migration state is empty or oversized"));
        }
        let text =
            std::str::from_utf8(bytes).map_err(|_| inaccessible("migration state is not UTF-8"))?;
        let trimmed = text
            .strip_suffix('\n')
            .ok_or_else(|| inaccessible("migration state is malformed"))?;
        let value: Value = serde_json::from_str(trimmed)
            .map_err(|_| inaccessible("migration state is malformed"))?;
        if canonical_json(&value).map_err(|_| inaccessible("migration state is malformed"))?
            != trimmed
        {
            return Err(inaccessible("migration state is not canonical"));
        }
        let object = value
            .as_object()
            .ok_or_else(|| inaccessible("migration state has an invalid shape"))?;
        let allowed = [
            "version",
            "workspaceId",
            "sourceDatabaseId",
            "sourceProfileId",
            "sourceDescription",
            "startedAt",
        ];
        if object.len() != allowed.len()
            || object.keys().any(|key| !allowed.contains(&key.as_str()))
        {
            return Err(inaccessible("migration state has an invalid shape"));
        }
        if object.get("version").and_then(Value::as_u64) != Some(u64::from(MIGRATION_STATE_VERSION))
        {
            return Err(WorkspaceError::new(
                super::error::WorkspaceFailure::UnsupportedVersion,
                "migration state version is not supported",
            ));
        }
        let string = |source: &Map<String, Value>, key: &str| {
            source
                .get(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| inaccessible("migration state field is invalid"))
        };
        let state = Self {
            workspace_id: string(object, "workspaceId")?,
            source_database_id: string(object, "sourceDatabaseId")?,
            source_profile_id: string(object, "sourceProfileId")?,
            source_description: string(object, "sourceDescription")?,
            started_at: string(object, "startedAt")?,
        };
        state.validate()?;
        Ok(state)
    }
}
