//! Argument shape for trvaru workspace open.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "open",
        about: "Open an existing workspace directory and resolve its owner key.",
        hidden: false,
        positionals: &[crate::commands::support::PositionalSpec::optional("path")],
        templates: &[],
        options: &[
            crate::commands::support::value("key", "key", "file", "Explicit owner-key file."),
            crate::commands::support::value(
                "vault",
                "vault",
                "id",
                "Vault to authenticate when a passphrase is supplied.",
            ),
            crate::commands::support::flag(
                "passphrase-stdin",
                "passphrase-stdin",
                "Read the owner-key passphrase as the first protected stdin frame.",
            ),
            crate::commands::support::flag(
                "no-activate",
                "no-activate",
                "Validate without making this workspace active on this machine.",
            ),
            crate::commands::support::JSON,
        ],
        trailing: None,
        usage: None,
    };

/// Builds this command's clap shape for the centralized parser.
pub(crate) fn command() -> Command {
    crate::commands::support::build_command(&SPEC)
}
