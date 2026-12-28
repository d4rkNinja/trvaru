//! Reusable non-secret profile routing resolution.
//!
//! Profiles never contain passphrases, remote connection URLs, portable keys, or vault
//! key material. This module only reads the protected registry and resolves
//! non-secret routing metadata for feature services.

use std::path::PathBuf;

use crate::modules::profile::registry::{
    PROFILE_REGISTRY_MAX_BYTES, ProfileEntry, ProfileRegistry, registry_from_bytes,
};
use crate::security::protection::{ProtectedFileSystemPort, ProtectionErrorKind};
use crate::shared::paths::ProtectedPathBuf;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::resolve_config_dir;

    #[test]
    fn explicit_overrides_win_in_order() {
        assert_eq!(
            resolve_config_dir(Some("/xdg"), Some("/home"), Some("/appdata")),
            PathBuf::from("/xdg").join("trvaru")
        );
        assert_eq!(
            resolve_config_dir(None, Some("/home"), Some("/appdata")),
            PathBuf::from("/home").join(".config").join("trvaru")
        );
    }

    #[test]
    fn empty_values_are_ignored() {
        assert_eq!(
            resolve_config_dir(Some(""), Some("/home"), None),
            PathBuf::from("/home").join(".config").join("trvaru")
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_without_home_uses_appdata_instead_of_a_relative_path() {
        assert_eq!(
            resolve_config_dir(None, None, Some(r"C:\Users\example\AppData\Roaming")),
            PathBuf::from(r"C:\Users\example\AppData\Roaming").join("Trvaru")
        );
        // Only when no real per-user location exists does the relative
        // fallback remain, and it is explicitly relative.
        assert!(resolve_config_dir(None, None, None).is_relative());
    }
}

/// Profile access failure classification. Details are deliberately static and
/// never include file contents or secret material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ProfileAccessError {
    #[error("profile registry is malformed or unsafe")]
    MalformedRegistry,
    #[error("profile does not exist")]
    MissingProfile,
    #[error("profile selection is ambiguous")]
    AmbiguousProfile,
    #[error("profile routing is invalid")]
    InvalidRouting,
    #[error("profile registry is temporarily unavailable due to contention")]
    Busy,
}

/// Chooses the configuration directory from candidate environment values.
///
/// Explicit overrides win. Windows normally has no `HOME`, and falling back to
/// a relative path would make profile routing depend on the process working
/// directory (often a read-only install directory), so per-user application
/// data is the last real location there.
fn resolve_config_dir(xdg: Option<&str>, home: Option<&str>, appdata: Option<&str>) -> PathBuf {
    if let Some(xdg) = xdg.filter(|value| !value.is_empty()) {
        return PathBuf::from(xdg).join("trvaru");
    }
    if let Some(home) = home.filter(|value| !value.is_empty()) {
        return PathBuf::from(home).join(".config").join("trvaru");
    }
    if cfg!(windows)
        && let Some(appdata) = appdata.filter(|value| !value.is_empty())
    {
        return PathBuf::from(appdata).join("Trvaru");
    }
    PathBuf::from(".trvaru-config")
}

/// Platform default configuration directory used for `profiles.json`.
#[must_use]
pub(crate) fn default_config_dir() -> PathBuf {
    resolve_config_dir(
        std::env::var("XDG_CONFIG_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
        std::env::var("APPDATA").ok().as_deref(),
    )
}

/// Resolves the protected registry path. `config_dir` is an explicit test or
/// interface override; business logic does not mutate the environment.
pub(crate) fn registry_path(
    config_dir: Option<&str>,
) -> Result<ProtectedPathBuf, ProfileAccessError> {
    let base = config_dir.map_or_else(default_config_dir, PathBuf::from);
    ProtectedPathBuf::new(base.join("profiles.json"))
        .map_err(|_| ProfileAccessError::InvalidRouting)
}

/// Reads the protected registry. A missing registry is an empty registry;
/// malformed or unsafe content fails closed.
pub(crate) fn read_registry(
    fs: &dyn ProtectedFileSystemPort,
    path: &ProtectedPathBuf,
) -> Result<ProfileRegistry, ProfileAccessError> {
    match fs.read_owner_only_file(path, PROFILE_REGISTRY_MAX_BYTES) {
        Ok(bytes) => registry_from_bytes(&bytes).map_err(|_| ProfileAccessError::MalformedRegistry),
        Err(error) if error.kind() == ProtectionErrorKind::NotFound => Ok(ProfileRegistry {
            current: None,
            profiles: vec![],
        }),
        Err(error) if error.kind() == ProtectionErrorKind::Busy => Err(ProfileAccessError::Busy),
        Err(_) => Err(ProfileAccessError::MalformedRegistry),
    }
}

/// Resolves the explicitly requested profile or the registry's current
/// profile. If neither selects exactly one entry, resolution fails closed.
pub(crate) fn resolve_profile<'a>(
    registry: &'a ProfileRegistry,
    requested_profile_id: Option<&str>,
) -> Result<&'a ProfileEntry, ProfileAccessError> {
    if let Some(requested) = requested_profile_id {
        return registry
            .profiles
            .iter()
            .find(|profile| profile.id == requested)
            .ok_or(ProfileAccessError::MissingProfile);
    }
    if let Some(current) = &registry.current {
        return registry
            .profiles
            .iter()
            .find(|profile| profile.id == *current)
            .ok_or(ProfileAccessError::MissingProfile);
    }
    if registry.profiles.len() == 1 {
        return registry
            .profiles
            .first()
            .ok_or(ProfileAccessError::MissingProfile);
    }
    Err(ProfileAccessError::AmbiguousProfile)
}
