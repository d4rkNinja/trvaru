//! Argument shape for `trvaru audit`.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "audit",
        about: "Unavailable: the legacy audit command is not implemented in this build. Use 'trvaru usage list' for recorded usage and security events.",
        hidden: true,
        positionals: &[],
        templates: &[crate::commands::support::OptionTemplate::ExecutionRouting],
        options: &[
            crate::commands::support::defaulted_value(
                "limit",
                "limit",
                "count",
                "Maximum events to show.",
                "100",
            ),
            crate::commands::support::flag("json", "json", "Emit machine-readable output."),
        ],
        trailing: None,
        usage: None,
    };

/// Builds this command's clap shape for the centralized parser.
pub(crate) fn command() -> Command {
    crate::commands::support::build_command(&SPEC)
}
