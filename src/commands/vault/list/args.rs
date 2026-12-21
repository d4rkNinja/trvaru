//! Argument shape for `trvaru vault list`.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "list",
        about: "List vault identifiers stored in the selected MongoDB collection.",
        hidden: true,
        positionals: &[],
        templates: &[
            crate::commands::support::OptionTemplate::LegacyDatabaseOnly,
            crate::commands::support::OptionTemplate::ProfileSelection,
        ],
        options: &[
            crate::commands::support::flag("json", "json", "Emit machine-readable output."),
            // codeql[rust/cleartext-logging] -- clap help text naming the flag, not a secret value
            crate::commands::support::flag(
                "passphrase-stdin",
                "passphrase-stdin",
                "Read the vault passphrase as the first protected stdin frame.",
            ),
        ],
        trailing: None,
        usage: None,
    };

/// Builds this command's clap shape for the centralized parser.
pub(crate) fn command() -> Command {
    crate::commands::support::build_command(&SPEC)
        // Unlock rejects direct routing overrides; keep them parseable for the
        // compatibility diagnostic without presenting them as accepted input.
        .mut_arg("data-file", |arg| arg.hide(true))
        .mut_arg("database", |arg| arg.hide(true))
        .mut_arg("collection", |arg| arg.hide(true))
        .mut_arg("datastore", |arg| {
            arg.help(
                "Optional local datastore assertion (file or local); remote routing comes from the selected profile.",
            )
        })
}
