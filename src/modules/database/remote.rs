//! Provider-neutral remote datastore routing.
//!
//! These types describe *where* a remote datastore lives without carrying
//! secrets: no connection URL, credential, or passphrase is ever part of a
//! [`RemoteTarget`]. The per-operation secret URL is supplied separately as
//! `SecretString` and is never persisted in profile metadata.

use crate::security::secrets::SecretString;

/// PostgreSQL-family backend flavor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostgresFlavor {
    /// User-managed PostgreSQL server. TLS is required for non-loopback
    /// transport unless the operator explicitly opts into insecure transport.
    Standard,
    /// Neon serverless PostgreSQL. Transport is always TLS and pooled
    /// endpoints are `PgBouncer` transaction-mode.
    Neon,
}

impl PostgresFlavor {
    /// Stable datastore identifier used by the profile registry, CLI
    /// `--datastore` values, and machine-readable responses.
    #[must_use]
    pub const fn datastore_id(self) -> &'static str {
        match self {
            Self::Standard => "postgresql",
            Self::Neon => "neon",
        }
    }

    /// Human-readable provider label for messages and summaries.
    #[must_use]
    pub const fn provider_label(self) -> &'static str {
        match self {
            Self::Standard => "PostgreSQL",
            Self::Neon => "Neon",
        }
    }
}

/// Default schema Trvaru objects are created in for PostgreSQL-family
/// storage. The name is validated like any operator-supplied schema.
pub const DEFAULT_POSTGRES_SCHEMA: &str = "trvaru";

/// Whether `name` is an acceptable schema identifier for Trvaru tables.
///
/// The accepted shape is `^[a-z_][a-z0-9_]{0,62}$` with the `pg_` prefix
/// reserved by PostgreSQL rejected outright. Identifiers are never quoted
/// from user input; the storage adapter quotes the validated name itself.
#[must_use]
pub fn is_valid_postgres_schema(name: &str) -> bool {
    if name.is_empty() || name.len() > 63 || name.starts_with("pg_") {
        return false;
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Provider-neutral, non-secret routing for one remote datastore.
///
/// Collapsing remote routing to a single variant keeps business logic
/// provider-independent: services branch once on file-vs-remote and the
/// storage factory owns the provider-specific transport and persistence
/// details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteTarget {
    /// MongoDB deployment: database name plus the two document collections.
    MongoDb {
        /// Database name holding the collections.
        database: String,
        /// Collection of database catalog documents.
        database_collection: String,
        /// Collection of vault documents.
        vault_collection: String,
    },
    /// PostgreSQL-family datastore: one schema holding the Trvaru tables.
    Postgres {
        /// Provider flavor (standard server or Neon).
        flavor: PostgresFlavor,
        /// Schema containing `trvaru_meta`, `trvaru_databases`, `trvaru_vaults`.
        schema: String,
    },
}

impl RemoteTarget {
    /// Stable datastore identifier matching the profile registry encoding.
    #[must_use]
    pub const fn datastore_id(&self) -> &'static str {
        match self {
            Self::MongoDb { .. } => "mongodb",
            Self::Postgres { flavor, .. } => flavor.datastore_id(),
        }
    }

    /// Human-readable provider label for messages and summaries.
    #[must_use]
    pub const fn provider_label(&self) -> &'static str {
        match self {
            Self::MongoDb { .. } => "MongoDB",
            Self::Postgres { flavor, .. } => flavor.provider_label(),
        }
    }

    /// Short non-secret location for initialization summaries.
    #[must_use]
    pub fn summary_location(&self) -> String {
        match self {
            Self::MongoDb {
                database,
                database_collection,
                ..
            } => format!("{database}/{database_collection}"),
            Self::Postgres { schema, .. } => schema.clone(),
        }
    }

    /// Detailed non-secret location naming every routed object.
    #[must_use]
    pub fn status_location(&self) -> String {
        match self {
            Self::MongoDb {
                database,
                database_collection,
                vault_collection,
            } => format!("{database}.{database_collection}/{vault_collection}"),
            Self::Postgres { schema, .. } => {
                format!("{schema}.trvaru_databases/trvaru_vaults")
            }
        }
    }

    /// Provider-qualified location for a specific database identity, used in
    /// inspection diagnostics. Never contains the connection URL.
    #[must_use]
    pub fn inspection_location(&self, database_id: &str) -> String {
        match self {
            Self::MongoDb {
                database,
                database_collection,
                ..
            } => format!("mongodb:{database}/{database_collection}/{database_id}"),
            Self::Postgres { flavor, schema } => {
                format!("{}:{schema}/{database_id}", flavor.datastore_id())
            }
        }
    }
}

/// Builds the default non-secret routing for a datastore id selected at an
/// interface boundary (`mongodb`, `postgresql`, `neon`; the legacy `mongo`
/// spelling is also accepted). `schema` applies only to PostgreSQL-family
/// datastores and defaults to [`DEFAULT_POSTGRES_SCHEMA`].
///
/// Used when a direct probe supplies a connection URL without a profile: the
/// routing names are the documented defaults so probe diagnostics name real
/// objects. Profiles store their own explicit routing instead.
#[must_use]
pub fn remote_target_for_datastore(datastore: &str, schema: Option<&str>) -> Option<RemoteTarget> {
    match datastore {
        "mongodb" | "mongo" => Some(RemoteTarget::MongoDb {
            database: "trvaru".to_owned(),
            database_collection: "trvaru_databases".to_owned(),
            vault_collection: "trvaru_vaults".to_owned(),
        }),
        "postgresql" | "postgres" => Some(RemoteTarget::Postgres {
            flavor: PostgresFlavor::Standard,
            schema: schema.unwrap_or(DEFAULT_POSTGRES_SCHEMA).to_owned(),
        }),
        "neon" => Some(RemoteTarget::Postgres {
            flavor: PostgresFlavor::Neon,
            schema: schema.unwrap_or(DEFAULT_POSTGRES_SCHEMA).to_owned(),
        }),
        _ => None,
    }
}

/// Infers a probe target from a connection URL scheme when no explicit
/// datastore selection is present. MongoDB URLs keep their historical
/// direct-probe behavior; PostgreSQL URLs probe the default schema. The URL
/// scheme itself is the explicit routing — no value is guessed beyond the
/// documented default routing names.
#[must_use]
pub fn remote_target_from_url_scheme(url: &str) -> Option<RemoteTarget> {
    if url.starts_with("mongodb://") || url.starts_with("mongodb+srv://") {
        remote_target_for_datastore("mongodb", None)
    } else if url.starts_with("postgres://") || url.starts_with("postgresql://") {
        remote_target_for_datastore("postgresql", None)
    } else {
        None
    }
}

/// Validates the non-secret routing fields of a remote target. Messages are
/// operator-safe field descriptions callers wrap in their own error types.
///
/// The MongoDB rules intentionally match the existing collection/database
/// name contract so behavior is unchanged; PostgreSQL routing enforces the
/// safe schema identifier shape.
///
/// # Errors
/// Returns a field-labelled message when any routing value is invalid.
pub fn validate_remote_target(target: &RemoteTarget) -> Result<(), String> {
    match target {
        RemoteTarget::MongoDb {
            database,
            database_collection,
            vault_collection,
        } => {
            validate_remote_name(database, "database name", 63)?;
            validate_remote_name(database_collection, "database collection", 64)?;
            validate_remote_name(vault_collection, "vault collection", 64)?;
            if database_collection == vault_collection {
                return Err("database and vault collections must differ".to_owned());
            }
        }
        RemoteTarget::Postgres { schema, .. } => {
            if !is_valid_postgres_schema(schema) {
                return Err(
                    "schema name must be 1-63 lowercase alphanumeric or underscore characters, start with a letter or underscore, and not begin with pg_"
                        .to_owned(),
                );
            }
        }
    }
    Ok(())
}

fn validate_remote_name(value: &str, field: &str, max: usize) -> Result<(), String> {
    if value.is_empty() || value.len() > max {
        return Err(format!("{field} must be 1-{max} characters"));
    }
    if !value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!("{field} may contain only [A-Za-z0-9_-]"));
    }
    Ok(())
}

/// Percent-encodes a Postgres URL component per RFC 3986 unreserved rules.
fn url_encode_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => {
                use std::fmt::Write as _;
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}

/// Non-secret pieces of a PostgreSQL connection URL assembled by interfaces.
///
/// The password is secret input: it arrives already wrapped in
/// [`SecretString`] and the returned URL keeps it in the same protection
/// class. Host, database, username, and TLS/policy settings are non-secret
/// routing metadata.
// Interfaces (desktop/TUI field-based connection forms) construct URLs from
// these parts via the `postgres_compose_url` IPC command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostgresUrlParts {
    /// Host name or address (IPv6 literals may include brackets).
    pub host: String,
    /// Optional port; the server default applies when absent.
    pub port: Option<u16>,
    /// Database name; required for a usable URL.
    pub database: String,
    /// Optional login role.
    pub username: Option<String>,
    /// sslmode value (`disable`, `prefer`, `require`, `verify-ca`,
    /// `verify-full`). Unknown values are rejected by transport validation
    /// later; this builder only carries the caller's selection.
    pub sslmode: Option<String>,
    /// Path to a PEM root certificate used as an additional trust anchor.
    pub sslrootcert: Option<String>,
    /// Connection timeout in seconds.
    pub connect_timeout_seconds: Option<u64>,
}

impl PostgresUrlParts {
    /// Builds the URL parts with just the mandatory fields.
    #[must_use]
    pub fn new(host: impl Into<String>, database: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            port: None,
            database: database.into(),
            username: None,
            sslmode: None,
            sslrootcert: None,
            connect_timeout_seconds: None,
        }
    }
}

/// Assembles a `postgresql://` URL from individual fields with correct
/// percent-encoding. Returns `None` when the mandatory fields cannot form a
/// URL (empty host or database); transport validation performs the full
/// policy check later.
///
/// The password is secret: callers pass `Option<&SecretString>` and the
/// result is itself a `SecretString` so the assembled credential URL keeps
/// the same handling rules as the password it embeds.
#[must_use]
pub fn build_postgres_url(
    parts: &PostgresUrlParts,
    password: Option<&SecretString>,
) -> Option<SecretString> {
    if parts.host.is_empty() || parts.database.is_empty() {
        return None;
    }
    let mut url = String::from("postgresql://");
    match (&parts.username, password) {
        (Some(username), Some(password)) => {
            url.push_str(&url_encode_component(username));
            url.push(':');
            url.push_str(&url_encode_component(password.expose_secret()));
            url.push('@');
        }
        (Some(username), None) => {
            url.push_str(&url_encode_component(username));
            url.push('@');
        }
        (None, Some(_)) => {
            // A password without a username cannot be encoded; reject rather
            // than silently dropping secret material into a malformed URL.
            return None;
        }
        (None, None) => {}
    }
    url.push_str(&parts.host);
    if let Some(port) = parts.port {
        url.push(':');
        url.push_str(&port.to_string());
    }
    url.push('/');
    url.push_str(&url_encode_component(&parts.database));
    let mut query: Vec<String> = Vec::new();
    if let Some(sslmode) = &parts.sslmode {
        query.push(format!("sslmode={}", url_encode_component(sslmode)));
    }
    if let Some(sslrootcert) = &parts.sslrootcert {
        query.push(format!("sslrootcert={}", url_encode_component(sslrootcert)));
    }
    if let Some(timeout) = parts.connect_timeout_seconds {
        query.push(format!("connect_timeout={timeout}"));
    }
    if !query.is_empty() {
        url.push('?');
        url.push_str(&query.join("&"));
    }
    Some(SecretString::new(url))
}

#[cfg(test)]
mod tests {
    use super::{
        DEFAULT_POSTGRES_SCHEMA, PostgresUrlParts, build_postgres_url, is_valid_postgres_schema,
    };
    use crate::security::secrets::SecretString;

    #[test]
    fn schema_validation_accepts_only_safe_identifiers() {
        assert!(is_valid_postgres_schema(DEFAULT_POSTGRES_SCHEMA));
        assert!(is_valid_postgres_schema("_internal"));
        assert!(is_valid_postgres_schema("a1_b2"));
        assert!(!is_valid_postgres_schema(""));
        assert!(!is_valid_postgres_schema("1abc"));
        assert!(!is_valid_postgres_schema("Pg_catalog"));
        assert!(!is_valid_postgres_schema("pg_temp"));
        assert!(!is_valid_postgres_schema("has space"));
        assert!(!is_valid_postgres_schema("semi;colon"));
        assert!(!is_valid_postgres_schema("hyphen-ated"));
        assert!(!is_valid_postgres_schema(&"x".repeat(64)));
        assert!(is_valid_postgres_schema(&"x".repeat(63)));
    }

    #[test]
    fn url_builder_percent_encodes_hostile_password_and_username() {
        let mut parts = PostgresUrlParts::new("db.internal", "trvaru");
        parts.username = Some("svc user@corp".to_owned());
        parts.port = Some(5433);
        parts.sslmode = Some("verify-full".to_owned());
        parts.sslrootcert = Some("C:\\certs\\ca root.pem".to_owned());
        let password = SecretString::new("p@ss:w0rd/with?&=stuff#%");
        let url = build_postgres_url(&parts, Some(&password)).expect("valid URL");
        let url = url.expose_secret();
        assert_eq!(
            url,
            "postgresql://svc%20user%40corp:p%40ss%3Aw0rd%2Fwith%3F%26%3Dstuff%23%25@db.internal:5433/trvaru?sslmode=verify-full&sslrootcert=C%3A%5Ccerts%5Cca%20root.pem"
        );
        // The raw hostile characters never appear unencoded.
        assert!(!url.contains("p@ss"));
        assert!(!url.contains("stuff#%"));
    }

    #[test]
    fn url_builder_rejects_missing_mandatory_fields() {
        assert!(build_postgres_url(&PostgresUrlParts::new("", "db"), None).is_none());
        assert!(build_postgres_url(&PostgresUrlParts::new("h", ""), None).is_none());
        let mut parts = PostgresUrlParts::new("h", "db");
        parts.username = None;
        // Password without a username cannot be represented in a URL.
        assert!(build_postgres_url(&parts, Some(&SecretString::new("secret"))).is_none());
    }

    #[test]
    fn url_builder_keeps_password_in_secret_protection_class() {
        let mut parts = PostgresUrlParts::new("h", "db");
        parts.username = Some("u".to_owned());
        let url = build_postgres_url(&parts, Some(&SecretString::new("pw"))).expect("url");
        // SecretString Debug output must never expose the assembled URL.
        let rendered = format!("{url:?}");
        assert!(!rendered.contains("postgresql://"));
        assert!(!rendered.contains("pw"));
    }
}
