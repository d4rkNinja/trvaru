//! PostgreSQL-family store over the synchronous `postgres` facade (the same
//! ADR 0008 pattern as the synchronous MongoDB driver: no Tokio runtime is
//! introduced into business code).
//!
//! Documents are stored as canonical JSON `text` in one schema:
//! `trvaru_databases` keyed by `id` and `trvaru_vaults` keyed by
//! `(database_id, id)`; `trvaru_meta` records the storage layout version.
//! Vault creation and deletion run inside real transactions with
//! compare-and-swap revision guards.
//!
//! Transport policy fails closed: `postgres://`/`postgresql://` URLs only,
//! `sslmode`/`sslrootcert` are parsed and stripped here before the driver
//! sees the URL, TLS always verifies chain and hostname (webpki roots plus
//! an optional `sslrootcert` PEM anchor), remote hosts always require TLS,
//! and plaintext is permitted only for loopback transport or an explicit
//! insecure-transport opt-in. The connection URL is consumed in memory only
//! and is never logged, persisted, or placed in any error/Debug output.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use postgres::types::Type;
use postgres::{IsolationLevel, NoTls};

use crate::modules::database::documents::{
    CONTAINER_MAX_BYTES, DatabaseDocument, VaultDocument, database_document_from_json,
    database_document_to_json, vault_document_from_json, vault_document_to_json,
};
use crate::modules::database::remote::{PostgresFlavor, is_valid_postgres_schema};
use crate::modules::database::store::{
    DatabaseStorePort, DatabaseVaultRead, ProbeState, STORE_INSPECTION_SCAN_LIMIT, StoreError,
    StoreInspection, StoreProbe,
};

/// Layout version recorded in `trvaru_meta`. Readers only understand
/// version 1; anything newer fails closed as `Unsupported`.
const SCHEMA_VERSION: i32 = 1;

/// Minimum supported PostgreSQL server version (`server_version_num`).
const MIN_SERVER_VERSION: i64 = 13_00_00;

/// Bounded connect attempts: connection failures are retryable because they
/// happen before any server-visible state exists.
const CONNECT_ATTEMPTS: usize = 4;
/// Bounded retries for idempotent reads. Mutations are never retried.
const READ_ATTEMPTS: usize = 3;
/// Read-only statement budget; long enough for container-sized rows.
const READ_STATEMENT_TIMEOUT: &str = "SET LOCAL statement_timeout = '10s'";
/// Mutation transaction statement budget.
const WRITE_STATEMENT_TIMEOUT: &str = "SET LOCAL statement_timeout = '15s'";

/// Table names inside the configured schema.
const META_TABLE: &str = "trvaru_meta";
const DATABASES_TABLE: &str = "trvaru_databases";
const VAULTS_TABLE: &str = "trvaru_vaults";

/// TLS requirement resolved from the URL `sslmode` and the transport policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TlsRequirement {
    /// `sslmode=disable`: no TLS; only permitted for loopback transport or an
    /// explicit insecure-transport opt-in.
    Disabled,
    /// `sslmode=prefer` or absent on local/opt-in transport: TLS attempted
    /// first with full verification, plaintext fallback only where the
    /// driver itself permits it (server without TLS support).
    Preferred,
    /// `require`/`verify-ca`/`verify-full`, `prefer` on remote transport, and
    /// every Neon endpoint: TLS mandatory, chain and hostname verified.
    Required,
}

/// Parsed URL facts needed before driver parsing: `sslmode`/`sslrootcert`
/// are consumed by the transport policy and never reach the driver, and
/// `options` is rejected outright (session-level settings are unsafe under
/// transaction-mode pooling).
struct UrlFacts {
    /// The URL with `sslmode` and `sslrootcert` removed, safe to hand to
    /// `postgres::Config` for full parsing.
    stripped: String,
    /// Raw `sslmode` value (validated later).
    sslmode: Option<String>,
    /// `sslrootcert` PEM path (additional trust anchor, read at connect).
    sslrootcert: Option<String>,
}

fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let hex = |b: u8| -> Option<u8> {
                match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                }
            };
            out.push(hex(bytes[index + 1])? << 4 | hex(bytes[index + 2])?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Splits a PostgreSQL URL into scheme-validated parts, extracts the
/// transport-policy parameters, and rebuilds the URL without them.
fn split_url(url: &str) -> Result<UrlFacts, StoreError> {
    let rest = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))
        .ok_or(StoreError::Connection)?;
    let (head, query) = match rest.split_once('?') {
        Some((head, query)) => (head, query),
        None => (rest, ""),
    };
    // An explicit database name is required: `<authority>/<dbname>`.
    let Some((_, dbname)) = head.split_once('/') else {
        return Err(StoreError::Connection);
    };
    if dbname.is_empty() {
        return Err(StoreError::Connection);
    }
    let mut sslmode = None;
    let mut sslrootcert = None;
    let mut kept: Vec<&str> = Vec::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let Some((key, value)) = pair.split_once('=') else {
            // Bare keywords are not valid parameters; let the driver reject
            // the malformed pair rather than silently dropping it.
            kept.push(pair);
            continue;
        };
        match key {
            "sslmode" => {
                sslmode = Some(percent_decode(value).ok_or(StoreError::Connection)?);
            }
            "sslrootcert" => {
                sslrootcert = Some(percent_decode(value).ok_or(StoreError::Connection)?);
            }
            // Session-level `options` (for example `-c key=value` startup
            // settings) are unsafe under transaction-mode pooling and are
            // never required by this contract: reject fail-closed.
            "options" => return Err(StoreError::Connection),
            _ => kept.push(pair),
        }
    }
    let mut stripped = String::with_capacity(url.len());
    if let Some(prefix_len) = url.len().checked_sub(rest.len()) {
        stripped.push_str(&url[..prefix_len]);
    }
    stripped.push_str(head);
    if !kept.is_empty() {
        stripped.push('?');
        stripped.push_str(&kept.join("&"));
    }
    Ok(UrlFacts {
        stripped,
        sslmode,
        sslrootcert,
    })
}

/// TLS connector with full chain and hostname verification. Mozilla webpki
/// roots are the baseline trust anchors; `sslrootcert` adds a PEM file as an
/// additional anchor (self-signed and private-CA deployments). The ring
/// provider is selected explicitly so no process-global provider state is
/// required.
fn tls_connector(
    sslrootcert: Option<&str>,
) -> Result<tokio_postgres_rustls::MakeRustlsConnect, StoreError> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if let Some(path) = sslrootcert {
        let pem = std::fs::read(path).map_err(|_| StoreError::Connection)?;
        let certs = rustls_pemfile_certs(&pem)?;
        let (added, _ignored) = roots.add_parsable_certificates(certs);
        if added == 0 {
            return Err(StoreError::Connection);
        }
    }
    // ring is the only sanctioned provider (see ADR for the pinned
    // dependency set); `default_provider` is deprecated for missing
    // post-quantum suites, which is acceptable for this transport.
    #[allow(deprecated)]
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| StoreError::Connection)?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(tokio_postgres_rustls::MakeRustlsConnect::new(config))
}

/// Extracts DER certificates from a PEM bundle.
fn rustls_pemfile_certs(
    pem: &[u8],
) -> Result<Vec<rustls::pki_types::CertificateDer<'static>>, StoreError> {
    use base64::Engine as _;
    let text = std::str::from_utf8(pem).map_err(|_| StoreError::Connection)?;
    let mut certs = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
        rest = &rest[start + "-----BEGIN CERTIFICATE-----".len()..];
        let Some(end) = rest.find("-----END CERTIFICATE-----") else {
            return Err(StoreError::Connection);
        };
        let body: String = rest[..end].chars().filter(|c| !c.is_whitespace()).collect();
        let der = base64::engine::general_purpose::STANDARD
            .decode(body)
            .map_err(|_| StoreError::Connection)?;
        certs.push(rustls::pki_types::CertificateDer::from(der));
        rest = &rest[end + "-----END CERTIFICATE-----".len()..];
    }
    if certs.is_empty() {
        return Err(StoreError::Connection);
    }
    Ok(certs)
}

/// Whether one configured host counts as loopback transport. Unix sockets
/// (Unix only) must be owner-only just like the MongoDB policy.
fn host_is_local(host: &postgres::config::Host) -> bool {
    match host {
        postgres::config::Host::Tcp(name) => super::loopback_host(name),
        #[cfg(unix)]
        postgres::config::Host::Unix(path) => super::unix_socket_is_owner_only(path),
    }
}

/// Parses and policy-checks a PostgreSQL connection URL, returning a driver
/// configuration plus the resolved TLS requirement. The URL is consumed in
/// memory only; nothing returned retains or renders secret material.
fn resolve_transport(
    url: &str,
    flavor: PostgresFlavor,
    allow_insecure_transport: bool,
) -> Result<(postgres::Config, TlsRequirement, Option<String>), StoreError> {
    let facts = split_url(url)?;
    let mut config: postgres::Config =
        facts.stripped.parse().map_err(|_| StoreError::Connection)?;
    let sslmode = facts.sslmode.as_deref().unwrap_or("prefer");
    let mut requirement = match sslmode {
        "disable" => TlsRequirement::Disabled,
        "prefer" => TlsRequirement::Preferred,
        // `require`, `verify-ca`, and `verify-full` all receive full chain and
        // hostname verification: verification is never relaxable.
        "require" | "verify-ca" | "verify-full" => TlsRequirement::Required,
        _ => return Err(StoreError::Connection),
    };
    // Neon never permits plaintext transport.
    if flavor == PostgresFlavor::Neon && requirement == TlsRequirement::Disabled {
        return Err(StoreError::Connection);
    }
    // `hostaddr` overrides the network address the driver dials, so the
    // locality check must cover both lists: a hostaddr-only URL or a
    // loopback host name paired with a remote hostaddr is remote transport.
    // An empty host list means the driver's localhost default (local).
    let hosts = config.get_hosts();
    let all_local = (hosts.is_empty() || hosts.iter().all(host_is_local))
        && config
            .get_hostaddrs()
            .iter()
            .all(std::net::IpAddr::is_loopback);
    match requirement {
        TlsRequirement::Disabled => {
            if !all_local && !allow_insecure_transport {
                return Err(StoreError::Connection);
            }
        }
        TlsRequirement::Preferred => {
            // On remote transport a plaintext fallback is never acceptable,
            // so `prefer` resolves to `require`. On loopback/opt-in transport
            // the driver's own TLS-first negotiation is permitted.
            if !all_local && !allow_insecure_transport {
                requirement = TlsRequirement::Required;
            }
        }
        TlsRequirement::Required => {}
    }
    if flavor == PostgresFlavor::Neon && requirement == TlsRequirement::Preferred {
        // Neon endpoints are remote by definition; keep the explicit guard so
        // a future loopback-shaped host cannot weaken the invariant.
        requirement = TlsRequirement::Required;
    }
    config.ssl_mode(match requirement {
        TlsRequirement::Disabled => postgres::config::SslMode::Disable,
        TlsRequirement::Preferred => postgres::config::SslMode::Prefer,
        TlsRequirement::Required => postgres::config::SslMode::Require,
    });
    if config.get_connect_timeout().is_none() {
        // Neon serverless computes can sleep; allow the documented wake-up
        // window while standard servers answer faster.
        let seconds = match flavor {
            PostgresFlavor::Neon => 20,
            PostgresFlavor::Standard => 10,
        };
        config.connect_timeout(Duration::from_secs(seconds));
    }
    Ok((config, requirement, facts.sslrootcert))
}

/// Validates a PostgreSQL URL against the transport policy without opening
/// a connection.
pub(crate) fn validate_postgres_transport(
    url: &str,
    flavor: PostgresFlavor,
    allow_insecure_transport: bool,
) -> Result<(), StoreError> {
    resolve_transport(url, flavor, allow_insecure_transport).map(|_| ())
}

/// Non-secret endpoint facts interfaces may display for a PostgreSQL-family
/// connection URL: the primary host, the database name, and whether the host
/// is a Neon `-pooler` endpoint (`PgBouncer` transaction mode). The URL is
/// parsed in memory only; the username and password are never returned.
///
/// Returns `None` for URLs that fail scheme/driver parsing so callers keep
/// the field's ordinary validation messages instead of a second opinion.
pub(crate) fn postgres_endpoint_info(url: &str) -> Option<(String, String, bool)> {
    let facts = split_url(url).ok()?;
    let config: postgres::Config = facts.stripped.parse().ok()?;
    let host = match config.get_hosts().first() {
        Some(postgres::config::Host::Tcp(name)) => name.clone(),
        #[cfg(unix)]
        Some(postgres::config::Host::Unix(path)) => path.display().to_string(),
        None => "localhost".to_owned(),
    };
    // The driver already percent-decodes the path segment into `dbname`.
    let database = config.get_dbname()?.to_owned();
    let pooled = host.contains("-pooler");
    Some((host, database, pooled))
}

/// Connect failures distinguish a transport-policy rejection (rejected
/// before any network contact, never retryable) from a driver-level failure
/// that the probe must classify truthfully.
enum ConnectFailure {
    /// The URL or transport policy was rejected before network contact.
    Policy,
    /// The driver attempted the connection and failed.
    Driver(postgres::Error),
}

fn connect_once(
    url: &str,
    flavor: PostgresFlavor,
    allow_insecure_transport: bool,
) -> Result<postgres::Client, ConnectFailure> {
    let (config, requirement, sslrootcert) =
        resolve_transport(url, flavor, allow_insecure_transport)
            .map_err(|_| ConnectFailure::Policy)?;
    if requirement == TlsRequirement::Disabled {
        config.connect(NoTls).map_err(ConnectFailure::Driver)
    } else {
        let connector =
            tls_connector(sslrootcert.as_deref()).map_err(|_| ConnectFailure::Policy)?;
        config.connect(connector).map_err(ConnectFailure::Driver)
    }
}

/// Jittered backoff between bounded attempts.
fn backoff_sleep(attempt: usize) {
    let base_ms = 50u64 << attempt.min(3);
    let jitter = {
        let mut byte = [0u8; 1];
        if getrandom::getrandom(&mut byte).is_ok() {
            u64::from(byte[0]) % (base_ms / 2 + 1)
        } else {
            0
        }
    };
    std::thread::sleep(Duration::from_millis(base_ms + jitter));
}

fn is_transport_error(error: &postgres::Error) -> bool {
    if error.is_closed() {
        return true;
    }
    let mut source = std::error::Error::source(error);
    while let Some(inner) = source {
        if inner.is::<std::io::Error>() {
            return true;
        }
        source = inner.source();
    }
    false
}

/// Maps a driver failure to the store classification. On mutations any
/// transport-class failure is `Ambiguous`: the write may have been applied
/// before the connection was lost and must never be blindly retried.
fn map_pg_error(error: &postgres::Error, mutation: bool) -> StoreError {
    // A dead connection with a SQLSTATE (for example 57P01 admin shutdown)
    // is transport loss, not a server verdict on the operation: on mutations
    // the outcome is unknowable and on reads it is retryable.
    if error.is_closed() || is_transport_error(error) {
        if mutation {
            return StoreError::Ambiguous;
        }
        return StoreError::Connection;
    }
    if let Some(state) = error.code() {
        return match state.code() {
            "28P01" | "28000" => StoreError::Authentication,
            "23505" | "40001" | "40P01" => StoreError::Conflict,
            _ => StoreError::Operation,
        };
    }
    StoreError::Operation
}

/// Whether an error means the Trvaru schema or its tables do not exist yet:
/// uninitialized storage reads as empty rather than as a failure.
fn is_missing_relation(error: &postgres::Error) -> bool {
    matches!(
        error.code().map(postgres::error::SqlState::code),
        Some("42P01" | "3F000")
    )
}

fn retry_read<T>(mut op: impl FnMut() -> Result<T, StoreError>) -> Result<T, StoreError> {
    let mut attempts = READ_ATTEMPTS;
    loop {
        match op() {
            Err(StoreError::Connection) if attempts > 1 => {
                attempts -= 1;
                backoff_sleep(READ_ATTEMPTS - attempts);
            }
            result => return result,
        }
    }
}

/// Connects with bounded retries (connection failures occur before any
/// server-visible state, so retrying them cannot double-apply anything).
pub(crate) fn connect_postgres(
    url: &str,
    flavor: PostgresFlavor,
    allow_insecure_transport: bool,
) -> Result<postgres::Client, StoreError> {
    let mut attempts = CONNECT_ATTEMPTS;
    loop {
        match connect_once(url, flavor, allow_insecure_transport) {
            Ok(client) => return Ok(client),
            Err(ConnectFailure::Policy) => return Err(StoreError::Connection),
            Err(ConnectFailure::Driver(error)) => {
                let mapped = map_pg_error(&error, false);
                // Authentication and server-side refusals are not retryable.
                if mapped != StoreError::Connection || attempts <= 1 {
                    return Err(mapped);
                }
                attempts -= 1;
                backoff_sleep(CONNECT_ATTEMPTS - attempts);
            }
        }
    }
}

/// Connection identity for one cached PostgreSQL client. The URL is digested
/// rather than retained so a cached entry cannot extend the lifetime of
/// embedded credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PostgresClientKey {
    url_digest: [u8; 32],
    flavor: &'static str,
    schema: String,
    allow_insecure_transport: bool,
}

pub(crate) fn postgres_client_key(
    url: &str,
    flavor: PostgresFlavor,
    schema: &str,
    allow_insecure_transport: bool,
) -> PostgresClientKey {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    PostgresClientKey {
        url_digest: hasher.finalize().into(),
        flavor: flavor.datastore_id(),
        schema: schema.to_owned(),
        allow_insecure_transport,
    }
}

/// Shared, mutex-guarded client handle held by the bounded factory cache and
/// by each store opened for an operation.
pub(crate) type SharedClient = Arc<Mutex<postgres::Client>>;

fn lock_client(
    client: &SharedClient,
) -> Result<std::sync::MutexGuard<'_, postgres::Client>, StoreError> {
    // A poisoned lock means a previous operation panicked mid-statement; the
    // connection's framing state is unknown, so degrade to a hard failure
    // rather than reusing it.
    client.lock().map_err(|_| StoreError::Operation)
}

/// PostgreSQL store bound to one schema inside the connected database.
///
/// The struct deliberately stores no `Debug`-renderable configuration: the
/// driver client may retain connection parameters, so `Debug` prints only
/// the non-secret schema name.
pub struct PostgresDatabaseStore {
    client: SharedClient,
    /// Reopens a dead connection in place so an already-open store recovers
    /// from a server restart like the driver's own pool would. The closure
    /// retains the connection parameters only in memory — equivalent to the
    /// driver client itself — and is never rendered or persisted.
    reconnect: Box<dyn Fn() -> Result<postgres::Client, StoreError> + Send>,
    /// Validated, quote-ready schema name (`"name"`).
    schema: String,
}

impl std::fmt::Debug for PostgresDatabaseStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PostgresDatabaseStore")
            .field("schema", &self.schema)
            .finish_non_exhaustive()
    }
}

impl PostgresDatabaseStore {
    #[must_use]
    pub(crate) fn new(
        client: SharedClient,
        reconnect: Box<dyn Fn() -> Result<postgres::Client, StoreError> + Send>,
        schema: &str,
    ) -> Self {
        debug_assert!(is_valid_postgres_schema(schema));
        Self {
            client,
            reconnect,
            schema: schema.to_owned(),
        }
    }

    /// `"schema"."table"` — the schema is validated against the identifier
    /// allowlist before any interpolation, and double-quoted regardless.
    fn table(&self, name: &str) -> String {
        format!("\"{}\".{name}", self.schema)
    }

    fn databases_table(&self) -> String {
        self.table(DATABASES_TABLE)
    }

    fn vaults_table(&self) -> String {
        self.table(VAULTS_TABLE)
    }

    fn meta_table(&self) -> String {
        self.table(META_TABLE)
    }

    /// Locks the shared client, transparently reopening the connection in
    /// place when the server closed it (restart, terminated backend) so an
    /// open store recovers without a new `remote_store` call.
    fn client(&self) -> Result<std::sync::MutexGuard<'_, postgres::Client>, StoreError> {
        let mut guard = lock_client(&self.client)?;
        if guard.is_closed() {
            *guard = (self.reconnect)()?;
        }
        Ok(guard)
    }

    /// Ensures the Trvaru schema and tables exist exactly once per creating
    /// write, serialized across concurrent initializers by a transaction
    /// advisory lock on the schema name. Least-privilege roles without
    /// `CREATE` on the database work when the schema already exists: the
    /// existence check runs first and `CREATE SCHEMA` is issued only when
    /// the schema is missing.
    fn ensure_schema(
        txn: &mut postgres::Transaction<'_>,
        schema: &str,
        meta_table: &str,
        databases_table: &str,
        vaults_table: &str,
    ) -> Result<(), StoreError> {
        txn.query_typed(
            "SELECT pg_advisory_xact_lock(hashtext($1))",
            &[(&schema as &(dyn postgres::types::ToSql + Sync), Type::TEXT)],
        )
        .map_err(|error| map_pg_error(&error, true))?;
        let schema_exists = txn
            .query_typed_one(
                "SELECT EXISTS(SELECT 1 FROM pg_namespace WHERE nspname = $1)",
                &[(&schema as &(dyn postgres::types::ToSql + Sync), Type::TEXT)],
            )
            .map_err(|error| map_pg_error(&error, true))?
            .get::<_, bool>(0);
        if !schema_exists {
            txn.batch_execute(&format!("CREATE SCHEMA \"{schema}\""))
                .map_err(|error| map_pg_error(&error, true))?;
        }
        txn.batch_execute(&format!(
            "CREATE TABLE IF NOT EXISTS {meta_table} (\
             version int primary key, \
             applied_at timestamptz not null default now())"
        ))
        .map_err(|error| map_pg_error(&error, true))?;
        // A recorded layout newer than this implementation can read fails
        // closed before any further objects are created.
        let recorded = txn
            .query_typed(&format!("SELECT version FROM {meta_table}"), &[])
            .map_err(|error| map_pg_error(&error, true))?;
        if recorded
            .iter()
            .any(|row| row.get::<_, i32>(0) > SCHEMA_VERSION)
        {
            return Err(StoreError::Unsupported);
        }
        txn.batch_execute(&format!(
            "CREATE TABLE IF NOT EXISTS {databases_table} (\
             id text primary key, \
             revision bigint not null, \
             document text not null)"
        ))
        .map_err(|error| map_pg_error(&error, true))?;
        txn.batch_execute(&format!(
            "CREATE TABLE IF NOT EXISTS {vaults_table} (\
             database_id text not null references {databases_table}(id), \
             id text not null, \
             revision bigint not null, \
             document text not null, \
             primary key (database_id, id))"
        ))
        .map_err(|error| map_pg_error(&error, true))?;
        txn.query_typed(
            &format!("INSERT INTO {meta_table} (version) VALUES ($1) ON CONFLICT DO NOTHING"),
            &[(
                &SCHEMA_VERSION as &(dyn postgres::types::ToSql + Sync),
                Type::INT4,
            )],
        )
        .map_err(|error| map_pg_error(&error, true))?;
        Ok(())
    }

    /// Refuses a recorded layout version newer than this build, inside the
    /// caller's transaction so the verdict and the operation share one
    /// snapshot. A missing meta table means uninitialized storage and is the
    /// caller's own not-found/conflict business, not a version verdict — it
    /// is detected with `to_regclass` rather than by tolerating the error,
    /// because a failed statement aborts the whole transaction (25P02).
    fn check_txn_version(
        txn: &mut postgres::Transaction<'_>,
        meta_table: &str,
        mutation: bool,
    ) -> Result<(), StoreError> {
        let exists = txn
            .query_typed_one(
                "SELECT to_regclass($1) IS NOT NULL",
                &[(
                    &meta_table as &(dyn postgres::types::ToSql + Sync),
                    Type::TEXT,
                )],
            )
            .map_err(|error| map_pg_error(&error, mutation))?
            .get::<_, bool>(0);
        if !exists {
            return Ok(());
        }
        let rows = txn
            .query_typed(&format!("SELECT version FROM {meta_table}"), &[])
            .map_err(|error| map_pg_error(&error, mutation))?;
        if rows.iter().any(|row| row.get::<_, i32>(0) > SCHEMA_VERSION) {
            return Err(StoreError::Unsupported);
        }
        Ok(())
    }

    /// Serializes one document row: the row key and revision must match the
    /// embedded canonical JSON, so a tampered row fails `Invalid`.
    fn database_row(row: &postgres::Row) -> Result<DatabaseDocument, StoreError> {
        let document_len: i32 = row.get(0);
        let text: String = row.get(1);
        if i64::from(document_len) > CONTAINER_MAX_BYTES.cast_signed() {
            return Err(StoreError::Invalid);
        }
        let json: serde_json::Value =
            serde_json::from_str(&text).map_err(|_| StoreError::Invalid)?;
        let document = database_document_from_json(&json).ok_or(StoreError::Invalid)?;
        let key: &str = row.get(2);
        let revision: i64 = row.get(3);
        if key != document.id || revision < 0 || revision.cast_unsigned() != document.revision {
            return Err(StoreError::Invalid);
        }
        Ok(document)
    }

    fn vault_row(row: &postgres::Row) -> Result<VaultDocument, StoreError> {
        let document_len: i32 = row.get(0);
        let text: String = row.get(1);
        if i64::from(document_len) > CONTAINER_MAX_BYTES.cast_signed() {
            return Err(StoreError::Invalid);
        }
        let json: serde_json::Value =
            serde_json::from_str(&text).map_err(|_| StoreError::Invalid)?;
        let document = vault_document_from_json(&json).ok_or(StoreError::Invalid)?;
        let database_id: &str = row.get(2);
        let key: &str = row.get(3);
        let revision: i64 = row.get(4);
        if database_id != document.database_id
            || key != document.id
            || revision < 0
            || revision.cast_unsigned() != document.revision
        {
            return Err(StoreError::Invalid);
        }
        Ok(document)
    }

    /// `SELECT` column list with a bounded document transfer: rows larger
    /// than the container maximum are detected by `octet_length` before the
    /// (truncated) text is materialized.
    fn database_select(&self) -> String {
        format!(
            "SELECT octet_length(document) AS document_len, \
             substr(document, 1, {}) AS document, id, revision \
             FROM {}",
            CONTAINER_MAX_BYTES + 1,
            self.databases_table()
        )
    }

    fn vault_select(&self) -> String {
        format!(
            "SELECT octet_length(document) AS document_len, \
             substr(document, 1, {}) AS document, database_id, id, revision \
             FROM {}",
            CONTAINER_MAX_BYTES + 1,
            self.vaults_table()
        )
    }

    fn read_database_row(
        txn: &mut postgres::Transaction<'_>,
        select: &str,
        database_id: &str,
    ) -> Result<Option<DatabaseDocument>, StoreError> {
        let rows = txn
            .query_typed(
                &format!("{select} WHERE id = $1"),
                &[(
                    &database_id as &(dyn postgres::types::ToSql + Sync),
                    Type::TEXT,
                )],
            )
            .map_err(|error| map_pg_error(&error, false))?;
        match rows.first() {
            Some(row) => Self::database_row(row).map(Some),
            None => Ok(None),
        }
    }

    fn read_vault_row(
        txn: &mut postgres::Transaction<'_>,
        select: &str,
        database_id: &str,
        vault_id: &str,
    ) -> Result<Option<VaultDocument>, StoreError> {
        let rows = txn
            .query_typed(
                &format!("{select} WHERE database_id = $1 AND id = $2"),
                &[
                    (
                        &database_id as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                    (
                        &vault_id as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                ],
            )
            .map_err(|error| map_pg_error(&error, false))?;
        match rows.first() {
            Some(row) => Self::vault_row(row).map(Some),
            None => Ok(None),
        }
    }

    /// Runs `op` inside one REPEATABLE READ read-only transaction so combined
    /// reads never observe a torn snapshot. Uninitialized storage (missing
    /// schema or tables) reads as the caller's `empty` value rather than
    /// failing, per the documented empty-storage contract; `to_regclass`
    /// detects this without relying on error SQLSTATEs mid-transaction.
    fn read_snapshot<T: Clone>(
        &mut self,
        empty: T,
        mut op: impl FnMut(&mut postgres::Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        retry_read(|| {
            let mut client = self.client()?;
            let mut txn = client
                .build_transaction()
                .isolation_level(IsolationLevel::RepeatableRead)
                .read_only(true)
                .start()
                .map_err(|error| map_pg_error(&error, false))?;
            txn.batch_execute(READ_STATEMENT_TIMEOUT)
                .map_err(|error| map_pg_error(&error, false))?;
            // A layout recorded by a newer build fails closed on every read,
            // even when the version landed after the store was opened.
            Self::check_txn_version(&mut txn, &self.meta_table(), false)?;
            let initialized = txn
                .query_typed_one(
                    "SELECT to_regclass($1) IS NOT NULL AND to_regclass($2) IS NOT NULL",
                    &[
                        (
                            &self.databases_table() as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                        (
                            &self.vaults_table() as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                    ],
                )
                .map_err(|error| map_pg_error(&error, false))?
                .get::<_, bool>(0);
            if !initialized {
                txn.rollback()
                    .map_err(|error| map_pg_error(&error, false))?;
                return Ok(empty.clone());
            }
            // A read-only COMMIT cannot corrupt data but still proves the
            // snapshot stayed coherent; treat its failure as a read failure.
            let value = op(&mut txn)?;
            txn.commit()
                .map(|()| value)
                .map_err(|error| map_pg_error(&error, false))
        })
    }

    /// Revision-guarded CAS on `trvaru_databases`, shared by `update_database`
    /// and the vault transactions.
    fn cas_database(
        txn: &mut postgres::Transaction<'_>,
        table: &str,
        database: &DatabaseDocument,
        expected_revision: u64,
    ) -> Result<(), StoreError> {
        if database.revision != expected_revision.saturating_add(1) {
            return Err(StoreError::Conflict);
        }
        let expected = i64::try_from(expected_revision).map_err(|_| StoreError::Invalid)?;
        let revision = i64::try_from(database.revision).map_err(|_| StoreError::Invalid)?;
        let document = database_document_to_json(database).to_string();
        let rows = txn
            .query_typed(
                &format!(
                    "UPDATE {table} SET revision = $2, document = $3 \
                     WHERE id = $1 AND revision = $4 RETURNING id"
                ),
                &[
                    (
                        &database.id as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                    (
                        &revision as &(dyn postgres::types::ToSql + Sync),
                        Type::INT8,
                    ),
                    (
                        &document as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                    (
                        &expected as &(dyn postgres::types::ToSql + Sync),
                        Type::INT8,
                    ),
                ],
            )
            .map_err(|error| map_pg_error(&error, true))?;
        if rows.is_empty() {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }
}

impl DatabaseStorePort for PostgresDatabaseStore {
    /// Creates the database document, initializing the schema inside the same
    /// transaction when it does not exist yet.
    fn create_database(&mut self, database: &DatabaseDocument) -> Result<(), StoreError> {
        let mut client = self.client()?;
        let mut txn = client
            .transaction()
            .map_err(|error| map_pg_error(&error, true))?;
        txn.batch_execute(WRITE_STATEMENT_TIMEOUT)
            .map_err(|error| map_pg_error(&error, true))?;
        let result = (|| -> Result<(), StoreError> {
            Self::ensure_schema(
                &mut txn,
                &self.schema,
                &self.meta_table(),
                &self.databases_table(),
                &self.vaults_table(),
            )?;
            let revision = i64::try_from(database.revision).map_err(|_| StoreError::Invalid)?;
            let document = database_document_to_json(database).to_string();
            txn.query_typed(
                &format!(
                    "INSERT INTO {} (id, revision, document) VALUES ($1, $2, $3) RETURNING id",
                    self.databases_table()
                ),
                &[
                    (
                        &database.id as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                    (
                        &revision as &(dyn postgres::types::ToSql + Sync),
                        Type::INT8,
                    ),
                    (
                        &document as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                ],
            )
            .map_err(|error| map_pg_error(&error, true))?;
            Ok(())
        })();
        match result {
            Ok(()) => txn.commit().map_err(|error| map_pg_error(&error, true)),
            Err(error) => {
                let _ = txn.rollback();
                Err(error)
            }
        }
    }

    /// Publishes a complete migration snapshot in one transaction: schema
    /// initialization (advisory-locked, create-only) runs in the same unit,
    /// then the database row and every vault row are inserted verbatim. Any
    /// existing row routed to this database id — database or vault —
    /// conflicts before the first insert, so a failed import leaves the
    /// schema exactly as it was.
    #[allow(clippy::too_many_lines)] // Occupancy checks plus verbatim parameterized row inserts stay in one explicit transaction.
    fn import_snapshot(
        &mut self,
        database: &DatabaseDocument,
        vaults: &[VaultDocument],
    ) -> Result<(), StoreError> {
        crate::modules::database::store::validate_snapshot_routing(database, vaults)?;
        let mut client = self.client()?;
        let mut txn = client
            .transaction()
            .map_err(|error| map_pg_error(&error, true))?;
        txn.batch_execute(WRITE_STATEMENT_TIMEOUT)
            .map_err(|error| map_pg_error(&error, true))?;
        let result = (|| -> Result<(), StoreError> {
            Self::ensure_schema(
                &mut txn,
                &self.schema,
                &self.meta_table(),
                &self.databases_table(),
                &self.vaults_table(),
            )?;
            let occupied = txn
                .query_typed_one(
                    &format!(
                        "SELECT EXISTS(SELECT 1 FROM {} WHERE id = $1)",
                        self.databases_table()
                    ),
                    &[(
                        &database.id as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    )],
                )
                .map_err(|error| map_pg_error(&error, true))?
                .get::<_, bool>(0);
            if occupied {
                return Err(StoreError::Conflict);
            }
            // Any vault row already routed to this database id — imported key
            // or not — claims the database's vault namespace and must abort
            // the import rather than merge with foreign records.
            let stray_vaults = txn
                .query_typed_one(
                    &format!(
                        "SELECT EXISTS(SELECT 1 FROM {} WHERE database_id = $1)",
                        self.vaults_table()
                    ),
                    &[(
                        &database.id as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    )],
                )
                .map_err(|error| map_pg_error(&error, true))?
                .get::<_, bool>(0);
            if stray_vaults {
                return Err(StoreError::Conflict);
            }
            let db_revision = i64::try_from(database.revision).map_err(|_| StoreError::Invalid)?;
            let db_document = database_document_to_json(database).to_string();
            txn.query_typed(
                &format!(
                    "INSERT INTO {} (id, revision, document) VALUES ($1, $2, $3) RETURNING id",
                    self.databases_table()
                ),
                &[
                    (
                        &database.id as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                    (
                        &db_revision as &(dyn postgres::types::ToSql + Sync),
                        Type::INT8,
                    ),
                    (
                        &db_document as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                ],
            )
            .map_err(|error| map_pg_error(&error, true))?;
            for vault in vaults {
                let revision = i64::try_from(vault.revision).map_err(|_| StoreError::Invalid)?;
                let document = vault_document_to_json(vault).to_string();
                txn.query_typed(
                    &format!(
                        "INSERT INTO {} (database_id, id, revision, document) \
                         VALUES ($1, $2, $3, $4) RETURNING id",
                        self.vaults_table()
                    ),
                    &[
                        (
                            &vault.database_id as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                        (
                            &vault.id as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                        (
                            &revision as &(dyn postgres::types::ToSql + Sync),
                            Type::INT8,
                        ),
                        (
                            &document as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                    ],
                )
                .map_err(|error| map_pg_error(&error, true))?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => txn.commit().map_err(|error| map_pg_error(&error, true)),
            Err(error) => {
                let _ = txn.rollback();
                Err(error)
            }
        }
    }

    fn create_vault_transactional(
        &mut self,
        database: &DatabaseDocument,
        expected_revision: u64,
        vault: &VaultDocument,
    ) -> Result<(), StoreError> {
        if vault.database_id != database.id {
            return Err(StoreError::Conflict);
        }
        let mut client = self.client()?;
        let mut txn = client
            .transaction()
            .map_err(|error| map_pg_error(&error, true))?;
        txn.batch_execute(WRITE_STATEMENT_TIMEOUT)
            .map_err(|error| map_pg_error(&error, true))?;
        let result = (|| -> Result<(), StoreError> {
            Self::check_txn_version(&mut txn, &self.meta_table(), true)?;
            Self::cas_database(
                &mut txn,
                &self.databases_table(),
                database,
                expected_revision,
            )?;
            // Uninitialized storage cannot satisfy the CAS precondition, so
            // reaching this point means the schema exists; a missing table
            // mid-flight is a hard failure, never an implicit create.
            let revision = i64::try_from(vault.revision).map_err(|_| StoreError::Invalid)?;
            let document = vault_document_to_json(vault).to_string();
            txn.query_typed(
                &format!(
                    "INSERT INTO {} (database_id, id, revision, document) \
                     VALUES ($1, $2, $3, $4) RETURNING id",
                    self.vaults_table()
                ),
                &[
                    (
                        &vault.database_id as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                    (
                        &vault.id as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                    (
                        &revision as &(dyn postgres::types::ToSql + Sync),
                        Type::INT8,
                    ),
                    (
                        &document as &(dyn postgres::types::ToSql + Sync),
                        Type::TEXT,
                    ),
                ],
            )
            .map_err(|error| match map_pg_error(&error, true) {
                StoreError::Operation if is_missing_relation(&error) => StoreError::Conflict,
                mapped => mapped,
            })?;
            Ok(())
        })();
        match result {
            Ok(()) => txn.commit().map_err(|error| map_pg_error(&error, true)),
            Err(error) => {
                let _ = txn.rollback();
                Err(error)
            }
        }
    }

    fn update_database(
        &mut self,
        database: &DatabaseDocument,
        expected_revision: u64,
    ) -> Result<(), StoreError> {
        if database.revision != expected_revision.saturating_add(1) {
            return Err(StoreError::Conflict);
        }
        let expected = i64::try_from(expected_revision).map_err(|_| StoreError::Invalid)?;
        let revision = i64::try_from(database.revision).map_err(|_| StoreError::Invalid)?;
        let document = database_document_to_json(database).to_string();
        // Mutations are never retried: a transport failure after the server
        // applied the write is ambiguous, not safely repeatable.
        let mut client = self.client()?;
        let mut txn = client
            .transaction()
            .map_err(|error| map_pg_error(&error, true))?;
        txn.batch_execute(WRITE_STATEMENT_TIMEOUT)
            .map_err(|error| map_pg_error(&error, true))?;
        let result = (|| -> Result<(), StoreError> {
            Self::check_txn_version(&mut txn, &self.meta_table(), true)?;
            let rows = txn
                .query_typed(
                    &format!(
                        "UPDATE {} SET revision = $2, document = $3 \
                         WHERE id = $1 AND revision = $4 RETURNING id",
                        self.databases_table()
                    ),
                    &[
                        (
                            &database.id as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                        (
                            &revision as &(dyn postgres::types::ToSql + Sync),
                            Type::INT8,
                        ),
                        (
                            &document as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                        (
                            &expected as &(dyn postgres::types::ToSql + Sync),
                            Type::INT8,
                        ),
                    ],
                )
                .map_err(|error| map_pg_error(&error, true))?;
            if rows.is_empty() {
                return Err(StoreError::Conflict);
            }
            Ok(())
        })();
        match result {
            Ok(()) => txn.commit().map_err(|error| map_pg_error(&error, true)),
            Err(error) => {
                let _ = txn.rollback();
                Err(error)
            }
        }
    }

    fn read_database(&mut self, database_id: &str) -> Result<Option<DatabaseDocument>, StoreError> {
        let select = self.database_select();
        self.read_snapshot(None, move |txn| {
            Self::read_database_row(txn, &select, database_id)
        })
    }

    fn read_vault(
        &mut self,
        database_id: &str,
        vault_id: &str,
    ) -> Result<Option<VaultDocument>, StoreError> {
        let select = self.vault_select();
        self.read_snapshot(None, move |txn| {
            Self::read_vault_row(txn, &select, database_id, vault_id)
        })
    }

    fn read_database_with_vaults(
        &mut self,
        database_id: &str,
    ) -> Result<Option<(DatabaseDocument, Vec<VaultDocument>)>, StoreError> {
        let database_select = self.database_select();
        let vault_select = self.vault_select();
        self.read_snapshot(None, move |txn| {
            let Some(database) = Self::read_database_row(txn, &database_select, database_id)?
            else {
                return Ok(None);
            };
            let vaults = Self::list_vault_rows(txn, &vault_select, database_id)?;
            Ok(Some((database, vaults)))
        })
    }

    fn read_database_and_vault(
        &mut self,
        database_id: &str,
        vault_id: &str,
    ) -> Result<DatabaseVaultRead, StoreError> {
        let database_select = self.database_select();
        let vault_select = self.vault_select();
        self.read_snapshot(DatabaseVaultRead::DatabaseMissing, move |txn| {
            let Some(database) = Self::read_database_row(txn, &database_select, database_id)?
            else {
                return Ok(DatabaseVaultRead::DatabaseMissing);
            };
            let Some(vault) = Self::read_vault_row(txn, &vault_select, database_id, vault_id)?
            else {
                return Ok(DatabaseVaultRead::VaultMissing);
            };
            Ok(DatabaseVaultRead::Found {
                database: Box::new(database),
                vault: Box::new(vault),
            })
        })
    }

    fn update_vault(
        &mut self,
        vault: &VaultDocument,
        expected_revision: u64,
    ) -> Result<(), StoreError> {
        if vault.revision != expected_revision.saturating_add(1) {
            return Err(StoreError::Conflict);
        }
        let expected = i64::try_from(expected_revision).map_err(|_| StoreError::Invalid)?;
        let revision = i64::try_from(vault.revision).map_err(|_| StoreError::Invalid)?;
        let document = vault_document_to_json(vault).to_string();
        let mut client = self.client()?;
        let mut txn = client
            .transaction()
            .map_err(|error| map_pg_error(&error, true))?;
        txn.batch_execute(WRITE_STATEMENT_TIMEOUT)
            .map_err(|error| map_pg_error(&error, true))?;
        let result = (|| -> Result<(), StoreError> {
            Self::check_txn_version(&mut txn, &self.meta_table(), true)?;
            let rows = txn
                .query_typed(
                    &format!(
                        "UPDATE {} SET revision = $3, document = $4 \
                         WHERE database_id = $1 AND id = $2 AND revision = $5 RETURNING id",
                        self.vaults_table()
                    ),
                    &[
                        (
                            &vault.database_id as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                        (
                            &vault.id as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                        (
                            &revision as &(dyn postgres::types::ToSql + Sync),
                            Type::INT8,
                        ),
                        (
                            &document as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                        (
                            &expected as &(dyn postgres::types::ToSql + Sync),
                            Type::INT8,
                        ),
                    ],
                )
                .map_err(|error| map_pg_error(&error, true))?;
            if rows.is_empty() {
                return Err(StoreError::Conflict);
            }
            Ok(())
        })();
        match result {
            Ok(()) => txn.commit().map_err(|error| map_pg_error(&error, true)),
            Err(error) => {
                let _ = txn.rollback();
                Err(error)
            }
        }
    }

    fn delete_vault_transactional(
        &mut self,
        database: &DatabaseDocument,
        expected_database_revision: u64,
        vault_id: &str,
        expected_vault_revision: u64,
    ) -> Result<(), StoreError> {
        let mut client = self.client()?;
        let mut txn = client
            .transaction()
            .map_err(|error| map_pg_error(&error, true))?;
        txn.batch_execute(WRITE_STATEMENT_TIMEOUT)
            .map_err(|error| map_pg_error(&error, true))?;
        let result = (|| -> Result<(), StoreError> {
            Self::check_txn_version(&mut txn, &self.meta_table(), true)?;
            Self::cas_database(
                &mut txn,
                &self.databases_table(),
                database,
                expected_database_revision,
            )?;
            let expected =
                i64::try_from(expected_vault_revision).map_err(|_| StoreError::Invalid)?;
            let rows = txn
                .query_typed(
                    &format!(
                        "DELETE FROM {} WHERE database_id = $1 AND id = $2 \
                         AND revision = $3 RETURNING id",
                        self.vaults_table()
                    ),
                    &[
                        (
                            &database.id as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                        (
                            &vault_id as &(dyn postgres::types::ToSql + Sync),
                            Type::TEXT,
                        ),
                        (
                            &expected as &(dyn postgres::types::ToSql + Sync),
                            Type::INT8,
                        ),
                    ],
                )
                .map_err(|error| map_pg_error(&error, true))?;
            if rows.is_empty() {
                return Err(StoreError::Conflict);
            }
            Ok(())
        })();
        match result {
            Ok(()) => txn.commit().map_err(|error| map_pg_error(&error, true)),
            Err(error) => {
                let _ = txn.rollback();
                Err(error)
            }
        }
    }

    fn list_vaults(&mut self, database_id: &str) -> Result<Vec<VaultDocument>, StoreError> {
        let select = self.vault_select();
        self.read_snapshot(Vec::new(), move |txn| {
            Self::list_vault_rows(txn, &select, database_id)
        })
    }

    fn inspect_contents(&mut self) -> Result<StoreInspection, StoreError> {
        let limit =
            i64::try_from(STORE_INSPECTION_SCAN_LIMIT).map_err(|_| StoreError::Operation)?;
        let database_select = self.database_select();
        let vault_select = self.vault_select();
        self.read_snapshot(StoreInspection::empty(), move |txn| {
            let (database_records, malformed_database_records) = Self::scan_rows(
                txn,
                &format!("{database_select} LIMIT {limit}"),
                Self::database_row,
            )?;
            let (vault_records, malformed_vault_records) = Self::scan_rows(
                txn,
                &format!("{vault_select} LIMIT {limit}"),
                Self::vault_row,
            )?;
            Ok(StoreInspection {
                database_records,
                malformed_database_records,
                vault_records,
                malformed_vault_records,
            })
        })
    }
}

impl PostgresDatabaseStore {
    fn list_vault_rows(
        txn: &mut postgres::Transaction<'_>,
        select: &str,
        database_id: &str,
    ) -> Result<Vec<VaultDocument>, StoreError> {
        let rows = txn
            .query_typed(
                &format!("{select} WHERE database_id = $1"),
                &[(
                    &database_id as &(dyn postgres::types::ToSql + Sync),
                    Type::TEXT,
                )],
            )
            .map_err(|error| map_pg_error(&error, false))?;
        rows.iter().map(Self::vault_row).collect()
    }

    fn scan_rows<T>(
        txn: &mut postgres::Transaction<'_>,
        query: &str,
        parse: fn(&postgres::Row) -> Result<T, StoreError>,
    ) -> Result<(Vec<T>, usize), StoreError> {
        let rows = txn
            .query_typed(query, &[])
            .map_err(|error| map_pg_error(&error, false))?;
        let mut valid = Vec::new();
        let mut malformed = 0usize;
        for row in &rows {
            match parse(row) {
                Ok(record) => valid.push(record),
                Err(StoreError::Invalid) => malformed += 1,
                Err(error) => return Err(error),
            }
        }
        Ok((valid, malformed))
    }
}

/// Checks the recorded layout version on a freshly opened store. Missing
/// schema/meta (uninitialized storage) is acceptable; a recorded version
/// newer than this implementation is `Unsupported` on every connect.
pub(crate) fn check_schema_version(client: &SharedClient, schema: &str) -> Result<(), StoreError> {
    let meta = format!("\"{schema}\".{META_TABLE}");
    let mut attempts = READ_ATTEMPTS;
    loop {
        let outcome = {
            let mut guard = lock_client(client)?;
            if guard.is_closed() {
                Err(StoreError::Connection)
            } else {
                match guard.query_typed(&format!("SELECT version FROM {meta}"), &[]) {
                    Ok(rows) => Ok(rows.iter().any(|row| row.get::<_, i32>(0) > SCHEMA_VERSION)),
                    // Uninitialized storage: no recorded version to reject.
                    Err(error) if is_missing_relation(&error) => return Ok(()),
                    Err(error) => Err(map_pg_error(&error, false)),
                }
            }
        };
        match outcome {
            Ok(true) => return Err(StoreError::Unsupported),
            Ok(false) => return Ok(()),
            Err(StoreError::Connection) if attempts > 1 => {
                attempts -= 1;
                backoff_sleep(READ_ATTEMPTS - attempts);
            }
            Err(error) => return Err(error),
        }
    }
}

/// Classifies a connect failure for the probe. Authentication SQLSTATEs and
/// `3D000` (missing database) are server answers; a rustls source means TLS
/// negotiation or verification failed; an `io::ErrorKind::TimedOut` source is
/// the connect deadline; everything else means no answer at all.
fn classify_connect_failure(error: &postgres::Error) -> ProbeState {
    if let Some(state) = error.code() {
        return match state.code() {
            "28P01" | "28000" => ProbeState::NotAuthorized,
            "3D000" => ProbeState::DatabaseMissing,
            "42501" => ProbeState::PermissionDenied,
            _ => ProbeState::Disconnected,
        };
    }
    // tokio-postgres reports TLS handshake failures as `Kind::Tls`, which has
    // neither a SqlState nor a `rustls::Error` in the source chain: the driver
    // flattens it into an io::Error whose message embeds the rustls reason.
    // Its Display ("error performing TLS handshake") plus certificate text in
    // the flattened source are the truthful signals.
    if error.to_string() == "error performing TLS handshake" {
        return ProbeState::TlsFailure;
    }
    let mut source = std::error::Error::source(error);
    let mut saw_tls = false;
    let mut saw_timeout = false;
    while let Some(inner) = source {
        if inner.is::<rustls::Error>() {
            saw_tls = true;
        }
        if let Some(io) = inner.downcast_ref::<std::io::Error>() {
            if io.kind() == std::io::ErrorKind::TimedOut {
                saw_timeout = true;
            }
            if io.to_string().contains("certificate") {
                saw_tls = true;
            }
        }
        source = inner.source();
    }
    if saw_tls {
        ProbeState::TlsFailure
    } else if saw_timeout {
        ProbeState::Timeout
    } else {
        ProbeState::Disconnected
    }
}

fn connect_failure_detail(state: ProbeState) -> &'static str {
    match state {
        ProbeState::NotAuthorized => "server reachable; authentication failed",
        ProbeState::DatabaseMissing => "server reachable; the named database does not exist",
        ProbeState::TlsFailure => "TLS negotiation or certificate verification failed",
        ProbeState::Timeout => "server did not answer before the connect deadline",
        ProbeState::PermissionDenied => "server reachable; the role lacks required privileges",
        _ => "server unreachable or authentication failed",
    }
}

/// Probes a PostgreSQL deployment: connect, server-version check, a real
/// write-free BEGIN/ROLLBACK transaction probe, schema-initialization state,
/// and the privileges the storage contract requires. The URL is consumed in
/// memory only; details are static strings that never echo it.
#[must_use]
pub(crate) fn probe_postgres(
    flavor: PostgresFlavor,
    schema: &str,
    url: &str,
    allow_insecure_transport: bool,
) -> StoreProbe {
    let invalid = |detail: &'static str| StoreProbe {
        ok: false,
        transaction_capable: false,
        state: ProbeState::Invalid,
        detail: detail.into(),
    };
    if !is_valid_postgres_schema(schema) {
        return invalid("schema name is invalid");
    }
    if resolve_transport(url, flavor, allow_insecure_transport).is_err() {
        return invalid("connection string is invalid or its transport is not permitted");
    }
    // Single diagnostic connect: classify the raw driver error so the probe
    // can distinguish timeout/TLS/auth/missing-database truthfully.
    let mut client = match connect_once(url, flavor, allow_insecure_transport) {
        Ok(client) => client,
        Err(ConnectFailure::Policy) => {
            return invalid("connection string is invalid or its transport is not permitted");
        }
        Err(ConnectFailure::Driver(error)) => {
            let state = classify_connect_failure(&error);
            return StoreProbe {
                ok: false,
                transaction_capable: false,
                state,
                detail: connect_failure_detail(state).into(),
            };
        }
    };
    // Server version gate.
    let version = client.query_typed("SHOW server_version_num", &[]);
    let version_num: i64 = match version {
        Ok(rows) => rows
            .first()
            .and_then(|row| row.try_get::<_, String>(0).ok())
            .and_then(|text| text.parse::<i64>().ok())
            .unwrap_or(0),
        Err(error) => {
            let state = classify_connect_failure(&error);
            return StoreProbe {
                ok: false,
                transaction_capable: false,
                state,
                detail: connect_failure_detail(state).into(),
            };
        }
    };
    if version_num < MIN_SERVER_VERSION {
        return StoreProbe {
            ok: false,
            transaction_capable: false,
            state: ProbeState::Available,
            detail:
                "server reachable; PostgreSQL server version is below the supported minimum (13)"
                    .into(),
        };
    }
    // Real write-free transaction probe: BEGIN, a trivial read, ROLLBACK.
    let transaction_capable = client
        .batch_execute("BEGIN")
        .and_then(|()| client.batch_execute(WRITE_STATEMENT_TIMEOUT))
        .and_then(|()| client.batch_execute("SELECT 1"))
        .and_then(|()| client.batch_execute("ROLLBACK"))
        .is_ok();
    // Schema state and privileges.
    let detail = schema_probe_detail(&mut client, schema);
    let (ok, state) = match detail {
        SchemaDetail::NeedsInit { can_create } | SchemaDetail::TablesMissing { can_create }
            if !can_create =>
        {
            (false, ProbeState::PermissionDenied)
        }
        SchemaDetail::VersionUnsupported | SchemaDetail::InsufficientPrivileges => {
            (false, ProbeState::PermissionDenied)
        }
        _ => (true, ProbeState::Available),
    };
    StoreProbe {
        ok: ok && version_num >= MIN_SERVER_VERSION,
        transaction_capable,
        state,
        detail: detail.text(transaction_capable),
    }
}

enum SchemaDetail {
    /// Schema absent; `can_create` reports database-level CREATE privilege.
    NeedsInit { can_create: bool },
    /// Schema present but Trvaru tables absent; `can_create` reports
    /// schema-level CREATE privilege needed for init-on-write.
    TablesMissing { can_create: bool },
    /// A recorded layout version newer than this implementation.
    VersionUnsupported,
    /// Required USAGE/table privileges are missing.
    InsufficientPrivileges,
    /// Initialized schema with required privileges.
    Ready,
}

impl SchemaDetail {
    fn text(&self, transaction_capable: bool) -> String {
        let base = match self {
            Self::NeedsInit { can_create: true } => {
                "server reachable; Trvaru schema is not initialized and will be created on first write"
            }
            Self::NeedsInit { can_create: false } => {
                "server reachable; Trvaru schema is not initialized and the role cannot create it (CREATE on the database is required once)"
            }
            Self::TablesMissing { can_create: true } => {
                "server reachable; Trvaru tables are missing and will be created on first write"
            }
            Self::TablesMissing { can_create: false } => {
                "server reachable; Trvaru tables are missing and the role cannot create them (CREATE on the schema is required once)"
            }
            Self::VersionUnsupported => {
                "server reachable; Trvaru storage layout version is newer than this build supports"
            }
            Self::InsufficientPrivileges => {
                "server reachable; the role lacks the schema/table privileges the storage contract requires"
            }
            Self::Ready => {
                if transaction_capable {
                    "server reachable; transaction capability proven by a write-free transaction probe; Trvaru schema initialized"
                } else {
                    "server reachable; transaction capability could not be proven by the write-free transaction probe; Trvaru schema initialized"
                }
            }
        };
        if matches!(self, Self::Ready) {
            base.to_owned()
        } else if transaction_capable {
            format!("{base}; transaction capability proven by a write-free transaction probe")
        } else {
            format!("{base}; transaction capability could not be proven")
        }
    }
}

fn query_bool(client: &mut postgres::Client, sql: &str) -> bool {
    client
        .query_typed(sql, &[])
        .ok()
        .and_then(|rows| rows.first().map(|row| row.get::<_, bool>(0)))
        .unwrap_or(false)
}

fn query_bool_p(client: &mut postgres::Client, sql: &str, argument: &str) -> bool {
    client
        .query_typed(
            sql,
            &[(
                &argument as &(dyn postgres::types::ToSql + Sync),
                Type::TEXT,
            )],
        )
        .ok()
        .and_then(|rows| rows.first().map(|row| row.get::<_, bool>(0)))
        .unwrap_or(false)
}

fn schema_probe_detail(client: &mut postgres::Client, schema: &str) -> SchemaDetail {
    let schema_exists = client
        .query_typed(
            "SELECT EXISTS(SELECT 1 FROM pg_namespace WHERE nspname = $1)",
            &[(&schema as &(dyn postgres::types::ToSql + Sync), Type::TEXT)],
        )
        .ok()
        .and_then(|rows| rows.first().map(|row| row.get::<_, bool>(0)))
        .unwrap_or(false);
    if !schema_exists {
        let can_create = query_bool(
            client,
            "SELECT has_database_privilege(current_database(), 'CREATE')",
        );
        return SchemaDetail::NeedsInit { can_create };
    }
    let meta = format!("\"{schema}\".{META_TABLE}");
    let databases = format!("\"{schema}\".{DATABASES_TABLE}");
    let vaults = format!("\"{schema}\".{VAULTS_TABLE}");
    let tables_exist = client
        .query_typed(
            "SELECT to_regclass($1) IS NOT NULL AND to_regclass($2) IS NOT NULL AND to_regclass($3) IS NOT NULL",
            &[
                (&meta as &(dyn postgres::types::ToSql + Sync), Type::TEXT),
                (&databases as &(dyn postgres::types::ToSql + Sync), Type::TEXT),
                (&vaults as &(dyn postgres::types::ToSql + Sync), Type::TEXT),
            ],
        )
        .ok()
        .and_then(|rows| rows.first().map(|row| row.get::<_, bool>(0)))
        .unwrap_or(false);
    if !tables_exist {
        let can_create = query_bool_p(
            client,
            "SELECT has_schema_privilege($1, 'USAGE, CREATE')",
            schema,
        );
        return SchemaDetail::TablesMissing { can_create };
    }
    let newer = client
        .query_typed(&format!("SELECT version FROM {meta}"), &[])
        .is_ok_and(|rows| rows.iter().any(|row| row.get::<_, i32>(0) > SCHEMA_VERSION));
    if newer {
        return SchemaDetail::VersionUnsupported;
    }
    let privileged = query_bool_p(client, "SELECT has_schema_privilege($1, 'USAGE')", schema)
        && query_bool_p(
            client,
            "SELECT has_table_privilege($1, 'SELECT, INSERT, UPDATE, DELETE')",
            &databases,
        )
        && query_bool_p(
            client,
            "SELECT has_table_privilege($1, 'SELECT, INSERT, UPDATE, DELETE')",
            &vaults,
        );
    if privileged {
        SchemaDetail::Ready
    } else {
        SchemaDetail::InsufficientPrivileges
    }
}

#[cfg(test)]
mod tests {
    use super::{
        PostgresClientKey, TlsRequirement, postgres_client_key, probe_postgres, resolve_transport,
        split_url,
    };
    use crate::modules::database::remote::PostgresFlavor;
    use crate::modules::database::store::ProbeState;

    fn requirement(url: &str, flavor: PostgresFlavor, allow: bool) -> Option<TlsRequirement> {
        resolve_transport(url, flavor, allow)
            .ok()
            .map(|(_, req, _)| req)
    }

    #[test]
    fn transport_policy_accepts_only_postgres_schemes() {
        assert!(split_url("postgres://u:p@h/db").is_ok());
        assert!(split_url("postgresql://u:p@h/db").is_ok());
        assert!(split_url("mongodb://u:p@h/db").is_err());
        assert!(split_url("http://h/db").is_err());
        // Missing database name is a policy rejection, not a driver default.
        assert!(split_url("postgresql://u:p@h").is_err());
        assert!(split_url("postgresql://u:p@h/").is_err());
        assert!(split_url("postgresql://u:p@h/?sslmode=require").is_err());
    }

    #[test]
    fn transport_policy_strips_and_maps_sslmode() {
        let facts = split_url("postgresql://u@h/db?sslmode=verify-full&application_name=trvaru")
            .expect("facts");
        assert_eq!(facts.sslmode.as_deref(), Some("verify-full"));
        // sslmode never reaches the driver (verify-* values are unsupported
        // there); other parameters pass through.
        assert!(!facts.stripped.contains("sslmode"));
        assert!(facts.stripped.contains("application_name=trvaru"));
        assert_eq!(
            requirement(
                "postgresql://u@db.example.com/trvaru?sslmode=require",
                PostgresFlavor::Standard,
                false
            ),
            Some(TlsRequirement::Required)
        );
        assert_eq!(
            requirement(
                "postgresql://u@db.example.com/trvaru?sslmode=verify-ca",
                PostgresFlavor::Standard,
                false
            ),
            Some(TlsRequirement::Required)
        );
    }

    #[test]
    fn transport_policy_rejects_unknown_sslmode_and_options() {
        for url in [
            "postgresql://h/db?sslmode=disable-me",
            "postgresql://h/db?sslmode=allow",
            "postgresql://h/db?options=-c%20statement_timeout%3D0",
            "postgresql://h/db?sslmode=require&options=x",
        ] {
            assert!(
                resolve_transport(url, PostgresFlavor::Standard, true).is_err(),
                "{url} must be rejected"
            );
        }
    }

    #[test]
    fn transport_policy_plaintext_needs_loopback_or_opt_in() {
        // Loopback plaintext is permitted.
        assert_eq!(
            requirement(
                "postgresql://127.0.0.1:5432/trvaru?sslmode=disable",
                PostgresFlavor::Standard,
                false
            ),
            Some(TlsRequirement::Disabled)
        );
        assert_eq!(
            requirement(
                "postgresql://localhost/trvaru?sslmode=disable",
                PostgresFlavor::Standard,
                false
            ),
            Some(TlsRequirement::Disabled)
        );
        // Remote plaintext is rejected without the explicit opt-in, and every
        // host in a multi-host list must qualify.
        for url in [
            "postgresql://db.example.com/trvaru?sslmode=disable",
            "postgresql://127.0.0.1,db.example.com/trvaru?sslmode=disable",
        ] {
            assert!(
                resolve_transport(url, PostgresFlavor::Standard, false).is_err(),
                "{url} must be rejected"
            );
        }
        assert_eq!(
            requirement(
                "postgresql://db.example.com/trvaru?sslmode=disable",
                PostgresFlavor::Standard,
                true
            ),
            Some(TlsRequirement::Disabled)
        );
    }

    #[test]
    fn transport_policy_hostaddr_is_a_real_connect_target() {
        // `hostaddr` overrides the network address the driver dials: a
        // loopback-looking host name or an absent host must not mask a
        // remote hostaddr, or plaintext could reach a remote server.
        for url in [
            "postgresql://u@/db?hostaddr=203.0.113.5&sslmode=disable",
            "postgresql://u@localhost/db?hostaddr=203.0.113.5&sslmode=disable",
            "postgresql://u@localhost/db?hostaddr=127.0.0.1,203.0.113.5&sslmode=disable",
        ] {
            assert!(
                resolve_transport(url, PostgresFlavor::Standard, false).is_err(),
                "{url} must be rejected: hostaddr selects the real connect target"
            );
        }
        // A remote hostaddr also forces `prefer` up to `require`.
        assert_eq!(
            requirement(
                "postgresql://u@localhost/db?hostaddr=203.0.113.5&sslmode=prefer",
                PostgresFlavor::Standard,
                false
            ),
            Some(TlsRequirement::Required)
        );
        // Loopback hostaddr stays plaintext-permitted, host present or not.
        assert_eq!(
            requirement(
                "postgresql://u@/db?hostaddr=127.0.0.1&sslmode=disable",
                PostgresFlavor::Standard,
                false
            ),
            Some(TlsRequirement::Disabled)
        );
        assert_eq!(
            requirement(
                "postgresql://u@localhost/db?hostaddr=127.0.0.1&sslmode=disable",
                PostgresFlavor::Standard,
                false
            ),
            Some(TlsRequirement::Disabled)
        );
        // Neon never resolves to plaintext even for a loopback hostaddr, and
        // a loopback-shaped Neon URL must not weaken the TLS invariant.
        assert!(
            resolve_transport(
                "postgresql://u@/db?hostaddr=127.0.0.1&sslmode=disable",
                PostgresFlavor::Neon,
                false
            )
            .is_err()
        );
        assert_eq!(
            requirement(
                "postgresql://u@/db?hostaddr=127.0.0.1",
                PostgresFlavor::Neon,
                false
            ),
            Some(TlsRequirement::Required)
        );
    }

    #[test]
    fn transport_policy_prefer_upgrades_to_require_on_remote_hosts() {
        // Remote `prefer` must never silently fall back to plaintext.
        assert_eq!(
            requirement(
                "postgresql://db.example.com/trvaru",
                PostgresFlavor::Standard,
                false
            ),
            Some(TlsRequirement::Required)
        );
        assert_eq!(
            requirement(
                "postgresql://db.example.com/trvaru?sslmode=prefer",
                PostgresFlavor::Standard,
                false
            ),
            Some(TlsRequirement::Required)
        );
        // Loopback `prefer` keeps the driver's TLS-first negotiation.
        assert_eq!(
            requirement(
                "postgresql://127.0.0.1/trvaru?sslmode=prefer",
                PostgresFlavor::Standard,
                false
            ),
            Some(TlsRequirement::Preferred)
        );
    }

    #[test]
    fn transport_policy_neon_always_requires_tls() {
        assert!(
            resolve_transport(
                "postgresql://ep-x.neon.tech/db?sslmode=disable",
                PostgresFlavor::Neon,
                true
            )
            .is_err()
        );
        assert_eq!(
            requirement(
                "postgresql://ep-x.neon.tech/db?sslmode=prefer",
                PostgresFlavor::Neon,
                true
            ),
            Some(TlsRequirement::Required)
        );
        assert_eq!(
            requirement(
                "postgresql://ep-x.neon.tech/db",
                PostgresFlavor::Neon,
                false
            ),
            Some(TlsRequirement::Required)
        );
    }

    #[test]
    fn transport_policy_defaults_connect_timeout_per_flavor() {
        let (standard, _, _) = resolve_transport(
            "postgresql://h/db?sslmode=require",
            PostgresFlavor::Standard,
            false,
        )
        .expect("standard");
        assert_eq!(
            standard.get_connect_timeout(),
            Some(&std::time::Duration::from_secs(10))
        );
        let (neon, _, _) = resolve_transport(
            "postgresql://h/db?sslmode=require",
            PostgresFlavor::Neon,
            false,
        )
        .expect("neon");
        assert_eq!(
            neon.get_connect_timeout(),
            Some(&std::time::Duration::from_secs(20))
        );
        // An explicit URL value always wins.
        let (explicit, _, _) = resolve_transport(
            "postgresql://h/db?sslmode=require&connect_timeout=3",
            PostgresFlavor::Neon,
            false,
        )
        .expect("explicit");
        assert_eq!(
            explicit.get_connect_timeout(),
            Some(&std::time::Duration::from_secs(3))
        );
    }

    #[test]
    fn invalid_probe_never_echoes_url_material() {
        let url = "postgresql://svc:s3cr3t-canary@db.example.com/trvaru?sslmode=bogus";
        let probe = probe_postgres(PostgresFlavor::Standard, "trvaru", url, false);
        assert_eq!(probe.state, ProbeState::Invalid);
        let rendered = format!("{probe:?} {}", probe.detail);
        assert!(!rendered.contains("s3cr3t-canary"), "{rendered}");
        assert!(!rendered.contains("db.example.com"), "{rendered}");
        assert!(!rendered.contains("postgresql://"), "{rendered}");
    }

    #[test]
    fn invalid_schema_probe_never_echoes_url_material() {
        let url = "postgresql://svc:s3cr3t-canary@h/trvaru";
        let probe = probe_postgres(PostgresFlavor::Standard, "pg_bad", url, false);
        assert_eq!(probe.state, ProbeState::Invalid);
        assert!(!probe.detail.contains("s3cr3t-canary"), "{}", probe.detail);
    }

    #[test]
    fn client_key_digests_url_without_retaining_it() {
        let url = "postgresql://svc:s3cr3t-canary@h/trvaru";
        let key: PostgresClientKey =
            postgres_client_key(url, PostgresFlavor::Standard, "trvaru", false);
        let rendered = format!("{key:?}");
        assert!(!rendered.contains("s3cr3t-canary"), "{rendered}");
        assert_ne!(
            key,
            postgres_client_key(
                "postgresql://svc:other@h/trvaru",
                PostgresFlavor::Standard,
                "trvaru",
                false
            )
        );
        assert_ne!(
            key,
            postgres_client_key(url, PostgresFlavor::Neon, "trvaru", false)
        );
        assert_ne!(
            key,
            postgres_client_key(url, PostgresFlavor::Standard, "other", false)
        );
    }
}
