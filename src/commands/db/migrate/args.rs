//! Argument shape for `trvaru db migrate`.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "migrate",
        about: "Move one profile's encrypted database to different storage. Records are copied verbatim (same ids, revisions, envelopes); the source is never modified or deleted. A verified encrypted backup is written before the import.",
        hidden: false,
        positionals: &[],
        templates: &[crate::commands::support::OptionTemplate::ProfileConfig],
        options: &[
            crate::commands::support::flag("json", "json", "Emit machine-readable output."),
            crate::commands::support::required_value(
                "source-profile",
                "source-profile",
                "id",
                "Profile whose routed storage the database is migrated away from.",
            ),
            crate::commands::support::required_value(
                "datastore",
                "datastore",
                "type",
                "Destination datastore type: file, mongodb, postgresql, or neon.",
            ),
            crate::commands::support::value(
                "data-file",
                "data-file",
                "path",
                "Destination encrypted local database file path (file datastore).",
            ),
            crate::commands::support::value(
                "database",
                "database",
                "name",
                "Destination MongoDB database routing name.",
            ),
            crate::commands::support::value(
                "database-collection",
                "database-collection",
                "name",
                "Destination MongoDB database document collection.",
            ),
            crate::commands::support::value(
                "vault-collection",
                "vault-collection",
                "name",
                "Destination MongoDB vault document collection.",
            ),
            crate::commands::support::value(
                "schema",
                "schema",
                "name",
                "Destination PostgreSQL or Neon schema routing name.",
            ),
            crate::commands::support::flag(
                "allow-insecure-transport",
                "allow-insecure-transport",
                "Explicitly permit unencrypted transport to a non-local remote datastore (isolated networks only; never valid for Neon).",
            ),
            crate::commands::support::value(
                "backup",
                "backup",
                "path",
                "Create-only destination for the verified encrypted backup written before the import (required to run).",
            ),
            crate::commands::support::flag(
                "preview",
                "preview",
                "Authenticate the source and classify the destination without writing anything.",
            ),
            crate::commands::support::flag(
                "yes",
                "yes",
                "Confirm the migration without an interactive prompt (required in automation).",
            ),
            crate::commands::support::flag(
                "secrets-stdin",
                "secrets-stdin",
                "Read the secret frames from stdin: passphrase, then the source connection URL (remote source only), then the destination connection URL (remote destination only).",
            ),
        ],
        trailing: None,
        usage: None,
    };

/// Builds this command's clap shape for the centralized parser.
pub(crate) fn command() -> Command {
    crate::commands::support::build_command(&SPEC)
}
