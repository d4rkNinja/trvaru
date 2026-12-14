//! Canonical on-disk workspace layout.
//!
//! The layout deliberately reuses the existing storage engine instead of
//! inventing a parallel one: one protected profile registry, one armored
//! owner key (optionally elsewhere), one encrypted file-container database,
//! its revision anchor, and the existing recovery-kit format.

use std::path::{Path, PathBuf};

use super::error::WorkspaceError;
use super::paths::resolve_inside;

pub(crate) const MANIFEST_FILE: &str = "manifest.json";
pub(crate) const CONFIG_DIRECTORY: &str = "config";
pub(crate) const PROFILE_REGISTRY_FILE: &str = "profiles.json";
pub(crate) const KEYS_DIRECTORY: &str = "keys";
pub(crate) const DEFAULT_OWNER_KEY_FILE: &str = "owner.key";
pub(crate) const STORAGE_DIRECTORY: &str = "storage";
pub(crate) const DEFAULT_DATA_FILE: &str = "data.db";
pub(crate) const RECOVERY_DIRECTORY: &str = "recovery";
pub(crate) const DEFAULT_RECOVERY_FILE: &str = "recovery-kit.json";
pub(crate) const AUDIT_DIRECTORY: &str = "audit";
pub(crate) const BACKUPS_DIRECTORY: &str = "backups";
pub(crate) const EXPORTS_DIRECTORY: &str = "exports";

/// The legacy revision anchor is published beside the owner key file with
/// this suffix. The name is part of the existing storage format.
pub(crate) fn key_anchor_path_for(key_file: &Path) -> PathBuf {
    let mut name = key_file.as_os_str().to_os_string();
    name.push(".database-anchor");
    PathBuf::from(name)
}

/// Mutation lock used by the file-container store, also held by workspace
/// snapshot operations so exports observe one consistent container/anchor
/// pair.
pub(crate) fn store_lock_path_for(data_file: &Path) -> PathBuf {
    let mut name = data_file.as_os_str().to_os_string();
    name.push(".lock");
    PathBuf::from(name)
}

/// Workspace root plus lexical accessors. Every accessor is derived from the
/// root; no machine-specific location is embedded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceLayout {
    root: PathBuf,
}

impl WorkspaceLayout {
    pub(crate) fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub(crate) fn manifest_path(&self) -> PathBuf {
        self.root.join(MANIFEST_FILE)
    }

    pub(crate) fn config_directory(&self) -> PathBuf {
        self.root.join(CONFIG_DIRECTORY)
    }

    pub(crate) fn profile_registry_path(&self) -> PathBuf {
        self.config_directory().join(PROFILE_REGISTRY_FILE)
    }

    pub(crate) fn keys_directory(&self) -> PathBuf {
        self.root.join(KEYS_DIRECTORY)
    }

    pub(crate) fn default_owner_key_path(&self) -> PathBuf {
        self.keys_directory().join(DEFAULT_OWNER_KEY_FILE)
    }

    pub(crate) fn storage_directory(&self) -> PathBuf {
        self.root.join(STORAGE_DIRECTORY)
    }

    pub(crate) fn default_data_file(&self) -> PathBuf {
        self.storage_directory().join(DEFAULT_DATA_FILE)
    }

    pub(crate) fn recovery_directory(&self) -> PathBuf {
        self.root.join(RECOVERY_DIRECTORY)
    }

    pub(crate) fn default_recovery_file(&self) -> PathBuf {
        self.recovery_directory().join(DEFAULT_RECOVERY_FILE)
    }

    pub(crate) fn audit_directory(&self) -> PathBuf {
        self.root.join(AUDIT_DIRECTORY)
    }

    pub(crate) fn backups_directory(&self) -> PathBuf {
        self.root.join(BACKUPS_DIRECTORY)
    }

    pub(crate) fn exports_directory(&self) -> PathBuf {
        self.root.join(EXPORTS_DIRECTORY)
    }

    /// Resolves a manifest-declared portable relative path under this root.
    pub(crate) fn resolve(&self, relative: &str) -> Result<PathBuf, WorkspaceError> {
        resolve_inside(&self.root, relative)
    }

    /// Creates the standard directory skeleton. Files are always created
    /// through the protected filesystem port; directories exist only to hold
    /// them, and are owner-only on POSIX.
    pub(crate) fn create_directories(&self) -> Result<(), WorkspaceError> {
        for directory in [
            self.root.clone(),
            self.config_directory(),
            self.storage_directory(),
            self.recovery_directory(),
            self.audit_directory(),
            self.backups_directory(),
            self.exports_directory(),
        ] {
            create_directory(&directory)?;
        }
        Ok(())
    }
}

/// Creates one directory (and missing parents) with owner-only permissions on
/// POSIX. Windows protection is enforced per protected file by the filesystem
/// adapter.
pub(crate) fn create_directory(directory: &Path) -> Result<(), WorkspaceError> {
    if directory.exists() {
        let metadata = std::fs::symlink_metadata(directory)
            .map_err(|_| super::error::inaccessible("directory cannot be inspected"))?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(super::error::unsafe_path(
                "workspace directory path is not a real directory",
            ));
        }
        return Ok(());
    }
    std::fs::create_dir_all(directory)
        .map_err(|_| super::error::inaccessible("workspace directory cannot be created"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o700))
            .map_err(|_| super::error::inaccessible("workspace directory permissions failed"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{WorkspaceLayout, key_anchor_path_for};
    use std::path::{Path, PathBuf};

    #[test]
    fn layout_is_derived_only_from_root() {
        let layout = WorkspaceLayout::new(PathBuf::from("D:\\Personal\\Trvaru"));
        assert_eq!(
            layout.profile_registry_path(),
            Path::new("D:\\Personal\\Trvaru")
                .join("config")
                .join("profiles.json")
        );
        assert_eq!(
            layout.default_data_file(),
            Path::new("D:\\Personal\\Trvaru")
                .join("storage")
                .join("data.db")
        );
    }

    #[test]
    fn anchor_and_lock_have_stable_suffixes() {
        let key = Path::new("workspace").join("keys").join("owner.key");
        let data = Path::new("workspace").join("storage").join("data.db");
        assert_eq!(
            key_anchor_path_for(&key),
            Path::new("workspace")
                .join("keys")
                .join("owner.key.database-anchor")
        );
        assert_eq!(
            super::store_lock_path_for(&data),
            Path::new("workspace").join("storage").join("data.db.lock")
        );
    }

    #[test]
    fn manifest_paths_cannot_escape_the_root() {
        let layout = WorkspaceLayout::new(PathBuf::from("workspace"));
        assert!(layout.resolve("storage/data.db").is_ok());
        assert!(layout.resolve("../data.db").is_err());
        assert!(layout.resolve("C:/data.db").is_err());
    }
}
