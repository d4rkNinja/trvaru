//! Argument shape for trvaru workspace locate-key.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "locate-key",
        about: "Register an external owner-key location for a workspace.",
        hidden: false,
        positionals: &[crate::commands::support::PositionalSpec::required(
            "key-path",
        )],
        templates: &[],
        options: &[
            crate::commands::support::value(
                "workspace",
                "workspace",
                "directory",
                "Workspace to bind (default: the active workspace).",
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
