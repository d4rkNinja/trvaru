//! Argument shape for `trvaru db init`.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "init",
        about: "Initialize one encrypted multi-vault database.",
        hidden: true,
        positionals: &[],
        templates: &[
            crate::commands::support::OptionTemplate::DatabaseOwnerRouting,
            crate::commands::support::OptionTemplate::DatabaseStdinFrames,
        ],
        options: &[crate::commands::support::flag(
            "json",
            "json",
            "Emit machine-readable output.",
        )],
        trailing: None,
        usage: None,
    };

/// Builds this command's clap shape for the centralized parser.
pub(crate) fn command() -> Command {
    crate::commands::support::build_command(&SPEC)
}
