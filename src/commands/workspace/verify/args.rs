//! Argument shape for trvaru workspace verify.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "verify",
        about: "Verify workspace structure; with --passphrase-stdin also authenticate it (fails if no owner key is available).",
        hidden: false,
        positionals: &[crate::commands::support::PositionalSpec::optional("path")],
        templates: &[],
        options: &[
            crate::commands::support::flag(
                "passphrase-stdin",
                "passphrase-stdin",
                "Read the owner-key passphrase as the first protected stdin frame and require authenticated verification.",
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
