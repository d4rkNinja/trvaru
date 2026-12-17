//! Argument shape for trvaru workspace switch.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "switch",
        about: "Make a known workspace active on this machine.",
        hidden: false,
        positionals: &[crate::commands::support::PositionalSpec::required(
            "workspace-id",
        )],
        templates: &[],
        options: &[crate::commands::support::JSON],
        trailing: None,
        usage: None,
    };

/// Builds this command's clap shape for the centralized parser.
pub(crate) fn command() -> Command {
    crate::commands::support::build_command(&SPEC)
}
