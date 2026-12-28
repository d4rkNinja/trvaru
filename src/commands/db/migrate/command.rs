//! Execution adapter for `trvaru db migrate`.
//!
//! Moves one profile's encrypted database to different storage through the
//! shared migration service: records are copied verbatim (same ids,
//! revisions, envelopes — nothing re-encrypted), a verified create-only
//! backup is written first, and only the profile's non-secret routing is
//! switched. Secret input (passphrase, per-operation connection URLs) is
//! collected interactively or as documented stdin frames in a fixed order:
//! passphrase, source URL (remote source only), destination URL (remote
//! destination only).

use clap::ArgMatches;
use serde_json::{Value, json};

use crate::commands::support::credential::{confirm_interactive, explicit, flag, json_requested};
use crate::commands::support::storage_ops::{profile_storage_input, storage_json};
use crate::core::context::AppContext;
use crate::core::contracts::{CommandInvocation, CommandOutcome};
use crate::core::errors::{AppError, ErrorCode};
use crate::modules::database::{
    DestinationState, MigrationErrorCategory, StorageMigrationError, StorageMigrationRequest,
    StorageMigrationService,
};
use crate::modules::profile::registry::ProfileStorage;
use crate::modules::profile::{ProfileService, ProfileStorageInput};
use crate::presentation::terminal::sanitize_control_text;
use crate::security::secrets::SecretString;

fn usage(message: impl Into<String>) -> AppError {
    AppError::usage(message)
}

fn config_dir(matches: &ArgMatches) -> Option<String> {
    explicit(matches, "config-dir").or_else(|| explicit(matches, "profile-config-dir"))
}

fn migration_error(error: StorageMigrationError) -> AppError {
    let (code, message) = match error.category {
        MigrationErrorCategory::Validation => (ErrorCode::UsageError, error.message),
        MigrationErrorCategory::Missing => (ErrorCode::CredentialMissing, error.message),
        MigrationErrorCategory::Authentication => (ErrorCode::AuthenticationFailed, error.message),
        MigrationErrorCategory::AnchorMismatch | MigrationErrorCategory::Unsafe => {
            (ErrorCode::SecurityIntegrityFailure, error.message)
        }
        MigrationErrorCategory::Ambiguous => (ErrorCode::SecurityIntegrityFailure, error.message),
        MigrationErrorCategory::Conflict | MigrationErrorCategory::SourceChanged => {
            (ErrorCode::RevisionConflict, error.message)
        }
        MigrationErrorCategory::Connection | MigrationErrorCategory::Unsupported => {
            (ErrorCode::DatastoreFailure, error.message)
        }
        MigrationErrorCategory::Cancelled | MigrationErrorCategory::Internal => {
            (ErrorCode::UnclassifiedFailure, error.message)
        }
    };
    AppError::new(code, sanitize_control_text(&message))
}

fn prompt_secret(label: &str) -> Result<SecretString, AppError> {
    dialoguer::Password::new()
        .with_prompt(label)
        .interact()
        .map(SecretString::new)
        .map_err(|_| usage(format!("{label} could not be read from the terminal")))
}

/// Collects the operation's secrets in the documented frame order:
/// passphrase, source URL (remote source only), destination URL (remote
/// destination only). The count is derived from the resolved source routing
/// and the requested destination, never from input length.
fn collect_secrets(
    source_is_remote: bool,
    destination_is_remote: bool,
    source_url_label: &str,
    destination_url_label: &str,
) -> Result<(SecretString, Option<SecretString>, Option<SecretString>), AppError> {
    let interactive = std::io::IsTerminal::is_terminal(&std::io::stdin())
        && std::io::IsTerminal::is_terminal(&std::io::stdout());
    if interactive {
        let passphrase = prompt_secret("Key-file passphrase")?;
        let source_url = if source_is_remote {
            Some(prompt_secret(source_url_label)?)
        } else {
            None
        };
        let destination_url = if destination_is_remote {
            Some(prompt_secret(destination_url_label)?)
        } else {
            None
        };
        return Ok((passphrase, source_url, destination_url));
    }
    let frame_count = 1 + usize::from(source_is_remote) + usize::from(destination_is_remote);
    let mut stdin = std::io::stdin().lock();
    let mut frames = crate::commands::init::frames::read_secret_frames(&mut stdin, frame_count)
        .map_err(|error| usage(error.message()))?;
    let passphrase = frames.remove(0);
    let source_url = if source_is_remote {
        Some(frames.remove(0))
    } else {
        None
    };
    let destination_url = if destination_is_remote {
        Some(frames.remove(0))
    } else {
        None
    };
    Ok((passphrase, source_url, destination_url))
}

fn preview_json(preview: &crate::modules::database::StorageMigrationPreview) -> Value {
    json!({
        "preview": true,
        "profileId": sanitize_control_text(&preview.profile_id),
        "databaseId": sanitize_control_text(&preview.database_id),
        "databaseRevision": preview.database_revision,
        "vaultCount": preview.vault_count,
        "encryptedBytes": preview.encrypted_bytes,
        "destinationState": preview.destination_state.as_str(),
        "destination": preview.destination_summary,
        "destinationDetail": sanitize_control_text(&preview.destination_detail),
        "previousRouting": storage_json(&preview.previous_routing),
        "destinationRouting": storage_json(&preview.destination_routing),
    })
}

fn preview_text(preview: &crate::modules::database::StorageMigrationPreview) -> String {
    format!(
        "Migration preview\n\
         profile: {}\n\
         database: {} (revision {})\n\
         vaults: {}\n\
         encrypted bytes: {}\n\
         destination: {}\n\
         destination state: {} — {}",
        sanitize_control_text(&preview.profile_id),
        sanitize_control_text(&preview.database_id),
        preview.database_revision,
        preview.vault_count,
        preview.encrypted_bytes,
        sanitize_control_text(&preview.destination_summary),
        preview.destination_state.as_str(),
        sanitize_control_text(&preview.destination_detail),
    )
}

#[allow(clippy::too_many_lines)] // One adapter keeps frame ordering, preview, confirmation, and receipt mapping explicit.
pub(crate) fn execute(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let source_profile_id = matches
        .get_one::<String>("source-profile")
        .ok_or_else(|| usage("--source-profile is required"))?
        .clone();
    let destination_input = profile_storage_input(matches)?;
    let preview_only = flag(matches, "preview");
    let backup_path = explicit(matches, "backup");
    let confirmed = flag(matches, "yes");
    let config_dir = config_dir(matches);

    let profiles = context.services().profile_service::<ProfileService>()?;
    let migrations = context
        .services()
        .storage_migration_service::<StorageMigrationService>()?;

    // Resolve the source profile's non-secret routing first: it decides how
    // many secret frames are read and in which order.
    let source_profile = profiles
        .status(config_dir.as_deref(), Some(&source_profile_id))
        .map_err(crate::commands::support::storage_ops::profile_error)?;
    let source_is_remote = matches!(source_profile.storage, ProfileStorage::Remote(_));
    let destination_is_remote = matches!(destination_input, ProfileStorageInput::Remote { .. });
    let source_url_label = match &source_profile.storage {
        ProfileStorage::Remote(target) => {
            format!(
                "{} connection URL (source profile)",
                target.provider_label()
            )
        }
        ProfileStorage::File { .. } => "source connection URL".to_owned(),
    };
    let destination_url_label = match &destination_input {
        ProfileStorageInput::Remote { target, .. } => {
            format!("{} connection URL (destination)", target.provider_label())
        }
        ProfileStorageInput::File { .. } => "destination connection URL".to_owned(),
    };

    let (passphrase, source_database_url, destination_database_url) = collect_secrets(
        source_is_remote,
        destination_is_remote,
        &source_url_label,
        &destination_url_label,
    )?;

    let request = StorageMigrationRequest {
        profile_id: source_profile_id.clone(),
        destination: destination_input,
        passphrase,
        source_database_url,
        destination_database_url,
        backup_path: backup_path.clone().unwrap_or_default(),
        config_dir: config_dir.clone(),
        confirmed,
    };
    let json = json_requested(matches, invocation.json_requested());

    // Every migration path previews first: the operator (or automation)
    // sees authenticated counts and the destination verdict before any run.
    let preview = migrations.preview(&request).map_err(migration_error)?;
    if preview_only {
        if json {
            return Ok(CommandOutcome::with_stdout(format!(
                "{}\n",
                serde_json::to_string_pretty(&preview_json(&preview))
                    .map_err(|_| AppError::internal("JSON serialization failed"))?
            )));
        }
        return Ok(CommandOutcome::with_stdout(format!(
            "{}\n",
            preview_text(&preview)
        )));
    }

    if preview.destination_state == DestinationState::Conflicting {
        return Err(migration_error(StorageMigrationError {
            category: MigrationErrorCategory::Conflict,
            message: preview.destination_detail.clone(),
        }));
    }

    if !json {
        eprintln!("{}", preview_text(&preview));
    }
    if !confirmed {
        let proceed = confirm_interactive(
            &format!(
                "Move storage for profile {source_profile_id} to {}?",
                preview.destination_summary
            ),
            &["--yes"],
        )?;
        if !proceed {
            return Err(AppError::new(
                ErrorCode::ConfirmationRequired,
                "migration declined",
            ));
        }
    }
    let backup_path =
        backup_path.ok_or_else(|| usage("--backup is required to run a migration"))?;

    let request = StorageMigrationRequest {
        backup_path,
        confirmed: true,
        ..request
    };
    let interactive = std::io::IsTerminal::is_terminal(&std::io::stderr()) && !json;
    let mut progress = move |event: crate::modules::onboarding::service::ProgressEvent| {
        if interactive {
            eprintln!(
                "  [{}/{}] {}",
                event.sequence,
                event.total,
                sanitize_control_text(event.stage)
            );
        }
    };
    let receipt = migrations
        .run(
            &request,
            &crate::modules::onboarding::service::NeverCancelled,
            Some(&mut progress),
        )
        .map_err(migration_error)?;

    if json {
        return Ok(CommandOutcome::with_stdout(format!(
            "{}\n",
            serde_json::to_string_pretty(&json!({
                "profileId": sanitize_control_text(&receipt.profile_id),
                "databaseId": sanitize_control_text(&receipt.database_id),
                "databaseRevision": receipt.database_revision,
                "vaultCount": receipt.vault_count,
                "encryptedBytes": receipt.encrypted_bytes,
                "imported": receipt.imported,
                "previousRouting": storage_json(&receipt.previous_routing),
                "newRouting": storage_json(&receipt.new_routing),
                "backupPath": sanitize_control_text(&receipt.backup_path),
                "backupBytes": receipt.backup_bytes,
                "backupReadbackVerified": receipt.backup_readback_verified,
            }))
            .map_err(|_| AppError::internal("JSON serialization failed"))?
        )));
    }
    Ok(CommandOutcome::with_stdout(format!(
        "Migrated database {} for profile {} ({} vaults, {} encrypted bytes{}).\n\
         Backup: {} ({} bytes, verified).\n\
         The source storage was left untouched; to roll back, migrate the profile back to its previous routing.\n",
        sanitize_control_text(&receipt.database_id),
        sanitize_control_text(&receipt.profile_id),
        receipt.vault_count,
        receipt.encrypted_bytes,
        if receipt.imported {
            ""
        } else {
            ", import skipped — destination already held this exact snapshot"
        },
        sanitize_control_text(&receipt.backup_path),
        receipt.backup_bytes,
    )))
}
