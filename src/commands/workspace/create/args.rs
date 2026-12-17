//! Argument shape for trvaru workspace create.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "create",
        about: "Create a portable workspace with its first identity and vault.",
        hidden: false,
        positionals: &[],
        templates: &[],
        options: &[
            crate::commands::support::required_value(
                "path",
                "path",
                "directory",
                "Workspace directory to create.",
            ),
            crate::commands::support::value(
                "key-path",
                "key-path",
                "file",
                "Owner-key file (default: <workspace>/keys/owner.key).",
            ),
            crate::commands::support::value(
                "recovery-path",
                "recovery-path",
                "file",
                "Recovery-kit file (default: <workspace>/recovery/recovery-kit.json).",
            ),
            crate::commands::support::value(
                "label",
                "label",
                "text",
                "Workspace label (default: the directory name).",
            ),
            crate::commands::support::value(
                "vault-name",
                "vault-name",
                "name",
                "First vault name (default: Personal).",
            ),
            crate::commands::support::value(
                "profile",
                "profile",
                "id",
                "Explicit datastore profile id.",
            ),
            crate::commands::support::flag(
                "passphrase-stdin",
                "passphrase-stdin",
                "Read master, master confirmation, recovery, and recovery confirmation as protected stdin frames.",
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
