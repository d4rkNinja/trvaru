//! Public portable-workspace manifest.
//!
//! The manifest is intentionally minimal and contains no secrets: it names the
//! workspace, its storage format version, the encrypted database container,
//! the optional in-workspace owner-key copy, recovery kits, and the
//! directories that belong to the workspace. Datastore routing lives in the
//! non-secret profile registry; credentials, projects, history, policies, and
//! audit records live inside the encrypted database container.

use serde_json::{Map, Value, json};

use super::error::{WorkspaceError, WorkspaceFailure, corrupted};
use super::paths::validate_portable_relative;
use crate::shared::serialization::canonical_json;
use crate::shared::time::is_canonical_timestamp;

pub(crate) const WORKSPACE_FORMAT: &str = "trvaru-workspace";
pub(crate) const WORKSPACE_FORMAT_VERSION: u32 = 1;
pub(crate) const WORKSPACE_MANIFEST_MAX_BYTES: u64 = 64 * 1024;
pub(crate) const WORKSPACE_MAX_LABEL_CHARS: usize = 128;
pub(crate) const WORKSPACE_MAX_RECOVERY_KITS: usize = 16;

/// Where the owner key lives relative to the workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnerKeyMode {
    /// A copy inside the workspace (usually `keys/owner.key`).
    Workspace,
    /// The key lives outside the workspace; its location is machine-local
    /// state and is deliberately absent from the portable manifest.
    External,
}

impl OwnerKeyMode {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::External => "external",
        }
    }
}

/// Validated public workspace manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceManifest {
    workspace_id: String,
    label: String,
    created_at: String,
    updated_at: String,
    profile_registry: String,
    data_file: String,
    owner_key_mode: OwnerKeyMode,
    owner_key_path: Option<String>,
    owner_key_anchor: Option<String>,
    recovery_kits: Vec<String>,
    audit_directory: String,
    backups_directory: String,
    exports_directory: String,
}

pub(crate) fn is_workspace_id(value: &str) -> bool {
    value.len() > 3
        && value.len() <= 64
        && value.starts_with("ws_")
        && value[3..]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn is_valid_label(value: &str) -> bool {
    !value.is_empty()
        && value.chars().count() <= WORKSPACE_MAX_LABEL_CHARS
        && !value.chars().any(char::is_control)
        && value.trim() == value
}

impl WorkspaceManifest {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        workspace_id: String,
        label: String,
        created_at: String,
        updated_at: String,
        profile_registry: String,
        data_file: String,
        owner_key_mode: OwnerKeyMode,
        owner_key_path: Option<String>,
        owner_key_anchor: Option<String>,
        recovery_kits: Vec<String>,
        audit_directory: String,
        backups_directory: String,
        exports_directory: String,
    ) -> Result<Self, WorkspaceError> {
        let manifest = Self {
            workspace_id,
            label,
            created_at,
            updated_at,
            profile_registry,
            data_file,
            owner_key_mode,
            owner_key_path,
            owner_key_anchor,
            recovery_kits,
            audit_directory,
            backups_directory,
            exports_directory,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    pub(crate) fn workspace_id(&self) -> &str {
        &self.workspace_id
    }

    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    pub(crate) fn created_at(&self) -> &str {
        &self.created_at
    }

    pub(crate) fn updated_at(&self) -> &str {
        &self.updated_at
    }

    pub(crate) fn profile_registry(&self) -> &str {
        &self.profile_registry
    }

    pub(crate) fn data_file(&self) -> &str {
        &self.data_file
    }

    pub(crate) fn owner_key_anchor(&self) -> Option<&str> {
        self.owner_key_anchor.as_deref()
    }

    pub(crate) fn owner_key_mode(&self) -> OwnerKeyMode {
        self.owner_key_mode
    }

    pub(crate) fn owner_key_path(&self) -> Option<&str> {
        self.owner_key_path.as_deref()
    }

    pub(crate) fn recovery_kits(&self) -> &[String] {
        &self.recovery_kits
    }

    pub(crate) fn backups_directory(&self) -> &str {
        &self.backups_directory
    }

    pub(crate) fn exports_directory(&self) -> &str {
        &self.exports_directory
    }

    fn validate(&self) -> Result<(), WorkspaceError> {
        if !is_workspace_id(&self.workspace_id) {
            return Err(WorkspaceError::new(
                WorkspaceFailure::Validation,
                "workspace identifier is invalid",
            ));
        }
        if !is_valid_label(&self.label) {
            return Err(WorkspaceError::new(
                WorkspaceFailure::Validation,
                "workspace label is empty, too long, or contains control characters",
            ));
        }
        for timestamp in [&self.created_at, &self.updated_at] {
            if !is_canonical_timestamp(timestamp) {
                return Err(WorkspaceError::new(
                    WorkspaceFailure::Validation,
                    "workspace timestamp is not canonical",
                ));
            }
        }
        for path in [
            &self.profile_registry,
            &self.data_file,
            &self.audit_directory,
            &self.backups_directory,
            &self.exports_directory,
        ] {
            validate_portable_relative(path)?;
        }
        for kit in &self.recovery_kits {
            validate_portable_relative(kit)?;
        }
        if self.recovery_kits.len() > WORKSPACE_MAX_RECOVERY_KITS {
            return Err(WorkspaceError::new(
                WorkspaceFailure::Validation,
                "workspace declares too many recovery kits",
            ));
        }
        match self.owner_key_mode {
            OwnerKeyMode::Workspace => {
                let path = self.owner_key_path.as_deref().ok_or_else(|| {
                    WorkspaceError::new(
                        WorkspaceFailure::Validation,
                        "workspace-owned owner key requires a relative path",
                    )
                })?;
                validate_portable_relative(path)?;
                if let Some(anchor) = self.owner_key_anchor.as_deref() {
                    validate_portable_relative(anchor)?;
                }
            }
            OwnerKeyMode::External => {
                if self.owner_key_path.is_some() || self.owner_key_anchor.is_some() {
                    return Err(WorkspaceError::new(
                        WorkspaceFailure::Validation,
                        "external owner keys must not carry portable path or anchor references",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn to_json(&self) -> Value {
        let owner_key = match self.owner_key_mode {
            OwnerKeyMode::Workspace => json!({
                "mode": self.owner_key_mode.as_str(),
                "path": self.owner_key_path,
                "anchorFile": self.owner_key_anchor,
            }),
            OwnerKeyMode::External => json!({"mode": self.owner_key_mode.as_str()}),
        };
        json!({
            "format": WORKSPACE_FORMAT,
            "version": WORKSPACE_FORMAT_VERSION,
            "workspaceId": self.workspace_id,
            "label": self.label,
            "createdAt": self.created_at,
            "updatedAt": self.updated_at,
            "profileRegistry": self.profile_registry,
            "storage": {
                "dataFile": self.data_file,
            },
            "ownerKey": owner_key,
            "recoveryKits": self.recovery_kits,
            "directories": {
                "audit": self.audit_directory,
                "backups": self.backups_directory,
                "exports": self.exports_directory,
            },
        })
    }

    /// Canonical manifest bytes terminated by exactly one LF, matching the
    /// repository's persisted-JSON convention.
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut out = canonical_json(&self.to_json()).unwrap_or_default();
        out.push('\n');
        out.into_bytes()
    }

    #[allow(clippy::too_many_lines)] // Strict field-by-field validation is intentionally explicit.
    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<Self, WorkspaceError> {
        if bytes.is_empty() || bytes.len() as u64 > WORKSPACE_MANIFEST_MAX_BYTES {
            return Err(corrupted("workspace manifest is empty or oversized"));
        }
        let text =
            std::str::from_utf8(bytes).map_err(|_| corrupted("workspace manifest is not UTF-8"))?;
        let trimmed = text
            .strip_suffix('\n')
            .ok_or_else(|| corrupted("workspace manifest must end with one newline"))?;
        if trimmed.ends_with('\n') {
            return Err(corrupted("workspace manifest has trailing content"));
        }
        let value: Value = serde_json::from_str(trimmed)
            .map_err(|_| corrupted("workspace manifest is not JSON"))?;
        if canonical_json(&value).map_err(|_| corrupted("workspace manifest is not canonical"))?
            != trimmed
        {
            return Err(corrupted("workspace manifest is not in canonical form"));
        }
        let object = value
            .as_object()
            .ok_or_else(|| corrupted("workspace manifest must be an object"))?;
        let allowed = [
            "format",
            "version",
            "workspaceId",
            "label",
            "createdAt",
            "updatedAt",
            "profileRegistry",
            "storage",
            "ownerKey",
            "recoveryKits",
            "directories",
        ];
        if object.len() != allowed.len()
            || object.keys().any(|key| !allowed.contains(&key.as_str()))
        {
            return Err(corrupted("workspace manifest has an unexpected shape"));
        }
        if object.get("format").and_then(Value::as_str) != Some(WORKSPACE_FORMAT) {
            return Err(corrupted("workspace manifest format is not Trvaru"));
        }
        let version = object
            .get("version")
            .and_then(Value::as_u64)
            .ok_or_else(|| corrupted("workspace manifest version is missing"))?;
        if version != u64::from(WORKSPACE_FORMAT_VERSION) {
            return Err(WorkspaceError::new(
                WorkspaceFailure::UnsupportedVersion,
                format!("workspace storage format version {version} is not supported"),
            ));
        }
        let string = |source: &Map<String, Value>, key: &str| {
            source
                .get(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| corrupted("workspace manifest field is missing"))
        };
        let storage = object
            .get("storage")
            .and_then(Value::as_object)
            .ok_or_else(|| corrupted("workspace storage reference is missing"))?;
        if storage.len() != 1 {
            return Err(corrupted(
                "workspace storage reference has an unexpected shape",
            ));
        }
        let owner = object
            .get("ownerKey")
            .and_then(Value::as_object)
            .ok_or_else(|| corrupted("workspace owner-key reference is missing"))?;
        let owner_mode = match owner.get("mode").and_then(Value::as_str) {
            Some("workspace") => OwnerKeyMode::Workspace,
            Some("external") => OwnerKeyMode::External,
            _ => return Err(corrupted("workspace owner-key mode is invalid")),
        };
        let owner_key_path = owner
            .get("path")
            .map(|_| string(owner, "path"))
            .transpose()?;
        let owner_key_anchor = owner
            .get("anchorFile")
            .map(|_| string(owner, "anchorFile"))
            .transpose()?;
        let owner_shape_valid = match owner_mode {
            OwnerKeyMode::Workspace => owner.len() == 2 || owner.len() == 3,
            OwnerKeyMode::External => owner.len() == 1,
        };
        if !owner_shape_valid {
            return Err(corrupted(
                "workspace owner-key reference has an unexpected shape",
            ));
        }
        let recovery = object
            .get("recoveryKits")
            .and_then(Value::as_array)
            .ok_or_else(|| corrupted("workspace recovery references are missing"))?;
        if recovery.len() > WORKSPACE_MAX_RECOVERY_KITS {
            return Err(corrupted("workspace declares too many recovery kits"));
        }
        let mut kits = Vec::with_capacity(recovery.len());
        for kit in recovery {
            kits.push(
                kit.as_str()
                    .ok_or_else(|| corrupted("workspace recovery reference is not text"))?
                    .to_owned(),
            );
        }
        let directories = object
            .get("directories")
            .and_then(Value::as_object)
            .ok_or_else(|| corrupted("workspace directory references are missing"))?;
        if directories.len() != 3 {
            return Err(corrupted(
                "workspace directory references have an unexpected shape",
            ));
        }
        let manifest = Self {
            workspace_id: string(object, "workspaceId")?,
            label: string(object, "label")?,
            created_at: string(object, "createdAt")?,
            updated_at: string(object, "updatedAt")?,
            profile_registry: string(object, "profileRegistry")?,
            data_file: string(storage, "dataFile")?,
            owner_key_mode: owner_mode,
            owner_key_path,
            owner_key_anchor,
            recovery_kits: kits,
            audit_directory: string(directories, "audit")?,
            backups_directory: string(directories, "backups")?,
            exports_directory: string(directories, "exports")?,
        };
        manifest.validate()?;
        Ok(manifest)
    }
}

#[cfg(test)]
mod tests {
    use super::{OwnerKeyMode, WorkspaceManifest};

    fn sample() -> WorkspaceManifest {
        WorkspaceManifest::new(
            "ws_01234567-89ab-4cde-8f01-23456789abcd".into(),
            "Personal".into(),
            "2026-12-14T10:00:00.000Z".into(),
            "2026-12-14T10:00:00.000Z".into(),
            "config/profiles.json".into(),
            "storage/data.db".into(),
            OwnerKeyMode::Workspace,
            Some("keys/owner.key".into()),
            Some("keys/owner.key.database-anchor".into()),
            vec!["recovery/recovery-kit.json".into()],
            "audit".into(),
            "backups".into(),
            "exports".into(),
        )
        .expect("valid manifest")
    }

    #[test]
    fn canonical_round_trip() {
        let manifest = sample();
        let bytes = manifest.to_bytes();
        assert!(bytes.ends_with(b"\n"));
        assert_eq!(
            WorkspaceManifest::from_bytes(&bytes).expect("parse"),
            manifest
        );
    }

    #[test]
    fn rejects_non_canonical_and_absolute_paths() {
        let manifest = sample();
        let bytes = manifest.to_bytes();
        let text = String::from_utf8(bytes).expect("utf8");
        let non_canonical = text.replacen("\"format\":", "\"format\": ", 1);
        assert_ne!(non_canonical, text);
        assert!(WorkspaceManifest::from_bytes(non_canonical.as_bytes()).is_err());
        assert!(
            WorkspaceManifest::new(
                "ws_01234567-89ab-4cde-8f01-23456789abcd".into(),
                "Personal".into(),
                "2026-12-14T10:00:00.000Z".into(),
                "2026-12-14T10:00:00.000Z".into(),
                "C:/Users/example/profiles.json".into(),
                "storage/data.db".into(),
                OwnerKeyMode::Workspace,
                Some("keys/owner.key".into()),
                Some("keys/owner.key.database-anchor".into()),
                vec![],
                "audit".into(),
                "backups".into(),
                "exports".into(),
            )
            .is_err()
        );
    }

    #[test]
    fn unsupported_version_is_distinct() {
        let mut value: serde_json::Value =
            serde_json::from_slice(&sample().to_bytes()).expect("json");
        value["version"] = serde_json::json!(99);
        let mut bytes = crate::shared::serialization::canonical_json(&value)
            .expect("canonical")
            .into_bytes();
        bytes.push(b'\n');
        let error = WorkspaceManifest::from_bytes(&bytes).expect_err("version");
        assert_eq!(error.kind(), super::WorkspaceFailure::UnsupportedVersion);
    }
}
