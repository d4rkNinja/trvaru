//! Argument shape for `trvaru db ping`.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "ping",
        about: "Check direct remote datastore connectivity without unlocking a vault.",
        hidden: false,
        positionals: &[],
        templates: &[crate::commands::support::OptionTemplate::ProfileSelection],
        options: &[
            crate::commands::support::value(
                "datastore",
                "datastore",
                "type",
                "Encrypted datastore for ping: mongodb, postgresql, or neon.",
            ),
            crate::commands::support::value(
                "data-file",
                "data-file",
                "path",
                "Encrypted local vault file path.",
            ),
            crate::commands::support::flag(
                "allow-insecure-transport",
                "allow-insecure-transport",
                "Explicitly permit unencrypted transport to a non-local remote datastore (isolated networks only; never valid for Neon).",
            ),
            crate::commands::support::flag(
                "database-url-stdin",
                "database-url-stdin",
                "Read the remote datastore connection URL from standard input.",
            ),
            crate::commands::support::value(
                "database",
                "database",
                "name",
                "MongoDB database name when it is not in the URL.",
            ),
            crate::commands::support::value(
                "schema",
                "schema",
                "name",
                "PostgreSQL or Neon schema name for the probe.",
            ),
            crate::commands::support::defaulted_value(
                "collection",
                "collection",
                "name",
                "MongoDB collection name.",
                "trvaru_vaults",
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
