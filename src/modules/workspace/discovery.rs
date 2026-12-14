//! Bounded workspace discovery and owner-key resolution.
//!
//! Discovery never scans outside the workspace, its registered external key
//! locations, or an explicit user path. Every candidate is inspected without
//! following links and matched to the workspace's database identity using the
//! armored key-file header, which is non-secret binding metadata.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::error::{WorkspaceError, WorkspaceFailure, corrupted, inaccessible};
use super::layout::WorkspaceLayout;
use super::local::LocalWorkspaceEntry;
use super::manifest::WorkspaceManifest;
use super::paths::absolute;
use crate::modules::database::documents::{
    CONTAINER_MAX_BYTES, FileContainer, REVISION_ANCHOR_MAX_BYTES, container_from_bytes,
    revision_anchor_parse,
};
use crate::modules::database::keyfile::{KEYFILE_MAX_BYTES, ParsedKeyFile, parse_key_file};
use crate::security::protection::{PathOccupant, ProtectedFileSystemPort};
use crate::shared::paths::ProtectedPathBuf;

/// Maximum key files considered during one bounded directory scan.
pub(crate) const KEY_DIRECTORY_SCAN_LIMIT: usize = 32;

/// Where an owner-key candidate came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeySource {
    Explicit,
    WorkspaceManifest,
    LocalRegistration,
    WorkspaceKeysDirectory,
}

/// One candidate path before inspection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyCandidate {
    pub(crate) path: PathBuf,
    pub(crate) source: KeySource,
}

/// Per-candidate inspection result, safe to display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyInspection {
    pub(crate) path: String,
    pub(crate) source: KeySource,
    pub(crate) status: &'static str,
    pub(crate) detail: String,
    pub(crate) database_id: Option<String>,
}

/// A structurally valid owner key matching the workspace database identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiscoveredKey {
    pub(crate) path: PathBuf,
    pub(crate) source: KeySource,
    pub(crate) database_id: String,
    pub(crate) key_slot_id: String,
}

/// Aggregate owner-key search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyDiscovery {
    pub(crate) found: Option<DiscoveredKey>,
    pub(crate) inspected: Vec<KeyInspection>,
}

impl KeyDiscovery {
    pub(crate) fn mismatched(&self) -> usize {
        self.inspected
            .iter()
            .filter(|entry| entry.status == "mismatched")
            .count()
    }

    pub(crate) fn malformed(&self) -> usize {
        self.inspected
            .iter()
            .filter(|entry| entry.status == "malformed")
            .count()
    }

    pub(crate) fn unsafe_objects(&self) -> usize {
        self.inspected
            .iter()
            .filter(|entry| entry.status == "unsafe")
            .count()
    }
}

/// Collects candidate owner-key paths in deterministic priority order.
///
/// The workspace keys directory is scanned only when it exists, only at its
/// top level, and only up to [`KEY_DIRECTORY_SCAN_LIMIT`] entries. Links and
/// non-files are never followed.
pub(crate) fn key_candidates(
    layout: &WorkspaceLayout,
    manifest: &WorkspaceManifest,
    local: Option<&LocalWorkspaceEntry>,
    explicit: Option<&Path>,
) -> Result<Vec<KeyCandidate>, WorkspaceError> {
    let mut candidates = Vec::new();
    let mut seen = BTreeSet::new();
    let mut push = |path: PathBuf, source: KeySource| {
        let identity = path.to_string_lossy().to_lowercase();
        if seen.insert(identity) {
            candidates.push(KeyCandidate { path, source });
        }
    };
    if let Some(explicit) = explicit {
        push(absolute(explicit)?, KeySource::Explicit);
    }
    if manifest.owner_key_mode() == super::manifest::OwnerKeyMode::Workspace
        && let Some(relative) = manifest.owner_key_path()
    {
        push(layout.resolve(relative)?, KeySource::WorkspaceManifest);
    }
    if let Some(local) = local {
        for location in &local.key_locations {
            push(PathBuf::from(location), KeySource::LocalRegistration);
        }
    }
    let keys_directory = layout.keys_directory();
    if let Ok(metadata) = std::fs::symlink_metadata(&keys_directory)
        && metadata.is_dir()
        && !metadata.file_type().is_symlink()
        && let Ok(entries) = std::fs::read_dir(&keys_directory)
    {
        for entry in entries.take(KEY_DIRECTORY_SCAN_LIMIT) {
            let Ok(entry) = entry else { continue };
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_file() {
                continue;
            }
            let path = entry.path();
            let is_key = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("key"));
            if is_key {
                push(path, KeySource::WorkspaceKeysDirectory);
            }
        }
    }
    Ok(candidates)
}

fn protected(path: &Path) -> Result<ProtectedPathBuf, WorkspaceError> {
    ProtectedPathBuf::new(path.to_path_buf()).map_err(|_| inaccessible("owner-key path is invalid"))
}

/// Inspects candidates and returns the first structural match for
/// `expected_database_id`.
pub(crate) fn discover_owner_key(
    fs: &dyn ProtectedFileSystemPort,
    layout: &WorkspaceLayout,
    manifest: &WorkspaceManifest,
    local: Option<&LocalWorkspaceEntry>,
    explicit: Option<&Path>,
    expected_database_id: Option<&str>,
) -> Result<KeyDiscovery, WorkspaceError> {
    let candidates = key_candidates(layout, manifest, local, explicit)?;
    let mut inspected = Vec::new();
    let mut found = None;
    for candidate in candidates {
        let path = protected(&candidate.path)?;
        let occupant = fs.inspect_path(&path);
        let (status, detail, database_id) = match occupant {
            Ok(PathOccupant::Vacant) => ("absent", "no file exists at this path".to_owned(), None),
            Ok(PathOccupant::ProtectedFile { size }) => {
                if size > KEYFILE_MAX_BYTES {
                    (
                        "malformed",
                        "key file exceeds the supported size".to_owned(),
                        None,
                    )
                } else {
                    match fs.read_owner_only_file(&path, KEYFILE_MAX_BYTES) {
                        Ok(bytes) => match parse_key_file(&bytes) {
                            Ok(ParsedKeyFile {
                                database_id,
                                key_slot_id,
                                ..
                            }) => {
                                if expected_database_id
                                    .is_some_and(|expected| expected != database_id)
                                {
                                    (
                                        "mismatched",
                                        "key belongs to a different workspace database".to_owned(),
                                        Some(database_id),
                                    )
                                } else {
                                    (
                                        "match",
                                        format!(
                                            "owner key matches database binding (key slot {key_slot_id})"
                                        ),
                                        Some(database_id),
                                    )
                                }
                            }
                            Err(_) => (
                                "malformed",
                                "file is not a valid Trvaru owner key".to_owned(),
                                None,
                            ),
                        },
                        Err(_) => ("unsafe", "key file cannot be read safely".to_owned(), None),
                    }
                }
            }
            Ok(PathOccupant::ExposedFile { .. }) => (
                "unsafe",
                "key file permissions are broader than owner-only".to_owned(),
                None,
            ),
            Ok(PathOccupant::Link) => ("unsafe", "key path is a link".to_owned(), None),
            Ok(PathOccupant::Directory) => ("unsafe", "key path is a directory".to_owned(), None),
            Ok(PathOccupant::Other) => ("unsafe", "key path is a special object".to_owned(), None),
            Err(_) => ("unsafe", "key path cannot be inspected".to_owned(), None),
        };
        inspected.push(KeyInspection {
            path: candidate.path.to_string_lossy().into_owned(),
            source: candidate.source,
            status,
            detail,
            database_id: database_id.clone(),
        });
        // An explicitly selected key is authoritative: never silently use a
        // different key after the user pointed at this one.
        if candidate.source == KeySource::Explicit && status != "match" {
            break;
        }
        if status == "match" && found.is_none() {
            let ParsedKeyFile {
                database_id,
                key_slot_id,
                ..
            } = {
                let path = protected(&candidate.path)?;
                let bytes = fs
                    .read_owner_only_file(&path, KEYFILE_MAX_BYTES)
                    .map_err(|_| inaccessible("owner key cannot be read"))?;
                parse_key_file(&bytes).map_err(|_| corrupted("owner key is malformed"))?
            };
            found = Some(DiscoveredKey {
                path: candidate.path,
                source: candidate.source,
                database_id,
                key_slot_id,
            });
        }
    }
    Ok(KeyDiscovery { found, inspected })
}

/// Reads and strictly parses the workspace's encrypted file container.
pub(crate) fn read_container(
    fs: &dyn ProtectedFileSystemPort,
    path: &Path,
) -> Result<FileContainer, WorkspaceError> {
    let protected = protected(path)?;
    let bytes = fs
        .read_owner_only_file(&protected, CONTAINER_MAX_BYTES)
        .map_err(|error| match error.kind() {
            crate::security::protection::ProtectionErrorKind::NotFound => {
                WorkspaceError::new(WorkspaceFailure::NotFound, "workspace data file is missing")
            }
            _ => corrupted("workspace data file cannot be read safely"),
        })?;
    container_from_bytes(&bytes).ok_or_else(|| corrupted("workspace data file is malformed"))
}

/// Non-secret structural anchor view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AnchorStructure {
    pub(crate) database_id: String,
    pub(crate) database_revision: u64,
    pub(crate) vault_heads: usize,
}

/// Parses the revision anchor and checks its non-secret routing metadata
/// against the container. The HMAC itself can only be verified with the
/// database root key, so this is structural evidence, not authentication.
pub(crate) fn read_anchor(
    fs: &dyn ProtectedFileSystemPort,
    path: &Path,
    container: &FileContainer,
) -> Result<AnchorStructure, WorkspaceError> {
    let protected = protected(path)?;
    let bytes = fs
        .read_owner_only_file(&protected, REVISION_ANCHOR_MAX_BYTES)
        .map_err(|error| match error.kind() {
            crate::security::protection::ProtectionErrorKind::NotFound => WorkspaceError::new(
                WorkspaceFailure::NotFound,
                "workspace revision anchor is missing",
            ),
            _ => corrupted("workspace revision anchor cannot be read safely"),
        })?;
    let (metadata, _tag) = revision_anchor_parse(&bytes)
        .ok_or_else(|| corrupted("workspace revision anchor is malformed"))?;
    let database_id = metadata
        .get("databaseId")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| corrupted("workspace revision anchor has no database identity"))?
        .to_owned();
    let database_revision = metadata
        .get("databaseRevision")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| corrupted("workspace revision anchor has no revision"))?;
    let vault_heads = metadata
        .get("vaultHeads")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| corrupted("workspace revision anchor has no vault heads"))?;
    if database_id != container.database.id || database_revision != container.database.revision {
        return Err(corrupted(
            "workspace revision anchor does not match the encrypted database",
        ));
    }
    let container_ids = container
        .vaults
        .iter()
        .map(|vault| vault.id.as_str())
        .collect::<BTreeSet<_>>();
    if vault_heads.len() != container_ids.len()
        || !container_ids.iter().all(|id| vault_heads.contains_key(*id))
    {
        return Err(corrupted(
            "workspace revision anchor vault heads do not match stored vaults",
        ));
    }
    Ok(AnchorStructure {
        database_id,
        database_revision,
        vault_heads: vault_heads.len(),
    })
}
