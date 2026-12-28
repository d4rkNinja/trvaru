//! Shared CLI command-shape builders.
//!
//! These helpers centralize only flags and positional shapes that are part of
//! the documented cross-command contract. Command-specific flags remain in
//! each command folder's `args.rs`.

pub(crate) mod credential;
pub(crate) mod credential_ops;
pub(crate) mod key_ops;
pub(crate) mod organization_ops;
pub(crate) mod project_ops;
pub(crate) mod security_ops;
pub(crate) mod storage_ops;
pub(crate) mod vault_transfer_ops;
pub(crate) mod workspace_ops;

use clap::{Arg, ArgAction, Command};

use crate::core::context::AppContext;
use crate::core::contracts::{CommandInvocation, CommandOutcome, FeatureArea};
use crate::core::errors::AppError;

/// Positional argument shape owned by one command.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PositionalSpec {
    pub(crate) name: &'static str,
    pub(crate) required: bool,
}

impl PositionalSpec {
    pub(crate) const fn required(name: &'static str) -> Self {
        Self {
            name,
            required: true,
        }
    }

    pub(crate) const fn optional(name: &'static str) -> Self {
        Self {
            name,
            required: false,
        }
    }
}

/// Variadic trailing argv capture used by pass-through commands.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TrailingSpec {
    pub(crate) name: &'static str,
    pub(crate) required: bool,
}

impl TrailingSpec {
    pub(crate) const fn required(name: &'static str) -> Self {
        Self {
            name,
            required: true,
        }
    }

    pub(crate) const fn optional(name: &'static str) -> Self {
        Self {
            name,
            required: false,
        }
    }
}

/// Scalar validation applied while parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValueValidation {
    None,
    PositiveInteger,
}

/// Command-specific option shape.
#[derive(Debug, Clone, Copy)]
pub(crate) enum OptionSpec {
    Flag {
        id: &'static str,
        long: &'static str,
        help: &'static str,
    },
    Value {
        id: &'static str,
        long: &'static str,
        value_name: &'static str,
        help: &'static str,
        required: bool,
        default: Option<&'static str>,
        append: bool,
        validation: ValueValidation,
        short: Option<char>,
        alias: Option<&'static str>,
        hidden: bool,
    },
    OptionalValue {
        id: &'static str,
        long: &'static str,
        value_name: &'static str,
        help: &'static str,
    },
}

/// Documented cross-command option blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OptionTemplate {
    LegacyDatabaseOnly,
    LegacyDatabase,
    LegacyKey,
    ProfileSelection,
    StructuredDatabase,
    ExecutionRouting,
    TransferRouting,
    DatabaseOwnerRouting,
    DatabaseVaultRouting,
    DatabaseOwnerRoutingNoKey,
    DatabaseStdinFrames,
    KeyOnly,
    ProfileUnlockInput,
    ProfileConfig,
    TuiRouting,
}

/// Complete shape of one executable command.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CommandSpec {
    pub(crate) name: &'static str,
    pub(crate) about: &'static str,
    pub(crate) hidden: bool,
    pub(crate) positionals: &'static [PositionalSpec],
    pub(crate) templates: &'static [OptionTemplate],
    pub(crate) options: &'static [OptionSpec],
    pub(crate) trailing: Option<TrailingSpec>,
    pub(crate) usage: Option<&'static str>,
}

pub(crate) const fn flag(id: &'static str, long: &'static str, help: &'static str) -> OptionSpec {
    OptionSpec::Flag { id, long, help }
}

pub(crate) const fn value(
    id: &'static str,
    long: &'static str,
    value_name: &'static str,
    help: &'static str,
) -> OptionSpec {
    OptionSpec::Value {
        id,
        long,
        value_name,
        help,
        required: false,
        default: None,
        append: false,
        validation: ValueValidation::None,
        short: None,
        alias: None,
        hidden: false,
    }
}

/// A value option with an explicit single-character short form.
pub(crate) const fn value_short(
    id: &'static str,
    long: &'static str,
    value_name: &'static str,
    help: &'static str,
    short: char,
) -> OptionSpec {
    OptionSpec::Value {
        id,
        long,
        value_name,
        help,
        required: false,
        default: None,
        append: false,
        validation: ValueValidation::None,
        short: Some(short),
        alias: None,
        hidden: false,
    }
}

/// A repeatable value option with a short form and one hidden long alias.
pub(crate) const fn repeated_value_short_alias(
    id: &'static str,
    long: &'static str,
    value_name: &'static str,
    help: &'static str,
    short: char,
    alias: &'static str,
) -> OptionSpec {
    OptionSpec::Value {
        id,
        long,
        value_name,
        help,
        required: false,
        default: None,
        append: true,
        validation: ValueValidation::None,
        short: Some(short),
        alias: Some(alias),
        hidden: false,
    }
}

/// A value option that parses but is omitted from help.
pub(crate) const fn hidden_value(
    id: &'static str,
    long: &'static str,
    value_name: &'static str,
    help: &'static str,
) -> OptionSpec {
    OptionSpec::Value {
        id,
        long,
        value_name,
        help,
        required: false,
        default: None,
        append: false,
        validation: ValueValidation::None,
        short: None,
        alias: None,
        hidden: true,
    }
}

/// A repeatable value option that parses but is omitted from help.
pub(crate) const fn hidden_repeated_value(
    id: &'static str,
    long: &'static str,
    value_name: &'static str,
    help: &'static str,
) -> OptionSpec {
    OptionSpec::Value {
        id,
        long,
        value_name,
        help,
        required: false,
        default: None,
        append: true,
        validation: ValueValidation::None,
        short: None,
        alias: None,
        hidden: true,
    }
}

pub(crate) const fn required_value(
    id: &'static str,
    long: &'static str,
    value_name: &'static str,
    help: &'static str,
) -> OptionSpec {
    OptionSpec::Value {
        id,
        long,
        value_name,
        help,
        required: true,
        default: None,
        append: false,
        validation: ValueValidation::None,
        short: None,
        alias: None,
        hidden: false,
    }
}

pub(crate) const fn defaulted_value(
    id: &'static str,
    long: &'static str,
    value_name: &'static str,
    help: &'static str,
    default: &'static str,
) -> OptionSpec {
    OptionSpec::Value {
        id,
        long,
        value_name,
        help,
        required: false,
        default: Some(default),
        append: false,
        validation: ValueValidation::None,
        short: None,
        alias: None,
        hidden: false,
    }
}

pub(crate) const fn repeated_value(
    id: &'static str,
    long: &'static str,
    value_name: &'static str,
    help: &'static str,
) -> OptionSpec {
    OptionSpec::Value {
        id,
        long,
        value_name,
        help,
        required: false,
        default: None,
        append: true,
        validation: ValueValidation::None,
        short: None,
        alias: None,
        hidden: false,
    }
}

pub(crate) const fn positive_value(
    id: &'static str,
    long: &'static str,
    value_name: &'static str,
    help: &'static str,
) -> OptionSpec {
    OptionSpec::Value {
        id,
        long,
        value_name,
        help,
        required: false,
        default: None,
        append: false,
        validation: ValueValidation::PositiveInteger,
        short: None,
        alias: None,
        hidden: false,
    }
}

pub(crate) const JSON: OptionSpec = flag("json", "json", "Emit machine-readable output.");

fn positive_integer(raw: &str) -> Result<u32, String> {
    if raw.len() > 7 || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("expects a positive whole number".to_owned());
    }
    let value = raw
        .parse::<u32>()
        .map_err(|_| "expects a positive whole number".to_owned())?;
    if value == 0 {
        Err("expects a positive whole number".to_owned())
    } else {
        Ok(value)
    }
}

fn option_arg(spec: &OptionSpec) -> Arg {
    match *spec {
        OptionSpec::Flag { id, long, help } => Arg::new(id)
            .long(long)
            .help(help)
            .action(ArgAction::SetTrue),
        OptionSpec::Value {
            id,
            long,
            value_name,
            help,
            required,
            default,
            append,
            validation,
            short,
            alias,
            hidden,
        } => {
            let mut arg = Arg::new(id)
                .long(long)
                .value_name(value_name)
                .help(help)
                .required(required)
                .action(if append {
                    ArgAction::Append
                } else {
                    ArgAction::Set
                });
            if let Some(default) = default {
                arg = arg.default_value(default);
            }
            if validation == ValueValidation::PositiveInteger {
                arg = arg.value_parser(positive_integer);
            }
            if let Some(short) = short {
                arg = arg.short(short);
            }
            if let Some(alias) = alias {
                arg = arg.alias(alias);
            }
            if hidden {
                arg = arg.hide(true);
            }
            arg
        }
        OptionSpec::OptionalValue {
            id,
            long,
            value_name,
            help,
        } => Arg::new(id)
            .long(long)
            .value_name(value_name)
            .help(help)
            .num_args(0..=1)
            .action(ArgAction::Set),
    }
}

fn opt(id: &'static str, long: &'static str, value_name: &'static str, help: &'static str) -> Arg {
    option_arg(&value(id, long, value_name, help))
}

fn flg(id: &'static str, long: &'static str, help: &'static str) -> Arg {
    option_arg(&flag(id, long, help))
}

fn profile_config_args(command: Command) -> Command {
    command
        .arg(
            opt(
                "config-dir",
                "config-dir",
                "path",
                "Protected datastore-profile configuration directory.",
            )
            .conflicts_with("profile-config-dir"),
        )
        .arg(opt(
            "profile-config-dir",
            "profile-config-dir",
            "path",
            "Protected datastore-profile configuration directory.",
        ))
}

fn profile_selection_args(command: Command) -> Command {
    profile_config_args(command.arg(opt(
        "profile",
        "profile",
        "id",
        "Use one non-secret datastore profile for this command.",
    )))
}

fn legacy_database_only_args(command: Command) -> Command {
    command
        .arg(option_arg(&defaulted_value(
            "datastore",
            "datastore",
            "type",
            "Encrypted datastore: file, mongodb, postgresql, or neon.",
            "file",
        )))
        .arg(opt("data-file", "data-file", "path", "Encrypted local vault file path."))
        .arg(flg(
            "allow-insecure-transport",
            "allow-insecure-transport",
            "Explicitly permit unencrypted transport to a non-local remote datastore (isolated networks only; never valid for Neon).",
        ))
        .arg(flg(
            "database-url-stdin",
            "database-url-stdin",
            "Read the remote datastore connection URL from standard input (never from an argument).",
        ))
        .arg(opt("database", "database", "name", "MongoDB database name when it is not in the URL."))
        .arg(opt("schema", "schema", "name", "PostgreSQL or Neon schema name."))
        .arg(option_arg(&defaulted_value(
            "collection",
            "collection",
            "name",
            "MongoDB collection name.",
            "trvaru_vaults",
        )))
}

fn legacy_database_args(command: Command) -> Command {
    profile_selection_args(legacy_database_only_args(command))
        // Clap help text names the flag; it does not contain a secret value.
        .arg(flg(
            "passphrase-stdin",
            "passphrase-stdin",
            "Read the key-file passphrase from standard input (never from an argument).",
        ))
        // Clap help text names the flag; it does not contain a secret value.
        .arg(flg(
            "session",
            "session",
            "Unlock with the stored OS session (keychain-gated) instead of the passphrase.",
        ))
        // These legacy direct-routing overrides remain parseable so old
        // scripts receive the credential-engine diagnostic, but they are not
        // supported routing inputs and must not be advertised as such.
        .mut_arg("data-file", |arg| arg.hide(true))
        .mut_arg("database", |arg| arg.hide(true))
        .mut_arg("collection", |arg| arg.hide(true))
        .mut_arg("schema", |arg| arg.hide(true))
        .mut_arg("session", |arg| arg.hide(true))
        .mut_arg("datastore", |arg| {
            arg.help(
                "Optional local datastore assertion (file or local); remote routing comes from the selected profile.",
            )
        })
}

fn legacy_key_args(command: Command) -> Command {
    command
        .arg(option_arg(&defaulted_value(
            "key-file",
            "key-file",
            "path",
            "Protected portable-key file path.",
            "./trvaru.key",
        )))
        .arg(option_arg(&defaulted_value(
            "vault",
            "vault",
            "id",
            "Opaque vault identifier.",
            "default",
        )))
}

fn structured_database_args(command: Command) -> Command {
    profile_config_args(command)
        .arg(option_arg(&defaulted_value(
            "vault",
            "vault",
            "id",
            "Opaque database vault identifier.",
            "default",
        )))
        .arg(opt(
            "profile",
            "profile",
            "id",
            "Database profile identifier.",
        ))
        .arg(opt(
            "datastore",
            "datastore",
            "type",
            "Optional local datastore assertion (file or local); remote routing comes from the selected profile.",
        ))
        .arg(opt(
            "data-file",
            "data-file",
            "path",
            "Encrypted file datastore path.",
        ))
        .arg(opt(
            "database",
            "database",
            "name",
            "MongoDB database name.",
        ))
        .arg(opt(
            "collection",
            "collection",
            "name",
            "MongoDB vault collection name.",
        ))
        .arg(opt("schema", "schema", "name", "PostgreSQL or Neon schema name."))
        .arg(opt(
            "key-file",
            "key-file",
            "path",
            "Protected portable key-file path.",
        ))
        // Direct routing overrides are unsupported by the credential engine.
        // Keep parsing them for compatibility diagnostics without advertising
        // them; profiles own routing.
        .mut_arg("data-file", |arg| arg.hide(true))
        .mut_arg("database", |arg| arg.hide(true))
        .mut_arg("collection", |arg| arg.hide(true))
        .mut_arg("schema", |arg| arg.hide(true))
        .mut_arg("key-file", |arg| arg.hide(true))
        .arg(flg(
            "database-url-stdin",
            "database-url-stdin",
            "Read the remote datastore connection URL from protected stdin.",
        ))
        // Clap help text names the flag; it does not contain a secret value.
        .arg(flg(
            "passphrase-stdin",
            "passphrase-stdin",
            "Read the key-file passphrase from protected stdin.",
        ))
        .arg(flg(
            "allow-insecure-transport",
            "allow-insecure-transport",
            "Allow explicitly requested insecure remote datastore transport.",
        ))
}

fn execution_routing_args(command: Command) -> Command {
    profile_config_args(command)
        .arg(opt("profile", "profile", "id", "Bound database profile."))
        .arg(opt(
            "datastore",
            "datastore",
            "type",
            "Optional local datastore assertion (file or local); remote routing comes from the selected profile.",
        ))
        .arg(opt("data-file", "data-file", "path", "Local database file override."))
        .arg(opt("database", "database", "name", "MongoDB database name override."))
        .arg(opt("collection", "collection", "name", "MongoDB vault collection override."))
        .arg(opt("schema", "schema", "name", "PostgreSQL or Neon schema name override."))
        .arg(opt("key-file", "key-file", "path", "Protected key file path override."))
        // Direct routing overrides are unsupported by the credential engine.
        // Keep parsing them for compatibility diagnostics without advertising
        // them; profiles own routing.
        .mut_arg("data-file", |arg| arg.hide(true))
        .mut_arg("database", |arg| arg.hide(true))
        .mut_arg("collection", |arg| arg.hide(true))
        .mut_arg("schema", |arg| arg.hide(true))
        .mut_arg("key-file", |arg| arg.hide(true))
        .arg(flg(
            "database-url-stdin",
            "database-url-stdin",
            "Read the remote datastore connection URL from standard input.",
        ))
        // Clap help text names the flag; it does not contain a secret value.
        .arg(flg(
            "passphrase-stdin",
            "passphrase-stdin",
            "Read the key passphrase from standard input.",
        ))
        .arg(flg(
            "allow-insecure-transport",
            "allow-insecure-transport",
            "Explicitly permit unencrypted transport to a non-local remote datastore (isolated networks only; never valid for Neon).",
        ))
        .arg(
            option_arg(&defaulted_value(
                "vault",
                "vault",
                "id",
                "Opaque vault identifier holding the credentials.",
                "default",
            ))
            .short('v'),
        )
}

fn transfer_routing_args(command: Command) -> Command {
    execution_routing_args(command)
        // Clap help text names the flag; it does not contain a secret value.
        .arg(flg(
            "session",
            "session",
            "Unlock with the stored OS session (keychain-gated) instead of the passphrase.",
        ))
        .mut_arg("session", |arg| arg.hide(true))
}

fn database_owner_args(command: Command, include_key: bool) -> Command {
    let command = profile_config_args(command)
        .arg(opt("profile", "profile", "id", "Protected datastore profile alias."))
        .arg(opt("datastore", "datastore", "type", "Encrypted datastore: file, mongodb, postgresql, or neon."))
        .arg(opt("data-file", "data-file", "path", "Encrypted local database path."))
        .arg(opt("database", "database", "name", "MongoDB database routing name."))
        .arg(opt(
            "database-collection",
            "database-collection",
            "name",
            "MongoDB database document collection.",
        ))
        .arg(opt(
            "vault-collection",
            "vault-collection",
            "name",
            "MongoDB vault document collection.",
        ))
        .arg(opt(
            "schema",
            "schema",
            "name",
            "PostgreSQL or Neon schema routing name.",
        ))
        .arg(flg(
            "allow-insecure-transport",
            "allow-insecure-transport",
            "Explicitly permit unencrypted transport to a non-local remote datastore (isolated networks only; never valid for Neon).",
        ));
    if include_key {
        command.arg(opt(
            "key-file",
            "key-file",
            "path",
            "Protected database-owner key file.",
        ))
    } else {
        command
    }
}

fn database_vault_routing_args(command: Command) -> Command {
    // `db vault` unlocks through the credential engine, which rejects these
    // direct routing overrides. Keep them parseable so old scripts still get
    // the profile-routing diagnostic, but do not advertise them as supported
    // input for a route that cannot honor them.
    database_owner_args(command, true)
        .mut_arg("datastore", |arg| {
            arg.help(
                "Optional local datastore assertion (file or local); remote routing comes from the selected profile.",
            )
        })
        .mut_arg("data-file", |arg| arg.hide(true))
        .mut_arg("database", |arg| arg.hide(true))
        .mut_arg("database-collection", |arg| arg.hide(true))
        .mut_arg("vault-collection", |arg| arg.hide(true))
        .mut_arg("schema", |arg| arg.hide(true))
        .mut_arg("key-file", |arg| arg.hide(true))
}

fn database_stdin_frame_args(command: Command) -> Command {
    command
        .arg(flg(
            "secrets-stdin",
            "secrets-stdin",
            "Read the exact documented secret frames from stdin.",
        ))
        // Clap help text names the flag; it does not contain a secret value.
        .arg(flg(
            "passphrase-stdin",
            "passphrase-stdin",
            "Alias of --secrets-stdin for compatibility (reads the same frames).",
        ))
        .arg(flg(
            "database-url-stdin",
            "database-url-stdin",
            "Read the remote datastore connection URL as a protected stdin frame.",
        ))
}

fn profile_unlock_input_args(command: Command) -> Command {
    profile_config_args(command)
        .arg(opt(
            "profile",
            "profile",
            "id",
            "Protected datastore profile alias.",
        ))
        .arg(flg(
            "allow-insecure-transport",
            "allow-insecure-transport",
            "Explicitly permit unencrypted transport to a non-local remote datastore (never valid for Neon).",
        ))
        .arg(flg(
            "database-url-stdin",
            "database-url-stdin",
            "Read the remote datastore connection URL as a protected stdin frame.",
        ))
        .arg(opt(
            "key-file",
            "key-file",
            "path",
            "Protected owner-key file path override.",
        ))
        // Clap help text names the flag; it does not contain a secret value.
        .arg(flg(
            "passphrase-stdin",
            "passphrase-stdin",
            "Read secret frames from standard input (never from an argument).",
        ))
        .arg(option_arg(&JSON))
}

fn key_only_args(command: Command) -> Command {
    profile_config_args(command)
        .arg(opt(
            "profile",
            "profile",
            "id",
            "Protected datastore profile alias.",
        ))
        .arg(flg(
            "allow-insecure-transport",
            "allow-insecure-transport",
            "Explicitly permit unencrypted transport to a non-local remote datastore (never valid for Neon).",
        ))
        .arg(flg(
            "database-url-stdin",
            "database-url-stdin",
            "Read the remote datastore connection URL as a protected stdin frame.",
        ))
        .arg(option_arg(&defaulted_value(
            "key-file",
            "key-file",
            "path",
            "Protected portable-key file path.",
            "./trvaru.key",
        )))
        .arg(opt(
            "source",
            "source",
            "path",
            "Source protected key-file path.",
        ))
        // Clap help text names the flag; it does not contain a secret value.
        .arg(flg(
            "passphrase-stdin",
            "passphrase-stdin",
            "Read the key-file passphrase from standard input (never from an argument).",
        ))
        .arg(option_arg(&JSON))
}

fn tui_routing_args(command: Command) -> Command {
    // The TUI resolves one profile for this invocation only. The selector
    // never rewrites the registry's saved current profile.
    profile_selection_args(command).arg(flg(
        "allow-insecure-transport",
        "allow-insecure-transport",
        "Permit non-TLS remote datastore transport for remote hosts on explicitly isolated networks (never valid for Neon).",
    ))
}

fn apply_template(command: Command, template: OptionTemplate) -> Command {
    match template {
        OptionTemplate::LegacyDatabaseOnly => legacy_database_only_args(command),
        OptionTemplate::LegacyDatabase => legacy_database_args(command),
        OptionTemplate::LegacyKey => legacy_key_args(command),
        OptionTemplate::ProfileSelection => profile_selection_args(command),
        OptionTemplate::StructuredDatabase => structured_database_args(command),
        OptionTemplate::ExecutionRouting => execution_routing_args(command),
        OptionTemplate::TransferRouting => transfer_routing_args(command),
        OptionTemplate::DatabaseOwnerRouting => database_owner_args(command, true),
        OptionTemplate::DatabaseVaultRouting => database_vault_routing_args(command),
        OptionTemplate::DatabaseOwnerRoutingNoKey => database_owner_args(command, false),
        OptionTemplate::DatabaseStdinFrames => database_stdin_frame_args(command),
        OptionTemplate::KeyOnly => key_only_args(command),
        OptionTemplate::ProfileUnlockInput => profile_unlock_input_args(command),
        OptionTemplate::ProfileConfig => profile_config_args(command),
        OptionTemplate::TuiRouting => tui_routing_args(command),
    }
}

/// Builds one executable command from its owned shape specification.
pub(crate) fn build_command(spec: &CommandSpec) -> Command {
    let mut command = Command::new(spec.name).about(spec.about).hide(spec.hidden);
    if let Some(usage) = spec.usage {
        command = command.override_usage(usage);
    }
    for positional in spec.positionals {
        command = command.arg(
            Arg::new(positional.name)
                .value_name(positional.name)
                .required(positional.required),
        );
    }
    for template in spec.templates {
        command = apply_template(command, *template);
    }
    for option in spec.options {
        command = command.arg(option_arg(option));
    }
    // `LegacyKey` also serves `init`, where a direct key path is required.
    // When it is composed with the credential-engine `LegacyDatabase`
    // template, however, `--key-file` always rejects and must stay hidden.
    if spec.templates.contains(&OptionTemplate::LegacyDatabase)
        && spec.templates.contains(&OptionTemplate::LegacyKey)
    {
        command = command.mut_arg("key-file", |arg| arg.hide(true));
    }
    // `DatabaseStdinFrames` owns `--secrets-stdin` and is applied after the
    // vault-routing template, so the hide must run on the composed shape.
    if spec
        .templates
        .contains(&OptionTemplate::DatabaseVaultRouting)
        && spec
            .templates
            .contains(&OptionTemplate::DatabaseStdinFrames)
    {
        command = command
            .mut_arg("secrets-stdin", |arg| arg.hide(true))
            // Clap help text names the flag; it does not contain a secret value.
            .mut_arg("passphrase-stdin", |arg| {
                arg.help("Read the passphrase as the first protected stdin frame.")
            });
    }
    if let Some(trailing) = spec.trailing {
        command = command.arg(
            Arg::new(trailing.name)
                .value_name(trailing.name)
                .num_args(if trailing.required { 1.. } else { 0.. })
                .trailing_var_arg(true)
                .allow_hyphen_values(true),
        );
    }
    command
}

/// Delegates a parsed command to the feature service selected by its owning command adapter.
pub(crate) fn delegate(
    feature: FeatureArea,
    invocation: &CommandInvocation,
    context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    let service = context.services().service(feature)?;
    service.execute(invocation, context)
}

#[cfg(test)]
mod tests {
    use clap::Command;

    use super::{CommandSpec, OptionTemplate, build_command};

    const TEST_JSON: &[super::OptionSpec] = &[super::flag("json", "json", "Emit JSON.")];

    fn argument<'a>(command: &'a Command, id: &str) -> &'a clap::Arg {
        command
            .get_arguments()
            .find(|argument| argument.get_id() == id)
            .expect("argument must remain registered")
    }

    #[test]
    #[allow(clippy::too_many_lines)] // One matrix covers legacy, structured, vault, key, and init template families.
    fn credential_engine_templates_hide_rejected_routing_but_keep_parsing() {
        let legacy = build_command(&CommandSpec {
            name: "get",
            about: "test",
            hidden: false,
            positionals: &[],
            templates: &[OptionTemplate::LegacyDatabase, OptionTemplate::LegacyKey],
            options: TEST_JSON,
            trailing: None,
            usage: None,
        });
        for id in ["data-file", "key-file", "database", "collection", "session"] {
            assert!(argument(&legacy, id).is_hide_set(), "{id} must be hidden");
        }
        assert!(!argument(&legacy, "datastore").is_hide_set());
        assert!(!argument(&legacy, "vault").is_hide_set());

        let matches = legacy
            .try_get_matches_from([
                "get",
                "--session",
                "--data-file",
                "target/trvaru-test-tmp/example.vault",
                "--key-file",
                "target/trvaru-test-tmp/example.key",
                "--database",
                "example",
                "--collection",
                "example",
                "--json",
            ])
            .expect("hidden compatibility flags must remain parseable");
        assert!(matches.get_flag("session"));
        assert_eq!(
            matches.get_one::<String>("data-file").map(String::as_str),
            Some("target/trvaru-test-tmp/example.vault")
        );

        let structured = build_command(&CommandSpec {
            name: "project",
            about: "test",
            hidden: false,
            positionals: &[],
            templates: &[OptionTemplate::StructuredDatabase],
            options: &[],
            trailing: None,
            usage: None,
        });
        for id in ["data-file", "key-file", "database", "collection"] {
            assert!(
                argument(&structured, id).is_hide_set(),
                "{id} must be hidden"
            );
        }
        assert!(!argument(&structured, "datastore").is_hide_set());

        let vault = build_command(&CommandSpec {
            name: "vault",
            about: "test",
            hidden: false,
            positionals: &[],
            templates: &[
                OptionTemplate::DatabaseVaultRouting,
                OptionTemplate::DatabaseStdinFrames,
            ],
            options: &[],
            trailing: None,
            usage: None,
        });
        for id in [
            "data-file",
            "database",
            "database-collection",
            "vault-collection",
            "key-file",
        ] {
            assert!(
                argument(&vault, id).is_hide_set(),
                "db vault must hide {id}"
            );
        }
        assert!(!argument(&vault, "datastore").is_hide_set());
        assert!(!argument(&vault, "allow-insecure-transport").is_hide_set());
        assert!(argument(&vault, "secrets-stdin").is_hide_set());

        // Key-service routes legitimately use a key-file override.
        let key = build_command(&CommandSpec {
            name: "key",
            about: "test",
            hidden: false,
            positionals: &[],
            templates: &[OptionTemplate::DatabaseOwnerRouting],
            options: &[],
            trailing: None,
            usage: None,
        });
        for id in [
            "data-file",
            "database",
            "database-collection",
            "vault-collection",
            "key-file",
        ] {
            assert!(
                !argument(&key, id).is_hide_set(),
                "key routes must keep {id} visible"
            );
        }

        // `init` legitimately uses direct paths and must keep advertising them.
        let init = build_command(&CommandSpec {
            name: "init",
            about: "test",
            hidden: false,
            positionals: &[],
            templates: &[
                OptionTemplate::LegacyDatabaseOnly,
                OptionTemplate::ProfileSelection,
                OptionTemplate::LegacyKey,
            ],
            options: &[],
            trailing: None,
            usage: None,
        });
        for id in ["data-file", "key-file", "database", "collection"] {
            assert!(
                !argument(&init, id).is_hide_set(),
                "init must keep {id} visible"
            );
        }
    }
}
