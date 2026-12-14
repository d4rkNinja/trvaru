//! Typed workspace failures with a stable interface category vocabulary.
//!
//! Messages are operator-safe and never contain passphrases, key material,
//! decrypted payloads, or archive contents.

/// Stable workspace failure classification. The categories are deliberately
/// distinct because "no key", "wrong key", "locked key", and "corrupt
/// workspace" require different user actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum WorkspaceFailure {
    /// Request shape or user input failed validation.
    Validation,
    /// A referenced workspace object does not exist.
    NotFound,
    /// The workspace has no discoverable owner key.
    MissingOwnerKey,
    /// A key exists but does not belong to this workspace.
    IncorrectOwnerKey,
    /// The owner key exists but needs its passphrase (or is otherwise locked).
    LockedOwnerKey,
    /// Workspace or encrypted record integrity failed.
    Corrupted,
    /// The workspace storage format is newer than this build.
    UnsupportedVersion,
    /// The workspace exists but cannot be read safely right now.
    Inaccessible,
    /// An exclusive operation conflicts with another workspace or process.
    Conflict,
    /// A path, archive entry, or filesystem object is unsafe.
    Unsafe,
    /// Authenticated decryption failed.
    Authentication,
    /// A storage backend operation failed.
    Storage,
    /// The operation is not supported for this workspace shape.
    Unsupported,
    /// Unexpected internal failure.
    Internal,
}

impl WorkspaceFailure {
    /// Stable kebab-case category used by every interface.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Validation => "validation",
            Self::NotFound => "not-found",
            Self::MissingOwnerKey => "missing-owner-key",
            Self::IncorrectOwnerKey => "incorrect-owner-key",
            Self::LockedOwnerKey => "locked-owner-key",
            Self::Corrupted => "corrupted",
            Self::UnsupportedVersion => "unsupported-version",
            Self::Inaccessible => "inaccessible",
            Self::Conflict => "conflict",
            Self::Unsafe => "unsafe",
            Self::Authentication => "authentication",
            Self::Storage => "storage",
            Self::Unsupported => "unsupported",
            Self::Internal => "internal",
        }
    }
}

/// Secret-free workspace failure.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub(crate) struct WorkspaceError {
    kind: WorkspaceFailure,
    message: String,
}

impl WorkspaceError {
    /// Builds a failure with a stable category and sanitized detail.
    pub(crate) fn new(kind: WorkspaceFailure, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// Stable failure classification.
    pub(crate) fn kind(&self) -> WorkspaceFailure {
        self.kind
    }

    /// Operator-safe detail.
    pub(crate) fn message(&self) -> &str {
        &self.message
    }
}

pub(crate) fn validation(message: impl Into<String>) -> WorkspaceError {
    WorkspaceError::new(WorkspaceFailure::Validation, message)
}

pub(crate) fn unsafe_path(message: impl Into<String>) -> WorkspaceError {
    WorkspaceError::new(WorkspaceFailure::Unsafe, message)
}

pub(crate) fn corrupted(message: impl Into<String>) -> WorkspaceError {
    WorkspaceError::new(WorkspaceFailure::Corrupted, message)
}

pub(crate) fn inaccessible(message: impl Into<String>) -> WorkspaceError {
    WorkspaceError::new(WorkspaceFailure::Inaccessible, message)
}

pub(crate) fn unsupported(message: impl Into<String>) -> WorkspaceError {
    WorkspaceError::new(WorkspaceFailure::Unsupported, message)
}

pub(crate) fn storage(message: impl Into<String>) -> WorkspaceError {
    WorkspaceError::new(WorkspaceFailure::Storage, message)
}
