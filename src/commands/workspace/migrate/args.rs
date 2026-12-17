//! Argument shape for trvaru workspace migrate.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "migrate",
        about: "Migrate an existing Trvaru installation into a portable workspace without changing its encryption or identity.",
        hidden: false,
        positionals: &[],
        templates: &[],
        options: &[
            crate::commands::support::value(
                "from",
                "from",
                "directory",
                "Legacy protected profile configuration directory (default: platform configuration directory).",
            ),
            crate::commands::support::required_value(
                "path",
                "path",
                "directory",
                "Workspace directory to migrate into.",
            ),
            crate::commands::support::value(
                "profile",
                "profile",
                "id",
                "Existing profile to migrate (default: the registered current profile).",
            ),
            crate::commands::support::flag(
                "database-url-stdin",
                "database-url-stdin",
                "Read the MongoDB deployment URI as the first protected stdin frame when the profile uses MongoDB.",
            ),
            crate::commands::support::flag(
                "allow-insecure-transport",
                "allow-insecure-transport",
                "Allow non-TLS MongoDB transport for this operation.",
            ),
            crate::commands::support::value(
                "recovery-file",
                "recovery-file",
                "file",
                "Recovery kit to copy into the workspace.",
            ),
            crate::commands::support::flag(
                "open",
                "open",
                "Open and activate the migrated workspace.",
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
