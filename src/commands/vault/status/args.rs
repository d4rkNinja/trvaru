//! Argument shape for `trvaru vault status`.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "status",
        about: "Show non-secret metadata for the selected vault.",
        hidden: true,
        positionals: &[],
        templates: &[
            crate::commands::support::OptionTemplate::LegacyDatabaseOnly,
            crate::commands::support::OptionTemplate::ProfileSelection,
        ],
        options: &[crate::commands::support::value(
            "vault",
            "vault",
            "id",
            "Opaque vault identifier.",
        )],
        trailing: None,
        usage: None,
    };

/// Builds this command's clap shape for the centralized parser.
// codeql[rust/cleartext-logging] -- clap help text naming the flag, not a secret value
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
