//! Argument shape for trvaru vault export.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "export",
        about: "Export one vault as a passphrase-sealed transfer package.",
        hidden: true,
        positionals: &[crate::commands::support::PositionalSpec::required("vault")],
        templates: &[crate::commands::support::OptionTemplate::ProfileSelection],
        options: &[
            crate::commands::support::value(
                "output",
                "output",
                "file",
                "Transfer archive destination (default: trvaru-vault-<name>-<date>.json).",
            ),
            crate::commands::support::flag(
                "overwrite",
                "overwrite",
                "Replace an existing transfer archive.",
            ),
            crate::commands::support::flag(
                "passphrase-stdin",
                "passphrase-stdin",
                "Read the vault passphrase as the first protected stdin frame.",
            ),
            crate::commands::support::flag(
                "transfer-passphrase-stdin",
                "transfer-passphrase-stdin",
                "Read the transfer passphrase as the next protected stdin frame.",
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
