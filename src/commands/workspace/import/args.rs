//! Argument shape for trvaru workspace import.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "import",
        about: "Import a workspace archive into a vacant destination.",
        hidden: false,
        positionals: &[crate::commands::support::PositionalSpec::required(
            "archive",
        )],
        templates: &[],
        options: &[
            crate::commands::support::required_value(
                "destination",
                "destination",
                "directory",
                "Destination workspace directory (must not exist).",
            ),
            crate::commands::support::value(
                "key",
                "key",
                "file",
                "Owner-key file used only with --open. Without --open the import does not register or select this key; register it afterwards with 'workspace locate-key <file> --workspace <destination>'.",
            ),
            crate::commands::support::flag(
                "open",
                "open",
                "Open and activate the imported workspace after verification.",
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
