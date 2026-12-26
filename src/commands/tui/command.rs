//! Execution adapter for `trvaru tui`: resolves the selected datastore
//! profile, collects only the secrets that profile needs through masked
//! prompts, unlocks the shared credential service, and launches the Ratatui
//! credential manager.

use clap::ArgMatches;
use dialoguer::{Confirm, Input, Password};

use crate::core::context::AppContext;
use crate::core::contracts::{CommandInvocation, CommandOutcome};
use crate::core::errors::{AppError, ErrorCode};
use crate::modules::credential::domain::CredentialError;
use crate::modules::credential::service::{AccessStatus, CredentialService, UnlockRequest};
use crate::modules::database::DatabaseService;
use crate::modules::database::store::ProbeState;
use crate::modules::key::{KeyContextRequest, KeyService, ProfileRouting};
use crate::modules::security::SecurityService;
use crate::presentation::terminal::sanitize_control_text;
use crate::presentation::tui::theme::ThemeId;
use crate::presentation::tui::{TuiOptions, app::ExitReason};
use crate::security::secrets::SecretString;

/// What the interactive unlock loop can do after a failed attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnlockRetry {
    /// Re-prompt the vault passphrase (wrong passphrase).
    Passphrase,
    /// Re-prompt the remote connection URL (storage unavailable for a
    /// remote profile).
    DatabaseUrl,
    /// Report the error and leave the TUI unopened.
    Stop,
}

/// Classifies an unlock failure without exposing secret or storage detail.
///
/// `AnchorMismatch` deliberately falls through to `Stop`: the passphrase was
/// accepted, so re-prompting it cannot help; the user must see the freshness
/// failure honestly instead of looping on a correct passphrase.
fn unlock_retry(error: &CredentialError, remote_profile: bool) -> UnlockRetry {
    match error {
        CredentialError::Authentication => UnlockRetry::Passphrase,
        CredentialError::Storage if remote_profile => UnlockRetry::DatabaseUrl,
        _ => UnlockRetry::Stop,
    }
}

/// Why a remote connection probe failed, mapped from the typed
/// `ProbeState` the engine reports. The variants keep each truthful
/// distinction (malformed URL, timeout, TLS failure, rejected credentials,
/// missing database, missing privileges, transaction-incapable) as a
/// distinct, sanitized, actionable message. The probe detail strings are
/// static (they never echo the URL), so rendering them cannot leak secret
/// material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProbeFailure {
    /// The connection URL itself was rejected (invalid syntax or
    /// disallowed transport), before any network contact.
    InvalidUrl,
    /// The server could not be reached at all.
    Unreachable,
    /// The server answered but rejected the supplied credentials.
    NotAuthorized,
    /// The server did not answer before the connect deadline.
    Timeout,
    /// TLS negotiation or certificate verification failed.
    TlsFailure,
    /// The server answered but the named database does not exist.
    DatabaseMissing,
    /// The role lacks the privileges the storage contract requires.
    PermissionDenied,
    /// The server answered but is not transaction-capable.
    Unsupported,
    /// Any other probe failure.
    Other,
}

fn classify_probe_failure(state: ProbeState, transaction_capable: bool) -> ProbeFailure {
    match state {
        ProbeState::Invalid => ProbeFailure::InvalidUrl,
        ProbeState::Disconnected => ProbeFailure::Unreachable,
        ProbeState::NotAuthorized => ProbeFailure::NotAuthorized,
        ProbeState::Timeout => ProbeFailure::Timeout,
        ProbeState::TlsFailure => ProbeFailure::TlsFailure,
        ProbeState::DatabaseMissing => ProbeFailure::DatabaseMissing,
        ProbeState::PermissionDenied => ProbeFailure::PermissionDenied,
        ProbeState::Available if !transaction_capable => ProbeFailure::Unsupported,
        ProbeState::Available => ProbeFailure::Other,
    }
}

fn probe_failure_message(provider: &str, failure: ProbeFailure, detail: &str) -> String {
    let detail = sanitize_control_text(detail);
    match failure {
        ProbeFailure::InvalidUrl => format!(
            "{provider} connection URL is invalid or its transport is not permitted ({detail}). Check the URL scheme, host, and transport options."
        ),
        ProbeFailure::Unreachable => {
            format!(
                "{provider} server is unreachable ({detail}). Check the host, port, and network path."
            )
        }
        ProbeFailure::NotAuthorized => format!(
            "{provider} server rejected the credentials ({detail}). Check the username and password in the connection URL."
        ),
        ProbeFailure::Timeout => format!(
            "{provider} server did not answer before the connect deadline ({detail}). Check reachability and retry; a sleeping compute can take time to wake."
        ),
        ProbeFailure::TlsFailure => format!(
            "{provider} TLS negotiation or certificate verification failed ({detail}). Check sslmode and the CA certificate file."
        ),
        ProbeFailure::DatabaseMissing => format!(
            "{provider} server answered, but the named database does not exist ({detail}). Create the database or fix the name in the URL."
        ),
        ProbeFailure::PermissionDenied => format!(
            "{provider} role lacks required privileges ({detail}). Grant the privileges shown, then retry."
        ),
        ProbeFailure::Unsupported => format!(
            "{provider} deployment is not transaction-capable; Trvaru requires a backend with proven transaction support ({detail})."
        ),
        ProbeFailure::Other => format!("{provider} connection failed ({detail})."),
    }
}

/// A user-cancelled interactive prompt. Dialoguer's interrupt/EOF error is
/// distinct from a storage or authentication failure and must stay an
/// honest cancellation, never a retry loop or a fabricated unlock.
/// Prompts are cancelled with Ctrl-C (interrupt); EOF needs no mapping.
fn cancelled_prompt(label: &str) -> AppError {
    AppError::usage(format!("{label} cancelled; the TUI was not opened"))
}

fn prompt_password(label: &str) -> Result<SecretString, AppError> {
    Password::new()
        .with_prompt(label)
        .report(false)
        .allow_empty_password(false)
        .interact()
        .map(SecretString::new)
        .map_err(|error| match &error {
            dialoguer::Error::IO(io) if io.kind() == std::io::ErrorKind::Interrupted => {
                cancelled_prompt(label)
            }
            dialoguer::Error::IO(_) => {
                AppError::unclassified(format!("{label} prompt failed: {error}"))
            }
        })
}

fn confirm_prompt(prompt: &str, default: bool) -> Result<bool, AppError> {
    Confirm::new()
        .with_prompt(prompt)
        .default(default)
        .interact()
        .map_err(|error| match &error {
            dialoguer::Error::IO(io) if io.kind() == std::io::ErrorKind::Interrupted => {
                cancelled_prompt(prompt)
            }
            dialoguer::Error::IO(_) => {
                AppError::unclassified(format!("{prompt} prompt failed: {error}"))
            }
        })
}

/// Collects a remote datastore connection URL through a masked prompt and
/// proves it can reach the selected profile's deployment before any vault
/// passphrase is requested.
///
/// The URL is held in memory only for this invocation. It is never written
/// to the profile registry, rendered, or passed as a command-line argument.
fn prompt_database_url(
    database: &DatabaseService,
    config_dir: Option<&str>,
    profile_id: &str,
    provider: &str,
    allow_insecure_transport: bool,
) -> Result<SecretString, AppError> {
    let label = format!(
        "{provider} connection URL for profile {}",
        sanitize_control_text(profile_id)
    );
    loop {
        let url = prompt_password(&label)?;
        let status = database
            .test_connection(
                config_dir,
                Some(profile_id),
                None,
                Some(&url),
                allow_insecure_transport,
            )
            .map_err(|error| {
                AppError::new(
                    ErrorCode::DatastoreFailure,
                    sanitize_control_text(&error.to_string()),
                )
            })?;
        if status.ok && status.transaction_capable {
            return Ok(url);
        }
        eprintln!(
            "{}",
            probe_failure_message(
                provider,
                classify_probe_failure(status.state, status.transaction_capable),
                &status.detail
            )
        );
        let retry = confirm_prompt(&format!("Retry the {provider} connection URL"), true)?;
        if !retry {
            return Err(AppError::new(
                ErrorCode::DatastoreFailure,
                format!("{provider} connection was not established; the TUI was not opened"),
            ));
        }
    }
}

/// Runs one unlock attempt with the invocation-scoped routing. The status
/// reports whether a vault resolved or the catalog merely opened without
/// one (profile without a default, multiple vaults).
fn unlock_once(
    service: &CredentialService,
    passphrase: &SecretString,
    profile_id: Option<&str>,
    config_dir: Option<&str>,
    database_url: Option<&SecretString>,
    allow_insecure_transport: bool,
) -> Result<AccessStatus, CredentialError> {
    service.unlock(&UnlockRequest {
        passphrase: passphrase.clone_secret(),
        profile_id: profile_id.map(str::to_owned),
        config_dir: config_dir.map(str::to_owned),
        vault_id: None,
        database_url: database_url.map(SecretString::clone_secret),
        allow_insecure_transport,
    })
}

/// Offers the authenticated catalog's vaults as a picker and selects the
/// chosen vault, persisting it as this profile's default so later CLI/TUI
/// invocations resolve it without prompting again. Listing and selection
/// go through the shared vault service; this adapter only collects the
/// choice.
fn prompt_vault_selection(vaults: &crate::modules::vault::VaultService) -> Result<(), AppError> {
    let metadata = vaults
        .list()
        .map_err(|error| crate::presentation::tui::app::app_error(&error))?;
    if metadata.is_empty() {
        return Err(AppError::new(
            ErrorCode::CredentialMissing,
            "The authenticated database catalog contains no vaults; the TUI was not opened",
        ));
    }
    let items: Vec<String> = metadata
        .iter()
        .map(|vault| format!("{} ({})", sanitize_control_text(&vault.name), vault.id))
        .collect();
    let selection = dialoguer::Select::new()
        .with_prompt("Select a vault for this profile")
        .items(&items)
        .default(0)
        .interact()
        .map_err(|error| match &error {
            dialoguer::Error::IO(io) if io.kind() == std::io::ErrorKind::Interrupted => {
                cancelled_prompt("Vault selection")
            }
            // `interact()` on a Select only surfaces I/O failures in practice;
            // any other dialoguer failure is still an honest prompt failure.
            dialoguer::Error::IO(_) => {
                AppError::unclassified(format!("vault selection prompt failed: {error}"))
            }
        })?;
    let chosen = metadata.get(selection).ok_or_else(|| {
        AppError::new(
            ErrorCode::CredentialMissing,
            "The selected vault is no longer available; the TUI was not opened",
        )
    })?;
    vaults
        .select(&chosen.id)
        .map_err(|error| crate::presentation::tui::app::app_error(&error))?;
    vaults
        .set_default(&chosen.id)
        .map_err(|error| crate::presentation::tui::app::app_error(&error))?;
    Ok(())
}

#[allow(clippy::too_many_lines)] // Interactive unlock and recovery prompts must remain ordered before raw-mode startup.
pub(crate) fn execute(
    matches: &ArgMatches,
    _invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let environment = context.environment();
    if !(environment.stdin_is_terminal() && environment.stdout_is_terminal()) {
        return Err(AppError::usage(
            "`trvaru tui` requires an interactive terminal on stdin and stdout",
        ));
    }

    let service = context
        .services()
        .credential_service::<CredentialService>()?;
    let vaults = context
        .services()
        .vault_service::<crate::modules::vault::VaultService>()?;
    let keys = context.services().key_service::<KeyService>()?;
    let security = context.services().security_service::<SecurityService>()?;
    let database = context.services().database_service::<DatabaseService>()?;

    let config_dir = matches
        .get_one::<String>("config-dir")
        .or_else(|| matches.get_one::<String>("profile-config-dir"))
        .cloned();
    // Explicit selection is scoped to this TUI invocation. Without it the
    // registry's current profile is resolved once, before any secret input.
    let profile_id = matches.get_one::<String>("profile").cloned();
    let allow_insecure_transport = matches.get_flag("allow-insecure-transport");

    // Resolve and identify the selected profile before collecting any secret:
    // a remote profile needs its invocation-scoped URL, while a local-file
    // profile must stay URL-free.
    let routing = keys
        .profile_routing(&KeyContextRequest {
            profile_id: profile_id.clone(),
            config_dir: config_dir.clone(),
            key_file_override: None,
            database_url: None,
            allow_insecure_transport,
        })
        .map_err(crate::commands::support::key_ops::key_error)?;
    eprintln!(
        "Using datastore profile {} ({}).",
        sanitize_control_text(&routing.profile_id),
        profile_storage_label(&routing)
    );
    // The passphrase prompt names the target too, so a masked entry can
    // never be mistaken for a different profile's passphrase.
    let passphrase_label = format!(
        "Vault passphrase for profile {}",
        sanitize_control_text(&routing.profile_id)
    );
    let mut database_url = if routing.requires_database_url {
        Some(prompt_database_url(
            &database,
            config_dir.as_deref(),
            &routing.profile_id,
            routing.provider_label,
            allow_insecure_transport,
        )?)
    } else {
        None
    };

    // Masked passphrase entry happens before raw mode so the terminal is in a
    // normal state for dialoguer's line input.
    let mut passphrase = prompt_password(&passphrase_label)?;
    let mut attempts = 0;
    let mut unlock_status: Option<AccessStatus> = None;
    let unlock_error = loop {
        match unlock_once(
            &service,
            &passphrase,
            profile_id.as_deref(),
            config_dir.as_deref(),
            database_url.as_ref(),
            allow_insecure_transport,
        ) {
            Ok(status) => {
                unlock_status = Some(status);
                break None;
            }
            Err(error) => match unlock_retry(&error, routing.requires_database_url) {
                UnlockRetry::Passphrase => {
                    attempts += 1;
                    if attempts >= 3 {
                        break Some(error);
                    }
                    eprintln!("Vault authentication failed. Try the passphrase again.");
                    passphrase = prompt_password(&passphrase_label)?;
                }
                UnlockRetry::DatabaseUrl => {
                    eprintln!(
                        "{} storage unavailable: {}",
                        routing.provider_label,
                        sanitize_control_text(&error.to_string())
                    );
                    let retry = confirm_prompt(
                        &format!(
                            "Retry with a different {} connection URL",
                            routing.provider_label
                        ),
                        true,
                    )?;
                    if !retry {
                        break Some(error);
                    }
                    database_url = Some(prompt_database_url(
                        &database,
                        config_dir.as_deref(),
                        &routing.profile_id,
                        routing.provider_label,
                        allow_insecure_transport,
                    )?);
                }
                UnlockRetry::Stop => break Some(error),
            },
        }
    };
    if let Some(unlock_error) = unlock_error {
        let authentication_failed = matches!(unlock_error, CredentialError::Authentication);
        let recover = authentication_failed
            && confirm_prompt(
                "Forgot the master passphrase? Reset it with a recovery kit",
                false,
            )?;
        if !recover {
            return Err(crate::presentation::tui::app::app_error(&unlock_error));
        }
        let recovery_file: String = Input::new()
            .with_prompt("Recovery kit file")
            .interact_text()
            .map_err(|error| {
                AppError::unclassified(format!("recovery kit path prompt failed: {error}"))
            })?;
        let recovery_passphrase = prompt_password("Recovery kit passphrase")?;
        let new_passphrase = Password::new()
            .with_prompt("New master passphrase")
            .with_confirmation("Confirm new master passphrase", "Passphrases do not match")
            .report(false)
            .allow_empty_password(false)
            .interact()
            .map_err(|error| {
                AppError::unclassified(format!("new passphrase prompt failed: {error}"))
            })?;
        let new_secret = SecretString::new(new_passphrase);
        let key_context = KeyContextRequest {
            profile_id: profile_id.clone(),
            config_dir: config_dir.clone(),
            key_file_override: None,
            database_url: database_url.as_ref().map(SecretString::clone_secret),
            allow_insecure_transport,
        };
        keys.reset_passphrase_with_recovery(
            &key_context,
            recovery_file.trim(),
            &recovery_passphrase,
            &new_secret,
            &new_secret.clone_secret(),
        )
        .map_err(crate::commands::support::key_ops::key_error)?;
        eprintln!(
            "Recovery reset verified. Owner access was replaced; database and vault root keys were not rotated."
        );
        unlock_status = Some(
            unlock_once(
                &service,
                &new_secret,
                profile_id.as_deref(),
                config_dir.as_deref(),
                database_url.as_ref(),
                allow_insecure_transport,
            )
            .map_err(|error| crate::presentation::tui::app::app_error(&error))?,
        );
    }

    // A catalog-only unlock (profile without a default vault facing several
    // vaults) authenticated the database but selected no vault. Offer the
    // picker before raw mode so the TUI never opens vault-less, and persist
    // the choice as this profile's default through the shared vault service.
    if unlock_status
        .as_ref()
        .is_some_and(|status| status.vault_selection_required)
    {
        prompt_vault_selection(&vaults)?;
    }

    let theme = if let Some(id) = matches.get_one::<String>("theme") {
        if let Some(theme) = ThemeId::parse(id) {
            theme
        } else {
            let _ = service.lock();
            return Err(AppError::usage(
                "unknown TUI theme; expected gold, ocean, magma, forest, or violet",
            ));
        }
    } else {
        ThemeId::default_platform()
    };

    let options = TuiOptions {
        theme,
        ascii: matches.get_flag("ascii"),
        color: environment.color_permitted() && !matches.get_flag("no-color")
            || matches.get_flag("color"),
    };

    // Organization services come from the composition root so the TUI shares
    // the same instances (and vault state) as every other interface.
    let org = crate::presentation::tui::app::OrgServices {
        folders: context
            .services()
            .folder_service::<crate::modules::credential::folders::FolderService>()?
            .as_ref()
            .clone(),
        tags: context
            .services()
            .tag_service::<crate::modules::credential::tags::TagService>()?
            .as_ref()
            .clone(),
        notes: context
            .services()
            .note_service::<crate::modules::note::NoteService>()?
            .as_ref()
            .clone(),
        keys,
        security,
        workspace: context
            .services()
            .workspace_service::<crate::modules::workspace::WorkspaceService>()?,
        projects: context
            .services()
            .project_service::<crate::modules::project::ProjectService>()?,
        environments: context
            .services()
            .environment_service::<crate::modules::environment::EnvironmentService>()?,
        usage: context
            .services()
            .usage_service::<crate::modules::activity::UsageService>()?,
        execution: context
            .services()
            .execution_service::<crate::modules::execution::ExecutionService>()?,
        key_context: crate::presentation::tui::app::KeyContext {
            profile_id,
            config_dir,
            key_file_override: None,
            // The URI lives only as long as this TUI session; it is moved out
            // of the local unlock scope and zeroized when `org` drops.
            database_url,
            allow_insecure_transport,
        },
    };
    let result = crate::presentation::tui::run(&service, &org, options);
    // Drop the session-held connection URL before locking: lock/quit clears
    // the vault state and the invocation's secret routing together.
    drop(org);
    // Locking is best-effort on every exit path; a lock failure must not mask
    // the application's own result.
    let _ = service.lock();
    match result? {
        ExitReason::Quit | ExitReason::Locked => Ok(CommandOutcome::silent()),
    }
}

fn profile_storage_label(routing: &ProfileRouting) -> &'static str {
    routing.provider_label
}

#[cfg(test)]
mod tests {
    use super::{
        ProbeFailure, UnlockRetry, classify_probe_failure, probe_failure_message, unlock_retry,
    };
    use crate::modules::credential::domain::CredentialError;
    use crate::modules::database::store::ProbeState;

    #[test]
    fn authentication_retries_the_vault_passphrase() {
        assert_eq!(
            unlock_retry(&CredentialError::Authentication, false),
            UnlockRetry::Passphrase
        );
        assert_eq!(
            unlock_retry(&CredentialError::Authentication, true),
            UnlockRetry::Passphrase
        );
    }

    #[test]
    fn anchor_mismatch_never_retries_the_passphrase() {
        assert_eq!(
            unlock_retry(&CredentialError::AnchorMismatch, false),
            UnlockRetry::Stop
        );
        assert_eq!(
            unlock_retry(&CredentialError::AnchorMismatch, true),
            UnlockRetry::Stop
        );
    }

    #[test]
    fn storage_retries_the_url_only_for_remote_profiles() {
        assert_eq!(
            unlock_retry(&CredentialError::Storage, true),
            UnlockRetry::DatabaseUrl
        );
        assert_eq!(
            unlock_retry(&CredentialError::Storage, false),
            UnlockRetry::Stop,
            "a local-file storage failure must never prompt for a connection URL"
        );
    }

    #[test]
    fn probe_failures_keep_distinct_sanitized_messages() {
        let invalid = classify_probe_failure(ProbeState::Invalid, false);
        assert_eq!(invalid, ProbeFailure::InvalidUrl);
        let invalid_text = probe_failure_message(
            "MongoDB",
            invalid,
            "connection string is invalid or its transport is not permitted",
        );
        assert!(
            invalid_text.contains("connection URL is invalid"),
            "{invalid_text}"
        );

        let unreachable = classify_probe_failure(ProbeState::Disconnected, false);
        assert_eq!(unreachable, ProbeFailure::Unreachable);
        let unreachable_text = probe_failure_message(
            "MongoDB",
            unreachable,
            "server unreachable or authentication failed",
        );
        assert!(
            unreachable_text.contains("unreachable"),
            "{unreachable_text}"
        );

        let standalone = classify_probe_failure(ProbeState::Available, false);
        assert_eq!(standalone, ProbeFailure::Unsupported);
        let standalone_text = probe_failure_message(
            "MongoDB",
            standalone,
            "server reachable; transactions not supported by the write-free transaction probe (standalone deployment; a single-member replica set is different and is supported)",
        );
        assert!(
            standalone_text.contains("not transaction-capable"),
            "{standalone_text}"
        );

        // The three failure classes stay distinct from one another and from
        // the wrong-passphrase retry message…
        assert_ne!(invalid, unreachable);
        assert_ne!(unreachable, standalone);
        assert_ne!(invalid_text, unreachable_text);
        assert_ne!(unreachable_text, standalone_text);
        // …and none of them ever echoes a URI or credential: messages are
        // built only from the static probe detail, control-sanitized.
        for text in [invalid_text, unreachable_text, standalone_text] {
            assert!(!text.contains("mongodb://"), "{text}");
            assert!(!text.contains("postgresql://"), "{text}");
            assert!(!text.contains("synthetic-canary"), "{text}");
        }
    }

    #[test]
    fn typed_probe_states_get_actionable_provider_labelled_messages() {
        let cases = [
            (
                ProbeState::Timeout,
                "did not answer before the connect deadline",
            ),
            (ProbeState::TlsFailure, "TLS"),
            (ProbeState::NotAuthorized, "rejected the credentials"),
            (ProbeState::DatabaseMissing, "does not exist"),
            (ProbeState::PermissionDenied, "lacks required privileges"),
        ];
        for (state, needle) in cases {
            let failure = classify_probe_failure(state, false);
            for provider in ["MongoDB", "PostgreSQL", "Neon"] {
                let text = probe_failure_message(provider, failure, "static detail");
                assert!(text.contains(provider), "{text}");
                assert!(text.contains(needle), "{text}");
                assert!(!text.contains("://"), "{text}");
            }
        }
        // A capable + available probe is not a failure worth a specific class.
        assert_eq!(
            classify_probe_failure(ProbeState::Available, true),
            ProbeFailure::Other
        );
    }

    #[test]
    fn missing_artifacts_and_ambiguous_storage_stop_instead_of_retrying() {
        for error in [
            CredentialError::ArtifactMissing,
            CredentialError::StorageAmbiguous,
            CredentialError::Malformed,
            CredentialError::Locked,
        ] {
            assert_eq!(unlock_retry(&error, true), UnlockRetry::Stop);
        }
    }
}
