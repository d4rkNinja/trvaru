//! Argument shape for `trvaru db profile rename`.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "rename",
        about: "Rename one datastore profile id.",
        hidden: false,
        positionals: &[
            crate::commands::support::PositionalSpec::required("id"),
            crate::commands::support::PositionalSpec::required("newId"),
        ],
        templates: &[crate::commands::support::OptionTemplate::ProfileConfig],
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
