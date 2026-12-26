//! Owned encrypted-database administration service.
//!
//! This service performs structural, non-secret database inspection and
//! connectivity checks. It never receives or exposes plaintext vault payloads;
//! authenticated cryptographic verification remains routed through credential
//! and vault services.

use std::sync::Arc;

use crate::core::context::AppContext;
use crate::core::contracts::{CommandInvocation, CommandOutcome, FeatureService};
use crate::core::errors::AppError;
use crate::modules::database::remote::RemoteTarget;
use crate::modules::database::store::DatabaseStoreFactoryPort;
use crate::modules::profile::access::{read_registry, registry_path, resolve_profile};
use crate::modules::profile::registry::{ProfileEntry, ProfileStorage};
use crate::security::protection::{PathOccupant, ProtectedFileSystemPort};
use crate::security::secrets::SecretString;
use crate::shared::paths::ProtectedPathBuf;

/// Stable database-service failure category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum DatabaseErrorCategory {
    Validation,
    Missing,
    Ambiguous,
    Unsafe,
    Connection,
    Unsupported,
    Conflict,
    Internal,
}

/// Typed database service failure with secret-free detail.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub(crate) struct DatabaseError {
    pub(crate) category: DatabaseErrorCategory,
    pub(crate) message: String,
}

impl DatabaseError {
    fn new(category: DatabaseErrorCategory, message: impl Into<String>) -> Self {
        Self {
            category,
            message: message.into(),
        }
    }
}

fn validation(message: impl Into<String>) -> DatabaseError {
    DatabaseError::new(DatabaseErrorCategory::Validation, message)
}

/// Secret-free structural database status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DatabaseStatus {
    pub(crate) profile_id: String,
    pub(crate) backend: String,
    pub(crate) database_id: Option<String>,
    pub(crate) default_vault_id: Option<String>,
    pub(crate) storage_location: String,
    /// Verified presence at the routed location. `None` when the backend
    /// was not inspected (remote storage without a per-operation URL): the
    /// profile is registered, but reachability is unknown and must not be
    /// reported as present.
    pub(crate) storage_present: Option<bool>,
    pub(crate) database_present: bool,
    pub(crate) database_revision: Option<u64>,
    pub(crate) vault_count: Option<usize>,
    pub(crate) malformed: bool,
    pub(crate) detail: String,
}

/// Connectivity/transaction-capability result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DatabaseConnectionStatus {
    pub(crate) ok: bool,
    pub(crate) transaction_capable: bool,
    /// Typed connectivity state distinguishing available, disconnected,
    /// not-authorized, and invalid. Machine consumers must switch on this,
    /// not on the human-readable detail text.
    pub(crate) state: crate::modules::database::store::ProbeState,
    pub(crate) detail: String,
    /// Backend that was actually checked: the remote datastore id
    /// (`mongodb`, `postgresql`, `neon`) for a direct or profile-routed
    /// remote probe, `file` for a local-file profile check. Responses must
    /// name it so a local-file result can never be mistaken for the
    /// requested remote server (or vice versa).
    pub(crate) backend: &'static str,
}

/// Shared database administration service consumed by all interfaces.
pub(crate) struct DatabaseService {
    fs: Arc<dyn ProtectedFileSystemPort>,
    stores: Arc<dyn DatabaseStoreFactoryPort>,
}

impl DatabaseService {
    /// Constructs the service from explicitly composed inward ports.
    pub(crate) fn new(
        fs: Arc<dyn ProtectedFileSystemPort>,
        stores: Arc<dyn DatabaseStoreFactoryPort>,
    ) -> Self {
        Self { fs, stores }
    }

    fn resolve_profile(
        &self,
        config_dir: Option<&str>,
        profile_id: Option<&str>,
    ) -> Result<ProfileEntry, DatabaseError> {
        let path = registry_path(config_dir)
            .map_err(|_| validation("profile configuration path is invalid"))?;
        let registry = read_registry(self.fs.as_ref(), &path).map_err(|error| {
            if matches!(
                error,
                crate::modules::profile::access::ProfileAccessError::Busy
            ) {
                DatabaseError::new(
                    DatabaseErrorCategory::Conflict,
                    "profile registry is temporarily unavailable due to contention",
                )
            } else {
                DatabaseError::new(
                    DatabaseErrorCategory::Unsafe,
                    "profile registry is malformed or unsafe",
                )
            }
        })?;
        resolve_profile(&registry, profile_id)
            .map_err(|error| match error {
                crate::modules::profile::access::ProfileAccessError::MissingProfile => {
                    DatabaseError::new(DatabaseErrorCategory::Missing, "profile does not exist")
                }
                crate::modules::profile::access::ProfileAccessError::AmbiguousProfile => {
                    DatabaseError::new(
                        DatabaseErrorCategory::Ambiguous,
                        "profile selection is ambiguous; pass an explicit profile id",
                    )
                }
                _ => {
                    DatabaseError::new(DatabaseErrorCategory::Unsafe, "profile routing is invalid")
                }
            })
            .cloned()
    }

    /// Performs bounded structural inspection of the selected profile's
    /// encrypted database. No passphrase, key, URI, or plaintext payload is
    /// required or exposed.
    pub(crate) fn status(
        &self,
        config_dir: Option<&str>,
        profile_id: Option<&str>,
    ) -> Result<DatabaseStatus, DatabaseError> {
        let profile = self.resolve_profile(config_dir, profile_id)?;
        match &profile.storage {
            ProfileStorage::File { data_file } => {
                let location = data_file.clone();
                let path = ProtectedPathBuf::new(data_file)
                    .map_err(|_| validation("database file path is invalid"))?;
                let occupant = self.fs.inspect_path(&path).map_err(|_| {
                    DatabaseError::new(
                        DatabaseErrorCategory::Unsafe,
                        "database file could not be inspected safely",
                    )
                })?;
                let storage_present = matches!(
                    occupant,
                    PathOccupant::ProtectedFile { .. } | PathOccupant::ExposedFile { .. }
                );
                if !storage_present {
                    return Ok(DatabaseStatus {
                        profile_id: profile.id,
                        backend: "file".into(),
                        database_id: profile.database_id,
                        default_vault_id: profile.default_vault_id,
                        storage_location: location,
                        storage_present: Some(storage_present),
                        database_present: false,
                        database_revision: None,
                        vault_count: None,
                        malformed: !matches!(occupant, PathOccupant::Vacant),
                        detail: match occupant {
                            PathOccupant::Vacant => "database file is absent",
                            _ => "database path is occupied by an unsafe object",
                        }
                        .into(),
                    });
                }
                let mut store = self.stores.file_store(self.fs.as_ref(), path);
                let database_id = profile.database_id.clone().ok_or_else(|| {
                    validation("profile does not carry a database identity binding")
                })?;
                let mut vault_count = None;
                let mut malformed = false;
                let mut database_present = false;
                let mut revision = None;
                let detail = match store.read_database(&database_id) {
                    Ok(Some(database)) => {
                        database_present = true;
                        revision = Some(database.revision);
                        if let Ok(contents) = store.inspect_contents() {
                            vault_count = Some(contents.vault_records.len());
                            if contents.malformed_vault_records != 0
                                || contents.malformed_database_records != 0
                            {
                                malformed = true;
                                "database is readable with malformed or unrelated records"
                            } else {
                                "database is structurally readable"
                            }
                        } else {
                            malformed = true;
                            "database record is readable but vault contents are malformed"
                        }
                    }
                    Ok(None) => "database identity is absent from the encrypted file",
                    Err(_) => {
                        malformed = true;
                        "database file is unreadable or malformed"
                    }
                };
                Ok(DatabaseStatus {
                    profile_id: profile.id,
                    backend: "file".into(),
                    database_id: profile.database_id,
                    default_vault_id: profile.default_vault_id,
                    storage_location: location,
                    storage_present: Some(storage_present),
                    database_present,
                    database_revision: revision,
                    vault_count,
                    malformed,
                    detail: detail.into(),
                })
            }
            ProfileStorage::Remote(target) => Ok(DatabaseStatus {
                profile_id: profile.id,
                backend: target.datastore_id().into(),
                database_id: profile.database_id,
                default_vault_id: profile.default_vault_id,
                storage_location: target.status_location(),
                // Registered only: without a per-operation URL nothing was
                // inspected, so presence/reachability stay unknown.
                storage_present: None,
                database_present: false,
                database_revision: None,
                vault_count: None,
                malformed: false,
                detail: format!(
                    "{} profile is registered but not inspected; inspection requires a per-operation connection URL",
                    target.provider_label()
                ),
            }),
        }
    }

    /// Tests backend connectivity. For remote datastores the connection URL
    /// is supplied only for this operation and is never persisted in profile
    /// metadata.
    ///
    /// Routing is explicit and never substitutions-based:
    ///
    /// - A supplied URL is authoritative. It is probed directly, without
    ///   reading any profile registry, so a direct probe works from a clean
    ///   or mixed registry. `remote_target` selects the datastore for a
    ///   direct probe; when absent, the URL scheme is the explicit routing.
    ///   `--profile` only scopes that probe: a named profile must exist and
    ///   be a remote profile whose datastore matches the requested probe
    ///   datastore, otherwise the combination is rejected instead of
    ///   probing a different backend.
    /// - Without a URL, the resolved profile is the target. A remote
    ///   profile then fails closed (a live check needs a per-operation
    ///   URL), while a file profile performs the local structural check and
    ///   reports `backend: "file"`.
    pub(crate) fn test_connection(
        &self,
        config_dir: Option<&str>,
        profile_id: Option<&str>,
        remote_target: Option<&RemoteTarget>,
        database_url: Option<&SecretString>,
        allow_insecure_transport: bool,
    ) -> Result<DatabaseConnectionStatus, DatabaseError> {
        if let Some(url) = database_url {
            let target = if let Some(requested) = profile_id {
                let profile = self.resolve_profile(config_dir, Some(requested))?;
                let ProfileStorage::Remote(profile_target) = &profile.storage else {
                    return Err(validation(format!(
                        "profile {requested} is a file profile, not remote; refusing to substitute its local database for the requested remote probe (omit --profile for a direct remote probe)"
                    )));
                };
                if let Some(selected) = remote_target
                    && selected.datastore_id() != profile_target.datastore_id()
                {
                    return Err(validation(format!(
                        "profile {requested} routes to {} storage, not the requested {} datastore",
                        profile_target.provider_label(),
                        selected.provider_label()
                    )));
                }
                profile_target.clone()
            } else if let Some(selected) = remote_target {
                selected.clone()
            } else {
                crate::modules::database::remote::remote_target_from_url_scheme(
                    url.expose_secret(),
                )
                .ok_or_else(|| {
                    validation(
                        "remote probe target is ambiguous: pass --datastore mongodb|postgresql|neon for the supplied connection URL",
                    )
                })?
            };
            let probe =
                self.stores
                    .probe_remote(&target, url.expose_secret(), allow_insecure_transport);
            return Ok(DatabaseConnectionStatus {
                ok: probe.ok,
                transaction_capable: probe.transaction_capable,
                state: probe.state,
                detail: probe.detail,
                backend: target.datastore_id(),
            });
        }
        let profile = self.resolve_profile(config_dir, profile_id)?;
        match &profile.storage {
            ProfileStorage::File { .. } => {
                let status = self.status(config_dir, Some(&profile.id))?;
                let present = status.storage_present == Some(true);
                let ok = present && status.database_present && !status.malformed;
                Ok(DatabaseConnectionStatus {
                    ok,
                    transaction_capable: present && status.database_present,
                    state: if ok {
                        crate::modules::database::store::ProbeState::Available
                    } else {
                        crate::modules::database::store::ProbeState::Disconnected
                    },
                    detail: status.detail,
                    backend: "file",
                })
            }
            ProfileStorage::Remote(target) => Err(validation(format!(
                "{} connection tests require a per-operation connection URL (pass --database-url-stdin for a direct probe)",
                target.provider_label()
            ))),
        }
    }

    /// Executes the generic secret-free feature boundary. Typed interfaces use
    /// the narrow methods above.
    pub(crate) fn execute_operation(
        invocation: &CommandInvocation,
        context: &AppContext,
    ) -> Result<CommandOutcome, AppError> {
        let _ = context;
        Err(AppError::unimplemented_command(invocation.path()))
    }
}

impl FeatureService for DatabaseService {
    fn execute(
        &self,
        invocation: &CommandInvocation,
        context: &AppContext,
    ) -> Result<CommandOutcome, AppError> {
        Self::execute_operation(invocation, context)
    }
}
