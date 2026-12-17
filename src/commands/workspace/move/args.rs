//! Argument shape for trvaru workspace move.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "move",
        about: "Copy a workspace to a new location with verification.",
        hidden: false,
        positionals: &[crate::commands::support::PositionalSpec::required(
            "destination",
        )],
        templates: &[],
        options: &[
            crate::commands::support::value(
                "source",
                "source",
                "directory",
                "Workspace to move (default: the active workspace).",
            ),
            crate::commands::support::flag(
                "remove-source",
                "remove-source",
                "Remove the original only after the copy is verified.",
            ),
            crate::commands::support::flag("yes", "yes", "Authorize source removal."),
            crate::commands::support::JSON,
        ],
        trailing: None,
        usage: None,
    };

/// Builds this command's clap shape for the centralized parser.
pub(crate) fn command() -> Command {
    crate::commands::support::build_command(&SPEC)
}
