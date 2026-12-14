//! Argument shape for trvaru vault verify.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "verify",
        about: "Verify and summarize a sealed vault transfer package without importing it.",
        hidden: true,
        positionals: &[crate::commands::support::PositionalSpec::required(
            "archive",
        )],
        templates: &[],
        options: &[
            crate::commands::support::flag(
                "transfer-passphrase-stdin",
                "transfer-passphrase-stdin",
                "Read the transfer passphrase as the first protected stdin frame.",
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
