//! Shared thin-adapter helpers for portable workspace CLI routes.
//!
//! This module only maps parsed arguments onto `WorkspaceService` requests and
//! renders typed results. Layout, discovery, cryptography, archive safety, and
//! persistence rules stay in the shared engine.

use std::io::IsTerminal;
use std::path::PathBuf;
use std::sync::Arc;

use clap::ArgMatches;
use dialoguer::Password;
use serde_json::{Value, json};

use crate::commands::init::frames::read_secret_frames;
use crate::core::context::AppContext;
use crate::core::contracts::CommandOutcome;
use crate::core::errors::{AppError, ErrorCode};
use crate::modules::workspace::{
    CreateWorkspaceRequest, ExportMode, ImportActivationFailure, ImportReceipt, ImportRequest,
    ImportStatus, KeyLocationReceipt, KeyLocationRequest, MigrateWorkspaceRequest,
    OpenWorkspaceRequest, RelocateWorkspaceRequest, WorkspaceExportRequest, WorkspaceFailure,
    WorkspaceInfo, WorkspaceRelocation, WorkspaceService, WorkspaceSummary, WorkspaceVerification,
};
use crate::security::secrets::SecretString;
use crate::shared::time::format_canonical_timestamp;

pub(crate) fn service(context: &AppContext) -> Result<Arc<WorkspaceService>, AppError> {
    context.services().workspace_service::<WorkspaceService>()
}

/// Maps typed workspace failures onto the stable CLI error classes.
#[allow(clippy::needless_pass_by_value)] // Used directly as a map_err adapter.
pub(crate) fn workspace_error(error: crate::modules::workspace::WorkspaceError) -> AppError {
    let code = match error.kind() {
        WorkspaceFailure::Validation => ErrorCode::UsageError,
        WorkspaceFailure::NotFound => ErrorCode::CredentialMissing,
        WorkspaceFailure::MissingOwnerKey
        | WorkspaceFailure::IncorrectOwnerKey
        | WorkspaceFailure::LockedOwnerKey
        | WorkspaceFailure::Authentication => ErrorCode::AuthenticationFailed,
        WorkspaceFailure::Corrupted
        | WorkspaceFailure::UnsupportedVersion
        | WorkspaceFailure::Inaccessible
        | WorkspaceFailure::Unsafe => ErrorCode::SecurityIntegrityFailure,
        WorkspaceFailure::Conflict => ErrorCode::RevisionConflict,
        WorkspaceFailure::Storage => ErrorCode::DatastoreFailure,
        WorkspaceFailure::Unsupported | WorkspaceFailure::Internal => {
            ErrorCode::UnclassifiedFailure
        }
    };
    AppError::new(code, error.message().to_owned())
}

fn terminal() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

fn read_frames(count: usize) -> Result<Vec<SecretString>, AppError> {
    let mut stdin = std::io::stdin().lock();
    read_secret_frames(&mut stdin, count).map_err(|error| AppError::usage(error.message()))
}

fn prompt_pair(label: &str) -> Result<(SecretString, SecretString), AppError> {
    let value = Password::new()
        .with_prompt(label)
        .with_confirmation("Confirm passphrase", "Passphrases do not match")
        .interact()
        .map_err(|_| AppError::usage("the passphrase could not be read from the terminal"))?;
    Ok((SecretString::new(value.clone()), SecretString::new(value)))
}

fn creation_passphrases(
    matches: &ArgMatches,
) -> Result<(SecretString, SecretString, SecretString, SecretString), AppError> {
    if matches.get_flag("passphrase-stdin") {
        let mut frames = read_frames(4)?.into_iter();
        return Ok((
            frames
                .next()
                .unwrap_or_else(|| SecretString::new(String::new())),
            frames
                .next()
                .unwrap_or_else(|| SecretString::new(String::new())),
            frames
                .next()
                .unwrap_or_else(|| SecretString::new(String::new())),
            frames
                .next()
                .unwrap_or_else(|| SecretString::new(String::new())),
        ));
    }
    if !terminal() {
        return Err(AppError::usage(
            "non-interactive workspace creation requires --passphrase-stdin with four protected frames: master, confirmation, recovery, confirmation",
        ));
    }
    let (master, master_confirmation) = prompt_pair("Master passphrase")?;
    let (recovery, recovery_confirmation) = prompt_pair("Recovery kit passphrase")?;
    Ok((master, master_confirmation, recovery, recovery_confirmation))
}

fn optional_passphrase(matches: &ArgMatches) -> Result<Option<SecretString>, AppError> {
    if matches.get_flag("passphrase-stdin") {
        return Ok(read_frames(1)?.into_iter().next());
    }
    if !terminal() {
        return Ok(None);
    }
    let value = Password::new()
        .with_prompt("Owner key passphrase (Enter to skip)")
        .allow_empty_password(true)
        .interact()
        .map_err(|_| AppError::usage("the passphrase could not be read from the terminal"))?;
    if value.is_empty() {
        Ok(None)
    } else {
        Ok(Some(SecretString::new(value)))
    }
}

fn path_option(matches: &ArgMatches, id: &str) -> Option<PathBuf> {
    matches.get_one::<String>(id).map(PathBuf::from)
}

fn positional(matches: &ArgMatches, id: &str) -> Option<PathBuf> {
    matches.get_one::<String>(id).map(PathBuf::from)
}

fn json_requested(matches: &ArgMatches) -> bool {
    matches.try_contains_id("json").unwrap_or(false) && matches.get_flag("json")
}

fn summary_json(summary: &WorkspaceSummary) -> Value {
    json!({
        "path": summary.path,
        "workspaceId": summary.workspace_id,
        "label": summary.label,
        "formatVersion": summary.format_version,
        "profileId": summary.profile_id,
        "databaseId": summary.database_id,
        "ownerKeyMode": summary.owner_key_mode,
        "ownerKeyPath": summary.owner_key_path,
        "ownerKeyPresent": summary.owner_key_present,
        "unlocked": summary.unlocked,
        "active": summary.active,
    })
}

fn summary_text(summary: &WorkspaceSummary) -> String {
    let mut lines = vec![
        format!("Workspace: {}", summary.label),
        format!("Identifier: {}", summary.workspace_id),
        format!("Location: {}", summary.path),
        format!("Format version: {}", summary.format_version),
        format!(
            "Owner key: {} ({})",
            summary.owner_key_mode,
            if summary.owner_key_present {
                "available"
            } else {
                "missing"
            }
        ),
        format!("Unlocked: {}", if summary.unlocked { "yes" } else { "no" }),
        format!(
            "Active on this machine: {}",
            if summary.active { "yes" } else { "no" }
        ),
    ];
    if let Some(key) = &summary.owner_key_path {
        lines.push(format!("Owner key location: {key}"));
    }
    if let Some(database) = &summary.database_id {
        lines.push(format!("Database: {database}"));
    }
    lines.join("\n")
}

fn render_summary(
    matches: &ArgMatches,
    summary: &WorkspaceSummary,
) -> Result<CommandOutcome, AppError> {
    if json_requested(matches) {
        crate::commands::support::credential::json_outcome(&summary_json(summary))
    } else {
        Ok(crate::commands::support::credential::text_outcome(
            summary_text(summary),
        ))
    }
}

pub(crate) fn run_create(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let path = path_option(matches, "path")
        .ok_or_else(|| AppError::usage("--path is required to create a workspace"))?;
    let label = matches
        .get_one::<String>("label")
        .cloned()
        .unwrap_or_else(|| {
            path.file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.is_empty())
                .unwrap_or("Workspace")
                .to_owned()
        });
    let vault_name = matches
        .get_one::<String>("vault-name")
        .cloned()
        .unwrap_or_else(|| "Personal".to_owned());
    let (master, master_confirmation, recovery, recovery_confirmation) =
        creation_passphrases(matches)?;
    let summary = service(context)?
        .create(&CreateWorkspaceRequest {
            path,
            key_path: path_option(matches, "key-path"),
            recovery_path: path_option(matches, "recovery-path"),
            label,
            vault_name,
            profile_id: matches.get_one::<String>("profile").cloned(),
            master_passphrase: master,
            master_confirmation,
            recovery_passphrase: recovery,
            recovery_confirmation,
        })
        .map_err(workspace_error)?;
    render_summary(matches, &summary)
}

pub(crate) fn run_open(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let service = service(context)?;
    let path = positional(matches, "path")
        .or_else(|| path_option(matches, "path"))
        .or_else(|| {
            service
                .active_workspace()
                .ok()
                .flatten()
                .map(|active| PathBuf::from(active.path))
        })
        .ok_or_else(|| {
            AppError::usage("a workspace path is required when no workspace is active")
        })?;
    let passphrase = optional_passphrase(matches)?;
    let summary = service
        .open(&OpenWorkspaceRequest {
            path,
            key_path: path_option(matches, "key"),
            passphrase,
            vault_id: matches.get_one::<String>("vault").cloned(),
            activate: !matches.get_flag("no-activate"),
        })
        .map_err(workspace_error)?;
    render_summary(matches, &summary)
}

pub(crate) fn run_list(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let entries = service(context)?.list().map_err(workspace_error)?;
    if json_requested(matches) {
        let values = entries
            .iter()
            .map(|entry| {
                json!({
                    "workspaceId": entry.workspace_id,
                    "label": entry.label,
                    "path": entry.path,
                    "active": entry.active,
                    "exists": entry.exists,
                    "ownerKeyPresent": entry.owner_key_present,
                    "lastOpenedAt": entry.last_opened_at,
                })
            })
            .collect::<Vec<_>>();
        crate::commands::support::credential::json_outcome(&json!({ "workspaces": values }))
    } else if entries.is_empty() {
        Ok(crate::commands::support::credential::text_outcome(
            "No workspaces are known on this machine. Create one with 'trvaru workspace create --path <directory>' or open an existing directory.",
        ))
    } else {
        let lines = entries
            .iter()
            .map(|entry| {
                format!(
                    "{} {}\n  {}  {}\n  last opened {}  owner key {}",
                    if entry.active { "*" } else { " " },
                    entry.label,
                    entry.workspace_id,
                    entry.path,
                    entry.last_opened_at,
                    match entry.owner_key_present {
                        Some(true) => "available",
                        Some(false) => "missing",
                        None => "not inspected",
                    }
                )
            })
            .collect::<Vec<_>>();
        Ok(crate::commands::support::credential::text_outcome(
            lines.join("\n\n"),
        ))
    }
}

fn info_json(info: &WorkspaceInfo) -> Value {
    json!({
        "path": info.path,
        "workspaceId": info.workspace_id,
        "label": info.label,
        "formatVersion": info.format_version,
        "createdAt": info.created_at,
        "updatedAt": info.updated_at,
        "active": info.active,
        "ownerKeyMode": info.owner_key_mode,
        "ownerKeyPath": info.owner_key_path,
        "ownerKeyPresent": info.owner_key_present,
        "ownerKeyStatus": info.owner_key_status,
        "profileId": info.profile_id,
        "databaseId": info.database_id,
        "databaseRevision": info.database_revision,
        "vaultCount": info.vault_count,
        "storagePresent": info.storage_present,
        "anchorPresent": info.anchor_present,
        "corrupted": info.corrupted,
        "fileCount": info.file_count,
        "totalBytes": info.total_bytes,
    })
}

pub(crate) fn run_info(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let info = service(context)?
        .info(positional(matches, "path").as_deref())
        .map_err(workspace_error)?;
    if json_requested(matches) {
        return crate::commands::support::credential::json_outcome(&info_json(&info));
    }
    let text = [
        format!("Workspace: {} ({})", info.label, info.workspace_id),
        format!("Location: {}", info.path),
        format!(
            "Format version: {}  created {}  updated {}",
            info.format_version, info.created_at, info.updated_at
        ),
        format!(
            "Active on this machine: {}",
            if info.active { "yes" } else { "no" }
        ),
        format!(
            "Owner key: {} ({}) - {}",
            info.owner_key_mode,
            info.owner_key_status,
            info.owner_key_path.as_deref().unwrap_or("no path")
        ),
        format!(
            "Profile: {}  database: {}",
            info.profile_id.as_deref().unwrap_or("none"),
            info.database_id.as_deref().unwrap_or("none")
        ),
        format!(
            "Database revision: {}  vaults: {}",
            info.database_revision
                .map_or_else(|| "unknown".to_owned(), |value| value.to_string()),
            info.vault_count
                .map_or_else(|| "unknown".to_owned(), |value| value.to_string())
        ),
        format!(
            "Storage file present: {}  anchor present: {}  corrupted: {}",
            info.storage_present, info.anchor_present, info.corrupted
        ),
        format!("Files: {}  bytes: {}", info.file_count, info.total_bytes),
    ]
    .join("\n");
    Ok(crate::commands::support::credential::text_outcome(text))
}

fn verification_json(report: &WorkspaceVerification) -> Value {
    json!({
        "ok": report.ok,
        "workspaceId": report.workspace_id,
        "ownerKey": report.owner_key,
        "unlocked": report.unlocked,
        "authenticated": report.authenticated,
        "mode": report.mode,
        "checks": report.checks.iter().map(|check| json!({
            "name": check.name,
            "status": check.status,
            "detail": check.detail,
        })).collect::<Vec<_>>(),
    })
}

pub(crate) fn run_verify(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let passphrase = optional_passphrase(matches)?;
    let report = service(context)?
        .verify(positional(matches, "path").as_deref(), passphrase.as_ref())
        .map_err(workspace_error)?;
    let rendered = if json_requested(matches) {
        serde_json::to_string(&verification_json(&report)).unwrap_or_default()
    } else {
        let mut lines = vec![format!(
            "Workspace verification: {}",
            if report.ok { "PASS" } else { "FAIL" }
        )];
        for check in &report.checks {
            lines.push(format!(
                "  [{}] {} - {}",
                check.status, check.name, check.detail
            ));
        }
        lines.join("\n")
    };
    let exit = if report.ok {
        0
    } else {
        i32::from(ErrorCode::SecurityIntegrityFailure.exit_code())
    };
    Ok(CommandOutcome::with_exit_code(exit, Some(rendered)))
}

pub(crate) fn run_switch(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let workspace_id = matches
        .get_one::<String>("workspace-id")
        .ok_or_else(|| AppError::usage("a workspace identifier is required"))?;
    let summary = service(context)?
        .switch(workspace_id)
        .map_err(workspace_error)?;
    render_summary(matches, &summary)
}

fn relocation_json(receipt: &WorkspaceRelocation) -> Value {
    json!({
        "workspaceId": receipt.workspace_id,
        "source": receipt.source,
        "destination": receipt.destination,
        "files": receipt.files,
        "bytes": receipt.bytes,
        "verified": receipt.verified,
        "sourceRemoved": receipt.source_removed,
    })
}

pub(crate) fn run_move(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let destination = positional(matches, "destination")
        .ok_or_else(|| AppError::usage("a destination path is required"))?;
    let receipt = service(context)?
        .relocate(&RelocateWorkspaceRequest {
            source: path_option(matches, "source"),
            destination,
            remove_source: matches.get_flag("remove-source"),
            confirmed: matches.get_flag("yes"),
        })
        .map_err(workspace_error)?;
    if json_requested(matches) {
        return crate::commands::support::credential::json_outcome(&relocation_json(&receipt));
    }
    Ok(crate::commands::support::credential::text_outcome(format!(
        "Workspace moved and verified.\nFrom: {}\nTo: {}\nFiles: {}  bytes: {}\nOriginal removed: {}",
        receipt.source, receipt.destination, receipt.files, receipt.bytes, receipt.source_removed
    )))
}

pub(crate) fn run_export(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let service = service(context)?;
    let workspace = path_option(matches, "workspace");
    let output = if let Some(output) = positional(matches, "output") {
        output
    } else {
        let root = workspace
            .clone()
            .or_else(|| {
                service
                    .active_workspace()
                    .ok()
                    .flatten()
                    .map(|active| PathBuf::from(active.path))
            })
            .ok_or_else(|| {
                AppError::usage("no output path was given and no workspace is active")
            })?;
        let date = format_canonical_timestamp(context.clock().now()).map_or_else(
            || "unknown-date".to_owned(),
            |timestamp| timestamp[..10].to_owned(),
        );
        root.join("exports")
            .join(format!("trvaru-workspace-{date}.zip"))
    };
    let mode = matches
        .get_one::<String>("mode")
        .map_or(ExportMode::Encrypted, |value| {
            ExportMode::parse(value).unwrap_or(ExportMode::Encrypted)
        });
    let receipt = service
        .export(&WorkspaceExportRequest {
            workspace,
            output,
            mode,
            overwrite: matches.get_flag("overwrite"),
        })
        .map_err(workspace_error)?;
    if json_requested(matches) {
        return crate::commands::support::credential::json_outcome(&json!({
            "path": receipt.path,
            "workspaceId": receipt.workspace_id,
            "mode": receipt.mode,
            "files": receipt.files,
            "bytes": receipt.bytes,
            "archiveBytes": receipt.archive_bytes,
        }));
    }
    Ok(crate::commands::support::credential::text_outcome(format!(
        "Workspace exported ({} mode).\nArchive: {}\nFiles: {}  workspace bytes: {}  archive bytes: {}\nOwner keys are never included.",
        receipt.mode, receipt.path, receipt.files, receipt.bytes, receipt.archive_bytes
    )))
}

fn import_key_note(receipt: &ImportReceipt) -> Option<String> {
    // Import-only deliberately ignores --key: registration happens through
    // locate-key (or a later --open import). Name that contract in the
    // result whenever the caller supplied a key without --open, so exit 0
    // never reads as "key registered".
    if receipt.key_supplied && !receipt.activation_requested {
        Some(format!(
            "supplied --key was not registered or selected (import-only; no --open): register it with 'workspace locate-key <owner-key-path> --workspace {}', then verify or open the workspace",
            receipt.path
        ))
    } else {
        None
    }
}

fn import_json(receipt: &ImportReceipt) -> Value {
    json!({
        "path": receipt.path,
        "workspaceId": receipt.workspace_id,
        "files": receipt.files,
        "bytes": receipt.bytes,
        "ownerKeyPresent": receipt.owner_key_present,
        "keySupplied": receipt.key_supplied,
        "keyNote": import_key_note(receipt),
        "opened": receipt.opened,
        "activationRequested": receipt.activation_requested,
        "activated": receipt.activated,
        "status": receipt.status.as_str(),
        "activationFailure": receipt
            .activation_failure
            .map(ImportActivationFailure::as_str),
    })
}

fn import_exit_code(receipt: &ImportReceipt) -> i32 {
    // A caller that explicitly asked for `--open` must be able to script
    // the distinction between "imported and activated" and "files safely
    // imported, activation still pending". The owner-key failures all map
    // to the existing authentication-failed class (10).
    if receipt.status == ImportStatus::ImportedNotOpened {
        ErrorCode::AuthenticationFailed.exit_code().into()
    } else {
        0
    }
}

fn import_text(receipt: &ImportReceipt) -> String {
    let mut output = match receipt.status {
        ImportStatus::Imported if receipt.key_supplied => format!(
            "Workspace imported and verified.\nLocation: {}\nIdentifier: {}\nFiles: {}  bytes: {}\nOwner key present: {}  opened: {}\nStatus: imported\nThe workspace was not activated, because --open was not requested. The supplied --key was not registered or selected.\nNext step: workspace locate-key <owner-key-path> --workspace {}\nThen verify or open the workspace with that key.",
            receipt.path,
            receipt.workspace_id,
            receipt.files,
            receipt.bytes,
            receipt.owner_key_present,
            receipt.opened,
            receipt.path
        ),
        ImportStatus::Imported => format!(
            "Workspace imported and verified.\nLocation: {}\nIdentifier: {}\nFiles: {}  bytes: {}\nOwner key present: {}  opened: {}\nStatus: imported\nThe workspace was not activated, because --open was not requested.",
            receipt.path,
            receipt.workspace_id,
            receipt.files,
            receipt.bytes,
            receipt.owner_key_present,
            receipt.opened
        ),
        ImportStatus::ImportedAndOpened => format!(
            "Workspace imported and verified.\nLocation: {}\nIdentifier: {}\nFiles: {}  bytes: {}\nOwner key present: {}  opened: {}\nStatus: imported-and-opened\nThe workspace has been opened and activated.",
            receipt.path,
            receipt.workspace_id,
            receipt.files,
            receipt.bytes,
            receipt.owner_key_present,
            receipt.opened
        ),
        ImportStatus::ImportedNotOpened => {
            let reason = receipt
                .activation_failure
                .map_or("owner-key unavailable", ImportActivationFailure::as_str);
            format!(
                "Workspace imported but not opened.\nLocation: {}\nIdentifier: {}\nFiles: {}  bytes: {}\nOwner key present: {}  opened: {}\nStatus: imported-not-opened\nActivation requested with --open did not happen ({reason}). The extracted files are preserved; only activation is pending.\nNext step: supply the matching owner key file: workspace locate-key <owner-key-path> --workspace {}\nThen open the workspace with that key.",
                receipt.path,
                receipt.workspace_id,
                receipt.files,
                receipt.bytes,
                receipt.owner_key_present,
                receipt.opened,
                receipt.path
            )
        }
    };
    output.push('\n');
    output
}

pub(crate) fn run_import(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let archive = positional(matches, "archive")
        .ok_or_else(|| AppError::usage("an archive path is required"))?;
    let destination = path_option(matches, "destination")
        .ok_or_else(|| AppError::usage("--destination is required"))?;
    let receipt = service(context)?
        .import(&ImportRequest {
            archive,
            destination,
            open_after: matches.get_flag("open"),
            key_path: path_option(matches, "key"),
        })
        .map_err(workspace_error)?;
    let rendered = if json_requested(matches) {
        serde_json::to_string(&import_json(&receipt))
            .map_err(|_| AppError::internal("output serialization failed"))?
    } else {
        import_text(&receipt)
    };
    Ok(CommandOutcome::with_exit_code(
        import_exit_code(&receipt),
        Some(rendered),
    ))
}

fn key_receipt_json(receipt: &KeyLocationReceipt) -> Value {
    json!({
        "workspaceId": receipt.workspace_id,
        "location": receipt.location,
        "databaseId": receipt.database_id,
        "matchesWorkspace": receipt.matches_workspace,
    })
}

pub(crate) fn run_locate_key(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let key_path = positional(matches, "key-path")
        .ok_or_else(|| AppError::usage("an owner-key path is required"))?;
    let receipt = service(context)?
        .locate_key(&KeyLocationRequest {
            workspace: path_option(matches, "workspace"),
            key_path,
        })
        .map_err(workspace_error)?;
    if json_requested(matches) {
        return crate::commands::support::credential::json_outcome(&key_receipt_json(&receipt));
    }
    Ok(crate::commands::support::credential::text_outcome(format!(
        "Owner key registered for workspace {}.\nLocation: {}\nDatabase: {}",
        receipt.workspace_id, receipt.location, receipt.database_id
    )))
}

pub(crate) fn run_migrate(
    matches: &ArgMatches,
    _invocation: &crate::core::contracts::CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let workspace_path = path_option(matches, "path")
        .ok_or_else(|| AppError::usage("--path is required to migrate an installation"))?;
    let database_url = if matches.get_flag("database-url-stdin") {
        read_frames(1)?.into_iter().next()
    } else {
        None
    };
    let receipt = service(context)?
        .migrate(&MigrateWorkspaceRequest {
            legacy_config_dir: path_option(matches, "from"),
            workspace_path,
            profile_id: matches.get_one::<String>("profile").cloned(),
            database_url,
            allow_insecure_transport: matches.get_flag("allow-insecure-transport"),
            recovery_path: path_option(matches, "recovery-file"),
            open_after: matches.get_flag("open"),
        })
        .map_err(workspace_error)?;
    if json_requested(matches) {
        return crate::commands::support::credential::json_outcome(&json!({
            "workspaceId": receipt.workspace_id,
            "path": receipt.path,
            "profileId": receipt.profile_id,
            "databaseId": receipt.database_id,
            "vaults": receipt.vaults,
            "keyCopied": receipt.key_copied,
            "anchorCopied": receipt.anchor_copied,
            "recoveryCopied": receipt.recovery_copied,
            "backupPath": receipt.backup_path,
            "migrated": receipt.migrated,
            "alreadyMigrated": receipt.already_migrated,
            "sourcePreserved": receipt.source_preserved,
            "opened": receipt.opened,
        }));
    }
    Ok(crate::commands::support::credential::text_outcome(format!(
        "{}\nWorkspace: {} ({})\nProfile: {}  database: {}\nVaults: {}  owner key copied: {}  anchor copied: {}  recovery copied: {}\nPre-migration backup: {}\nOriginal installation preserved: yes",
        if receipt.already_migrated {
            "Workspace was already migrated; local references were refreshed."
        } else {
            "Installation migrated and verified."
        },
        receipt.path,
        receipt.workspace_id,
        receipt.profile_id,
        receipt.database_id,
        receipt.vaults,
        receipt.key_copied,
        receipt.anchor_copied,
        receipt.recovery_copied,
        if receipt.backup_path.is_empty() {
            "(existing workspace)"
        } else {
            &receipt.backup_path
        },
    )))
}
