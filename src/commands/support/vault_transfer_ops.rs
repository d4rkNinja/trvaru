//! Shared thin-adapter helpers for single-vault transfer CLI routes.
//!
//! Transfer passphrases arrive only through masked terminal prompts or the
//! documented protected stdin-frame contract. They are never accepted as
//! ordinary command-line arguments.

use std::io::IsTerminal;
use std::path::Path;
use std::sync::Arc;

use clap::ArgMatches;
use dialoguer::Password;
use serde_json::json;

use crate::commands::support::credential::{credential_error, json_outcome, text_outcome, unlock};
use crate::core::context::AppContext;
use crate::core::contracts::{CommandInvocation, CommandOutcome};
use crate::core::errors::AppError;
use crate::modules::vault::VaultService;
use crate::security::secrets::SecretString;
use crate::shared::time::format_canonical_timestamp;

fn vaults(context: &AppContext) -> Result<Arc<VaultService>, AppError> {
    context.services().vault_service::<VaultService>()
}

fn terminal() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

fn prompt_transfer(confirm: bool) -> Result<SecretString, AppError> {
    if !terminal() {
        return Err(AppError::usage(
            "non-interactive use requires --transfer-passphrase-stdin for the transfer passphrase",
        ));
    }
    let password = if confirm {
        Password::new()
            .with_prompt("Transfer passphrase")
            .with_confirmation("Confirm transfer passphrase", "Passphrases do not match")
    } else {
        Password::new().with_prompt("Transfer passphrase")
    };
    password
        .interact()
        .map(SecretString::new)
        .map_err(|_| AppError::usage("the transfer passphrase could not be read from the terminal"))
}

fn transfer_from_frames(
    matches: &ArgMatches,
    frames: &mut std::collections::VecDeque<SecretString>,
    confirm: bool,
) -> Result<SecretString, AppError> {
    if matches.get_flag("transfer-passphrase-stdin") {
        return frames
            .pop_front()
            .ok_or_else(|| AppError::usage("the transfer passphrase stdin frame is missing"));
    }
    prompt_transfer(confirm)
}

fn default_output(vault: &str, context: &AppContext) -> String {
    let safe = vault
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '-'
            }
        })
        .take(48)
        .collect::<String>();
    let date = format_canonical_timestamp(context.clock().now()).map_or_else(
        || "unknown-date".to_owned(),
        |timestamp| timestamp[..10].to_owned(),
    );
    format!("trvaru-vault-{safe}-{date}.json")
}

pub(crate) fn run_export(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let vault = matches
        .get_one::<String>("vault")
        .ok_or_else(|| AppError::usage("a vault id or name is required"))?;
    let transfer_stdin = matches.get_flag("transfer-passphrase-stdin");
    let (_service, mut frames) = unlock(matches, context, usize::from(transfer_stdin))?;
    let transfer = transfer_from_frames(matches, &mut frames, true)?;
    let output = matches
        .get_one::<String>("output")
        .cloned()
        .unwrap_or_else(|| default_output(vault, context));
    let receipt = vaults(context)?
        .export_transfer(
            vault,
            &transfer,
            Path::new(&output),
            matches.get_flag("overwrite"),
        )
        .map_err(credential_error)?;
    if crate::commands::support::credential::json_requested(matches, invocation.json_requested()) {
        return json_outcome(&json!({
            "vaultId": receipt.vault_id,
            "label": receipt.label,
            "items": receipt.items,
            "path": receipt.path,
        }));
    }
    Ok(text_outcome(format!(
        "Vault exported and sealed.\nVault: {} ({})\nItems: {}\nArchive: {}",
        receipt.label, receipt.vault_id, receipt.items, receipt.path
    )))
}

pub(crate) fn run_import(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let archive = matches
        .get_one::<String>("archive")
        .ok_or_else(|| AppError::usage("a transfer archive path is required"))?;
    let transfer_stdin = matches.get_flag("transfer-passphrase-stdin");
    let (_service, mut frames) = unlock(matches, context, usize::from(transfer_stdin))?;
    let transfer = transfer_from_frames(matches, &mut frames, false)?;
    let receipt = vaults(context)?
        .import_transfer(
            Path::new(archive),
            &transfer,
            matches.get_one::<String>("name").map(String::as_str),
            matches.get_flag("select"),
        )
        .map_err(credential_error)?;
    if crate::commands::support::credential::json_requested(matches, invocation.json_requested()) {
        return json_outcome(&json!({
            "vaultId": receipt.vault_id,
            "databaseRevision": receipt.database_revision,
            "vaultRevision": receipt.vault_revision,
        }));
    }
    Ok(text_outcome(format!(
        "Vault imported and verified.\nVault: {}\nDatabase revision: {}\nVault revision: {}",
        receipt.vault_id,
        receipt.database_revision,
        receipt
            .vault_revision
            .map_or_else(|| "none".to_owned(), |revision| revision.to_string())
    )))
}

pub(crate) fn run_verify(
    matches: &ArgMatches,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let archive = matches
        .get_one::<String>("archive")
        .ok_or_else(|| AppError::usage("a transfer archive path is required"))?;
    let transfer = if matches.get_flag("transfer-passphrase-stdin") {
        let mut stdin = std::io::stdin().lock();
        crate::commands::init::frames::read_secret_frames(&mut stdin, 1)
            .map_err(|error| AppError::usage(error.message()))?
            .into_iter()
            .next()
            .ok_or_else(|| AppError::usage("the transfer passphrase stdin frame is missing"))?
    } else {
        prompt_transfer(false)?
    };
    let verification = vaults(context)?
        .verify_transfer(Path::new(archive), &transfer)
        .map_err(credential_error)?;
    if crate::commands::support::credential::json_requested(matches, invocation.json_requested()) {
        return json_outcome(&json!({
            "vaultId": verification.vault_id,
            "label": verification.label,
            "createdAt": verification.created_at,
            "items": verification.items,
            "folders": verification.folders,
            "tags": verification.tags,
            "notes": verification.notes,
        }));
    }
    Ok(text_outcome(format!(
        "Transfer archive verified and authenticated.\nVault: {} ({})\nCreated: {}\nItems: {}  folders: {}  tags: {}  notes: {}",
        verification.label,
        verification.vault_id,
        verification.created_at,
        verification.items,
        verification.folders,
        verification.tags,
        verification.notes
    )))
}
