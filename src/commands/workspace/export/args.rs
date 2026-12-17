//! Argument shape for trvaru workspace export.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "export",
        about: "Export the workspace as an integrity-indexed ZIP archive.",
        hidden: false,
        positionals: &[crate::commands::support::PositionalSpec::optional("output")],
        templates: &[],
        options: &[
            crate::commands::support::value(
                "workspace",
                "workspace",
                "directory",
                "Workspace to export (default: the active workspace).",
            ),
            crate::commands::support::value(
                "mode",
                "mode",
                "encrypted|recovery",
                "Export mode (default: encrypted; recovery includes only protected recovery kits).",
            ),
            crate::commands::support::flag(
                "overwrite",
                "overwrite",
                "Replace an existing archive.",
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
