//! Argument shape for trvaru workspace list.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "list",
        about: "List workspaces known on this machine.",
        hidden: false,
        positionals: &[],
        templates: &[],
        options: &[crate::commands::support::JSON],
        trailing: None,
        usage: None,
    };

/// Builds this command's clap shape for the centralized parser.
pub(crate) fn command() -> Command {
    crate::commands::support::build_command(&SPEC)
}
