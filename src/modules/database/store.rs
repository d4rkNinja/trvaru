//! Inward storage port for encrypted database persistence. Implementations
//! (file container, MongoDB, PostgreSQL) live in `infrastructure`; this
//! contract is the only dependency direction feature modules may use.

use crate::modules::database::documents::{DatabaseDocument, VaultDocument};
pub(crate) use crate::modules::database::remote::{RemoteTarget, validate_remote_target};

/// Number of collection entries inspected per onboarding reconciliation scan.
///
/// A fresh initialization can legitimately contain at most one database record
/// and at most one vault record. Reading two entries is therefore sufficient
/// to prove multiple/ambiguous state while bounding memory and network use.
pub const STORE_INSPECTION_SCAN_LIMIT: usize = 2;

/// Bounded, secret-free structural contents observed in a store.
///
/// The vectors contain only records that passed the strict document model and
/// whose collection key routing matches their embedded identifiers. Malformed
/// counts cover observed entries that could not be parsed or whose routing did
/// not match. Scans are intentionally capped at [`STORE_INSPECTION_SCAN_LIMIT`]
/// entries per collection; because a clean initialization has at most one
/// entry in each collection, reaching two entries is itself sufficient evidence
/// of multiple or ambiguous state.
// The explicit database/vault prefixes are part of the inspection evidence
// contract and keep malformed counts unambiguous at the storage boundary.
#[allow(clippy::struct_field_names)]
#[derive(Debug, Clone, PartialEq)]
pub struct StoreInspection {
    pub database_records: Vec<DatabaseDocument>,
    pub malformed_database_records: usize,
    pub vault_records: Vec<VaultDocument>,
    pub malformed_vault_records: usize,
}

impl StoreInspection {
    /// Empty bounded inspection result.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            database_records: Vec::new(),
            malformed_database_records: 0,
            vault_records: Vec::new(),
            malformed_vault_records: 0,
        }
    }

    /// Whether any valid or malformed entry was observed in either collection.
    #[must_use]
    pub fn has_observed_records(&self) -> bool {
        !self.database_records.is_empty()
            || !self.vault_records.is_empty()
            || self.malformed_database_records != 0
            || self.malformed_vault_records != 0
    }
}

/// Stable store failure classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    /// A creation target already exists or a revision precondition failed.
    #[error("store conflict")]
    Conflict,
    /// Persisted content is malformed or fails validation.
    #[error("stored content is invalid")]
    Invalid,
    /// The backend cannot perform the required transactional operation.
    #[error("unsupported storage operation")]
    Unsupported,
    /// Connection or transport failure.
    #[error("storage connection failed")]
    Connection,
    /// Authentication against the store backend failed.
    #[error("storage authentication failed")]
    Authentication,
    /// The outcome of a commit/publication is uncertain and must be inspected
    /// conservatively rather than retried blindly.
    #[error("storage operation outcome is ambiguous")]
    Ambiguous,
    /// Any other backend failure.
    #[error("storage operation failed")]
    Operation,
}

/// Result of one logical database-and-vault read.
///
/// The explicit missing variants preserve the authentication/not-found
/// distinction the credential service exposes without requiring a second
/// storage round trip just to learn which record was absent.
#[derive(Debug, Clone, PartialEq)]
pub enum DatabaseVaultRead {
    /// The database record itself is absent.
    DatabaseMissing,
    /// The database exists but the requested vault is absent.
    VaultMissing,
    /// Both records were read. The documents are boxed because they are large
    /// relative to the unit missing variants and this result is moved between
    /// services rather than stored.
    Found {
        /// The database document.
        database: Box<DatabaseDocument>,
        /// The requested vault document.
        vault: Box<VaultDocument>,
    },
}

/// Validates the routing invariants an [`DatabaseStorePort::import_snapshot`]
/// call must satisfy before any storage write: every imported vault routes to
/// the database being published and vault ids are unique. Violations are
/// `Conflict` (the snapshot does not describe one coherent database), exactly
/// like the vault-routing check in `create_vault_transactional`.
pub(crate) fn validate_snapshot_routing(
    database: &DatabaseDocument,
    vaults: &[VaultDocument],
) -> Result<(), StoreError> {
    let mut seen = std::collections::HashSet::with_capacity(vaults.len());
    for vault in vaults {
        if vault.database_id != database.id || !seen.insert(vault.id.as_str()) {
            return Err(StoreError::Conflict);
        }
    }
    Ok(())
}

/// Zero-knowledge encrypted database store boundary. Implementations are
/// structurally unable to decrypt: they only ever see ciphertext envelopes
/// and non-secret routing metadata.
pub trait DatabaseStorePort: Send {
    /// Creates the database document, failing with `Conflict` when the id or
    /// the container already exists.
    fn create_database(&mut self, database: &DatabaseDocument) -> Result<(), StoreError>;

    /// Transactionally replaces the database document (guarded by
    /// `expected_revision`) and inserts the vault document in the same
    /// atomic unit. File stores rewrite the container atomically; MongoDB
    /// uses a multi-document transaction.
    fn create_vault_transactional(
        &mut self,
        database: &DatabaseDocument,
        expected_revision: u64,
        vault: &VaultDocument,
    ) -> Result<(), StoreError>;

    /// Replaces the database document when the persisted revision still equals
    /// `expected_revision`. Vault documents are untouched; catalog/recovery
    /// mutations are revision-checked through this boundary.
    fn update_database(
        &mut self,
        database: &DatabaseDocument,
        expected_revision: u64,
    ) -> Result<(), StoreError>;

    /// Atomically publishes a complete database snapshot — the database
    /// document plus every vault document — into storage that does not yet
    /// hold this database. Records are copied verbatim: ids, revisions, and
    /// ciphertext envelopes are preserved exactly; nothing is re-encrypted
    /// and no revision is bumped.
    ///
    /// Create-only contract used by cross-provider storage migration:
    /// `Conflict` when that database id, any of the imported vault keys, or
    /// (for container backends) an occupied destination file already exists.
    /// Every imported vault must route to `database.id`; a foreign vault or
    /// duplicate vault id is `Conflict`. The whole snapshot lands in one
    /// atomic publication (file: one container write; MongoDB: one
    /// multi-document transaction with majority+journal write concern;
    /// PostgreSQL: one transaction including schema initialization), so a
    /// failed import never leaves a partial database behind.
    fn import_snapshot(
        &mut self,
        database: &DatabaseDocument,
        vaults: &[VaultDocument],
    ) -> Result<(), StoreError>;

    /// Reads the database document by id.
    fn read_database(&mut self, database_id: &str) -> Result<Option<DatabaseDocument>, StoreError>;

    /// Reads one vault document by database and vault id.
    fn read_vault(
        &mut self,
        database_id: &str,
        vault_id: &str,
    ) -> Result<Option<VaultDocument>, StoreError>;

    /// Reads the database and all of its vaults from one storage snapshot.
    ///
    /// The default implementation composes the narrower read methods.
    /// Backends that store the database and its vaults in one physical
    /// container should override this to avoid reading and parsing that
    /// container twice. Callers must still authenticate every returned
    /// envelope; this method is a storage optimization, not a trust boundary.
    fn read_database_with_vaults(
        &mut self,
        database_id: &str,
    ) -> Result<Option<(DatabaseDocument, Vec<VaultDocument>)>, StoreError> {
        let Some(database) = self.read_database(database_id)? else {
            return Ok(None);
        };
        let vaults = self.list_vaults(database_id)?;
        Ok(Some((database, vaults)))
    }

    /// Reads the database and one vault from one logical storage snapshot.
    ///
    /// The default implementation composes the narrower read methods.
    /// Container-backed stores should override this to read the container
    /// once while preserving the database-missing/vault-missing distinction.
    fn read_database_and_vault(
        &mut self,
        database_id: &str,
        vault_id: &str,
    ) -> Result<DatabaseVaultRead, StoreError> {
        let Some(database) = self.read_database(database_id)? else {
            return Ok(DatabaseVaultRead::DatabaseMissing);
        };
        let Some(vault) = self.read_vault(database_id, vault_id)? else {
            return Ok(DatabaseVaultRead::VaultMissing);
        };
        Ok(DatabaseVaultRead::Found {
            database: Box::new(database),
            vault: Box::new(vault),
        })
    }

    /// Replaces one vault document when the persisted revision still equals
    /// `expected_revision`. The replacement document must carry exactly
    /// `expected_revision + 1`; this precondition is part of the port contract
    /// and is enforced by implementations.
    fn update_vault(
        &mut self,
        vault: &VaultDocument,
        expected_revision: u64,
    ) -> Result<(), StoreError>;

    /// Transactionally replaces the database catalog document and deletes one
    /// vault document in the same atomic unit. Both revision preconditions are
    /// mandatory; deletion of the final vault is a business-rule decision and
    /// is not blocked by this storage primitive.
    fn delete_vault_transactional(
        &mut self,
        database: &DatabaseDocument,
        expected_database_revision: u64,
        vault_id: &str,
        expected_vault_revision: u64,
    ) -> Result<(), StoreError>;

    /// Lists all vault documents for the database.
    fn list_vaults(&mut self, database_id: &str) -> Result<Vec<VaultDocument>, StoreError>;

    /// Performs a bounded secret-free structural scan for onboarding
    /// reconciliation. Implementations must not decrypt envelopes or expose
    /// secret material. Individual malformed records are counted where the
    /// backend representation permits; backend/transport failures fail closed.
    fn inspect_contents(&mut self) -> Result<StoreInspection, StoreError>;
}

/// Connectivity state of a storage probe. `detail` is human-readable static
/// text; this typed state is the machine-readable distinction consumers must
/// switch on (metadata-only lookups never produce a probe at all, so a
/// remote profile that is merely registered is never reported with any of
/// these states, let alone as available).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeState {
    /// The server answered `ping`; credentials (when required) were accepted.
    Available,
    /// The server did not answer: unreachable host/port, DNS failure, or
    /// server-selection timeout. No authorization conclusion is possible.
    Disconnected,
    /// The server answered but rejected the supplied credentials.
    NotAuthorized,
    /// The connection string or transport policy was rejected before any
    /// network contact.
    Invalid,
    /// The server did not answer before the connect or probe deadline;
    /// distinct from an outright refusal so operators can tell overload or
    /// network latency apart from a closed port.
    Timeout,
    /// TLS negotiation or certificate verification failed.
    TlsFailure,
    /// The server answered but the named database does not exist.
    DatabaseMissing,
    /// The connection and credentials worked, but the role lacks the
    /// privileges the storage contract requires.
    PermissionDenied,
}

impl ProbeState {
    /// Stable machine-readable label for JSON output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Disconnected => "disconnected",
            Self::NotAuthorized => "not-authorized",
            Self::Invalid => "invalid",
            Self::Timeout => "timeout",
            Self::TlsFailure => "tls-failure",
            Self::DatabaseMissing => "database-missing",
            Self::PermissionDenied => "permission-denied",
        }
    }
}

/// Sanitized remote-datastore connectivity/transaction probe result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreProbe {
    /// Whether the server was reachable and answered `ping`.
    pub ok: bool,
    /// Whether a real write-free transaction probe completed successfully.
    pub transaction_capable: bool,
    /// Typed connectivity state; authoritative for machine consumers.
    pub state: ProbeState,
    /// Static sanitized detail suitable for display.
    pub detail: String,
}

/// Factory boundary for concrete zero-knowledge stores. This is the inward
/// dependency-inversion seam that keeps feature modules independent of
/// filesystem and driver implementations.
pub trait DatabaseStoreFactoryPort: Send + Sync {
    /// Opens a protected local file-container store at `path`.
    fn file_store<'a>(
        &'a self,
        fs: &'a dyn crate::security::protection::ProtectedFileSystemPort,
        path: crate::shared::paths::ProtectedPathBuf,
    ) -> Box<dyn DatabaseStorePort + 'a>;

    /// Connects to the remote datastore described by `target` using a secret
    /// connection URL supplied for this operation. The implementation must
    /// use the URL in memory only.
    ///
    /// # Errors
    /// Returns [`StoreError::Connection`] when the URL or connection is
    /// invalid, or [`StoreError::Authentication`] when credentials are
    /// rejected.
    fn remote_store(
        &self,
        target: &RemoteTarget,
        database_url: &str,
        allow_insecure_transport: bool,
    ) -> Result<Box<dyn DatabaseStorePort>, StoreError>;

    /// Validates the URL transport policy without opening a connection.
    ///
    /// # Errors
    /// Returns [`StoreError::Connection`] when the URL is invalid or uses
    /// insecure non-loopback transport without explicit opt-in.
    fn validate_remote_transport(
        &self,
        target: &RemoteTarget,
        database_url: &str,
        allow_insecure_transport: bool,
    ) -> Result<(), StoreError>;

    /// Probes connectivity and transaction capability without persisting
    /// anything. The `target` also scopes provider-specific capability and
    /// schema-initialization checks.
    fn probe_remote(
        &self,
        target: &RemoteTarget,
        database_url: &str,
        allow_insecure_transport: bool,
    ) -> StoreProbe;
}
