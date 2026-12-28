//! Production onboarding-service integration seam.
//!
//! This adapter maps CLI transport types onto the shared onboarding service.
//! It contains no cryptographic, persistence, filesystem, or validation logic.

use std::sync::Arc;

use crate::commands::init::backend::{
    BackendError, BackendErrorCategory, InitBackend, InitializationPreview, InitializationRequest,
    InitializationResult, InitializationVerification, InstallationQuery, InstallationState,
    OnboardingDefaults, OnboardingStatus, PassphrasePurpose, ProgressEvent, StorageConfiguration,
    StorageValidationInput, VaultValidationInput,
};
use crate::commands::init::model::StorageKind;
use crate::core::context::AppContext;
use crate::modules::database::remote::{DEFAULT_POSTGRES_SCHEMA, PostgresFlavor, RemoteTarget};
use crate::modules::onboarding::application::OnboardingService;
use crate::modules::onboarding::service::OnboardingEngine;
use crate::modules::onboarding::service::{
    CancellationToken, DestinationValidationInput, FailureCategory, IncompleteInspectionRequest,
    InitializationRequest as EngineRequest, ProgressEvent as EngineProgress, StorageSelection,
    storage_summary,
};
use crate::security::secrets::SecretString;

/// Returns the production backend composed in `bootstrap`.
pub(crate) fn production_backend(context: &AppContext) -> SharedInitBackend {
    SharedInitBackend {
        service: context
            .services()
            .onboarding_service::<OnboardingService>()
            .ok(),
    }
}

/// CLI adapter over the shared onboarding service.
pub(crate) struct SharedInitBackend {
    service: Option<Arc<OnboardingService>>,
}

impl SharedInitBackend {
    fn service(&self) -> Result<&OnboardingService, BackendError> {
        self.service.as_deref().ok_or_else(|| {
            BackendError::unavailable(
                "The shared Rust onboarding service is not composed. Initialization was not attempted.",
            )
        })
    }
}

/// Maps the stable field named by the current shared-engine message when the
/// engine itself does not carry typed field metadata.
///
/// This is interface-navigation metadata only. The engine remains the validation
/// authority; a missing or ambiguous match intentionally yields no field rather
/// than guessing. The patterns are ordered from most-specific cross-field
/// messages to broader single-field names, with destination-directory failures
/// before the bare "<name> file" patterns so a missing parent directory lands
/// on the editable path field.
fn infer_error_field(message: &str) -> Option<&'static str> {
    let text = message.to_ascii_lowercase();
    if text.contains("master and recovery passphrases") {
        Some("recoveryPassphrase")
    } else if text.contains("configuration directory") {
        Some("configDir")
    } else if text.contains("recovery file:")
        || text.contains("recovery kit directory")
        || text.contains("recovery directory")
    {
        Some("recoveryFile")
    } else if text.contains("data file:") || text.contains("storage directory") {
        Some("dataFile")
    } else if text.contains("key file:") || text.contains("owner key directory") {
        Some("keyFile")
    } else if text.contains("master passphrase confirmation") {
        Some("masterPassphraseConfirmation")
    } else if text.contains("recovery passphrase confirmation") {
        Some("recoveryPassphraseConfirmation")
    } else if text.contains("master passphrase") {
        Some("masterPassphrase")
    } else if text.contains("recovery passphrase") {
        Some("recoveryPassphrase")
    } else if text.contains("connection url")
        || text.contains("connection uri")
        || text.contains("connection string")
        || text.contains("insecure remote transport")
    {
        Some("databaseUrl")
    } else if text.contains("schema name") {
        Some("schema")
    } else if text.contains("recovery anchor") {
        Some("recoveryFile")
    } else if text.contains("key anchor") || text.contains("anchor file") {
        Some("keyFile")
    } else if text.contains("data lock")
        || text.contains("data file")
        || text.contains("storage directory")
    {
        Some("dataFile")
    } else if text.contains("recovery file") {
        Some("recoveryFile")
    } else if text.contains("key file") {
        Some("keyFile")
    } else if text.contains("database and vault collections") {
        Some("vaultCollection")
    } else if text.contains("database collection") {
        Some("databaseCollection")
    } else if text.contains("vault collection") {
        Some("vaultCollection")
    } else if text.contains("database name") {
        Some("database")
    } else if text.contains("vault name") {
        Some("vaultName")
    } else if text.contains("profile id") {
        Some("profileId")
    } else if text.contains("configuration directory")
        || text.contains("registry path")
        || text.contains("profile registry")
        || text.contains("initialization lock")
    {
        Some("configDir")
    } else {
        None
    }
}

/// User-facing message for a failed remote connection probe. Built only
/// from the probe's static detail strings (never the URL), so the message
/// cannot leak connection material. The standalone classification keys on
/// the exact static detail the storage probe emits for a deployment with
/// no replica-set/sharded topology whose transaction probe failed; the
/// "could not be proven" detail means the topology looked transactional
/// but the probe failed, so the server must not be called standalone.
fn remote_connection_failure_message(provider: &str, detail: &str) -> String {
    if detail == "connection string is invalid or its transport is not permitted" {
        format!(
            "{provider} connection URL is invalid or its transport is not permitted ({detail})."
        )
    } else {
        format!("{provider} server is unreachable or rejected the credentials ({detail}).")
    }
}

/// User-facing message for a reachable but unsupported remote deployment.
/// A standalone MongoDB server is named explicitly; a replica-set/sharded
/// topology whose transaction probe failed gets a generic capability message
/// so it is never mislabeled as standalone. Built only from the static
/// detail.
fn remote_unsupported_message(provider: &str, detail: &str) -> String {
    if detail.starts_with("server reachable; transactions not supported") {
        "This server is running standalone. Trvaru requires a replica set with transaction support. A one-member replica set is supported but has no failover.".to_owned()
    } else if detail
        == "server reachable; transaction capability could not be proven by the write-free transaction probe"
        && provider == "MongoDB"
    {
        // MongoDB wording is preserved verbatim: the replica-set guidance is
        // provider-specific remediation.
        "MongoDB deployment is not transaction-capable; Trvaru requires a replica set with proven transaction support. A one-member replica set is supported but has no failover.".to_owned()
    } else if detail.contains("could not be proven") {
        format!(
            "{provider} deployment is not transaction-capable; Trvaru requires a backend with proven transaction support."
        )
    } else {
        format!("{provider} deployment does not support required transactions")
    }
}

fn map_error_with_fallback(
    error: crate::modules::onboarding::service::OnboardingError,
    fallback_field: Option<&'static str>,
) -> BackendError {
    let category = match error.category {
        FailureCategory::Validation => BackendErrorCategory::Validation,
        FailureCategory::ExistingInstallation => BackendErrorCategory::ExistingInstallation,
        FailureCategory::UnsafeDestination => BackendErrorCategory::UnsafeDestination,
        FailureCategory::Connection => BackendErrorCategory::Connection,
        FailureCategory::UnsupportedStorage => BackendErrorCategory::UnsupportedStorage,
        FailureCategory::Authentication => BackendErrorCategory::Authentication,
        FailureCategory::Cancelled => BackendErrorCategory::Cancelled,
        FailureCategory::Conflict => BackendErrorCategory::Conflict,
        FailureCategory::Incomplete => BackendErrorCategory::Incomplete,
        FailureCategory::Ambiguous => BackendErrorCategory::Ambiguous,
        FailureCategory::Storage => BackendErrorCategory::Storage,
        FailureCategory::Internal => BackendErrorCategory::Internal,
    };
    let field = infer_error_field(&error.message).or(fallback_field);
    BackendError {
        category,
        field: field.map(str::to_owned),
        message: error.message,
    }
}

fn map_error(error: crate::modules::onboarding::service::OnboardingError) -> BackendError {
    map_error_with_fallback(error, None)
}

fn storage_selection_for(storage: &StorageConfiguration) -> StorageSelection {
    match storage {
        StorageConfiguration::Local { data_file } => StorageSelection::File {
            data_file: data_file.clone(),
        },
        StorageConfiguration::Remote {
            target,
            allow_insecure_transport,
        } => StorageSelection::Remote {
            target: target.clone(),
            allow_insecure_transport: *allow_insecure_transport,
        },
    }
}

fn engine_request(request: InitializationRequest) -> EngineRequest {
    let storage = storage_selection_for(&request.storage);
    EngineRequest {
        profile_id: Some(request.profile_id),
        storage,
        key_file: request.key_file,
        recovery_file: request.recovery_file,
        vault_name: request.vault.name,
        master_passphrase: request.secrets.master_passphrase,
        master_passphrase_confirmation: request.secrets.master_passphrase_confirmation,
        recovery_passphrase: request.secrets.recovery_passphrase,
        recovery_passphrase_confirmation: request.secrets.recovery_passphrase_confirmation,
        database_url: request.secrets.database_url,
        config_dir: request.config_dir,
    }
}

fn engine_request_validation_copy(request: &InitializationRequest) -> EngineRequest {
    EngineRequest {
        profile_id: Some(request.profile_id.clone()),
        storage: storage_selection_for(&request.storage),
        key_file: request.key_file.clone(),
        recovery_file: request.recovery_file.clone(),
        vault_name: request.vault.name.clone(),
        master_passphrase: request.secrets.master_passphrase.clone_secret(),
        master_passphrase_confirmation: request
            .secrets
            .master_passphrase_confirmation
            .clone_secret(),
        recovery_passphrase: request.secrets.recovery_passphrase.clone_secret(),
        recovery_passphrase_confirmation: request
            .secrets
            .recovery_passphrase_confirmation
            .clone_secret(),
        database_url: request
            .secrets
            .database_url
            .as_ref()
            .map(SecretString::clone_secret),
        config_dir: request.config_dir.clone(),
    }
}

fn storage_selection(input: &StorageValidationInput) -> StorageSelection {
    let remote = |target: RemoteTarget| StorageSelection::Remote {
        target,
        allow_insecure_transport: input.allow_insecure_transport,
    };
    match input.kind {
        StorageKind::Local => StorageSelection::File {
            data_file: input.data_file.clone().unwrap_or_default(),
        },
        StorageKind::MongoDb => remote(RemoteTarget::MongoDb {
            database: input.database.clone().unwrap_or_default(),
            database_collection: input.database_collection.clone().unwrap_or_default(),
            vault_collection: input.vault_collection.clone().unwrap_or_default(),
        }),
        StorageKind::PostgreSql => remote(RemoteTarget::Postgres {
            flavor: PostgresFlavor::Standard,
            schema: input
                .schema
                .clone()
                .unwrap_or_else(|| DEFAULT_POSTGRES_SCHEMA.to_owned()),
        }),
        StorageKind::Neon => remote(RemoteTarget::Postgres {
            flavor: PostgresFlavor::Neon,
            schema: input
                .schema
                .clone()
                .unwrap_or_else(|| DEFAULT_POSTGRES_SCHEMA.to_owned()),
        }),
    }
}

/// Diagnoses an already-registered installation from registry evidence only.
///
/// The registry owns the artifact locations of an installed profile, so a
/// second `init` must never judge a healthy installation by interface
/// defaults. A missing registered file is reported as incomplete with its
/// exact path; otherwise the installation is complete for this purpose.
fn registered_installation_status(
    current: Option<&str>,
    storage_file: Option<&str>,
    key_file: Option<&str>,
    storage_present: Option<bool>,
    key_present: Option<bool>,
) -> OnboardingStatus {
    let profile = current
        .map(|id| format!(" with profile '{id}'"))
        .unwrap_or_default();
    if storage_present == Some(false) || key_present == Some(false) {
        let (name, path) = if storage_present == Some(false) {
            ("encrypted datastore file", storage_file)
        } else {
            ("protected owner key file", key_file)
        };
        return OnboardingStatus {
            state: InstallationState::Incomplete,
            message: format!(
                "Trvaru is already initialized{profile}, but its registered {name} is missing{}.",
                path.map(|path| format!(": {path}")).unwrap_or_default(),
            ),
            guidance: vec![
                "Do not run init again at guessed destinations: restore the missing file from a verified copy, or inspect the registered profile before deciding how to proceed."
                    .to_owned(),
            ],
            retry_safe: false,
        };
    }
    OnboardingStatus {
        state: InstallationState::Configured,
        message: format!(
            "Trvaru is already initialized{profile}{}.",
            storage_file
                .map(|path| format!("; the existing datastore is {path}"))
                .unwrap_or_default(),
        ),
        guidance: vec![
            "Use the existing vault instead of running init again. To register another isolated instance, choose a different profile id and different artifact destinations."
                .to_owned(),
        ],
        retry_safe: false,
    }
}

impl InitBackend for SharedInitBackend {
    #[allow(clippy::too_many_lines)]
    fn status(&self, query: &InstallationQuery) -> Result<OnboardingStatus, BackendError> {
        let service = self.service()?;
        let value = service
            .engine()
            .onboarding_status(query.config_dir.as_deref());
        let current = value
            .get("currentProfile")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);

        let registry_installed = value
            .get("installed")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let configured_status = || OnboardingStatus {
            state: InstallationState::Configured,
            message: format!(
                "Trvaru is already initialized{}.",
                current
                    .clone()
                    .map(|id| format!(" with profile '{id}'"))
                    .unwrap_or_default()
            ),
            guidance: vec![
                "Open Trvaru or inspect the existing profile instead of initializing again."
                    .to_owned(),
            ],
            retry_safe: false,
        };

        // A registry entry is the only authority for where an installed
        // profile actually lives. Interface defaults are merely suggested
        // destinations for a new installation, so inspecting them on a second
        // run would misdiagnose a healthy vault as incomplete. Explicit
        // routing flags still win, because the caller asked about those exact
        // destinations.
        if registry_installed && !query.artifact_hints_explicit {
            return Ok(registered_installation_status(
                current.as_deref(),
                value
                    .get("currentProfileStorageFile")
                    .and_then(serde_json::Value::as_str),
                value
                    .get("currentProfileKeyFile")
                    .and_then(serde_json::Value::as_str),
                value
                    .get("storageFilePresent")
                    .and_then(serde_json::Value::as_bool),
                value
                    .get("keyFilePresent")
                    .and_then(serde_json::Value::as_bool),
            ));
        }

        let (Some(storage), Some(key_file), Some(recovery_file)) = (
            query.storage.clone(),
            query.key_file.clone(),
            query.recovery_file.clone(),
        ) else {
            return if registry_installed {
                Ok(configured_status())
            } else {
                Ok(OnboardingStatus {
                    state: InstallationState::NotConfigured,
                    message: "No existing Trvaru installation was detected.".to_owned(),
                    guidance: vec![],
                    retry_safe: true,
                })
            };
        };
        let engine_storage = match storage {
            StorageConfiguration::Local { data_file } => StorageSelection::File { data_file },
            StorageConfiguration::Remote {
                target,
                allow_insecure_transport,
            } => StorageSelection::Remote {
                target,
                allow_insecure_transport,
            },
        };
        let inspection = service
            .engine()
            .onboarding_inspect_incomplete(&IncompleteInspectionRequest {
                profile_id: query.profile_id.clone(),
                storage: Some(engine_storage),
                key_file: Some(key_file),
                recovery_file: Some(recovery_file),
                config_dir: query.config_dir.clone(),
                // The status gate runs before secret collection. For remote
                // storage this intentionally yields unknown server-side state
                // rather than inventing an unauthenticated inspection path.
                database_url: None,
            })
            .map_err(map_error)?;
        match inspection.assessment {
            "clean" if registry_installed => Ok(configured_status()),
            "clean" => Ok(OnboardingStatus {
                state: InstallationState::NotConfigured,
                message: "No existing Trvaru installation was detected.".to_owned(),
                guidance: vec![],
                retry_safe: true,
            }),
            "complete-no-incomplete-evidence" => Ok(configured_status()),
            "ambiguous-remote-server-unverified" if !registry_installed => Ok(OnboardingStatus {
                state: InstallationState::NotConfigured,
                message: "No local Trvaru installation was detected; remote datastore occupancy will be checked after the connection URL is supplied.".to_owned(),
                guidance: vec![],
                retry_safe: true,
            }),
            "partial-artifacts-coherent-retained" => Ok(OnboardingStatus {
                state: InstallationState::Incomplete,
                message: "Structurally consistent initialization artifacts exist, but no profile was registered.".to_owned(),
                guidance: vec![
                    "Retrying the same destinations will fail closed because they are occupied. Inspect, move, or remove those artifacts only after independent verification, or choose new protected destinations.".to_owned(),
                ],
                retry_safe: false,
            }),
            "stale-lock-manual-inspection" => Ok(OnboardingStatus {
                state: InstallationState::Incomplete,
                message: "Only initialization or storage lock remnants were detected; no key, recovery, datastore, anchor, or profile artifact exists.".to_owned(),
                guidance: vec![
                    "The initialization attempt itself will fail closed if a live process still holds the lock; otherwise the dead-owner lock is reconciled before retry.".to_owned(),
                ],
                retry_safe: true,
            }),
            "partial-artifacts-retained-unverified" => Ok(OnboardingStatus {
                state: InstallationState::Incomplete,
                message: "Initialization remnants exist but could not be verified.".to_owned(),
                guidance: vec![
                    "Verify that no initialization is running and inspect the protected artifacts manually before retrying; nothing is deleted automatically.".to_owned(),
                ],
                retry_safe: false,
            }),
            _ => Ok(OnboardingStatus {
                state: InstallationState::Incomplete,
                message: "The registered profile and expected initialization artifacts are incomplete or inconsistent.".to_owned(),
                guidance: vec![
                    "Inspect the protected artifacts manually before retrying; do not delete key, recovery, datastore, or anchor files unless you have independently verified they are redundant.".to_owned(),
                ],
                retry_safe: false,
            }),
        }
    }

    fn defaults(&self) -> Result<OnboardingDefaults, BackendError> {
        let service = self.service()?;
        let value = service.engine().onboarding_defaults();
        let get = |key: &str, fallback: &str| {
            value
                .get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or(fallback)
                .to_owned()
        };
        Ok(OnboardingDefaults {
            profile_id: get("profileId", "default"),
            data_file: get("dataFile", "./trvaru.vault"),
            key_file: get("keyFile", "./trvaru.key"),
            recovery_file: get("recoveryFile", "./trvaru.recovery"),
            vault_name: get("vaultName", "Personal"),
            database: get("database", "trvaru"),
            database_collection: get("databaseCollection", "trvaru_databases"),
            vault_collection: get("vaultCollection", "trvaru_vaults"),
            schema: get("schema", DEFAULT_POSTGRES_SCHEMA),
        })
    }

    fn validate_storage(
        &self,
        input: &StorageValidationInput,
        database_url: Option<&SecretString>,
    ) -> Result<(), BackendError> {
        let service = self.service()?;
        let selection = storage_selection(input);
        let storage_field =
            matches!(selection, StorageSelection::File { .. }).then_some("dataFile");
        service
            .engine()
            .onboarding_validate_storage(&selection, database_url)
            .map_err(|error| map_error_with_fallback(error, storage_field))?;
        // Every initialization file destination is validated here, before
        // any secret is collected, regardless of storage kind: a missing,
        // unsafe, or occupied parent lands on the editable destinations
        // step instead of failing only after the user has entered every
        // secret. The passphrase pairs are not known yet, so only the
        // destinations themselves are validated. The engine decides the
        // parent-chain rule per destination (application-owned defaults
        // may be a deeper securely-creatable chain; custom paths may rely
        // on at most one missing directory) and creates nothing.
        service
            .engine()
            .onboarding_validate_destinations(&DestinationValidationInput {
                storage: selection.clone(),
                key_file: input.key_file.clone(),
                recovery_file: input.recovery_file.clone(),
                config_dir: input.config_dir.clone(),
            })
            .map_err(|error| map_error_with_fallback(error, None))?;
        if let (
            StorageSelection::Remote {
                target,
                allow_insecure_transport,
            },
            Some(url),
        ) = (&selection, database_url)
        {
            let outcome =
                service
                    .engine()
                    .onboarding_test_connection(target, url, *allow_insecure_transport);
            let provider = target.provider_label();
            let detail = outcome
                .get("detail")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("remote datastore connection failed");
            if outcome.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
                return Err(BackendError::new(
                    BackendErrorCategory::Connection,
                    remote_connection_failure_message(provider, detail),
                )
                .with_field("databaseUrl"));
            }
            if outcome
                .get("transactionCapable")
                .and_then(serde_json::Value::as_bool)
                != Some(true)
            {
                return Err(BackendError::new(
                    BackendErrorCategory::UnsupportedStorage,
                    remote_unsupported_message(provider, detail),
                )
                .with_field("databaseUrl"));
            }
        }
        Ok(())
    }

    fn validate_vault(&self, input: &VaultValidationInput) -> Result<(), BackendError> {
        self.service()?
            .engine()
            .onboarding_validate_vault(&input.name)
            .map_err(|error| map_error_with_fallback(error, Some("vaultName")))
    }

    fn validate_passphrase(
        &self,
        purpose: PassphrasePurpose,
        passphrase: &SecretString,
        confirmation: &SecretString,
    ) -> Result<(), BackendError> {
        let fallback = match purpose {
            PassphrasePurpose::Master => "masterPassphrase",
            PassphrasePurpose::Recovery => "recoveryPassphrase",
        };
        self.service()?
            .engine()
            .onboarding_validate_passphrase_pair(
                passphrase,
                confirmation,
                matches!(purpose, PassphrasePurpose::Recovery),
            )
            .map_err(|error| map_error_with_fallback(error, Some(fallback)))
    }

    fn validate_recovery(
        &self,
        recovery_file: &str,
        master_passphrase: &SecretString,
        recovery_passphrase: &SecretString,
        recovery_passphrase_confirmation: &SecretString,
    ) -> Result<(), BackendError> {
        let service = self.service()?;
        service
            .engine()
            .onboarding_validate_recovery_configuration(
                recovery_file,
                recovery_passphrase,
                recovery_passphrase_confirmation,
            )
            .map_err(|error| map_error_with_fallback(error, Some("recoveryFile")))?;
        service
            .engine()
            .onboarding_validate_recovery(recovery_passphrase, master_passphrase)
            .map_err(|error| map_error_with_fallback(error, Some("recoveryPassphrase")))
    }

    fn passphrase_strength(
        &self,
        _purpose: PassphrasePurpose,
        passphrase: &SecretString,
    ) -> Result<serde_json::Value, BackendError> {
        self.service()?;
        Ok(OnboardingEngine::passphrase_strength(passphrase))
    }

    fn preview(
        &self,
        request: &InitializationRequest,
    ) -> Result<InitializationPreview, BackendError> {
        // The shared engine remains the validation authority. Secret fields
        // are explicitly cloned into short-lived zeroizing request storage
        // because this adapter must retain the original request for the
        // subsequent initialization call.
        let validation_request = engine_request_validation_copy(request);
        let preview = self
            .service()?
            .engine()
            .onboarding_preview(&validation_request)
            .map_err(map_error)?;
        Ok(InitializationPreview {
            summary_lines: vec![
                format!("Storage: {}", preview.storage_type),
                format!("Storage location: {}", preview.storage_location),
                format!("Vault name: {}", preview.vault_name),
                format!("Owner key file: {}", preview.key_file),
                format!("Recovery kit file: {}", preview.recovery_file),
                "Recovery kit: independently protected and verified".to_owned(),
            ],
        })
    }

    fn initialize(
        &self,
        request: InitializationRequest,
        cancellation: &dyn CancellationToken,
        progress: &mut dyn FnMut(ProgressEvent),
    ) -> Result<InitializationResult, BackendError> {
        let service = self.service()?;
        let storage_type = match &request.storage {
            StorageConfiguration::Local { .. } => StorageKind::Local,
            StorageConfiguration::Remote { target, .. } => match target {
                RemoteTarget::MongoDb { .. } => StorageKind::MongoDb,
                RemoteTarget::Postgres { flavor, .. } => match flavor {
                    PostgresFlavor::Standard => StorageKind::PostgreSql,
                    PostgresFlavor::Neon => StorageKind::Neon,
                },
            },
        };
        let storage_location = storage_summary(&storage_selection_for(&request.storage)).1;
        let key_file = request.key_file.clone();
        let recovery_file = request.recovery_file.clone();
        let engine_request = engine_request(request);
        let mut sink = |event: EngineProgress| {
            progress(ProgressEvent {
                stage: event.stage.to_owned(),
                stage_index: event.sequence as usize,
                stage_count: event.total as usize,
                message: event.stage.replace('-', " "),
            });
        };
        let receipt = service
            .engine()
            .onboarding_initialize(&engine_request, cancellation, Some(&mut sink))
            .map_err(map_error)?;
        Ok(InitializationResult {
            profile_id: receipt.profile_id,
            database_id: receipt.database_id,
            vault_id: receipt.vault_id,
            storage_type,
            storage_location,
            key_file,
            recovery_file,
            recovery_ready: receipt.recovery_ready,
            became_current: receipt.became_current,
            verification: InitializationVerification {
                key_file_authenticated: true,
                datastore_readback_authenticated: true,
                recovery_kit_authenticated: true,
                profile_selected: receipt.became_current,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        infer_error_field, map_error_with_fallback, registered_installation_status,
        remote_connection_failure_message, remote_unsupported_message,
    };
    use crate::commands::init::backend::{BackendErrorCategory, InstallationState};
    use crate::modules::onboarding::service::{FailureCategory, OnboardingError};

    fn error(message: &str) -> OnboardingError {
        OnboardingError {
            category: FailureCategory::Validation,
            message: message.to_owned(),
        }
    }

    #[test]
    fn engine_messages_map_to_navigation_fields_without_changing_engine_errors() {
        assert_eq!(
            infer_error_field("master and recovery passphrases must differ"),
            Some("recoveryPassphrase")
        );
        assert_eq!(
            infer_error_field("recovery passphrase confirmation does not match"),
            Some("recoveryPassphraseConfirmation")
        );
        assert_eq!(
            infer_error_field("database collection may contain only [A-Za-z0-9_-]"),
            Some("databaseCollection")
        );
        assert_eq!(
            infer_error_field("vault collection may contain only [A-Za-z0-9_-]"),
            Some("vaultCollection")
        );
        assert_eq!(
            infer_error_field("recovery file: parent directory does not exist"),
            Some("recoveryFile")
        );
        assert_eq!(
            infer_error_field("data file: parent directory does not exist"),
            Some("dataFile")
        );
        assert_eq!(
            infer_error_field("key file: parent directory does not exist"),
            Some("keyFile")
        );
        assert_eq!(infer_error_field("storage connection failed"), None);
    }

    #[test]
    fn operation_fallback_is_used_only_when_message_has_no_field() {
        let mapped =
            map_error_with_fallback(error("parent directory does not exist"), Some("dataFile"));
        assert_eq!(mapped.category, BackendErrorCategory::Validation);
        assert_eq!(mapped.field.as_deref(), Some("dataFile"));

        let explicit = map_error_with_fallback(error("key file path is invalid"), Some("dataFile"));
        assert_eq!(explicit.field.as_deref(), Some("keyFile"));
    }

    #[test]
    fn registered_profile_is_authoritative_over_interface_defaults() {
        let status = registered_installation_status(
            Some("default"),
            Some("/home/user/.local/share/trvaru/trvaru.vault"),
            Some("/home/user/.config/trvaru/trvaru.key"),
            Some(true),
            Some(true),
        );
        assert_eq!(status.state, InstallationState::Configured);
        assert!(status.message.contains("already initialized"));
        assert!(status.message.contains("trvaru.vault"));
        assert!(!status.retry_safe);
    }

    #[test]
    fn missing_registered_artifact_is_incomplete_and_names_its_path() {
        let status = registered_installation_status(
            Some("default"),
            Some("/data/trvaru.vault"),
            Some("/keys/trvaru.key"),
            Some(true),
            Some(false),
        );
        assert_eq!(status.state, InstallationState::Incomplete);
        assert!(status.message.contains("already initialized"));
        assert!(status.message.contains("/keys/trvaru.key"));
        assert!(!status.retry_safe);
    }

    #[test]
    fn missing_registered_datastore_is_incomplete_and_names_its_path() {
        let status = registered_installation_status(
            Some("default"),
            Some("/data/trvaru.vault"),
            Some("/keys/trvaru.key"),
            Some(false),
            Some(true),
        );
        assert_eq!(status.state, InstallationState::Incomplete);
        assert!(status.message.contains("/data/trvaru.vault"));
    }

    #[test]
    fn standalone_probe_detail_maps_to_the_explained_standalone_message() {
        // The exact static detail emitted by the storage probe for a
        // standalone deployment must surface the deployment explanation,
        // naming standalone and the supported one-member replica set.
        let message = remote_unsupported_message(
            "MongoDB",
            "server reachable; transactions not supported by the write-free transaction probe (standalone deployment; a single-member replica set is different and is supported)",
        );
        assert_eq!(
            message,
            "This server is running standalone. Trvaru requires a replica set with transaction support. A one-member replica set is supported but has no failover."
        );
        assert!(!message.contains("mongodb://"));
    }

    #[test]
    fn unproven_probe_detail_is_never_labeled_standalone() {
        // Replica-set/sharded topology whose transaction probe failed:
        // the server must not be called standalone.
        let message = remote_unsupported_message(
            "MongoDB",
            "server reachable; transaction capability could not be proven by the write-free transaction probe",
        );
        assert!(!message.contains("running standalone"));
        assert!(message.contains("not transaction-capable"));
        assert!(message.contains("one-member replica set is supported"));
        assert!(!message.contains("mongodb://"));
    }

    #[test]
    fn connection_failure_details_keep_distinct_sanitized_messages() {
        let invalid = remote_connection_failure_message(
            "MongoDB",
            "connection string is invalid or its transport is not permitted",
        );
        let unreachable = remote_connection_failure_message(
            "MongoDB",
            "server unreachable or authentication failed",
        );
        assert!(invalid.contains("invalid"));
        assert!(unreachable.contains("unreachable"));
        assert_ne!(invalid, unreachable);
        for message in [&invalid, &unreachable] {
            assert!(!message.contains("mongodb://"));
            assert!(!message.contains("canary"));
        }
    }
}
