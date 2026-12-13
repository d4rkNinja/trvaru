//! Argument shape for `trvaru desktop`.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "desktop",
        about: "Open the Trvaru desktop application.",
        hidden: false,
        positionals: &[],
        templates: &[],
        options: &[],
        trailing: None,
        usage: None,
    };

/// Builds this command's clap shape for the centralized parser.
pub(crate) fn command() -> Command {
    // A CLI-only build cannot launch the desktop app, so do not advertise the
    // route in help; invoking it still returns the typed "not composed" error.
    crate::commands::support::build_command(&SPEC).hide(!cfg!(feature = "desktop"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_route_is_hidden_only_without_the_desktop_feature() {
        assert_eq!(command().is_hide_set(), !cfg!(feature = "desktop"));
    }
}
