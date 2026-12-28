//! Thin Tauri adapters for shared database/profile/vault administration.
//!
//! These commands expose only non-secret metadata. Remote connection URLs
//! and key-file passphrases are per-operation `SecretString` inputs and are
//! never persisted in profile configuration or echoed in responses.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::modules::credential::service::CredentialService;
use crate::modules::database::remote::{RemoteTarget, remote_target_for_datastore};
use crate::modules::database::{DatabaseErrorCategory, DatabaseService};
use crate::modules::profile::registry::ProfileStorage;
use crate::modules::profile::{
    ProfileErrorCategory, ProfileService, ProfileStorageInput, ProfileSummary,
    RegisterProfileRequest,
};
use crate::modules::vault::{VaultMetadata, VaultService};
use crate::security::secrets::SecretString;

use super::credential::credential_error;
use super::tauri::{
    IpcError, deserialize_optional_secret_string, deserialize_secret_string, internal,
    ipc_error_named,
};

/// Composed desktop storage administration state.
pub struct DesktopStorageState {
    pub(crate) profile: Arc<ProfileService>,
    pub(crate) database: Arc<DatabaseService>,
    pub(crate) vault: Arc<VaultService>,
    pub(crate) credential: Arc<CredentialService>,
    pub(crate) migration: Arc<crate::modules::database::StorageMigrationService>,
}

impl DesktopStorageState {
    #[must_use]
    pub(crate) fn new(
        profile: Arc<ProfileService>,
        database: Arc<DatabaseService>,
        vault: Arc<VaultService>,
        credential: Arc<CredentialService>,
        migration: Arc<crate::modules::database::StorageMigrationService>,
    ) -> Self {
        Self {
            profile,
            database,
            vault,
            credential,
            migration,
        }
    }
}

fn profile_error(error: crate::modules::profile::ProfileError) -> IpcError {
    match error.category {
        ProfileErrorCategory::Validation => ipc_error_named("validation", error.message),
        ProfileErrorCategory::Missing => ipc_error_named("not-found", error.message),
        ProfileErrorCategory::Conflict => ipc_error_named("conflict", error.message),
        ProfileErrorCategory::Ambiguous => ipc_error_named("ambiguous", error.message),
        ProfileErrorCategory::Unsafe => ipc_error_named("storage", error.message),
        ProfileErrorCategory::Authentication => ipc_error_named("authentication", error.message),
        ProfileErrorCategory::Connection => ipc_error_named("connection", error.message),
        ProfileErrorCategory::Unsupported => ipc_error_named("unsupported", error.message),
        ProfileErrorCategory::Internal => internal("internal profile service error"),
    }
}

fn database_error(error: crate::modules::database::DatabaseError) -> IpcError {
    match error.category {
        DatabaseErrorCategory::Validation => ipc_error_named("validation", error.message),
        DatabaseErrorCategory::Missing => ipc_error_named("not-found", error.message),
        DatabaseErrorCategory::Ambiguous => ipc_error_named("ambiguous", error.message),
        DatabaseErrorCategory::Unsafe => ipc_error_named("storage", error.message),
        DatabaseErrorCategory::Connection => ipc_error_named("connection", error.message),
        DatabaseErrorCategory::Unsupported => ipc_error_named("unsupported", error.message),
        DatabaseErrorCategory::Conflict => ipc_error_named("conflict", error.message),
        DatabaseErrorCategory::Internal => internal("internal database service error"),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub(crate) struct ProfileSelectorRequest {
    profile_id: Option<String>,
    config_dir: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StorageRoutingOut {
    kind: String,
    data_file: Option<String>,
    database: Option<String>,
    database_collection: Option<String>,
    vault_collection: Option<String>,
    schema: Option<String>,
}

fn storage_out(storage: &ProfileStorage) -> StorageRoutingOut {
    match storage {
        ProfileStorage::File { data_file } => StorageRoutingOut {
            kind: "file".into(),
            data_file: Some(data_file.clone()),
            database: None,
            database_collection: None,
            vault_collection: None,
            schema: None,
        },
        ProfileStorage::Remote(target) => {
            let (database, database_collection, vault_collection, schema) = match target {
                RemoteTarget::MongoDb {
                    database,
                    database_collection,
                    vault_collection,
                } => (
                    Some(database.clone()),
                    Some(database_collection.clone()),
                    Some(vault_collection.clone()),
                    None,
                ),
                RemoteTarget::Postgres { schema, .. } => (None, None, None, Some(schema.clone())),
            };
            StorageRoutingOut {
                kind: target.datastore_id().into(),
                data_file: None,
                database,
                database_collection,
                vault_collection,
                schema,
            }
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProfileOut {
    id: String,
    current: bool,
    key_file: String,
    storage: StorageRoutingOut,
    database_id: Option<String>,
    default_vault_id: Option<String>,
    key_file_present: bool,
    /// `None` for remote profiles: registered but never inspected by a
    /// list/status call, so presence must not be claimed.
    storage_present: Option<bool>,
}

fn profile_out(profile: &ProfileSummary) -> ProfileOut {
    ProfileOut {
        id: profile.id.clone(),
        current: profile.current,
        key_file: profile.key_file.clone(),
        storage: storage_out(&profile.storage),
        database_id: profile.database_id.clone(),
        default_vault_id: profile.default_vault_id.clone(),
        key_file_present: profile.key_file_present,
        storage_present: profile.storage_present,
    }
}

#[tauri::command]
pub(crate) async fn profile_list(
    state: State<'_, DesktopStorageState>,
    request: Option<ProfileSelectorRequest>,
) -> Result<Vec<ProfileOut>, IpcError> {
    let service = state.profile.clone();
    let config_dir = request.and_then(|value| value.config_dir);
    tauri::async_runtime::spawn_blocking(move || {
        service
            .list(config_dir.as_deref())
            .map_err(profile_error)
            .map(|profiles| profiles.iter().map(profile_out).collect::<Vec<_>>())
    })
    .await
    .map_err(|_| internal("profile list task failed"))?
}

#[tauri::command]
pub(crate) async fn profile_status(
    state: State<'_, DesktopStorageState>,
    request: ProfileSelectorRequest,
) -> Result<ProfileOut, IpcError> {
    let service = state.profile.clone();
    tauri::async_runtime::spawn_blocking(move || {
        service
            .status(request.config_dir.as_deref(), request.profile_id.as_deref())
            .map_err(profile_error)
            .map(|profile| profile_out(&profile))
    })
    .await
    .map_err(|_| internal("profile status task failed"))?
}

#[tauri::command]
pub(crate) async fn profile_use(
    state: State<'_, DesktopStorageState>,
    request: ProfileSelectorRequest,
) -> Result<ProfileOut, IpcError> {
    let service = state.profile.clone();
    let credential = state.credential.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let profile_id = request
            .profile_id
            .ok_or_else(|| ipc_error_named("validation", "profile id is required"))?;
        service
            .select(request.config_dir.as_deref(), &profile_id)
            .map_err(profile_error)?;
        // Selecting a new profile invalidates every routing assumption in the
        // current invocation-scoped credential context. Locking is explicit
        // and zeroizes vault key material before the user re-authenticates.
        credential.lock().map_err(credential_error)?;
        service
            .status(request.config_dir.as_deref(), Some(&profile_id))
            .map_err(profile_error)
            .map(|profile| profile_out(&profile))
    })
    .await
    .map_err(|_| internal("profile selection task failed"))?
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub(crate) struct ProfileRenameRequest {
    profile_id: Option<String>,
    new_profile_id: Option<String>,
    config_dir: Option<String>,
}

/// Renames a datastore profile id. Anchors, owner key files, and the
/// encrypted database bind the database identity — never the profile id —
/// so no persisted trust state needs re-sealing; the registry is the only
/// document that changes. Remote data is untouched.
#[tauri::command]
pub(crate) async fn profile_rename(
    state: State<'_, DesktopStorageState>,
    request: ProfileRenameRequest,
) -> Result<serde_json::Value, IpcError> {
    let service = state.profile.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let profile_id = request
            .profile_id
            .ok_or_else(|| ipc_error_named("validation", "profile id is required"))?;
        let new_profile_id = request
            .new_profile_id
            .ok_or_else(|| ipc_error_named("validation", "new profile id is required"))?;
        service
            .rename(request.config_dir.as_deref(), &profile_id, &new_profile_id)
            .map_err(profile_error)?;
        Ok(serde_json::json!({"renamed": profile_id, "newId": new_profile_id}))
    })
    .await
    .map_err(|_| internal("profile rename task failed"))?
}

#[tauri::command]
pub(crate) async fn profile_remove(
    state: State<'_, DesktopStorageState>,
    request: ProfileSelectorRequest,
) -> Result<serde_json::Value, IpcError> {
    let service = state.profile.clone();
    let credential = state.credential.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let profile_id = request
            .profile_id
            .ok_or_else(|| ipc_error_named("validation", "profile id is required"))?;
        service
            .remove(request.config_dir.as_deref(), &profile_id)
            .map_err(profile_error)?;
        credential.lock().map_err(credential_error)?;
        Ok(serde_json::json!({"removed": profile_id, "databaseDeleted": false}))
    })
    .await
    .map_err(|_| internal("profile removal task failed"))?
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub(crate) struct RegisterProfileIpcRequest {
    profile_id: String,
    kind: String,
    data_file: Option<String>,
    database: Option<String>,
    database_collection: Option<String>,
    vault_collection: Option<String>,
    schema: Option<String>,
    allow_insecure_transport: Option<bool>,
    key_file: String,
    #[serde(deserialize_with = "deserialize_secret_string")]
    passphrase: SecretString,
    #[serde(default, deserialize_with = "deserialize_optional_secret_string")]
    database_url: Option<SecretString>,
    config_dir: Option<String>,
}

/// Maps the shared datastore kind plus routing fields to the non-secret
/// storage input shared by profile registration and storage migration.
/// Provider-neutral: remote providers resolve through
/// `remote_target_for_datastore`; MongoDB collection overrides stay
/// routable and PostgreSQL/Neon schema comes from the dedicated field.
fn storage_input_from_fields(
    kind: &str,
    data_file: Option<&str>,
    database: Option<&str>,
    database_collection: Option<&str>,
    vault_collection: Option<&str>,
    schema: Option<&str>,
    allow_insecure_transport: bool,
) -> Result<ProfileStorageInput, IpcError> {
    match kind {
        "file" | "local" => Ok(ProfileStorageInput::File {
            data_file: data_file
                .ok_or_else(|| ipc_error_named("validation", "data file is required"))?
                .to_owned(),
        }),
        "mongodb" | "mongo" | "postgresql" | "postgres" | "neon" => {
            let mut target = remote_target_for_datastore(kind, schema)
                .ok_or_else(|| ipc_error_named("validation", "unknown datastore"))?;
            if let RemoteTarget::MongoDb {
                database: mongo_database,
                database_collection: mongo_database_collection,
                vault_collection: mongo_vault_collection,
            } = &mut target
            {
                if let Some(value) = database {
                    value.clone_into(mongo_database);
                }
                if let Some(value) = database_collection {
                    value.clone_into(mongo_database_collection);
                }
                if let Some(value) = vault_collection {
                    value.clone_into(mongo_vault_collection);
                }
            }
            Ok(ProfileStorageInput::Remote {
                target,
                allow_insecure_transport,
            })
        }
        _ => Err(ipc_error_named(
            "validation",
            "storage type must be file, mongodb, postgresql, or neon",
        )),
    }
}

#[tauri::command]
pub(crate) async fn profile_register(
    state: State<'_, DesktopStorageState>,
    request: RegisterProfileIpcRequest,
) -> Result<ProfileOut, IpcError> {
    let service = state.profile.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let storage = storage_input_from_fields(
            &request.kind,
            request.data_file.as_deref(),
            request.database.as_deref(),
            request.database_collection.as_deref(),
            request.vault_collection.as_deref(),
            request.schema.as_deref(),
            request.allow_insecure_transport.unwrap_or(false),
        )?;
        service
            .register_existing(RegisterProfileRequest {
                profile_id: request.profile_id,
                storage,
                key_file: request.key_file,
                passphrase: request.passphrase,
                database_url: request.database_url,
                config_dir: request.config_dir,
                // Desktop registration must not silently replace the
                // current profile. The engine selects only when no
                // profile is current yet; switching stays an explicit
                // `profile_use` action.
                select: false,
            })
            .map_err(profile_error)
            .map(|profile| profile_out(&profile))
    })
    .await
    .map_err(|_| internal("profile registration task failed"))?
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DatabaseStatusOut {
    profile_id: String,
    backend: String,
    database_id: Option<String>,
    default_vault_id: Option<String>,
    storage_location: String,
    /// `None` when storage was not inspected (remote without a URL).
    storage_present: Option<bool>,
    database_present: bool,
    database_revision: Option<u64>,
    vault_count: Option<usize>,
    malformed: bool,
    detail: String,
}

/// Non-secret pieces of a PostgreSQL connection URL supplied by the desktop
/// manual-fields form. The password is secret input wrapped on arrival; the
/// composed URL is secret output consumed in memory only.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub(crate) struct PostgresComposeUrlRequest {
    host: String,
    port: Option<u16>,
    database: String,
    username: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_secret_string")]
    password: Option<SecretString>,
    ssl_mode: Option<String>,
    ssl_root_cert: Option<String>,
    connect_timeout_seconds: Option<u64>,
}

/// Composes a `postgresql://` URL from manual fields so interfaces never
/// assemble credential strings themselves. The returned URL contains the
/// password and is a per-operation secret: callers must hold it in memory
/// only and pass it to the operations that consume `databaseUrl`.
#[tauri::command]
pub(crate) async fn postgres_compose_url(
    request: PostgresComposeUrlRequest,
) -> Result<serde_json::Value, IpcError> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut parts =
            crate::modules::database::remote::PostgresUrlParts::new(request.host, request.database);
        parts.port = request.port;
        parts.username = request.username;
        parts.sslmode = request.ssl_mode;
        parts.sslrootcert = request.ssl_root_cert;
        parts.connect_timeout_seconds = request.connect_timeout_seconds;
        let url =
            crate::modules::database::remote::build_postgres_url(&parts, request.password.as_ref())
                .ok_or_else(|| {
                    ipc_error_named(
                        "validation",
                        "host, database, and a username when a password is set are required",
                    )
                })?;
        // The URL is secret material: it is sent to the webview for in-memory
        // use only and must never be persisted or logged by either side.
        Ok(serde_json::json!({
            "url": url.expose_secret(),
        }))
    })
    .await
    .map_err(|_| internal("postgres URL composition task failed"))?
}

/// Non-secret endpoint facts extracted from a PostgreSQL-family connection
/// URL for display: primary host, database name, and whether the endpoint is
/// a Neon `-pooler` (`PgBouncer` transaction-mode) address. The URL is parsed
/// in memory only; credentials are never returned.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PostgresEndpointInfoOut {
    host: String,
    database: String,
    endpoint: &'static str,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub(crate) struct PostgresEndpointInfoRequest {
    #[serde(deserialize_with = "deserialize_secret_string")]
    url: SecretString,
}

/// Returns `null` for unparseable input so the interface keeps its own field
/// validation messages instead of a second opinion.
#[tauri::command]
pub(crate) async fn postgres_endpoint_info(
    request: PostgresEndpointInfoRequest,
) -> Result<Option<PostgresEndpointInfoOut>, IpcError> {
    tauri::async_runtime::spawn_blocking(move || {
        let info = crate::infrastructure::storage::postgres::postgres_endpoint_info(
            request.url.expose_secret(),
        );
        Ok(
            info.map(|(host, database, pooled)| PostgresEndpointInfoOut {
                host,
                database,
                endpoint: if pooled { "pooler" } else { "direct" },
            }),
        )
    })
    .await
    .map_err(|_| internal("postgres endpoint inspection task failed"))?
}

#[tauri::command]
pub(crate) async fn database_status(
    state: State<'_, DesktopStorageState>,
    request: Option<ProfileSelectorRequest>,
) -> Result<DatabaseStatusOut, IpcError> {
    let service = state.database.clone();
    let request = request.unwrap_or(ProfileSelectorRequest {
        profile_id: None,
        config_dir: None,
    });
    tauri::async_runtime::spawn_blocking(move || {
        service
            .status(request.config_dir.as_deref(), request.profile_id.as_deref())
            .map_err(database_error)
            .map(|status| DatabaseStatusOut {
                profile_id: status.profile_id,
                backend: status.backend,
                database_id: status.database_id,
                default_vault_id: status.default_vault_id,
                storage_location: status.storage_location,
                storage_present: status.storage_present,
                database_present: status.database_present,
                database_revision: status.database_revision,
                vault_count: status.vault_count,
                malformed: status.malformed,
                detail: status.detail,
            })
    })
    .await
    .map_err(|_| internal("database status task failed"))?
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub(crate) struct DatabasePingRequest {
    profile_id: Option<String>,
    config_dir: Option<String>,
    datastore: Option<String>,
    schema: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_secret_string")]
    database_url: Option<SecretString>,
    allow_insecure_transport: Option<bool>,
}

#[tauri::command]
pub(crate) async fn database_ping(
    state: State<'_, DesktopStorageState>,
    request: DatabasePingRequest,
) -> Result<serde_json::Value, IpcError> {
    let service = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let target = request
            .datastore
            .as_deref()
            .map(|datastore| {
                remote_target_for_datastore(datastore, request.schema.as_deref())
                    .ok_or_else(|| ipc_error_named("validation", "unknown datastore"))
            })
            .transpose()?;
        let probe = service
            .test_connection(
                request.config_dir.as_deref(),
                request.profile_id.as_deref(),
                target.as_ref(),
                request.database_url.as_ref(),
                request.allow_insecure_transport.unwrap_or(false),
            )
            .map_err(database_error)?;
        Ok(serde_json::json!({
            "ok": probe.ok,
            "transactionCapable": probe.transaction_capable,
            "state": probe.state.as_str(),
            "backend": probe.backend,
            "detail": probe.detail,
        }))
    })
    .await
    .map_err(|_| internal("database ping task failed"))?
}

fn vault_out(metadata: &VaultMetadata) -> serde_json::Value {
    serde_json::json!({
        "id": metadata.id,
        "databaseId": metadata.database_id,
        "name": metadata.name,
        "active": metadata.active,
        "default": metadata.default,
        "createdAt": metadata.created_at,
        "updatedAt": metadata.updated_at,
        "vaultRevision": metadata.vault_revision,
        "databaseRevision": metadata.database_revision,
        "credentialCount": metadata.credential_count,
        "folderCount": metadata.folder_count,
        "tagCount": metadata.tag_count,
        "noteCount": metadata.note_count,
        "historyCount": metadata.history_count,
    })
}

#[tauri::command]
pub(crate) async fn vault_admin_list(
    state: State<'_, DesktopStorageState>,
) -> Result<Vec<serde_json::Value>, IpcError> {
    let service = state.vault.clone();
    tauri::async_runtime::spawn_blocking(move || {
        service
            .list()
            .map_err(credential_error)
            .map(|vaults| vaults.iter().map(vault_out).collect())
    })
    .await
    .map_err(|_| internal("vault list task failed"))?
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub(crate) struct VaultNameRequest {
    name: String,
}

#[tauri::command]
pub(crate) async fn vault_admin_create(
    state: State<'_, DesktopStorageState>,
    request: VaultNameRequest,
) -> Result<serde_json::Value, IpcError> {
    let service = state.vault.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let receipt = service
            .create(&request.name, true, true)
            .map_err(credential_error)?;
        Ok(serde_json::json!({
            "vaultId": receipt.vault_id,
            "databaseRevision": receipt.database_revision,
            "vaultRevision": receipt.vault_revision,
        }))
    })
    .await
    .map_err(|_| internal("vault creation task failed"))?
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub(crate) struct VaultReferenceRequest {
    vault_id: String,
    new_name: Option<String>,
    confirmation_name: Option<String>,
    expected_vault_revision: Option<u64>,
}

#[tauri::command]
pub(crate) async fn vault_admin_use(
    state: State<'_, DesktopStorageState>,
    request: VaultReferenceRequest,
) -> Result<serde_json::Value, IpcError> {
    let service = state.vault.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let metadata = service
            .select(&request.vault_id)
            .map_err(credential_error)?;
        service
            .set_default(&metadata.id)
            .map_err(credential_error)?;
        Ok(vault_out(&metadata))
    })
    .await
    .map_err(|_| internal("vault selection task failed"))?
}

#[tauri::command]
pub(crate) async fn vault_admin_rename(
    state: State<'_, DesktopStorageState>,
    request: VaultReferenceRequest,
) -> Result<serde_json::Value, IpcError> {
    let service = state.vault.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let new_name = request.new_name.ok_or_else(|| ipc_error_named("validation", "new vault name is required"))?;
        let receipt = service.rename(&request.vault_id, &new_name).map_err(credential_error)?;
        Ok(serde_json::json!({"vaultId": receipt.vault_id, "databaseRevision": receipt.database_revision}))
    })
    .await
    .map_err(|_| internal("vault rename task failed"))?
}

#[tauri::command]
pub(crate) async fn vault_admin_remove(
    state: State<'_, DesktopStorageState>,
    request: VaultReferenceRequest,
) -> Result<serde_json::Value, IpcError> {
    let service = state.vault.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let confirmation = request.confirmation_name.ok_or_else(|| ipc_error_named("confirmation-required", "exact vault-name confirmation is required"))?;
        let expected = request.expected_vault_revision.ok_or_else(|| ipc_error_named("validation", "expected vault revision is required"))?;
        let receipt = service.remove(&request.vault_id, &confirmation, expected).map_err(credential_error)?;
        Ok(serde_json::json!({"vaultId": receipt.vault_id, "databaseRevision": receipt.database_revision}))
    })
    .await
    .map_err(|_| internal("vault removal task failed"))?
}

/// Non-secret fields plus per-operation secrets for a storage migration
/// request. `kind` selects the destination datastore; the passphrase and
/// any connection URLs are consumed in memory only and never persisted.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub(crate) struct StorageMigrationIpcRequest {
    profile_id: String,
    kind: String,
    data_file: Option<String>,
    database: Option<String>,
    database_collection: Option<String>,
    vault_collection: Option<String>,
    schema: Option<String>,
    allow_insecure_transport: Option<bool>,
    #[serde(deserialize_with = "deserialize_secret_string")]
    passphrase: SecretString,
    #[serde(default, deserialize_with = "deserialize_optional_secret_string")]
    source_database_url: Option<SecretString>,
    #[serde(default, deserialize_with = "deserialize_optional_secret_string")]
    destination_database_url: Option<SecretString>,
    /// Required by `migration_run`; previews never create artifacts.
    backup_path: Option<String>,
    config_dir: Option<String>,
}

impl StorageMigrationIpcRequest {
    fn into_service_request(
        self,
        confirmed: bool,
    ) -> Result<crate::modules::database::StorageMigrationRequest, IpcError> {
        let destination = storage_input_from_fields(
            &self.kind,
            self.data_file.as_deref(),
            self.database.as_deref(),
            self.database_collection.as_deref(),
            self.vault_collection.as_deref(),
            self.schema.as_deref(),
            self.allow_insecure_transport.unwrap_or(false),
        )?;
        let backup_path = if confirmed {
            self.backup_path
                .ok_or_else(|| ipc_error_named("validation", "backup path is required"))?
        } else {
            self.backup_path.unwrap_or_default()
        };
        Ok(crate::modules::database::StorageMigrationRequest {
            profile_id: self.profile_id,
            destination,
            passphrase: self.passphrase,
            source_database_url: self.source_database_url,
            destination_database_url: self.destination_database_url,
            backup_path,
            config_dir: self.config_dir,
            confirmed,
        })
    }
}

fn migration_error(error: crate::modules::database::StorageMigrationError) -> IpcError {
    use crate::modules::database::MigrationErrorCategory as Category;
    match error.category {
        Category::Validation => ipc_error_named("validation", error.message),
        Category::Missing => ipc_error_named("not-found", error.message),
        Category::Authentication => ipc_error_named("authentication", error.message),
        Category::AnchorMismatch | Category::Unsafe | Category::Unsupported => {
            ipc_error_named("unsafe", error.message)
        }
        Category::Conflict => ipc_error_named("conflict", error.message),
        Category::Cancelled => ipc_error_named("cancelled", error.message),
        Category::Ambiguous => ipc_error_named("ambiguous", error.message),
        Category::SourceChanged => ipc_error_named("source-changed", error.message),
        Category::Connection => ipc_error_named("connection", error.message),
        Category::Internal => internal(&error.message),
    }
}

/// Emitted as `trvaru://storage-migration-progress` while `migration_run`
/// advances between stages.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StorageMigrationProgress {
    stage: String,
    sequence: u32,
    total: u32,
}

#[tauri::command]
pub(crate) async fn migration_preview(
    state: State<'_, DesktopStorageState>,
    request: StorageMigrationIpcRequest,
) -> Result<serde_json::Value, IpcError> {
    let service = state.migration.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let request = request.into_service_request(false)?;
        let preview = service.preview(&request).map_err(migration_error)?;
        Ok(serde_json::json!({
            "profileId": preview.profile_id,
            "databaseId": preview.database_id,
            "databaseRevision": preview.database_revision,
            "vaultCount": preview.vault_count,
            "encryptedBytes": preview.encrypted_bytes,
            "vaultRevisions": preview.vault_revisions,
            "destinationState": preview.destination_state.as_str(),
            "destinationSummary": preview.destination_summary,
            "destinationDetail": preview.destination_detail,
            "previousRouting": storage_out(&preview.previous_routing),
            "destinationRouting": storage_out(&preview.destination_routing),
        }))
    })
    .await
    .map_err(|_| internal("storage migration preview task failed"))?
}

#[tauri::command]
pub(crate) async fn migration_run(
    app: tauri::AppHandle,
    state: State<'_, DesktopStorageState>,
    request: StorageMigrationIpcRequest,
) -> Result<serde_json::Value, IpcError> {
    let service = state.migration.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let request = request.into_service_request(true)?;
        // Calling `migration_run` after the preview confirmation is the
        // explicit confirmation; the service-level flag stays a second
        // fail-closed guard.
        let app_for_events = app.clone();
        let mut progress = move |event: crate::modules::onboarding::service::ProgressEvent| {
            let _ = tauri::Emitter::emit(
                &app_for_events,
                "trvaru://storage-migration-progress",
                StorageMigrationProgress {
                    stage: event.stage.to_owned(),
                    sequence: event.sequence,
                    total: event.total,
                },
            );
        };
        let receipt = service
            .run(
                &request,
                &crate::modules::onboarding::service::NeverCancelled,
                Some(&mut progress),
            )
            .map_err(migration_error)?;
        Ok(serde_json::json!({
            "profileId": receipt.profile_id,
            "databaseId": receipt.database_id,
            "databaseRevision": receipt.database_revision,
            "vaultCount": receipt.vault_count,
            "encryptedBytes": receipt.encrypted_bytes,
            "imported": receipt.imported,
            "previousRouting": storage_out(&receipt.previous_routing),
            "newRouting": storage_out(&receipt.new_routing),
            "backupPath": receipt.backup_path,
            "backupBytes": receipt.backup_bytes,
            "backupReadbackVerified": receipt.backup_readback_verified,
        }))
    })
    .await
    .map_err(|_| internal("storage migration run task failed"))?
}
