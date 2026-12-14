//! Machine-local workspace references.
//!
//! This registry lives in the platform configuration directory and contains
//! only non-secret routing: the active workspace, recently known workspace
//! paths, and external key locations. Deleting it never destroys a workspace;
//! opening the workspace directory again rebuilds it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::error::{WorkspaceError, WorkspaceFailure, inaccessible, validation};
use super::layout::create_directory;
use crate::security::protection::{LockPort, PathOccupant, ProtectedFileSystemPort};
use crate::shared::paths::ProtectedPathBuf;
use crate::shared::serialization::canonical_json;
use crate::shared::time::is_canonical_timestamp;

pub(crate) const LOCAL_WORKSPACE_STATE_FILE: &str = "workspaces.json";
pub(crate) const LOCAL_WORKSPACE_STATE_VERSION: u32 = 1;
pub(crate) const LOCAL_WORKSPACE_STATE_MAX_BYTES: u64 = 256 * 1024;
pub(crate) const LOCAL_MAX_WORKSPACES: usize = 64;
pub(crate) const LOCAL_MAX_KEY_LOCATIONS: usize = 16;
pub(crate) const LOCAL_MAX_PATH_BYTES: usize = 4096;

/// One known workspace on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalWorkspaceEntry {
    pub(crate) workspace_id: String,
    pub(crate) path: String,
    pub(crate) label: String,
    pub(crate) last_opened_at: String,
    pub(crate) key_locations: Vec<String>,
}

/// Active workspace projection without the full history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActiveWorkspace {
    pub(crate) workspace_id: String,
    pub(crate) path: String,
    pub(crate) label: String,
}

/// Parsed machine-local registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LocalWorkspaceState {
    pub(crate) active_workspace_id: Option<String>,
    pub(crate) workspaces: Vec<LocalWorkspaceEntry>,
}

fn valid_local_path(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= LOCAL_MAX_PATH_BYTES
        && !value.chars().any(char::is_control)
        && Path::new(value).is_absolute()
}

fn valid_label(value: &str) -> bool {
    !value.is_empty()
        && value.chars().count() <= super::manifest::WORKSPACE_MAX_LABEL_CHARS
        && !value.chars().any(char::is_control)
}

impl LocalWorkspaceState {
    pub(crate) fn to_json(&self) -> Value {
        let mut workspaces = self.workspaces.clone();
        workspaces.sort_by(|left, right| left.workspace_id.cmp(&right.workspace_id));
        let entries = workspaces
            .iter()
            .map(|entry| {
                let mut object = Map::new();
                object.insert("workspaceId".into(), json!(entry.workspace_id));
                object.insert("path".into(), json!(entry.path));
                object.insert("label".into(), json!(entry.label));
                object.insert("lastOpenedAt".into(), json!(entry.last_opened_at));
                object.insert("keyLocations".into(), json!(entry.key_locations));
                Value::Object(object)
            })
            .collect::<Vec<_>>();
        json!({
            "version": LOCAL_WORKSPACE_STATE_VERSION,
            "activeWorkspaceId": self.active_workspace_id,
            "workspaces": entries,
        })
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut out = canonical_json(&self.to_json()).unwrap_or_default();
        out.push('\n');
        out.into_bytes()
    }

    #[allow(clippy::too_many_lines)] // Strict field-by-field validation is intentionally explicit.
    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<Self, WorkspaceError> {
        if bytes.is_empty() || bytes.len() as u64 > LOCAL_WORKSPACE_STATE_MAX_BYTES {
            return Err(inaccessible(
                "machine-local workspace state is empty or oversized",
            ));
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| inaccessible("machine-local workspace state is not UTF-8"))?;
        let trimmed = text
            .strip_suffix('\n')
            .ok_or_else(|| inaccessible("machine-local workspace state is malformed"))?;
        let value: Value = serde_json::from_str(trimmed)
            .map_err(|_| inaccessible("machine-local workspace state is malformed"))?;
        if canonical_json(&value).map_err(|_| inaccessible("workspace state is malformed"))?
            != trimmed
        {
            return Err(inaccessible(
                "machine-local workspace state is not canonical",
            ));
        }
        let object = value
            .as_object()
            .ok_or_else(|| inaccessible("machine-local workspace state has an invalid shape"))?;
        let allowed = ["version", "activeWorkspaceId", "workspaces"];
        if object.len() != allowed.len()
            || object.keys().any(|key| !allowed.contains(&key.as_str()))
        {
            return Err(inaccessible(
                "machine-local workspace state has an invalid shape",
            ));
        }
        if object.get("version").and_then(Value::as_u64)
            != Some(u64::from(LOCAL_WORKSPACE_STATE_VERSION))
        {
            return Err(WorkspaceError::new(
                WorkspaceFailure::UnsupportedVersion,
                "machine-local workspace state version is not supported",
            ));
        }
        let active_workspace_id = match object.get("activeWorkspaceId") {
            Some(Value::Null) => None,
            Some(value) => Some(
                value
                    .as_str()
                    .ok_or_else(|| inaccessible("active workspace reference is invalid"))?
                    .to_owned(),
            ),
            None => return Err(inaccessible("active workspace reference is missing")),
        };
        let entries = object
            .get("workspaces")
            .and_then(Value::as_array)
            .ok_or_else(|| inaccessible("workspace list is missing"))?;
        if entries.len() > LOCAL_MAX_WORKSPACES {
            return Err(inaccessible("machine-local workspace list is oversized"));
        }
        let mut workspaces: Vec<LocalWorkspaceEntry> = Vec::with_capacity(entries.len());
        for entry in entries {
            let entry = entry
                .as_object()
                .ok_or_else(|| inaccessible("workspace entry is invalid"))?;
            let keys = [
                "workspaceId",
                "path",
                "label",
                "lastOpenedAt",
                "keyLocations",
            ];
            if entry.len() != keys.len() || entry.keys().any(|key| !keys.contains(&key.as_str())) {
                return Err(inaccessible("workspace entry has an invalid shape"));
            }
            let field = |name: &str| {
                entry
                    .get(name)
                    .and_then(Value::as_str)
                    .ok_or_else(|| inaccessible("workspace entry field is invalid"))
            };
            let workspace_id = field("workspaceId")?.to_owned();
            let path = field("path")?.to_owned();
            let label = field("label")?.to_owned();
            let last_opened_at = field("lastOpenedAt")?.to_owned();
            if !workspace_id.starts_with("ws_")
                || !valid_local_path(&path)
                || !valid_label(&label)
                || !is_canonical_timestamp(&last_opened_at)
            {
                return Err(inaccessible("workspace entry values are invalid"));
            }
            let key_values = entry
                .get("keyLocations")
                .and_then(Value::as_array)
                .ok_or_else(|| inaccessible("workspace key locations are invalid"))?;
            if key_values.len() > LOCAL_MAX_KEY_LOCATIONS {
                return Err(inaccessible("workspace key locations are oversized"));
            }
            let mut key_locations = Vec::with_capacity(key_values.len());
            for key in key_values {
                let key = key
                    .as_str()
                    .ok_or_else(|| inaccessible("workspace key location is invalid"))?;
                if !valid_local_path(key) {
                    return Err(inaccessible("workspace key location is invalid"));
                }
                if !key_locations.iter().any(|existing| existing == key) {
                    key_locations.push(key.to_owned());
                }
            }
            if workspaces
                .iter()
                .any(|existing| existing.workspace_id == workspace_id)
            {
                return Err(inaccessible("workspace identifiers are duplicated"));
            }
            workspaces.push(LocalWorkspaceEntry {
                workspace_id,
                path,
                label,
                last_opened_at,
                key_locations,
            });
        }
        if let Some(active) = &active_workspace_id
            && !workspaces.iter().any(|entry| entry.workspace_id == *active)
        {
            return Err(inaccessible("active workspace is not registered"));
        }
        Ok(Self {
            active_workspace_id,
            workspaces,
        })
    }
}

/// Protected machine-local registry adapter.
pub(crate) struct LocalWorkspaceRegistry {
    fs: Arc<dyn ProtectedFileSystemPort>,
    locking: Arc<dyn LockPort>,
    base_dir: PathBuf,
}

impl LocalWorkspaceRegistry {
    pub(crate) fn new(
        fs: Arc<dyn ProtectedFileSystemPort>,
        locking: Arc<dyn LockPort>,
        base_dir: PathBuf,
    ) -> Self {
        Self {
            fs,
            locking,
            base_dir,
        }
    }

    pub(crate) fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub(crate) fn state_path(&self) -> PathBuf {
        self.base_dir.join(LOCAL_WORKSPACE_STATE_FILE)
    }

    pub(crate) fn registry_path(&self) -> PathBuf {
        self.base_dir.join(super::layout::PROFILE_REGISTRY_FILE)
    }

    fn protected(path: &Path) -> Result<ProtectedPathBuf, WorkspaceError> {
        ProtectedPathBuf::new(path.to_path_buf())
            .map_err(|_| validation("machine-local workspace path is invalid"))
    }

    fn acquire_lock(
        &self,
        path: &Path,
    ) -> Result<Box<dyn crate::security::protection::LockGuard>, WorkspaceError> {
        let mut name = path.as_os_str().to_os_string();
        name.push(".lock");
        let lock_path = Self::protected(Path::new(&name))?;
        let metadata = format!(
            "{{\"ownerPid\":{},\"purpose\":\"trvaru-workspace-state\"}}",
            std::process::id()
        );
        self.locking
            .try_acquire(&lock_path, metadata.as_bytes())
            .map_err(|error| match error.kind() {
                crate::security::protection::ProtectionErrorKind::Busy
                | crate::security::protection::ProtectionErrorKind::Exists => WorkspaceError::new(
                    WorkspaceFailure::Conflict,
                    "another workspace operation is in progress",
                ),
                _ => inaccessible("workspace state lock is unavailable"),
            })
    }

    pub(crate) fn load(&self) -> Result<LocalWorkspaceState, WorkspaceError> {
        let path = Self::protected(&self.state_path())?;
        match self
            .fs
            .read_owner_only_file(&path, LOCAL_WORKSPACE_STATE_MAX_BYTES)
        {
            Ok(bytes) => LocalWorkspaceState::from_bytes(&bytes),
            Err(error)
                if error.kind() == crate::security::protection::ProtectionErrorKind::NotFound =>
            {
                Ok(LocalWorkspaceState::default())
            }
            Err(_) => Err(inaccessible(
                "machine-local workspace state cannot be read safely",
            )),
        }
    }

    pub(crate) fn save(&self, state: &LocalWorkspaceState) -> Result<(), WorkspaceError> {
        create_directory(&self.base_dir)?;
        let path = Self::protected(&self.state_path())?;
        let _guard = self.acquire_lock(&self.state_path())?;
        let bytes = state.to_bytes();
        match self.fs.inspect_path(&path) {
            Ok(PathOccupant::Vacant) => self
                .fs
                .create_owner_only_file(&path, &bytes)
                .map_err(|_| inaccessible("workspace state cannot be created")),
            Ok(PathOccupant::ProtectedFile { .. }) => self
                .fs
                .replace_owner_only_file(&path, &bytes)
                .map_err(|_| inaccessible("workspace state cannot be updated")),
            _ => Err(WorkspaceError::new(
                WorkspaceFailure::Unsafe,
                "workspace state path is occupied by an unsafe object",
            )),
        }
    }

    fn mutate<T>(
        &self,
        update: impl FnOnce(&mut LocalWorkspaceState) -> Result<T, WorkspaceError>,
    ) -> Result<T, WorkspaceError> {
        let mut state = self.load()?;
        let value = update(&mut state)?;
        self.save(&state)?;
        Ok(value)
    }

    /// Records/updates one workspace and makes it active.
    pub(crate) fn activate(&self, entry: LocalWorkspaceEntry) -> Result<(), WorkspaceError> {
        self.mutate(|state| {
            if let Some(existing) = state
                .workspaces
                .iter_mut()
                .find(|existing| existing.workspace_id == entry.workspace_id)
            {
                existing.path.clone_from(&entry.path);
                existing.label.clone_from(&entry.label);
                existing.last_opened_at.clone_from(&entry.last_opened_at);
                for key in &entry.key_locations {
                    if !existing.key_locations.iter().any(|known| known == key) {
                        existing.key_locations.push(key.clone());
                    }
                }
                existing.key_locations.truncate(LOCAL_MAX_KEY_LOCATIONS);
            } else {
                if state.workspaces.len() >= LOCAL_MAX_WORKSPACES {
                    return Err(validation("too many known workspaces; remove one first"));
                }
                state.workspaces.push(entry.clone());
            }
            state.active_workspace_id = Some(entry.workspace_id);
            Ok(())
        })
    }

    pub(crate) fn active(&self) -> Result<Option<ActiveWorkspace>, WorkspaceError> {
        let state = self.load()?;
        let Some(active_id) = state.active_workspace_id else {
            return Ok(None);
        };
        Ok(state
            .workspaces
            .into_iter()
            .find(|entry| entry.workspace_id == active_id)
            .map(|entry| ActiveWorkspace {
                workspace_id: entry.workspace_id,
                path: entry.path,
                label: entry.label,
            }))
    }

    pub(crate) fn find(
        &self,
        workspace_id: &str,
    ) -> Result<Option<LocalWorkspaceEntry>, WorkspaceError> {
        Ok(self
            .load()?
            .workspaces
            .into_iter()
            .find(|entry| entry.workspace_id == workspace_id))
    }

    pub(crate) fn register_key_location(
        &self,
        workspace_id: &str,
        location: &str,
    ) -> Result<(), WorkspaceError> {
        if !valid_local_path(location) {
            return Err(validation("owner-key location must be an absolute path"));
        }
        self.mutate(|state| {
            let entry = state
                .workspaces
                .iter_mut()
                .find(|entry| entry.workspace_id == workspace_id)
                .ok_or_else(|| validation("workspace is not known on this machine"))?;
            if !entry.key_locations.iter().any(|known| known == location) {
                if entry.key_locations.len() >= LOCAL_MAX_KEY_LOCATIONS {
                    return Err(validation(
                        "too many owner-key locations for this workspace",
                    ));
                }
                entry.key_locations.push(location.to_owned());
            }
            Ok(())
        })
    }

    pub(crate) fn set_path(&self, workspace_id: &str, path: &str) -> Result<(), WorkspaceError> {
        if !valid_local_path(path) {
            return Err(validation("workspace path must be absolute"));
        }
        self.mutate(|state| {
            let entry = state
                .workspaces
                .iter_mut()
                .find(|entry| entry.workspace_id == workspace_id)
                .ok_or_else(|| validation("workspace is not known on this machine"))?;
            path.clone_into(&mut entry.path);
            Ok(())
        })
    }

    /// Publishes the runtime profile registry consumed by the existing
    /// credential, key, vault, project, and desktop services.
    ///
    /// A differing pre-existing registry is preserved under
    /// `materialized-backups/` before replacement; it is never silently lost.
    pub(crate) fn materialize_registry(
        &self,
        bytes: &[u8],
        timestamp: &str,
    ) -> Result<(), WorkspaceError> {
        if bytes.is_empty() || bytes.len() as u64 > 256 * 1024 {
            return Err(validation("runtime profile registry is oversized"));
        }
        if !is_canonical_timestamp(timestamp) {
            return Err(validation("registry backup timestamp is invalid"));
        }
        create_directory(&self.base_dir)?;
        let registry_path = self.registry_path();
        let path = Self::protected(&registry_path)?;
        let _guard = self.acquire_lock(&registry_path)?;
        match self.fs.inspect_path(&path) {
            Ok(PathOccupant::Vacant) => self
                .fs
                .create_owner_only_file(&path, bytes)
                .map_err(|_| inaccessible("runtime profile registry cannot be created")),
            Ok(PathOccupant::ProtectedFile { .. }) => {
                let existing = self
                    .fs
                    .read_owner_only_file(&path, 256 * 1024)
                    .map_err(|_| inaccessible("runtime profile registry cannot be read"))?;
                if existing == bytes {
                    return Ok(());
                }
                let backups = self.base_dir.join("materialized-backups");
                create_directory(&backups)?;
                let safe_timestamp = timestamp.replace(':', "-");
                let backup_path = backups.join(format!("profiles-{safe_timestamp}.json"));
                let backup = Self::protected(&backup_path)?;
                if matches!(self.fs.inspect_path(&backup), Ok(PathOccupant::Vacant)) {
                    self.fs
                        .create_owner_only_file(&backup, &existing)
                        .map_err(|_| {
                            inaccessible("previous profile registry cannot be preserved")
                        })?;
                }
                self.fs
                    .replace_owner_only_file(&path, bytes)
                    .map_err(|_| inaccessible("runtime profile registry cannot be updated"))
            }
            _ => Err(WorkspaceError::new(
                WorkspaceFailure::Unsafe,
                "runtime profile registry path is occupied by an unsafe object",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LocalWorkspaceEntry, LocalWorkspaceState};

    #[test]
    fn state_round_trips_canonically() {
        let state = LocalWorkspaceState {
            active_workspace_id: Some("ws_one".into()),
            workspaces: vec![LocalWorkspaceEntry {
                workspace_id: "ws_one".into(),
                path: if cfg!(windows) {
                    "C:\\Users\\example\\Trvaru".into()
                } else {
                    "/home/example/trvaru".into()
                },
                label: "Personal".into(),
                last_opened_at: "2026-12-14T10:00:00.000Z".into(),
                key_locations: vec![],
            }],
        };
        let bytes = state.to_bytes();
        assert_eq!(
            LocalWorkspaceState::from_bytes(&bytes).expect("parse"),
            state
        );
    }

    #[test]
    fn rejects_relative_paths_and_unknown_fields() {
        let mut value = serde_json::json!({
            "version": 1,
            "activeWorkspaceId": null,
            "workspaces": [{
                "workspaceId": "ws_one",
                "path": "relative/path",
                "label": "Personal",
                "lastOpenedAt": "2026-12-14T10:00:00.000Z",
                "keyLocations": []
            }]
        });
        let mut bytes = crate::shared::serialization::canonical_json(&value)
            .expect("canonical")
            .into_bytes();
        bytes.push(b'\n');
        assert!(LocalWorkspaceState::from_bytes(&bytes).is_err());
        value["workspaces"][0]["path"] = serde_json::json!(if cfg!(windows) {
            "C:\\Users\\example\\Trvaru"
        } else {
            "/home/example/trvaru"
        });
        value["unexpected"] = serde_json::json!(true);
        let mut bytes = crate::shared::serialization::canonical_json(&value)
            .expect("canonical")
            .into_bytes();
        bytes.push(b'\n');
        assert!(LocalWorkspaceState::from_bytes(&bytes).is_err());
    }
}
