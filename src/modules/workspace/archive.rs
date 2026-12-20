//! Portable export archive mechanics.
//!
//! A workspace export is a standard ZIP whose first entry is a canonical JSON
//! index. The index declares scope, mode, workspace identity, creation time,
//! and a SHA-256 inventory of every other entry. Extraction is bounded and
//! refuses unlisted entries, links, directories, duplicates, unsupported
//! compression, and any path that is not a portable relative path.
//!
//! This module owns archive bytes only. The workspace service performs the
//! snapshot, protected reads, staging, verification, and atomic activation.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read as _, Write as _};
use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::error::{WorkspaceError, WorkspaceFailure, corrupted, unsafe_path, validation};
use super::manifest::is_workspace_id;
use super::paths::validate_portable_relative;
use crate::shared::serialization::canonical_json;
use crate::shared::time::is_canonical_timestamp;

pub(crate) const EXPORT_INDEX_FILE: &str = "trvaru-export.json";
pub(crate) const EXPORT_FORMAT: &str = "trvaru-export";
pub(crate) const EXPORT_FORMAT_VERSION: u32 = 1;
pub(crate) const EXPORT_SCOPE_WORKSPACE: &str = "workspace";
pub(crate) const EXPORT_MAX_ENTRIES: usize = 50_000;
pub(crate) const EXPORT_MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
pub(crate) const EXPORT_MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
pub(crate) const EXPORT_MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
pub(crate) const EXPORT_MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;

/// Which artifacts a workspace export carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExportMode {
    /// Encrypted workspace data without private owner keys or recovery kits.
    Encrypted,
    /// Encrypted workspace data plus already passphrase-protected recovery
    /// kits. Unprotected private keys are never included.
    Recovery,
}

impl ExportMode {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Encrypted => "encrypted",
            Self::Recovery => "recovery",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "encrypted" => Some(Self::Encrypted),
            "recovery" => Some(Self::Recovery),
            _ => None,
        }
    }
}

/// Workspace export request.
pub(crate) struct WorkspaceExportRequest {
    pub(crate) workspace: Option<PathBuf>,
    pub(crate) output: PathBuf,
    pub(crate) mode: ExportMode,
    pub(crate) overwrite: bool,
}

/// Successful export receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExportReceipt {
    pub(crate) path: String,
    pub(crate) workspace_id: String,
    pub(crate) mode: &'static str,
    pub(crate) files: usize,
    pub(crate) bytes: u64,
    pub(crate) archive_bytes: u64,
}

/// Workspace import request.
pub(crate) struct ImportRequest {
    pub(crate) archive: PathBuf,
    pub(crate) destination: PathBuf,
    pub(crate) open_after: bool,
    pub(crate) key_path: Option<PathBuf>,
}

/// Imported-workspace outcome. The archive extraction is already committed
/// when this receipt exists; activation is a separate, explicitly reported
/// fact so a caller that requested `--open` can never mistake a preserved
/// but unopened workspace for a completed activation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImportStatus {
    /// Files were imported and no activation was requested.
    Imported,
    /// Files were imported and the workspace was opened/activated.
    ImportedAndOpened,
    /// Files were imported, activation was requested, but it did not happen
    /// because an owner key was unavailable, mismatched, or locked.
    ImportedNotOpened,
}

impl ImportStatus {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Imported => "imported",
            Self::ImportedAndOpened => "imported-and-opened",
            Self::ImportedNotOpened => "imported-not-opened",
        }
    }
}

/// Why a requested post-import activation did not happen. Kept distinct
/// because missing, wrong, and locked owner keys require different
/// follow-up actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImportActivationFailure {
    Missing,
    Incorrect,
    Locked,
}

impl ImportActivationFailure {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing-owner-key",
            Self::Incorrect => "incorrect-owner-key",
            Self::Locked => "locked-owner-key",
        }
    }
}

/// Successful import receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // Compatibility `opened` plus independent activation facts.
pub(crate) struct ImportReceipt {
    pub(crate) path: String,
    pub(crate) workspace_id: String,
    pub(crate) files: usize,
    pub(crate) bytes: u64,
    pub(crate) owner_key_present: bool,
    /// Whether the caller supplied `--key`/`keyPath` for this import.
    /// Import-only (no `--open`) deliberately does not register that key
    /// location or select the workspace; the next step is
    /// `workspace locate-key` (register) or a later `--open` import.
    pub(crate) key_supplied: bool,
    pub(crate) opened: bool,
    pub(crate) activation_requested: bool,
    pub(crate) activated: bool,
    pub(crate) status: ImportStatus,
    pub(crate) activation_failure: Option<ImportActivationFailure>,
}

/// One indexed archive member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExportFileEntry {
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) sha256: String,
}

/// Validated archive index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExportIndex {
    pub(crate) scope: String,
    pub(crate) mode: String,
    pub(crate) workspace_id: String,
    pub(crate) created_at: String,
    pub(crate) files: Vec<ExportFileEntry>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha2::Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

pub(crate) fn digest_hex(bytes: &[u8]) -> String {
    sha256_hex(bytes)
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl ExportIndex {
    pub(crate) fn new(
        mode: ExportMode,
        workspace_id: String,
        created_at: String,
        files: Vec<ExportFileEntry>,
    ) -> Result<Self, WorkspaceError> {
        let index = Self {
            scope: EXPORT_SCOPE_WORKSPACE.to_owned(),
            mode: mode.as_str().to_owned(),
            workspace_id,
            created_at,
            files,
        };
        index.validate()?;
        Ok(index)
    }

    fn validate(&self) -> Result<(), WorkspaceError> {
        if self.scope != EXPORT_SCOPE_WORKSPACE {
            return Err(corrupted("export scope is not supported"));
        }
        if ExportMode::parse(&self.mode).is_none() {
            return Err(corrupted("export mode is not supported"));
        }
        if !is_workspace_id(&self.workspace_id) {
            return Err(corrupted("export workspace identifier is invalid"));
        }
        if !is_canonical_timestamp(&self.created_at) {
            return Err(corrupted("export timestamp is not canonical"));
        }
        if self.files.len() > EXPORT_MAX_ENTRIES {
            return Err(validation("export contains too many files"));
        }
        let mut names = BTreeSet::new();
        let mut total = 0u64;
        for file in &self.files {
            validate_portable_relative(&file.path)?;
            if file.path == EXPORT_INDEX_FILE {
                return Err(validation("export index cannot list itself"));
            }
            if !names.insert(file.path.as_str()) {
                return Err(validation("export lists a duplicate file"));
            }
            if file.size > EXPORT_MAX_FILE_BYTES {
                return Err(validation("export contains an oversized file"));
            }
            if !is_sha256_hex(&file.sha256) {
                return Err(validation("export file digest is invalid"));
            }
            total = total
                .checked_add(file.size)
                .ok_or_else(|| validation("export size overflow"))?;
        }
        if total > EXPORT_MAX_TOTAL_BYTES {
            return Err(validation("export exceeds the supported total size"));
        }
        Ok(())
    }

    pub(crate) fn total_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let files = self
            .files
            .iter()
            .map(|file| json!({"path": file.path, "size": file.size, "sha256": file.sha256}))
            .collect::<Vec<_>>();
        let mut out = canonical_json(&json!({
            "format": EXPORT_FORMAT,
            "version": EXPORT_FORMAT_VERSION,
            "scope": self.scope,
            "mode": self.mode,
            "workspaceId": self.workspace_id,
            "createdAt": self.created_at,
            "files": files,
        }))
        .unwrap_or_default();
        out.push('\n');
        out.into_bytes()
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<Self, WorkspaceError> {
        if bytes.is_empty() || bytes.len() as u64 > EXPORT_MAX_INDEX_BYTES {
            return Err(corrupted("export index is empty or oversized"));
        }
        let text =
            std::str::from_utf8(bytes).map_err(|_| corrupted("export index is not UTF-8"))?;
        let trimmed = text
            .strip_suffix('\n')
            .ok_or_else(|| corrupted("export index must end with one newline"))?;
        if trimmed.ends_with('\n') {
            return Err(corrupted("export index has trailing content"));
        }
        let value: Value =
            serde_json::from_str(trimmed).map_err(|_| corrupted("export index is not JSON"))?;
        if canonical_json(&value).map_err(|_| corrupted("export index is not canonical"))?
            != trimmed
        {
            return Err(corrupted("export index is not canonical"));
        }
        let object = value
            .as_object()
            .ok_or_else(|| corrupted("export index must be an object"))?;
        let allowed = [
            "format",
            "version",
            "scope",
            "mode",
            "workspaceId",
            "createdAt",
            "files",
        ];
        if object.len() != allowed.len()
            || object.keys().any(|key| !allowed.contains(&key.as_str()))
        {
            return Err(corrupted("export index has an unexpected shape"));
        }
        if object.get("format").and_then(Value::as_str) != Some(EXPORT_FORMAT) {
            return Err(corrupted("export index format is not Trvaru"));
        }
        let version = object
            .get("version")
            .and_then(Value::as_u64)
            .ok_or_else(|| corrupted("export index version is missing"))?;
        if version != u64::from(EXPORT_FORMAT_VERSION) {
            return Err(WorkspaceError::new(
                WorkspaceFailure::UnsupportedVersion,
                format!("export format version {version} is not supported"),
            ));
        }
        let string = |source: &Map<String, Value>, key: &str| {
            source
                .get(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| corrupted("export index field is missing"))
        };
        let files = object
            .get("files")
            .and_then(Value::as_array)
            .ok_or_else(|| corrupted("export index file list is missing"))?;
        let mut entries = Vec::with_capacity(files.len());
        for file in files {
            let file = file
                .as_object()
                .ok_or_else(|| corrupted("export file entry is invalid"))?;
            if file.len() != 3
                || file
                    .keys()
                    .any(|key| !matches!(key.as_str(), "path" | "size" | "sha256"))
            {
                return Err(corrupted("export file entry has an unexpected shape"));
            }
            entries.push(ExportFileEntry {
                path: string(file, "path")?,
                size: file
                    .get("size")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| corrupted("export file size is invalid"))?,
                sha256: string(file, "sha256")?,
            });
        }
        let index = Self {
            scope: string(object, "scope")?,
            mode: string(object, "mode")?,
            workspace_id: string(object, "workspaceId")?,
            created_at: string(object, "createdAt")?,
            files: entries,
        };
        index.validate()?;
        Ok(index)
    }
}

/// Encodes the index and payload entries into a ZIP byte sequence.
pub(crate) fn encode_archive(
    index: &ExportIndex,
    files: &[(String, Vec<u8>)],
) -> Result<Vec<u8>, WorkspaceError> {
    if files.len() != index.files.len() {
        return Err(validation("archive payload does not match its index"));
    }
    let cursor = Cursor::new(Vec::new());
    let mut writer = zip::ZipWriter::new(cursor);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o600);
    writer
        .start_file(EXPORT_INDEX_FILE, options)
        .map_err(|_| corrupted("export index cannot be written"))?;
    writer
        .write_all(&index.to_bytes())
        .map_err(|_| corrupted("export index cannot be written"))?;
    for (name, bytes) in files {
        writer
            .start_file(name.as_str(), options)
            .map_err(|_| corrupted("export entry cannot be written"))?;
        writer
            .write_all(bytes)
            .map_err(|_| corrupted("export entry cannot be written"))?;
    }
    let cursor = writer
        .finish()
        .map_err(|_| corrupted("export archive cannot be finalized"))?;
    Ok(cursor.into_inner())
}

/// Decodes and fully validates an archive, returning the index and verified
/// payload entries. No filesystem access occurs here.
pub(crate) fn decode_archive(
    bytes: &[u8],
) -> Result<(ExportIndex, BTreeMap<String, Vec<u8>>), WorkspaceError> {
    if bytes.is_empty() || bytes.len() as u64 > EXPORT_MAX_ARCHIVE_BYTES {
        return Err(corrupted("archive is empty or oversized"));
    }
    let cursor = Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|_| corrupted("archive is not a valid ZIP file"))?;
    if archive.len() > EXPORT_MAX_ENTRIES + 1 {
        return Err(corrupted("archive contains too many entries"));
    }
    let mut seen = BTreeSet::new();
    let mut index_bytes: Option<Vec<u8>> = None;
    let mut payload: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut declared_total = 0u64;
    for position in 0..archive.len() {
        let mut entry = archive
            .by_index(position)
            .map_err(|_| corrupted("archive entry cannot be read"))?;
        let name = entry
            .name()
            .map_err(|_| corrupted("archive entry name cannot be read"))?
            .into_owned();
        if !seen.insert(name.clone()) {
            return Err(corrupted("archive contains duplicate entry names"));
        }
        if entry.is_dir() {
            return Err(unsafe_path("archive contains directory entries"));
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170_000 == 0o120_000)
        {
            return Err(unsafe_path("archive contains a symbolic link entry"));
        }
        if !matches!(
            entry.compression(),
            zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated
        ) {
            return Err(corrupted("archive uses an unsupported compression method"));
        }
        let relative = validate_portable_relative(&name)?;
        if relative.components().count() == 0 {
            return Err(unsafe_path("archive entry path is empty"));
        }
        let declared = entry.size();
        if declared > EXPORT_MAX_FILE_BYTES {
            return Err(corrupted("archive entry is oversized"));
        }
        declared_total = declared_total
            .checked_add(declared)
            .ok_or_else(|| corrupted("archive size overflow"))?;
        if declared_total > EXPORT_MAX_TOTAL_BYTES {
            return Err(corrupted("archive expands beyond the supported total size"));
        }
        let capacity = usize::try_from(declared).unwrap_or(0).min(64 * 1024);
        let mut content = Vec::with_capacity(capacity);
        entry
            .by_ref()
            .take(EXPORT_MAX_FILE_BYTES + 1)
            .read_to_end(&mut content)
            .map_err(|_| corrupted("archive entry cannot be decompressed"))?;
        if content.len() as u64 != declared {
            return Err(corrupted(
                "archive entry size does not match its ZIP header",
            ));
        }
        if name == EXPORT_INDEX_FILE {
            index_bytes = Some(content);
        } else {
            payload.insert(name, content);
        }
    }
    let index = ExportIndex::from_bytes(
        &index_bytes.ok_or_else(|| corrupted("archive has no Trvaru export index"))?,
    )?;
    let expected = index
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect::<BTreeSet<_>>();
    let actual = payload.keys().map(String::as_str).collect::<BTreeSet<_>>();
    if expected != actual {
        return Err(corrupted(
            "archive entries do not match the Trvaru export index",
        ));
    }
    for file in &index.files {
        let content = payload
            .get(&file.path)
            .ok_or_else(|| corrupted("archive entry is missing"))?;
        if content.len() as u64 != file.size || digest_hex(content) != file.sha256 {
            return Err(corrupted("archive entry failed integrity verification"));
        }
    }
    Ok((index, payload))
}

#[cfg(test)]
mod tests {
    use super::{
        ExportFileEntry, ExportIndex, ExportMode, decode_archive, digest_hex, encode_archive,
    };

    fn index(files: Vec<ExportFileEntry>) -> ExportIndex {
        ExportIndex::new(
            ExportMode::Encrypted,
            "ws_01234567-89ab-4cde-8f01-23456789abcd".into(),
            "2026-12-14T10:00:00.000Z".into(),
            files,
        )
        .expect("index")
    }

    #[test]
    fn archive_round_trips_and_verifies_hashes() {
        let payload = b"{\"version\":1}\n".to_vec();
        let files = vec![ExportFileEntry {
            path: "manifest.json".into(),
            size: payload.len() as u64,
            sha256: digest_hex(&payload),
        }];
        let index = index(files);
        let archive =
            encode_archive(&index, &[("manifest.json".into(), payload.clone())]).expect("encode");
        let (decoded, entries) = decode_archive(&archive).expect("decode");
        assert_eq!(decoded, index);
        assert_eq!(entries.get("manifest.json"), Some(&payload));
    }

    #[test]
    fn tampered_payload_is_rejected() {
        let payload = b"original".to_vec();
        let index = index(vec![ExportFileEntry {
            path: "manifest.json".into(),
            size: payload.len() as u64,
            sha256: digest_hex(&payload),
        }]);
        let archive = encode_archive(&index, &[("manifest.json".into(), b"tampered".to_vec())])
            .expect("encode");
        assert!(decode_archive(&archive).is_err());
    }

    #[test]
    fn path_traversal_entry_is_rejected() {
        let payload = b"x".to_vec();
        let index = index(vec![ExportFileEntry {
            path: "manifest.json".into(),
            size: 1,
            sha256: digest_hex(&payload),
        }]);
        let mut archive =
            encode_archive(&index, &[("manifest.json".into(), payload)]).expect("encode");
        // Corrupt the entry name in the local header and central directory.
        let needle = b"manifest.json";
        let replacement = b"../escape.txt";
        let mut replaced = 0;
        let mut position = 0;
        while position + needle.len() <= archive.len() {
            if &archive[position..position + needle.len()] == needle {
                archive[position..position + replacement.len()].copy_from_slice(replacement);
                replaced += 1;
                position += needle.len();
            } else {
                position += 1;
            }
        }
        assert!(replaced >= 1);
        assert!(decode_archive(&archive).is_err());
    }

    #[test]
    fn unlisted_extra_entry_is_rejected() {
        use std::io::Write as _;

        let payload = b"x".to_vec();
        let index = index(vec![ExportFileEntry {
            path: "manifest.json".into(),
            size: 1,
            sha256: digest_hex(&payload),
        }]);
        // Build the hostile archive directly: the encoder refuses to produce
        // an index/payload mismatch, and the decoder must still reject one
        // that arrived from an untrusted source.
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer
            .start_file(super::EXPORT_INDEX_FILE, options)
            .expect("index entry");
        writer.write_all(&index.to_bytes()).expect("index bytes");
        writer
            .start_file("manifest.json", options)
            .expect("manifest entry");
        writer.write_all(&payload).expect("manifest bytes");
        writer
            .start_file("extra.json", options)
            .expect("extra entry");
        writer.write_all(b"{}").expect("extra bytes");
        let archive = writer.finish().expect("finish").into_inner();
        assert!(decode_archive(&archive).is_err());
    }
}
