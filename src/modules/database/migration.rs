//! Cross-provider encrypted storage migration.
//!
//! Moves the SAME encrypted database (same ids, revisions, and ciphertext
//! envelopes — nothing is re-encrypted) from the storage routed by one
//! existing profile to a new storage destination supplied per-operation. The
//! profile's key file, anchor, recovery kit, and database identity binding are
//! untouched; only the profile's non-secret storage routing switches after the
//! destination copy is verified and the source is proven unchanged.
//!
//! Ordering invariants (see the phase handoff that specified this service):
//! the run holds the profile's revision-transition lock for the whole
//! migration; the source is fully authenticated (every vault envelope plus
//! the local revision anchor) before anything is written; the destination is
//! classified `Empty`, `Identical` (retry after interruption — import is
//! skipped) or `Conflicting` (abort, never overwrite); a create-only
//! encrypted backup of the source is written and verified before the import;
//! `Ambiguous` import outcomes are resolved by reading the destination back,
//! never retried blindly; the source is re-read after the destination
//! verifies and a changed source aborts without switching routing; and only
//! then is the profile routing atomically re-pointed. Cancellation is
//! checked between stages, never inside the atomic import or the routing
//! switch.

use std::sync::Arc;

use crate::core::types::time::Clock;
use crate::modules::database::anchor::{observed_anchor_metadata, verify_current_anchor_exact};
use crate::modules::database::documents::{
    DatabaseDocument, FileContainer, VaultDocument, container_from_bytes, container_to_bytes,
    database_document_to_json, vault_document_to_json,
};
use crate::modules::database::factory::{verify_and_open_vault, verify_catalog, verify_owner_slot};
use crate::modules::database::keyfile::{KEYFILE_MAX_BYTES, open_key_file_rich};
use crate::modules::database::store::{
    DatabaseStoreFactoryPort, DatabaseStorePort, ProbeState, StoreError,
};
use crate::modules::onboarding::service::{CancellationToken, ProgressEvent, ProgressSink};
use crate::modules::profile::access::{read_registry, registry_path, resolve_profile};
use crate::modules::profile::registry::{ProfileEntry, ProfileStorage};
use crate::modules::profile::{ProfileError, ProfileService, ProfileStorageInput};
use crate::security::crypto::{CryptoPrimitives, KEY_BYTES};
use crate::security::protection::{
    LockPort, PathOccupant, ProtectedFileSystemPort, ProtectionErrorKind,
};
use crate::security::secrets::SecretString;
use crate::shared::paths::ProtectedPathBuf;
use zeroize::Zeroizing;

/// Bounded read-back limit for the migration backup artifact. Backups carry
/// the same canonical container bytes the file backend accepts, so the
/// container bound applies.
const BACKUP_READ_LIMIT_BYTES: u64 = crate::modules::database::documents::CONTAINER_MAX_BYTES;

/// Migration progress stage names, in run order. Preview executes only the
/// authenticate/classify stages.
const MIGRATION_STAGES: [&str; 8] = [
    "acquire-transition-lock",
    "authenticate-source",
    "classify-destination",
    "write-verified-backup",
    "import-snapshot",
    "verify-destination",
    "recheck-source",
    "switch-routing",
];

/// Stable migration failure classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MigrationErrorCategory {
    Validation,
    Missing,
    Authentication,
    AnchorMismatch,
    /// Conflicting destination contents, or transition/registry contention.
    Conflict,
    Cancelled,
    /// Import outcome could not be proven; the destination may hold the
    /// snapshot. Inspecting the destination is required before retrying.
    Ambiguous,
    Unsafe,
    Connection,
    Unsupported,
    /// The source changed after authentication; the migration aborted
    /// without switching routing. The destination holds a stale copy.
    SourceChanged,
    Internal,
}

/// Typed migration failure with secret-free detail.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub(crate) struct StorageMigrationError {
    pub(crate) category: MigrationErrorCategory,
    pub(crate) message: String,
}

impl StorageMigrationError {
    fn new(category: MigrationErrorCategory, message: impl Into<String>) -> Self {
        Self {
            category,
            message: message.into(),
        }
    }
}

fn validation(message: impl Into<String>) -> StorageMigrationError {
    StorageMigrationError::new(MigrationErrorCategory::Validation, message)
}

fn store_error(error: StoreError, mutation: bool) -> StorageMigrationError {
    let category = match error {
        StoreError::Conflict => MigrationErrorCategory::Conflict,
        StoreError::Invalid => MigrationErrorCategory::Unsafe,
        StoreError::Unsupported => MigrationErrorCategory::Unsupported,
        StoreError::Connection => MigrationErrorCategory::Connection,
        StoreError::Authentication => MigrationErrorCategory::Authentication,
        StoreError::Ambiguous => MigrationErrorCategory::Ambiguous,
        StoreError::Operation => MigrationErrorCategory::Internal,
    };
    let context = if mutation {
        "storage write"
    } else {
        "storage read"
    };
    StorageMigrationError::new(category, format!("{context} failed ({error})"))
}

/// Observed state of the destination namespace for this database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DestinationState {
    /// The destination holds no record routed to this database and can accept
    /// the snapshot.
    Empty,
    /// The destination already holds this exact snapshot (an interrupted
    /// earlier run committed the import). Import is skipped; verification and
    /// the routing switch still run.
    Identical,
    /// The destination holds records routed to this database that differ
    /// from the source, or an occupied file destination. Migration never
    /// overwrites or deletes destination content.
    Conflicting,
}

impl DestinationState {
    /// Stable machine-readable label for JSON output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Identical => "identical",
            Self::Conflicting => "conflicting",
        }
    }
}

/// Non-secret migration request shared by every interface. The passphrase
/// and any connection URLs are operation-scoped secrets and are never
/// persisted.
pub(crate) struct StorageMigrationRequest {
    /// Existing profile whose routed storage is the migration source.
    pub profile_id: String,
    /// Non-secret destination routing (file or remote datastore).
    pub destination: ProfileStorageInput,
    /// Key-file passphrase, required to authenticate the source snapshot.
    pub passphrase: SecretString,
    /// Per-operation connection URL for a remote source profile.
    pub source_database_url: Option<SecretString>,
    /// Per-operation connection URL for a remote destination.
    pub destination_database_url: Option<SecretString>,
    /// Create-only destination for the verified encrypted backup artifact.
    pub backup_path: String,
    /// Optional config directory override (tests and non-default installs).
    pub config_dir: Option<String>,
    /// `run` refuses to mutate anything unless explicitly confirmed.
    pub confirmed: bool,
}

impl std::fmt::Debug for StorageMigrationRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("StorageMigrationRequest(<redacted>)")
    }
}

/// Secret-free preview of a planned migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StorageMigrationPreview {
    pub profile_id: String,
    pub database_id: String,
    pub database_revision: u64,
    pub vault_count: usize,
    /// Total canonical encrypted bytes of the snapshot (database plus all
    /// vault envelopes).
    pub encrypted_bytes: u64,
    pub vault_revisions: Vec<u64>,
    pub destination_state: DestinationState,
    /// Non-secret description of the destination store for the typed probe
    /// (remote provider + schema/namespace or file path).
    pub destination_summary: String,
    /// Current storage routing the profile will switch away from.
    pub previous_routing: ProfileStorage,
    /// Destination routing the profile will switch to.
    pub destination_routing: ProfileStorage,
    /// Provider/probe detail observed while classifying the destination.
    pub destination_detail: String,
}

/// Secret-free migration receipt. `previous_routing` plus `backup_path` are
/// the rollback handles: rollback is running a migration back to the
/// previous routing (the old source still holds an identical or stale copy,
/// which the destination classification handles fail-closed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StorageMigrationReceipt {
    pub profile_id: String,
    pub database_id: String,
    pub database_revision: u64,
    pub vault_count: usize,
    pub encrypted_bytes: u64,
    /// Whether the import ran (`Empty` destination) or was skipped because
    /// an interrupted earlier run had already committed it (`Identical`).
    pub imported: bool,
    pub previous_routing: ProfileStorage,
    pub new_routing: ProfileStorage,
    pub backup_path: String,
    pub backup_bytes: u64,
    pub backup_readback_verified: bool,
}

/// One fully authenticated source snapshot: verified documents plus the
/// derived database root needed to re-verify the destination copy. Secret
/// material is zeroized on drop and never leaves the service.
struct AuthenticatedSource {
    database: DatabaseDocument,
    vaults: Vec<VaultDocument>,
    database_root: Zeroizing<[u8; KEY_BYTES]>,
    encrypted_bytes: u64,
}

/// Shared cross-provider storage migration service. One `preview` and one
/// `run`; interfaces adapt confirmation, progress, and secret input.
pub(crate) struct StorageMigrationService {
    crypto: Arc<dyn CryptoPrimitives>,
    fs: Arc<dyn ProtectedFileSystemPort>,
    locking: Arc<dyn LockPort>,
    stores: Arc<dyn DatabaseStoreFactoryPort>,
    profiles: Arc<ProfileService>,
    #[allow(dead_code)]
    // Injected for parity with sibling services; reserved for receipt metadata.
    clock: Arc<dyn Clock>,
}

impl StorageMigrationService {
    /// Constructs the service from explicitly composed inward ports and the
    /// shared profile service (the routing switch reuses its atomic registry
    /// mutation; no registry logic is duplicated here).
    pub(crate) fn new(
        crypto: Arc<dyn CryptoPrimitives>,
        fs: Arc<dyn ProtectedFileSystemPort>,
        locking: Arc<dyn LockPort>,
        stores: Arc<dyn DatabaseStoreFactoryPort>,
        profiles: Arc<ProfileService>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            crypto,
            fs,
            locking,
            stores,
            profiles,
            clock,
        }
    }

    fn resolve_source_profile(
        &self,
        config_dir: Option<&str>,
        profile_id: &str,
    ) -> Result<ProfileEntry, StorageMigrationError> {
        let path = registry_path(config_dir)
            .map_err(|_| validation("profile configuration path is invalid"))?;
        let registry = read_registry(self.fs.as_ref(), &path).map_err(|error| {
            if matches!(
                error,
                crate::modules::profile::access::ProfileAccessError::Busy
            ) {
                StorageMigrationError::new(
                    MigrationErrorCategory::Conflict,
                    "profile registry is temporarily unavailable due to contention",
                )
            } else {
                StorageMigrationError::new(
                    MigrationErrorCategory::Unsafe,
                    "profile registry is malformed or unsafe",
                )
            }
        })?;
        resolve_profile(&registry, Some(profile_id))
            .map_err(|error| match error {
                crate::modules::profile::access::ProfileAccessError::MissingProfile => {
                    StorageMigrationError::new(
                        MigrationErrorCategory::Missing,
                        "source profile does not exist",
                    )
                }
                _ => StorageMigrationError::new(
                    MigrationErrorCategory::Unsafe,
                    "profile routing is invalid",
                ),
            })
            .cloned()
    }

    /// Opens the source or destination store for one operation. Remote
    /// stores require the per-operation URL for that side; the URL is used
    /// in memory only.
    fn open_store<'a>(
        &'a self,
        storage: &ProfileStorage,
        database_url: Option<&SecretString>,
        allow_insecure_transport: bool,
        role: &str,
    ) -> Result<Box<dyn DatabaseStorePort + 'a>, StorageMigrationError> {
        match storage {
            ProfileStorage::File { data_file } => {
                let path = ProtectedPathBuf::new(data_file)
                    .map_err(|_| validation(format!("{role} database file path is invalid")))?;
                Ok(self.stores.file_store(self.fs.as_ref(), path))
            }
            ProfileStorage::Remote(target) => {
                let url = database_url.ok_or_else(|| {
                    validation(format!(
                        "{role} {} storage requires a per-operation connection URL",
                        target.provider_label()
                    ))
                })?;
                self.stores
                    .remote_store(target, url.expose_secret(), allow_insecure_transport)
                    .map_err(|error| store_error(error, false))
            }
        }
    }

    /// Validates that the destination differs from the source and returns
    /// the destination as it will be persisted. Equal remote routing alone
    /// does not prove the same storage — two servers can share the schema
    /// or database/collection names — so a remote destination is refused
    /// only when its URL is byte-equal to the source URL. File routing is
    /// the path itself: equal file routing is always the same destination.
    fn destination_storage(
        source: &ProfileEntry,
        destination: &ProfileStorageInput,
        source_url: Option<&SecretString>,
        destination_url: Option<&SecretString>,
    ) -> Result<ProfileStorage, StorageMigrationError> {
        if let ProfileStorageInput::Remote { target, .. } = destination {
            crate::modules::database::store::validate_remote_target(target)
                .map_err(|_| validation("destination remote routing is invalid"))?;
        }
        let destination_storage = match destination {
            ProfileStorageInput::File { data_file } => {
                if data_file.trim().is_empty() {
                    return Err(validation("destination data file path is empty"));
                }
                ProtectedPathBuf::new(data_file)
                    .map_err(|_| validation("destination data file path is invalid"))?;
                ProfileStorage::File {
                    data_file: data_file.clone(),
                }
            }
            ProfileStorageInput::Remote { target, .. } => ProfileStorage::Remote(target.clone()),
        };
        if destination_storage == source.storage {
            let same_place = match (&destination_storage, &source.storage) {
                (ProfileStorage::Remote(_), ProfileStorage::Remote(_)) => matches!(
                    (destination_url, source_url),
                    (Some(destination), Some(source))
                        if destination.expose_secret() == source.expose_secret()
                ),
                _ => true,
            };
            if same_place {
                return Err(validation(
                    "destination storage is identical to the profile's current routing; migration requires a different destination",
                ));
            }
        }
        Ok(destination_storage)
    }

    /// Acquires the same local transition lock profile mutations use,
    /// held for the whole migration run.
    fn acquire_transition_lock(
        &self,
        profile: &ProfileEntry,
    ) -> Result<Box<dyn crate::security::protection::LockGuard>, StorageMigrationError> {
        let path_text = match &profile.storage {
            ProfileStorage::File { data_file } => format!("{data_file}.transition.lock"),
            ProfileStorage::Remote(_) => {
                format!("{}.database-anchor.transition.lock", profile.key_file)
            }
        };
        let path = ProtectedPathBuf::new(path_text)
            .map_err(|_| validation("transition lock path is invalid"))?;
        let metadata = format!(
            "{{\"ownerPid\":{},\"purpose\":\"database-revision-transition\"}}\n",
            std::process::id()
        );
        self.locking
            .try_acquire(&path, metadata.as_bytes())
            .map_err(|error| match error.kind() {
                ProtectionErrorKind::Busy | ProtectionErrorKind::Exists => {
                    StorageMigrationError::new(
                        MigrationErrorCategory::Conflict,
                        "a vault mutation or another migration is in progress for this database",
                    )
                }
                _ => StorageMigrationError::new(
                    MigrationErrorCategory::Unsafe,
                    "transition lock could not be acquired safely",
                ),
            })
    }

    /// Fully authenticates the source snapshot: opens the owner/local-share
    /// key with the passphrase, proves the database root through the owner
    /// slot, authenticates every vault envelope, and verifies the local
    /// revision anchor exactly (rollback/fork detection). Returns the
    /// verified snapshot; nothing is written or repaired.
    #[allow(clippy::too_many_lines)] // Ordered fail-closed authentication stages stay explicit together.
    fn authenticate_source(
        &self,
        profile: &ProfileEntry,
        store: &mut Box<dyn DatabaseStorePort + '_>,
        passphrase: &SecretString,
    ) -> Result<AuthenticatedSource, StorageMigrationError> {
        let key_path = ProtectedPathBuf::new(&profile.key_file)
            .map_err(|_| validation("profile key file path is invalid"))?;
        if matches!(self.fs.inspect_path(&key_path), Ok(PathOccupant::Vacant)) {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::Missing,
                "profile key file is absent",
            ));
        }
        let key_bytes = self
            .fs
            .read_owner_only_file(&key_path, KEYFILE_MAX_BYTES)
            .map_err(|_| {
                StorageMigrationError::new(
                    MigrationErrorCategory::Unsafe,
                    "profile key file is unreadable or unsafe",
                )
            })?;
        let opened_key = open_key_file_rich(
            self.crypto.as_ref(),
            &key_bytes,
            passphrase.expose_secret().as_bytes(),
        )
        .map_err(|_| {
            StorageMigrationError::new(
                MigrationErrorCategory::Authentication,
                "key file could not be opened with the supplied passphrase",
            )
        })?;
        if opened_key.database_id
            != profile
                .database_id
                .clone()
                .unwrap_or_else(|| opened_key.database_id.clone())
        {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::Authentication,
                "key file is not bound to this profile's database",
            ));
        }
        let Some((database, vaults)) = store
            .read_database_with_vaults(&opened_key.database_id)
            .map_err(|error| store_error(error, false))?
        else {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::Missing,
                "the profile's database is absent from its routed storage",
            ));
        };
        if database.key_slot.id != opened_key.key_slot_id {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::Authentication,
                "database key slot does not match the profile key file",
            ));
        }
        let root = verify_owner_slot(
            self.crypto.as_ref(),
            &database,
            opened_key.portable_key.expose_secret(),
        )
        .map_err(|_| {
            StorageMigrationError::new(
                MigrationErrorCategory::Authentication,
                "database owner slot could not be authenticated",
            )
        })?;
        if root.len() != KEY_BYTES {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::Authentication,
                "database root has an unexpected length",
            ));
        }
        let mut database_root = [0u8; KEY_BYTES];
        database_root.copy_from_slice(root.expose_secret());
        let database_root = Zeroizing::new(database_root);

        // Authenticate every vault envelope, not only a selected one: the
        // migration copies all of them verbatim, so a tampered vault must
        // abort the run rather than propagate corruption.
        for vault in &vaults {
            verify_catalog(self.crypto.as_ref(), &database, vault, &database_root).map_err(
                |_| {
                    StorageMigrationError::new(
                        MigrationErrorCategory::Authentication,
                        format!("vault {} failed catalog authentication", vault.id),
                    )
                },
            )?;
            verify_and_open_vault(self.crypto.as_ref(), &database, vault, &database_root).map_err(
                |_| {
                    StorageMigrationError::new(
                        MigrationErrorCategory::Authentication,
                        format!("vault {} failed envelope authentication", vault.id),
                    )
                },
            )?;
        }

        // Exact local revision-anchor verification: the anchor must
        // authenticate and describe precisely this snapshot, so a rollback
        // or fork on the source fails closed before any copy is made.
        let observed = observed_anchor_metadata(&database, &vaults).map_err(|_| {
            StorageMigrationError::new(
                MigrationErrorCategory::Unsafe,
                "observed anchor metadata is malformed",
            )
        })?;
        verify_current_anchor_exact(
            self.crypto.as_ref(),
            self.fs.as_ref(),
            &profile.key_file,
            &database_root,
            &observed,
        )
        .map_err(|_| {
            StorageMigrationError::new(
                MigrationErrorCategory::AnchorMismatch,
                "local revision anchor rejected the observed source state (rollback or fork)",
            )
        })?;

        let encrypted_bytes = snapshot_bytes(&database, &vaults);
        Ok(AuthenticatedSource {
            database,
            vaults,
            database_root,
            encrypted_bytes,
        })
    }

    /// Reads whatever the destination currently holds for this database id
    /// and classifies it against the authenticated source snapshot. Remote
    /// destinations are probed first (reachability, transactions,
    /// privileges, schema version); a failed probe aborts before any read.
    fn classify_destination(
        &self,
        destination: &ProfileStorage,
        destination_url: Option<&SecretString>,
        allow_insecure_transport: bool,
        source: &AuthenticatedSource,
    ) -> Result<(DestinationState, String), StorageMigrationError> {
        if let ProfileStorage::Remote(target) = destination {
            let url = destination_url.ok_or_else(|| {
                validation(format!(
                    "destination {} storage requires a per-operation connection URL",
                    target.provider_label()
                ))
            })?;
            let probe =
                self.stores
                    .probe_remote(target, url.expose_secret(), allow_insecure_transport);
            if !probe.ok {
                return Err(StorageMigrationError::new(
                    match probe.state {
                        ProbeState::NotAuthorized => MigrationErrorCategory::Authentication,
                        ProbeState::PermissionDenied => MigrationErrorCategory::Unsupported,
                        ProbeState::Invalid => MigrationErrorCategory::Validation,
                        _ => MigrationErrorCategory::Connection,
                    },
                    format!(
                        "destination probe failed ({}): {}",
                        probe.state.as_str(),
                        probe.detail
                    ),
                ));
            }
            if !probe.transaction_capable {
                return Err(StorageMigrationError::new(
                    MigrationErrorCategory::Unsupported,
                    format!(
                        "destination is reachable but cannot perform the required atomic transaction: {}",
                        probe.detail
                    ),
                ));
            }
        }
        let mut store = self.open_store(
            destination,
            destination_url,
            allow_insecure_transport,
            "destination",
        )?;
        let observed = store
            .read_database_with_vaults(&source.database.id)
            .map_err(|error| store_error(error, false))?;
        let state = match observed {
            None => {
                // A remote namespace may still hold stray vault rows routed
                // to this database id. A file destination has no such
                // distinction, but an occupied path that does not hold this
                // database is still conflicting: file import is create-only
                // on the whole container and can never merge.
                match destination {
                    ProfileStorage::Remote(_) => {
                        if store
                            .list_vaults(&source.database.id)
                            .map_err(|error| store_error(error, false))?
                            .is_empty()
                        {
                            DestinationState::Empty
                        } else {
                            DestinationState::Conflicting
                        }
                    }
                    ProfileStorage::File { data_file } => {
                        let path = ProtectedPathBuf::new(data_file)
                            .map_err(|_| validation("destination database file path is invalid"))?;
                        match self.fs.inspect_path(&path).map_err(|_| {
                            StorageMigrationError::new(
                                MigrationErrorCategory::Unsafe,
                                "destination database file could not be inspected safely",
                            )
                        })? {
                            PathOccupant::Vacant => DestinationState::Empty,
                            _ => DestinationState::Conflicting,
                        }
                    }
                }
            }
            Some((database, mut vaults)) => {
                let mut source_vaults = source.vaults.clone();
                vaults.sort_by(|left, right| left.id.cmp(&right.id));
                source_vaults.sort_by(|left, right| left.id.cmp(&right.id));
                if database == source.database && vaults == source_vaults {
                    DestinationState::Identical
                } else {
                    DestinationState::Conflicting
                }
            }
        };
        let detail = match state {
            DestinationState::Empty => {
                "destination is empty for this database and can accept the snapshot".to_owned()
            }
            DestinationState::Identical => {
                "destination already holds this exact snapshot (interrupted earlier run); import will be skipped and verification continues".to_owned()
            }
            DestinationState::Conflicting => {
                "destination already holds different records for this database; migration never overwrites or deletes destination content".to_owned()
            }
        };
        Ok((state, detail))
    }

    /// Writes the create-only encrypted backup of the authenticated source
    /// snapshot and verifies it reads back byte-identically. On verification
    /// failure the artifact is removed best-effort; the write itself never
    /// overwrites.
    fn write_verified_backup(
        &self,
        source: &AuthenticatedSource,
        destination: &str,
    ) -> Result<u64, StorageMigrationError> {
        let container = FileContainer {
            database: source.database.clone(),
            vaults: source.vaults.clone(),
        };
        let bytes = container_to_bytes(&container);
        let path = ProtectedPathBuf::new(destination).map_err(|_| {
            validation("backup destination must be a non-empty path without control characters")
        })?;
        self.fs.validate_new_file_destination(&path).map_err(|_| {
            validation("backup destination is not a safe protected-file destination")
        })?;
        self.fs
            .create_owner_only_file(&path, bytes.as_bytes())
            .map_err(|error| match error.kind() {
                ProtectionErrorKind::Exists => validation("backup destination already exists"),
                _ => StorageMigrationError::new(
                    MigrationErrorCategory::Unsafe,
                    "backup could not be written safely",
                ),
            })?;
        let verification = (|| -> Result<(), StorageMigrationError> {
            let readback = self
                .fs
                .read_owner_only_file(&path, BACKUP_READ_LIMIT_BYTES)
                .map_err(|_| {
                    StorageMigrationError::new(
                        MigrationErrorCategory::Unsafe,
                        "backup readback failed",
                    )
                })?;
            if readback != bytes.as_bytes() {
                return Err(StorageMigrationError::new(
                    MigrationErrorCategory::Unsafe,
                    "backup readback differs from the written bytes",
                ));
            }
            let parsed = container_from_bytes(&readback).ok_or_else(|| {
                StorageMigrationError::new(
                    MigrationErrorCategory::Unsafe,
                    "backup readback is not a valid encrypted container",
                )
            })?;
            if parsed.database != source.database || {
                let mut parsed_vaults = parsed.vaults;
                let mut source_vaults = source.vaults.clone();
                parsed_vaults.sort_by(|l, r| l.id.cmp(&r.id));
                source_vaults.sort_by(|l, r| l.id.cmp(&r.id));
                parsed_vaults != source_vaults
            } {
                return Err(StorageMigrationError::new(
                    MigrationErrorCategory::Unsafe,
                    "backup readback does not match the authenticated snapshot",
                ));
            }
            Ok(())
        })();
        if let Err(error) = verification {
            let _cleanup = self.fs.delete_regular_file(&path);
            return Err(error);
        }
        Ok(bytes.len() as u64)
    }

    /// Re-reads the destination and requires every document to equal the
    /// authenticated source snapshot, then re-authenticates every envelope
    /// under the passphrase-derived root. This is the cryptographic proof
    /// that the destination copy is intact and decryptable — the routing
    /// switch never happens on storage-shape checks alone.
    fn verify_destination(
        &self,
        store: &mut Box<dyn DatabaseStorePort + '_>,
        source: &AuthenticatedSource,
    ) -> Result<(), StorageMigrationError> {
        let Some((database, mut vaults)) = store
            .read_database_with_vaults(&source.database.id)
            .map_err(|error| store_error(error, false))?
        else {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::Ambiguous,
                "destination does not hold the imported database after import",
            ));
        };
        let mut source_vaults = source.vaults.clone();
        vaults.sort_by(|l, r| l.id.cmp(&r.id));
        source_vaults.sort_by(|l, r| l.id.cmp(&r.id));
        if database != source.database || vaults != source_vaults {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::Ambiguous,
                "destination contents differ from the authenticated source snapshot",
            ));
        }
        if database.key_slot.id != source.database.key_slot.id {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::Ambiguous,
                "destination key slot differs from the source",
            ));
        }
        for vault in &vaults {
            verify_catalog(
                self.crypto.as_ref(),
                &database,
                vault,
                &source.database_root,
            )
            .map_err(|_| {
                StorageMigrationError::new(
                    MigrationErrorCategory::Ambiguous,
                    "destination vault failed catalog authentication",
                )
            })?;
            verify_and_open_vault(
                self.crypto.as_ref(),
                &database,
                vault,
                &source.database_root,
            )
            .map_err(|_| {
                StorageMigrationError::new(
                    MigrationErrorCategory::Ambiguous,
                    "destination vault failed envelope authentication",
                )
            })?;
        }
        Ok(())
    }

    /// Re-reads the source and requires the snapshot to be unchanged since
    /// authentication. A changed source aborts WITHOUT switching routing;
    /// the destination may hold a stale copy and the error tells the
    /// operator exactly that (the stale copy is never deleted by this
    /// service).
    fn recheck_source(
        store: &mut Box<dyn DatabaseStorePort + '_>,
        source: &AuthenticatedSource,
    ) -> Result<(), StorageMigrationError> {
        let Some((database, mut vaults)) = store
            .read_database_with_vaults(&source.database.id)
            .map_err(|error| store_error(error, false))?
        else {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::SourceChanged,
                "the source database disappeared during migration",
            ));
        };
        let mut source_vaults = source.vaults.clone();
        vaults.sort_by(|l, r| l.id.cmp(&r.id));
        source_vaults.sort_by(|l, r| l.id.cmp(&r.id));
        if database != source.database || vaults != source_vaults {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::SourceChanged,
                "the source changed during migration; routing was NOT switched. \
                 The destination holds a stale copy of the pre-change snapshot — \
                 keep or discard it deliberately, then re-run the migration \
                 (re-running into that destination reports 'conflicting').",
            ));
        }
        Ok(())
    }

    /// Previews the migration without any mutation: authenticates the source
    /// and classifies the destination, returning non-secret counts and the
    /// routing that a confirmed `run` would switch between.
    pub(crate) fn preview(
        &self,
        request: &StorageMigrationRequest,
    ) -> Result<StorageMigrationPreview, StorageMigrationError> {
        let profile =
            self.resolve_source_profile(request.config_dir.as_deref(), &request.profile_id)?;
        let destination = Self::destination_storage(
            &profile,
            &request.destination,
            request.source_database_url.as_ref(),
            request.destination_database_url.as_ref(),
        )?;
        let allow_insecure = match &request.destination {
            ProfileStorageInput::Remote {
                allow_insecure_transport,
                ..
            } => *allow_insecure_transport,
            ProfileStorageInput::File { .. } => false,
        };
        let mut store = self.open_source_store(&profile, request)?;
        let source = self.authenticate_source(&profile, &mut store, &request.passphrase)?;
        let (destination_state, destination_detail) = self.classify_destination(
            &destination,
            request.destination_database_url.as_ref(),
            allow_insecure,
            &source,
        )?;
        let mut vault_revisions: Vec<u64> =
            source.vaults.iter().map(|vault| vault.revision).collect();
        vault_revisions.sort_unstable();
        Ok(StorageMigrationPreview {
            profile_id: profile.id,
            database_id: source.database.id,
            database_revision: source.database.revision,
            vault_count: source.vaults.len(),
            encrypted_bytes: source.encrypted_bytes,
            vault_revisions,
            destination_state,
            destination_summary: match &destination {
                ProfileStorage::File { data_file } => format!("file:{data_file}"),
                ProfileStorage::Remote(target) => target.summary_location(),
            },
            previous_routing: profile.storage.clone(),
            destination_routing: destination,
            destination_detail,
        })
    }

    fn open_source_store<'a>(
        &'a self,
        profile: &ProfileEntry,
        request: &StorageMigrationRequest,
    ) -> Result<Box<dyn DatabaseStorePort + 'a>, StorageMigrationError> {
        self.open_store(
            &profile.storage,
            request.source_database_url.as_ref(),
            false,
            "source",
        )
    }

    /// Runs the migration. Requires `request.confirmed`; stages emit
    /// progress and cancellation is checked between stages only — never
    /// inside the atomic import or the routing switch.
    #[allow(clippy::too_many_lines)] // Ordered migration stages stay explicit together per the fail-closed design.
    pub(crate) fn run(
        &self,
        request: &StorageMigrationRequest,
        cancellation: &dyn CancellationToken,
        progress: Option<&mut ProgressSink>,
    ) -> Result<StorageMigrationReceipt, StorageMigrationError> {
        if !request.confirmed {
            return Err(validation(
                "storage migration requires explicit confirmation",
            ));
        }
        let mut sequence = 0u32;
        let mut progress = progress;
        let mut emit = |stage: &'static str| {
            sequence += 1;
            if let Some(sink) = progress.as_deref_mut() {
                sink(ProgressEvent {
                    stage,
                    sequence,
                    total: u32::try_from(MIGRATION_STAGES.len()).unwrap_or(u32::MAX),
                });
            }
        };
        let cancelled = |stage: &'static str| -> Option<StorageMigrationError> {
            cancellation.cancelled().then(|| {
                StorageMigrationError::new(
                    MigrationErrorCategory::Cancelled,
                    format!("migration cancelled before {stage}"),
                )
            })
        };

        let profile =
            self.resolve_source_profile(request.config_dir.as_deref(), &request.profile_id)?;
        let destination = Self::destination_storage(
            &profile,
            &request.destination,
            request.source_database_url.as_ref(),
            request.destination_database_url.as_ref(),
        )?;
        let allow_insecure = match &request.destination {
            ProfileStorageInput::Remote {
                allow_insecure_transport,
                ..
            } => *allow_insecure_transport,
            ProfileStorageInput::File { .. } => false,
        };

        // Stage 1: the local transition lock mutations use for this key
        // file, held for the whole run so no commit can interleave with the
        // authenticate → copy → switch sequence.
        emit(MIGRATION_STAGES[0]);
        let _transition_lock = self.acquire_transition_lock(&profile)?;
        if let Some(error) = cancelled(MIGRATION_STAGES[1]) {
            return Err(error);
        }

        // Stage 2: full source authentication (all vault envelopes + exact
        // revision anchor). Tamper aborts here before anything is written.
        emit(MIGRATION_STAGES[1]);
        let mut source_store = self.open_source_store(&profile, request)?;
        let source = self.authenticate_source(&profile, &mut source_store, &request.passphrase)?;
        if let Some(error) = cancelled(MIGRATION_STAGES[2]) {
            return Err(error);
        }

        // Stage 3: destination classification. Conflicting aborts before
        // the backup; Identical is the interruption-retry path.
        emit(MIGRATION_STAGES[2]);
        let (destination_state, _destination_detail) = self.classify_destination(
            &destination,
            request.destination_database_url.as_ref(),
            allow_insecure,
            &source,
        )?;
        if destination_state == DestinationState::Conflicting {
            return Err(StorageMigrationError::new(
                MigrationErrorCategory::Conflict,
                "destination already holds different records for this database; nothing was written",
            ));
        }
        if let Some(error) = cancelled(MIGRATION_STAGES[3]) {
            return Err(error);
        }

        // Stage 4: verified create-only encrypted backup of the source.
        emit(MIGRATION_STAGES[3]);
        let backup_bytes = self.write_verified_backup(&source, &request.backup_path)?;
        if let Some(error) = cancelled(MIGRATION_STAGES[4]) {
            return Err(error);
        }

        // Stage 5: the atomic snapshot import, skipped when an interrupted
        // earlier run already committed it (Identical). Ambiguous outcomes
        // are resolved by classifying a read-back, never retried blindly.
        emit(MIGRATION_STAGES[4]);
        let mut destination_store = self.open_store(
            &destination,
            request.destination_database_url.as_ref(),
            allow_insecure,
            "destination",
        )?;
        let mut imported = false;
        if destination_state == DestinationState::Empty {
            match destination_store.import_snapshot(&source.database, &source.vaults) {
                Ok(()) => imported = true,
                Err(StoreError::Ambiguous) => {
                    let observed = destination_store
                        .read_database_with_vaults(&source.database.id)
                        .map_err(|error| store_error(error, false))?;
                    let Some((database, mut vaults)) = observed else {
                        return Err(store_error(StoreError::Ambiguous, true));
                    };
                    let mut source_vaults = source.vaults.clone();
                    vaults.sort_by(|l, r| l.id.cmp(&r.id));
                    source_vaults.sort_by(|l, r| l.id.cmp(&r.id));
                    if database != source.database || vaults != source_vaults {
                        return Err(store_error(StoreError::Ambiguous, true));
                    }
                    imported = true;
                }
                Err(error) => return Err(store_error(error, true)),
            }
        }
        if let Some(error) = cancelled(MIGRATION_STAGES[5]) {
            return Err(error);
        }

        // Stage 6: the destination copy must equal the source snapshot and
        // re-authenticate under the passphrase-derived root.
        emit(MIGRATION_STAGES[5]);
        self.verify_destination(&mut destination_store, &source)?;
        if let Some(error) = cancelled(MIGRATION_STAGES[6]) {
            return Err(error);
        }

        // Stage 7: the source must be unchanged since authentication before
        // the routing switch is touched.
        emit(MIGRATION_STAGES[6]);
        Self::recheck_source(&mut source_store, &source)?;
        if let Some(error) = cancelled(MIGRATION_STAGES[7]) {
            return Err(error);
        }

        // Stage 8: atomic routing switch for this profile only. The source
        // store is never modified or deleted; the receipt's previous routing
        // and backup path are the rollback handles.
        emit(MIGRATION_STAGES[7]);
        self.profiles
            .update_routing(
                request.config_dir.as_deref(),
                &profile.id,
                None,
                Some(request.destination.clone()),
            )
            .map_err(|_: ProfileError| {
                StorageMigrationError::new(
                    MigrationErrorCategory::Conflict,
                    "routing switch failed; the destination holds a verified copy and the source is unchanged — re-run the migration to retry the switch",
                )
            })?;

        Ok(StorageMigrationReceipt {
            profile_id: profile.id,
            database_id: source.database.id,
            database_revision: source.database.revision,
            vault_count: source.vaults.len(),
            encrypted_bytes: source.encrypted_bytes,
            imported,
            previous_routing: profile.storage.clone(),
            new_routing: destination,
            backup_path: request.backup_path.clone(),
            backup_bytes,
            backup_readback_verified: true,
        })
    }
}

/// Total canonical encrypted bytes of the snapshot as it would appear in a
/// file container or backup — a stable, secret-free size metric shared by
/// preview and receipts.
fn snapshot_bytes(database: &DatabaseDocument, vaults: &[VaultDocument]) -> u64 {
    let database_len = database_document_to_json(database).to_string().len() as u64;
    let vault_len: u64 = vaults
        .iter()
        .map(|vault| vault_document_to_json(vault).to_string().len() as u64)
        .sum();
    database_len + vault_len
}
