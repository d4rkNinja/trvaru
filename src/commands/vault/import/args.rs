//! Argument shape for trvaru vault import.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "import",
        about: "Import a sealed vault transfer package into the unlocked database.",
        hidden: true,
        positionals: &[crate::commands::support::PositionalSpec::required(
            "archive",
        )],
        templates: &[crate::commands::support::OptionTemplate::ProfileSelection],
        options: &[
            crate::commands::support::value("name", "name", "text", "Rename the imported vault."),
            crate::commands::support::flag(
                "select",
                "select",
                "Select the imported vault after import.",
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
