//! Portable relative path validation and lexical containment.
//!
//! Workspace manifests and archive indexes are untrusted input. They may only
//! name files with forward-slash separated relative components. Absolute
//! paths, drive prefixes, backslashes, empty components, and dot segments are
//! rejected before any filesystem operation.

use std::path::{Component, Path, PathBuf};

use super::error::{WorkspaceError, WorkspaceFailure, unsafe_path};

/// Maximum bytes accepted for one portable relative path.
pub(crate) const MAX_PORTABLE_PATH_BYTES: usize = 512;
/// Maximum components accepted for one portable relative path.
pub(crate) const MAX_PORTABLE_PATH_COMPONENTS: usize = 32;

/// Validates and converts a portable relative path (`a/b/c`) into a
/// platform-local relative path.
///
/// Only forward slashes are separators. Backslashes are rejected everywhere,
/// including on Unix, so an archive created on one platform cannot mean
/// different things on another.
pub(crate) fn validate_portable_relative(value: &str) -> Result<PathBuf, WorkspaceError> {
    if value.is_empty() {
        return Err(unsafe_path("relative path is empty"));
    }
    if value.len() > MAX_PORTABLE_PATH_BYTES {
        return Err(unsafe_path("relative path exceeds the supported length"));
    }
    if value
        .chars()
        .any(|character| character.is_control() || character == '\\' || character == '\0')
    {
        return Err(unsafe_path(
            "relative path contains control characters or a non-portable separator",
        ));
    }
    if value.starts_with('/') {
        return Err(unsafe_path(
            "absolute paths are not portable workspace paths",
        ));
    }
    let components = value.split('/').collect::<Vec<_>>();
    if components.len() > MAX_PORTABLE_PATH_COMPONENTS {
        return Err(unsafe_path("relative path has too many components"));
    }
    let mut path = PathBuf::new();
    for component in components {
        if component.is_empty() || component == "." || component == ".." {
            return Err(unsafe_path(
                "relative path contains an empty or dot component",
            ));
        }
        // A Windows drive or stream marker is never a portable component. It
        // is rejected on every platform so archives stay interchangeable.
        if component.contains(':') {
            return Err(unsafe_path(
                "relative path contains a drive or stream marker",
            ));
        }
        if component.len() > 255 {
            return Err(unsafe_path("relative path component is too long"));
        }
        path.push(component);
    }
    Ok(path)
}

/// Joins a validated portable relative path under `root`, proving the result
/// stays lexically inside `root`.
pub(crate) fn resolve_inside(root: &Path, value: &str) -> Result<PathBuf, WorkspaceError> {
    let relative = validate_portable_relative(value)?;
    // The root may itself be absolute (on Windows that includes a drive
    // prefix), so containment is proven on the relative portion only.
    if relative.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::Prefix(_) | Component::RootDir
        )
    }) {
        return Err(unsafe_path("relative path escapes its workspace root"));
    }
    Ok(root.join(relative))
}

/// Converts an absolute path under `root` into its portable relative form.
///
/// Both paths must be lexically absolute and `path` must be a descendant of
/// `root`. Nothing is canonicalized, so this cannot be fooled into following a
/// symlink; callers are responsible for having rejected links already.
pub(crate) fn portable_relative(root: &Path, path: &Path) -> Result<String, WorkspaceError> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| unsafe_path("path is outside the workspace root"))?;
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(name) => {
                let text = name
                    .to_str()
                    .ok_or_else(|| unsafe_path("path is not valid Unicode"))?;
                if text.is_empty() || text == "." || text == ".." || text.contains(':') {
                    return Err(unsafe_path("path contains a non-portable component"));
                }
                parts.push(text.to_owned());
            }
            Component::CurDir => {}
            _ => return Err(unsafe_path("path contains a non-portable component")),
        }
    }
    if parts.is_empty() {
        return Err(unsafe_path(
            "path does not name a file inside the workspace",
        ));
    }
    let value = parts.join("/");
    validate_portable_relative(&value)?;
    Ok(value)
}

/// Lexically absolute form of `path`, resolved against the process working
/// directory when relative. Does not touch the filesystem.
pub(crate) fn absolute(path: &Path) -> Result<PathBuf, WorkspaceError> {
    if path.as_os_str().is_empty() {
        return Err(unsafe_path("path is empty"));
    }
    if path.to_string_lossy().chars().any(char::is_control) {
        return Err(unsafe_path("path contains control characters"));
    }
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    let cwd = std::env::current_dir().map_err(|_| {
        WorkspaceError::new(
            WorkspaceFailure::Inaccessible,
            "working directory is unavailable",
        )
    })?;
    Ok(cwd.join(path))
}

#[cfg(test)]
mod tests {
    use super::{portable_relative, resolve_inside, validate_portable_relative};
    use std::path::Path;

    #[test]
    fn accepts_plain_relative_paths() {
        assert!(validate_portable_relative("manifest.json").is_ok());
        assert!(validate_portable_relative("vaults/catalog.enc").is_ok());
    }

    #[test]
    fn rejects_traversal_absolute_and_platform_ambiguity() {
        for value in [
            "",
            "../escape",
            "a/../../escape",
            "/absolute",
            "C:/drive",
            "a\\b",
            "a//b",
            "./a",
            "a\0b",
        ] {
            assert!(
                validate_portable_relative(value).is_err(),
                "must reject {value:?}"
            );
        }
    }

    #[test]
    fn resolves_only_inside_root() {
        let root = Path::new("workspace");
        assert_eq!(
            resolve_inside(root, "config/profiles.json").expect("safe"),
            root.join("config").join("profiles.json")
        );
        assert!(resolve_inside(root, "../outside").is_err());
    }

    #[test]
    fn portable_relative_round_trips() {
        let root = std::path::Path::new("root");
        assert_eq!(
            portable_relative(root, &root.join("a").join("b.txt")).expect("inside"),
            "a/b.txt"
        );
        assert!(portable_relative(root, std::path::Path::new("elsewhere/file")).is_err());
    }
}
