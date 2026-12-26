//! Real-PostgreSQL integration evidence for the zero-knowledge storage
//! adapter. Every test is `#[ignore]`d and gated on `TRVARU_TEST_POSTGRES_*`
//! environment variables; provision the loopback cluster and the matching
//! exports with `scripts/postgres-test-server.sh` (binaries and data live
//! under `target/` only, synthetic credentials, loopback listeners).

#[cfg(test)]
mod tests {
    use crate::infrastructure::filesystem::LocalProtectedFileSystem;
    use crate::infrastructure::locking::LocalLocking;
    use crate::infrastructure::storage::LocalDatabaseStoreFactory;
    use crate::infrastructure::storage::tests::{sample_database, sample_vault};
    use crate::modules::database::remote::{PostgresFlavor, RemoteTarget};
    use crate::modules::database::store::{
        DatabaseStoreFactoryPort, DatabaseStorePort, DatabaseVaultRead, ProbeState,
        STORE_INSPECTION_SCAN_LIMIT, StoreError,
    };
    use crate::modules::onboarding::service::{
        InitializationRequest, NeverCancelled, OnboardingEngine, StorageSelection,
    };
    use crate::security::secrets::SecretString;
    use std::sync::atomic::{AtomicU64, Ordering};

    const ADMIN_URL: &str = "TRVARU_TEST_POSTGRES_ADMIN_URL";
    const BASE_URL: &str = "TRVARU_TEST_POSTGRES_URL";
    const LP_URL: &str = "TRVARU_TEST_POSTGRES_LP_URL";
    const NOPRIV_URL: &str = "TRVARU_TEST_POSTGRES_NOPRIV_URL";
    const TLS_URL: &str = "TRVARU_TEST_POSTGRES_TLS_URL";
    const TEST_DB: &str = "trvaru_test";
    const SECOND_DB: &str = "trvaru_second";
    const TEST_PASSWORD: &str = "trvaru-test-pass";

    fn env_url(name: &str) -> String {
        std::env::var(name).unwrap_or_else(|_| {
            panic!(
                "{name} is unset; provision the loopback test server with \
                 scripts/postgres-test-server.sh and source \
                 target/trvaru-test-tmp/postgres/test-env.sh"
            )
        })
    }

    fn unique_schema(tag: &str) -> String {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
        format!(
            "t{:x}_{}_{}",
            std::process::id(),
            tag,
            nanos.wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed))
        )
        .chars()
        .take(63)
        .collect()
    }

    fn target(schema: &str) -> RemoteTarget {
        RemoteTarget::Postgres {
            flavor: PostgresFlavor::Standard,
            schema: schema.to_owned(),
        }
    }

    /// The shared fixture must survive the strict parsers the adapter runs on
    /// every row read; drift here turns into Invalid reads against a real
    /// server, which is far harder to diagnose than a local assertion.
    #[test]
    fn sample_documents_survive_strict_parsers() {
        use crate::modules::database::documents::{
            database_document_from_json, database_document_to_json, vault_document_from_json,
            vault_document_to_json,
        };
        assert!(
            database_document_from_json(&database_document_to_json(&sample_database("db_a", 0)))
                .is_some()
        );
        assert!(
            vault_document_from_json(&vault_document_to_json(&sample_vault("db_a", "vault_a")))
                .is_some()
        );
    }

    /// A revision bump re-binds the catalog AAD exactly as a real update's
    /// re-seal would; the strict parser rejects a document whose envelope
    /// revision disagrees with the record revision.
    fn set_database_revision(
        database: &mut crate::modules::database::documents::DatabaseDocument,
        revision: u64,
    ) {
        database.revision = revision;
        database.encrypted_catalog.aad.revision = revision;
    }

    /// Same binding for vaults: `encrypted_payload.revision` is the vault
    /// envelope's authenticated revision and must track the record revision.
    fn set_vault_revision(
        vault: &mut crate::modules::database::documents::VaultDocument,
        revision: u64,
    ) {
        vault.revision = revision;
        vault.encrypted_payload.revision = revision;
    }

    /// Rebases a connection URL onto another database in the same server.
    fn url_for_database(url: &str, database: &str) -> String {
        let (head, query) = match url.split_once('?') {
            Some((head, query)) => (head, Some(query)),
            None => (url, None),
        };
        let authority = head.rsplit_once('/').map_or(head, |(a, _)| a);
        match query {
            Some(query) => format!("{authority}/{database}?{query}"),
            None => format!("{authority}/{database}"),
        }
    }

    fn admin_client(database: &str) -> postgres::Client {
        postgres::Client::connect(
            &url_for_database(&env_url(ADMIN_URL), database),
            postgres::NoTls,
        )
        .expect("admin connection")
    }

    /// Drops every registered schema on test exit (including panics) so the
    /// throwaway cluster never accumulates generated data.
    struct SchemaGuard {
        drops: Vec<(String, String)>,
    }

    impl SchemaGuard {
        fn new() -> Self {
            Self { drops: Vec::new() }
        }
        fn track(&mut self, database: &str, schema: &str) {
            self.drops.push((database.to_owned(), schema.to_owned()));
        }
    }

    impl Drop for SchemaGuard {
        fn drop(&mut self) {
            if std::env::var(ADMIN_URL).is_err() {
                return;
            }
            for (database, schema) in self.drops.drain(..) {
                let url = url_for_database(&env_url(ADMIN_URL), &database);
                if let Ok(mut client) = postgres::Client::connect(&url, postgres::NoTls) {
                    let _ = client
                        .batch_execute(&format!("DROP SCHEMA IF EXISTS \"{schema}\" CASCADE"));
                }
            }
        }
    }

    fn factory() -> LocalDatabaseStoreFactory {
        LocalDatabaseStoreFactory::new()
    }

    fn pg_store(url: &str, schema: &str) -> Box<dyn DatabaseStorePort> {
        let factories = factory();
        DatabaseStoreFactoryPort::remote_store(&factories, &target(schema), url, false)
            .expect("open postgres store")
    }

    fn pg_probe(url: &str, schema: &str) -> crate::modules::database::store::StoreProbe {
        let factories = factory();
        DatabaseStoreFactoryPort::probe_remote(&factories, &target(schema), url, false)
    }

    fn test_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(format!(
                "pg-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            ));
        std::fs::create_dir_all(&dir).expect("create test dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&dir);
        dir
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL and a provisioned loopback PostgreSQL"]
    #[allow(clippy::too_many_lines)]
    fn store_contract_round_trip_create_read_update_delete() {
        let schema = unique_schema("contract");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(BASE_URL);
        let mut store = pg_store(&url, &schema);

        // Empty schema reads as empty, never as an error.
        assert!(store.read_database("db_a").expect("empty read").is_none());

        // create + read back (row keys and revisions verified on read).
        let mut database = sample_database("db_a", 0);
        store.create_database(&database).expect("create database");
        let stored = store
            .read_database("db_a")
            .expect("read")
            .expect("row present");
        assert_eq!(stored, database);
        store
            .create_database(&database)
            .expect_err("duplicate id must conflict");

        // CAS update: expected+1 enforced, stale revision conflicts.
        set_database_revision(&mut database, 1);
        store
            .update_database(&database, 0)
            .expect("CAS update to revision 1");
        set_database_revision(&mut database, 3);
        assert_eq!(
            store.update_database(&database, 1),
            Err(StoreError::Conflict),
            "update must carry exactly expected+1"
        );
        set_database_revision(&mut database, 2);
        assert_eq!(
            store.update_database(&database, 0),
            Err(StoreError::Conflict),
            "stale revision must conflict"
        );

        // Transactional vault create: identity bound, both revisions checked.
        let vault = sample_vault("db_a", "vault_a");
        store
            .create_vault_transactional(&database, 1, &vault)
            .expect("transactional vault create");
        let mut foreign = sample_vault("db_b", "vault_b");
        foreign.database_id = "db_b".into();
        let foreign_database = sample_database("db_b", 2);
        assert_eq!(
            store.create_vault_transactional(&foreign_database, 1, &foreign),
            Err(StoreError::Conflict),
            "missing/foreign database identity must conflict"
        );
        let mismatched = sample_vault("db_b", "vault_c");
        assert_eq!(
            store.create_vault_transactional(&database, 2, &mismatched),
            Err(StoreError::Conflict),
            "vault/database identity mismatch must conflict"
        );
        assert_eq!(
            store.create_vault_transactional(&database, 2, &vault),
            Err(StoreError::Conflict),
            "duplicate vault id must conflict"
        );

        // Snapshot reads.
        match store
            .read_database_and_vault("db_a", "vault_a")
            .expect("combined read")
        {
            DatabaseVaultRead::Found { database, vault } => {
                assert_eq!(database.revision, 2);
                assert_eq!(vault.revision, 0);
            }
            other => panic!("expected Found, got {other:?}"),
        }
        let (snapshot_database, snapshot_vaults) = store
            .read_database_with_vaults("db_a")
            .expect("snapshot read")
            .expect("database present");
        assert_eq!(snapshot_database.revision, 2);
        assert_eq!(snapshot_vaults.len(), 1);
        assert_eq!(
            store
                .read_database_and_vault("db_a", "vault_missing")
                .expect("missing vault read"),
            DatabaseVaultRead::VaultMissing
        );
        assert_eq!(
            store
                .read_database_and_vault("db_missing", "vault_a")
                .expect("missing database read"),
            DatabaseVaultRead::DatabaseMissing
        );
        assert_eq!(store.list_vaults("db_a").expect("list").len(), 1);

        // update_vault enforces expected+1 and persisted revision.
        let mut vault = vault;
        set_vault_revision(&mut vault, 1);
        store.update_vault(&vault, 0).expect("vault CAS update");
        set_vault_revision(&mut vault, 9);
        assert_eq!(store.update_vault(&vault, 1), Err(StoreError::Conflict));
        set_vault_revision(&mut vault, 2);
        assert_eq!(store.update_vault(&vault, 0), Err(StoreError::Conflict));

        // Transactional delete: vault gone, database revision advanced,
        // whole operation atomic.
        set_database_revision(&mut database, 3);
        store
            .delete_vault_transactional(&database, 2, "vault_a", 1)
            .expect("transactional delete");
        assert!(
            store
                .read_vault("db_a", "vault_a")
                .expect("post-delete read")
                .is_none()
        );
        assert_eq!(
            store
                .read_database("db_a")
                .expect("post-delete database")
                .expect("present")
                .revision,
            3
        );
        assert_eq!(
            store.delete_vault_transactional(&database, 3, "vault_a", 0),
            Err(StoreError::Conflict),
            "deleting a missing vault must conflict"
        );

        // Structural inspection counts real rows only.
        let inspection = store.inspect_contents().expect("inspect");
        assert_eq!(inspection.database_records.len(), 1);
        assert_eq!(inspection.vault_records.len(), 0);
        assert_eq!(inspection.malformed_database_records, 0);
        assert_eq!(inspection.malformed_vault_records, 0);
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL"]
    fn concurrent_writers_exactly_one_cas_wins() {
        let schema = unique_schema("race");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(BASE_URL);
        let mut seed = pg_store(&url, &schema);
        seed.create_database(&sample_database("db_race", 0))
            .expect("seed");
        drop(seed);

        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let mut handles = Vec::new();
        for writer in 0..2 {
            let url = url.clone();
            let schema = schema.clone();
            let barrier = std::sync::Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                let mut store = pg_store(&url, &schema);
                let mut document = sample_database("db_race", 1);
                document.updated_at = format!("2024-01-0{}T00:00:00.000Z", writer + 1);
                barrier.wait();
                store.update_database(&document, 0)
            }));
        }
        let results: Vec<_> = handles
            .into_iter()
            .map(|handle| handle.join().expect("writer"))
            .collect();
        assert_eq!(
            results.iter().filter(|result| result.is_ok()).count(),
            1,
            "exactly one concurrent CAS must win: {results:?}"
        );
        assert_eq!(
            results
                .iter()
                .filter(|result| **result == Err(StoreError::Conflict))
                .count(),
            1
        );
        assert_eq!(
            pg_store(&url, &schema)
                .read_database("db_race")
                .expect("final read")
                .expect("present")
                .revision,
            1
        );
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL"]
    fn concurrent_schema_init_is_idempotent() {
        let schema = unique_schema("initrace");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(BASE_URL);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
        let mut handles = Vec::new();
        for index in 0..4 {
            let url = url.clone();
            let schema = schema.clone();
            let barrier = std::sync::Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                let mut store = pg_store(&url, &schema);
                barrier.wait();
                store.create_database(&sample_database(&format!("db_{index}"), 0))
            }));
        }
        for handle in handles {
            handle
                .join()
                .expect("init writer")
                .expect("concurrent schema init must not fail");
        }
        // All four committed; inspection is intentionally capped at
        // STORE_INSPECTION_SCAN_LIMIT rows.
        let mut admin = admin_client(TEST_DB);
        let count: i64 = admin
            .query_one(
                &format!("SELECT count(*) FROM \"{schema}\".trvaru_databases"),
                &[],
            )
            .expect("raw count")
            .get(0);
        assert_eq!(count, 4, "every concurrent create must commit");
        let inspection = pg_store(&url, &schema).inspect_contents().expect("inspect");
        assert_eq!(
            inspection.database_records.len(),
            STORE_INSPECTION_SCAN_LIMIT
        );
        assert_eq!(inspection.malformed_database_records, 0);
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL and TRVARU_TEST_POSTGRES_ADMIN_URL"]
    fn tampered_row_is_invalid_not_trusted() {
        let schema = unique_schema("tamper");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(BASE_URL);
        let mut store = pg_store(&url, &schema);
        store
            .create_database(&sample_database("db_t", 0))
            .expect("seed");
        drop(store);

        let mut admin = admin_client(TEST_DB);
        // Rewrite the JSON payload so embedded identity no longer matches the
        // routing key: the row must be rejected as Invalid, never trusted.
        admin
            .execute(
                &format!(
                    "UPDATE \"{schema}\".trvaru_databases SET document = \
                     replace(document, '\"id\":\"db_t\"', '\"id\":\"db_forged\"') \
                     WHERE id = 'db_t'"
                ),
                &[],
            )
            .expect("tamper embedded id");
        assert_eq!(
            pg_store(&url, &schema).read_database("db_t"),
            Err(StoreError::Invalid),
            "forged embedded id must not be served"
        );
        // Row revision diverging from the embedded revision is equally
        // corrupt.
        admin
            .execute(
                &format!(
                    "UPDATE \"{schema}\".trvaru_databases SET document = \
                     replace(document, '\"id\":\"db_forged\"', '\"id\":\"db_t\"'), \
                     revision = 7 WHERE id = 'db_t'"
                ),
                &[],
            )
            .expect("tamper row revision");
        assert_eq!(
            pg_store(&url, &schema).read_database("db_t"),
            Err(StoreError::Invalid),
            "row/embedded revision mismatch must not be served"
        );
        // Malformed JSON counts in inspection rather than reading as valid.
        admin
            .execute(
                &format!(
                    "UPDATE \"{schema}\".trvaru_databases SET document = 'not-json' \
                     WHERE id = 'db_t'"
                ),
                &[],
            )
            .expect("tamper payload");
        let inspection = pg_store(&url, &schema).inspect_contents().expect("inspect");
        assert_eq!(inspection.database_records.len(), 0);
        assert_eq!(inspection.malformed_database_records, 1);
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL"]
    fn wrong_password_missing_database_and_policy_states() {
        let schema = unique_schema("probe");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(BASE_URL);
        let wrong = url.replace(TEST_PASSWORD, "trvaru-wrong-pass");
        assert_ne!(wrong, url, "test URL must embed the password");
        let probe = pg_probe(&wrong, &schema);
        assert_eq!(
            probe.state,
            ProbeState::NotAuthorized,
            "wrong password: {probe:?}"
        );
        assert!(!probe.detail.contains("trvaru-wrong-pass"));
        assert!(matches!(
            DatabaseStoreFactoryPort::remote_store(&factory(), &target(&schema), &wrong, false),
            Err(StoreError::Authentication)
        ));

        let missing = url_for_database(&url, "trvaru_no_such_database");
        let probe = pg_probe(&missing, &schema);
        assert_eq!(
            probe.state,
            ProbeState::DatabaseMissing,
            "missing database: {probe:?}"
        );

        let dead = url.replace("127.0.0.1:55432", "127.0.0.1:59999");
        let probe = pg_probe(&dead, &schema);
        assert!(
            matches!(probe.state, ProbeState::Disconnected | ProbeState::Timeout),
            "dead port must be truthful: {probe:?}"
        );

        // Fresh schema: probe reports it needs initialization, then Ready.
        let probe = pg_probe(&url, &schema);
        assert_eq!(probe.state, ProbeState::Available, "fresh probe: {probe:?}");
        assert!(
            probe.detail.contains("initializ") || probe.detail.contains("not initialized"),
            "fresh schema detail must report init state: {}",
            probe.detail
        );
        assert!(probe.transaction_capable);
        let mut seeded = pg_store(&url, &schema);
        seeded
            .create_database(&sample_database("db_probe", 0))
            .expect("seed");
        drop(seeded);
        let probe = pg_probe(&url, &schema);
        assert_eq!(probe.state, ProbeState::Available);
        assert!(probe.ok);
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_*"]
    fn least_privilege_role_on_precreated_schema_and_denied_role() {
        let schema = unique_schema("least");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let mut admin = admin_client(TEST_DB);
        admin
            .batch_execute(&format!(
                "CREATE SCHEMA \"{schema}\"; \
                 GRANT USAGE, CREATE ON SCHEMA \"{schema}\" TO trvaru_lp"
            ))
            .expect("pre-create schema for least-privilege role");

        let lp_url = env_url(LP_URL);
        let mut lp = pg_store(&lp_url, &schema);
        lp.create_database(&sample_database("db_lp", 0))
            .expect("least-privilege role must init tables and write");
        assert!(lp.read_database("db_lp").expect("lp read").is_some());

        // A role with CONNECT but no schema privileges is denied truthfully.
        let nopriv_url = env_url(NOPRIV_URL);
        let probe = pg_probe(&nopriv_url, &schema);
        assert_eq!(
            probe.state,
            ProbeState::PermissionDenied,
            "no-privilege role probe: {probe:?}"
        );
        // Opening a store as a role denied schema USAGE is itself a typed
        // failure; if it opens, reads must still fail closed.
        let denied = DatabaseStoreFactoryPort::remote_store(
            &factory(),
            &target(&schema),
            &nopriv_url,
            false,
        );
        match denied {
            Err(error) => assert!(
                matches!(error, StoreError::Operation | StoreError::Connection),
                "denied store open must fail closed: {error}"
            ),
            Ok(mut denied) => assert!(matches!(
                denied.read_database("db_lp"),
                Err(StoreError::Connection | StoreError::Invalid | StoreError::Operation)
            )),
        }
    }

    /// Strictest least-privilege layout: an administrator pre-creates the
    /// schema and tables (via the database owner), then grants the runtime
    /// role only USAGE on the schema and SELECT/INSERT/UPDATE/DELETE on the
    /// three tables. This is the GRANT set documented for production
    /// deployments and must probe Ready and satisfy the full store contract.
    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_*"]
    fn least_privilege_dml_only_role_on_fully_precreated_schema() {
        let schema = unique_schema("lpdml");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);

        // The database owner initializes schema + tables through the adapter,
        // so the DDL under test is the real production DDL, not a copy.
        let mut owner = pg_store(&env_url(BASE_URL), &schema);
        let database = sample_database("db_lpdml", 0);
        owner
            .create_database(&database)
            .expect("owner initializes schema and database row");

        let mut admin = admin_client(TEST_DB);
        admin
            .batch_execute(&format!(
                "GRANT USAGE ON SCHEMA \"{schema}\" TO trvaru_lp; \
                 GRANT SELECT ON \"{schema}\".trvaru_meta TO trvaru_lp; \
                 GRANT SELECT, INSERT, UPDATE, DELETE \
                     ON \"{schema}\".trvaru_databases, \"{schema}\".trvaru_vaults \
                     TO trvaru_lp"
            ))
            .expect("grant DML-only privileges");

        let lp_url = env_url(LP_URL);
        let probe = pg_probe(&lp_url, &schema);
        assert_eq!(
            probe.state,
            ProbeState::Available,
            "DML-only probe: {probe:?}"
        );

        let mut lp = pg_store(&lp_url, &schema);
        assert_eq!(
            lp.read_database("db_lpdml").expect("lp read"),
            Some(database.clone())
        );
        let mut updated = database.clone();
        set_database_revision(&mut updated, 1);
        lp.update_database(&updated, 0)
            .expect("lp CAS update on DML-only role");
        let mut bumped = updated.clone();
        set_database_revision(&mut bumped, 2);
        let vault = sample_vault("db_lpdml", "vault_lpdml");
        lp.create_vault_transactional(&bumped, 1, &vault)
            .expect("lp transactional vault create");
        let inspection = lp.inspect_contents().expect("lp inspect");
        assert_eq!(inspection.database_records.len(), 1);
        assert_eq!(inspection.vault_records.len(), 1);
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL and TRVARU_TEST_POSTGRES_ADMIN_URL"]
    fn newer_schema_version_refused_on_connect() {
        let schema = unique_schema("newer");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let mut admin = admin_client(TEST_DB);
        admin
            .batch_execute(&format!(
                "CREATE SCHEMA \"{schema}\"; \
                 CREATE TABLE \"{schema}\".trvaru_meta \
                 (version int primary key, applied_at timestamptz not null default now()); \
                 INSERT INTO \"{schema}\".trvaru_meta (version) VALUES (99); \
                 CREATE TABLE \"{schema}\".trvaru_databases \
                 (id text primary key, revision bigint not null, document text not null); \
                 CREATE TABLE \"{schema}\".trvaru_vaults \
                 (database_id text not null, id text not null, revision bigint not null, \
                  document text not null, primary key(database_id, id)); \
                 GRANT USAGE ON SCHEMA \"{schema}\" TO trvaru_test; \
                 GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA \
                 \"{schema}\" TO trvaru_test"
            ))
            .expect("seed newer version");
        let url = env_url(BASE_URL);
        assert!(matches!(
            DatabaseStoreFactoryPort::remote_store(&factory(), &target(&schema), &url, false)
                .map(|_| ()),
            Err(StoreError::Unsupported)
        ));
        let probe = pg_probe(&url, &schema);
        assert_eq!(probe.state, ProbeState::PermissionDenied, "{probe:?}");
    }

    /// A recorded layout version newer than this build must refuse every
    /// operation — not only the connect-time check — so a version bump that
    /// lands after `remote_store` still fails closed inside each operation's
    /// own transaction.
    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL and TRVARU_TEST_POSTGRES_ADMIN_URL"]
    fn newer_schema_version_refused_per_operation() {
        let schema = unique_schema("verrefuse");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(BASE_URL);
        let mut store = pg_store(&url, &schema);
        store
            .create_database(&sample_database("db_v", 0))
            .expect("seed");

        let mut admin = admin_client(TEST_DB);
        admin
            .execute(
                &format!("UPDATE \"{schema}\".trvaru_meta SET version = 99"),
                &[],
            )
            .expect("bump recorded version");

        let mut database = sample_database("db_v", 1);
        set_database_revision(&mut database, 1);
        let mut vault = sample_vault("db_v", "vault_x");
        set_vault_revision(&mut vault, 1);
        assert_eq!(
            store.update_database(&database, 0),
            Err(StoreError::Unsupported),
            "update_database must refuse the newer recorded layout"
        );
        assert_eq!(
            store.read_database("db_v"),
            Err(StoreError::Unsupported),
            "reads must refuse the newer recorded layout"
        );
        assert_eq!(store.list_vaults("db_v"), Err(StoreError::Unsupported));
        assert_eq!(
            store.inspect_contents(),
            Err(StoreError::Unsupported),
            "inspection must refuse the newer recorded layout"
        );
        assert_eq!(
            store.update_vault(&vault, 0),
            Err(StoreError::Unsupported),
            "update_vault must refuse the newer recorded layout"
        );
        assert_eq!(
            store.create_vault_transactional(&database, 1, &vault),
            Err(StoreError::Unsupported),
            "transactional vault create must refuse the newer recorded layout"
        );
        assert_eq!(
            store.delete_vault_transactional(&database, 1, "vault_x", 0),
            Err(StoreError::Unsupported),
            "transactional vault delete must refuse the newer recorded layout"
        );
        assert_eq!(
            store.create_database(&sample_database("db_v2", 0)),
            Err(StoreError::Unsupported),
            "create must still refuse the newer recorded layout"
        );
        // The probe reports the unsupported layout truthfully.
        let probe = pg_probe(&url, &schema);
        assert_eq!(probe.state, ProbeState::PermissionDenied, "{probe:?}");
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL"]
    fn multiple_databases_and_schemas_are_independent() {
        let schema_a = unique_schema("multia");
        let schema_b = unique_schema("multib");
        let schema_c = unique_schema("multic");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema_a);
        guard.track(TEST_DB, &schema_b);
        guard.track(SECOND_DB, &schema_c);
        let url = env_url(BASE_URL);
        let second = url_for_database(&url, SECOND_DB);

        pg_store(&url, &schema_a)
            .create_database(&sample_database("db_shared_id", 0))
            .expect("schema a");
        pg_store(&url, &schema_b)
            .create_database(&sample_database("db_shared_id", 0))
            .expect("same id in a second schema must not conflict");
        pg_store(&second, &schema_c)
            .create_database(&sample_database("db_shared_id", 0))
            .expect("same id in a second database must not conflict");
        assert_eq!(
            pg_store(&url, &schema_a)
                .inspect_contents()
                .expect("a inspect")
                .database_records
                .len(),
            1
        );
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL and TRVARU_TEST_POSTGRES_ADMIN_URL"]
    fn killed_connection_reconnects_transparently() {
        let schema = unique_schema("reconnect");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        // A unique application_name scopes the backend termination to this
        // test's connection: terminating every `trvaru_test` backend would
        // kill other tests' in-flight work when the suite runs in parallel,
        // and an unscoped pg_terminate_backend can terminate the admin's own
        // backend depending on qualifier evaluation order.
        let marker = format!("trvaru_reconnect_{}", std::process::id());
        let separator = if env_url(BASE_URL).contains('?') {
            "&"
        } else {
            "?"
        };
        let url = format!(
            "{}{}application_name={}",
            env_url(BASE_URL),
            separator,
            marker
        );
        let mut store = pg_store(&url, &schema);
        store
            .create_database(&sample_database("db_re", 0))
            .expect("seed");

        // Simulate a server restart at connection granularity: terminate this
        // test's backend, then demand the store recover. Backend pids are
        // resolved first so the admin connection cannot terminate itself.
        let mut admin = admin_client("postgres");
        let backends: Vec<i32> = admin
            .query(
                "SELECT pid FROM pg_stat_activity \
                 WHERE application_name = $1 AND pid <> pg_backend_pid()",
                &[&marker],
            )
            .expect("list backends")
            .iter()
            .map(|row| row.get(0))
            .collect();
        let mut killed = 0i64;
        for pid in backends {
            let terminated: bool = admin
                .query_one("SELECT pg_terminate_backend($1)", &[&pid])
                .expect("terminate backend")
                .get(0);
            killed += i64::from(terminated);
        }
        assert!(killed >= 1, "expected at least one terminated backend");

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        let recovered = loop {
            match store.read_database("db_re") {
                Ok(value) => break value,
                Err(_) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                Err(error) => panic!("reconnect failed: {error}"),
            }
        };
        assert!(recovered.is_some());
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_TLS_URL"]
    fn tls_verify_full_with_custom_ca_succeeds() {
        let schema = unique_schema("tls");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(TLS_URL);
        let probe = pg_probe(&url, &schema);
        assert_eq!(
            probe.state,
            ProbeState::Available,
            "verify-full with the test CA must succeed: {probe:?}"
        );
        assert!(probe.transaction_capable);
        let mut store = pg_store(&url, &schema);
        store
            .create_database(&sample_database("db_tls", 0))
            .expect("TLS round trip create");
        assert!(store.read_database("db_tls").expect("TLS read").is_some());
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_TLS_URL"]
    fn tls_verify_full_without_ca_and_hostname_mismatch_fail() {
        let schema = unique_schema("tlsfail");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(TLS_URL);
        // Strip sslrootcert: the test CA is not a public root, so full
        // verification must fail rather than silently downgrading.
        let without_ca: String = url
            .split('&')
            .filter(|part| !part.starts_with("sslrootcert="))
            .collect::<Vec<_>>()
            .join("&");
        let probe = pg_probe(&without_ca, &schema);
        assert_eq!(
            probe.state,
            ProbeState::TlsFailure,
            "untrusted CA must fail: {probe:?}"
        );
        // 127.0.0.2 is loopback but not covered by the server certificate's
        // SAN list: the hostname check must fail closed.
        let mismatched = url.replace("localhost", "127.0.0.2");
        assert_ne!(mismatched, url, "TLS URL must name localhost");
        let probe = pg_probe(&mismatched, &schema);
        assert_eq!(
            probe.state,
            ProbeState::TlsFailure,
            "hostname mismatch must fail: {probe:?}"
        );
        assert!(!probe.detail.contains(TEST_PASSWORD));
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL"]
    fn error_and_debug_output_never_contains_password() {
        let schema = unique_schema("redact");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(BASE_URL);
        let wrong = url.replace(TEST_PASSWORD, "trvaru-canary-pass");
        let Err(error) =
            DatabaseStoreFactoryPort::remote_store(&factory(), &target(&schema), &wrong, false)
        else {
            panic!("wrong password must fail")
        };
        let rendered = format!("{error:?} {error}");
        assert!(
            !rendered.contains("trvaru-canary-pass") && !rendered.contains("127.0.0.1:55432"),
            "error output leaks secret or routing detail: {rendered}"
        );
        let probe = pg_probe(&wrong, &schema);
        assert!(
            !probe.detail.contains("trvaru-canary-pass")
                && !format!("{probe:?}").contains("trvaru-canary-pass"),
            "probe output leaks the password"
        );
    }

    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL and TRVARU_TEST_POSTGRES_ADMIN_URL"]
    #[allow(clippy::too_many_lines)]
    fn onboarding_unlock_credential_and_second_vault_end_to_end() {
        use crate::modules::credential::domain::{
            CredentialFieldType, FieldValueInput, ValidationConstraints,
        };
        use crate::modules::credential::service::{
            CreateCredentialRequest, CredentialReference, CustomFieldInput, RevealFieldRequest,
            RevealedFieldValue,
        };
        let schema = unique_schema("e2e");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(BASE_URL);
        let dir = test_dir("onboarding");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&config_dir);

        let crypto = crate::infrastructure::crypto::RustCryptoPrimitives::new();
        let fs = LocalProtectedFileSystem::new();
        let locking = LocalLocking::new();
        let stores = LocalDatabaseStoreFactory::new();
        let clock = crate::core::types::time::SystemClock;
        let engine = OnboardingEngine {
            crypto: &crypto,
            fs: &fs,
            locking: &locking,
            stores: &stores,
            clock: &clock,
        };
        let request = InitializationRequest {
            profile_id: None,
            storage: StorageSelection::Remote {
                target: target(&schema),
                allow_insecure_transport: false,
            },
            key_file: dir.join("trvaru.key").to_string_lossy().into_owned(),
            recovery_file: dir.join("trvaru.recovery").to_string_lossy().into_owned(),
            vault_name: "Personal".into(),
            master_passphrase: SecretString::new("owner-passphrase-16+".to_string()),
            master_passphrase_confirmation: SecretString::new("owner-passphrase-16+".to_string()),
            recovery_passphrase: SecretString::new("recovery-passphrase-16+".to_string()),
            recovery_passphrase_confirmation: SecretString::new(
                "recovery-passphrase-16+".to_string(),
            ),
            database_url: Some(SecretString::new(url.clone())),
            config_dir: Some(config_dir.to_string_lossy().into_owned()),
        };
        let receipt = engine
            .onboarding_initialize(&request, &NeverCancelled, None)
            .expect("PostgreSQL initialization must succeed");

        // Registry records routing + schema but never the URL or passphrases.
        let registry =
            std::fs::read_to_string(config_dir.join("profiles.json")).expect("registry file");
        assert!(registry.contains("\"postgresql\""), "{registry}");
        assert!(registry.contains(&schema), "{registry}");
        for forbidden in ["postgresql://", TEST_PASSWORD, "owner-passphrase"] {
            assert!(
                !registry.contains(forbidden),
                "registry leaks {forbidden}: {registry}"
            );
        }

        // Unlock through the real credential service (per-operation URL).
        let service =
            std::sync::Arc::new(crate::modules::credential::service::CredentialService::new(
                std::sync::Arc::new(crypto),
                std::sync::Arc::new(fs),
                std::sync::Arc::new(stores),
                std::sync::Arc::new(clock),
                std::sync::Arc::new(locking),
            ));
        service
            .unlock(&crate::modules::credential::service::UnlockRequest {
                passphrase: SecretString::new("owner-passphrase-16+".to_string()),
                profile_id: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: Some(SecretString::new(url.clone())),
                allow_insecure_transport: false,
            })
            .expect("unlock against PostgreSQL storage");

        let receipt_credential = service
            .create_credential(CreateCredentialRequest {
                vault_id: None,
                name: "api-token".into(),
                description: None,
                folder: None,
                tags: vec![],
                expires_at: None,
                rotation_interval_days: None,
                custom_fields: vec![CustomFieldInput {
                    key: "password".into(),
                    label: "password".into(),
                    description: None,
                    field_type: CredentialFieldType::Password,
                    required: true,
                    repeatable: false,
                    sensitive: None,
                    validation: ValidationConstraints::default(),
                    value: Some(FieldValueInput::Secret(SecretString::new(
                        "synthetic-e2e-secret".to_owned(),
                    ))),
                }],
            })
            .expect("credential create on PostgreSQL storage");
        let revealed = service
            .reveal_field(&RevealFieldRequest {
                vault_id: None,
                reference: CredentialReference::Id(receipt_credential.credential_id),
                field_key: "password".into(),
                confirmed: true,
            })
            .expect("credential read-back");
        match revealed {
            RevealedFieldValue::Secret(secret) => {
                assert_eq!(secret.expose_secret(), "synthetic-e2e-secret");
            }
            _ => panic!("expected a revealed secret scalar"),
        }

        // A second vault lands in the same PostgreSQL database.
        let vaults = crate::modules::vault::VaultService::new(service.clone());
        vaults.create("Work", false, false).expect("second vault");
        assert_eq!(vaults.list().expect("vault list").len(), 2);

        // The raw rows contain ciphertext envelopes only.
        let mut admin = admin_client(TEST_DB);
        let rows = admin
            .query(
                &format!("SELECT document FROM \"{schema}\".trvaru_vaults"),
                &[],
            )
            .expect("raw vault rows");
        for row in rows {
            let document: String = row.get(0);
            for forbidden in [
                "synthetic-e2e-secret",
                "owner-passphrase",
                "postgresql://",
                TEST_PASSWORD,
            ] {
                assert!(
                    !document.contains(forbidden),
                    "stored vault document leaks {forbidden}"
                );
            }
        }
        let _ = receipt;
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// `db profile remove` (and rename) are registry-only operations: they
    /// must never reach into the routed remote datastore. This proves it
    /// against a live server by seeding real rows, removing the registered
    /// profile through the shared profile service, then re-reading the data.
    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL and a provisioned loopback PostgreSQL"]
    fn profile_remove_and_rename_never_touch_remote_data() {
        use std::sync::Arc;

        use crate::modules::profile::ProfileService;
        use crate::modules::profile::registry::{
            ProfileEntry, ProfileRegistry, ProfileStorage, registry_to_bytes,
        };
        use crate::security::protection::ProtectedFileSystemPort;
        use crate::shared::paths::ProtectedPathBuf;

        let schema = unique_schema("prm");
        let mut guard = SchemaGuard::new();
        guard.track(TEST_DB, &schema);
        let url = env_url(BASE_URL);

        // Seed a real database plus one vault row through the adapter.
        let mut store = pg_store(&url, &schema);
        let mut database = sample_database("db_prm", 0);
        store.create_database(&database).expect("seed database row");
        set_database_revision(&mut database, 1);
        store
            .create_vault_transactional(&database, 0, &sample_vault("db_prm", "vault_prm"))
            .expect("seed vault row");
        drop(store);

        // Register a postgresql routing profile in an isolated registry.
        let dir = test_dir("prm");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&config_dir);
        let crypto = Arc::new(crate::infrastructure::crypto::RustCryptoPrimitives::new());
        let fs = Arc::new(LocalProtectedFileSystem::new());
        let locking = Arc::new(LocalLocking::new());
        let stores = Arc::new(LocalDatabaseStoreFactory::new());
        let clock = Arc::new(crate::core::types::time::SystemClock);
        let onboarding = Arc::new(
            crate::modules::onboarding::application::OnboardingService::new(
                crypto.clone(),
                fs.clone(),
                locking.clone(),
                stores.clone(),
                clock.clone(),
            ),
        );
        let profiles = ProfileService::new(crypto, fs.clone(), locking, stores, onboarding, clock);
        let registry_path =
            ProtectedPathBuf::new(config_dir.join("profiles.json")).expect("registry path");
        fs.create_owner_only_file(
            &registry_path,
            &registry_to_bytes(&ProfileRegistry {
                current: Some("pg-main".into()),
                profiles: vec![ProfileEntry {
                    id: "pg-main".into(),
                    key_file: dir.join("trvaru.key").to_string_lossy().into_owned(),
                    storage: ProfileStorage::Remote(target(&schema)),
                    database_id: Some("db_prm".into()),
                    default_vault_id: Some("vault_prm".into()),
                }],
            }),
        )
        .expect("write registry");
        let config_dir_text = config_dir.to_string_lossy().into_owned();

        // Rename moves only the registry label; the remote rows stay.
        profiles
            .rename(Some(&config_dir_text), "pg-main", "pg-renamed")
            .expect("rename profile");
        let renamed = std::fs::read_to_string(config_dir.join("profiles.json"))
            .expect("registry after rename");
        assert!(renamed.contains("pg-renamed"), "{renamed}");
        assert!(!renamed.contains("pg-main"), "{renamed}");

        // Remove unregisters the profile but must not touch the datastore.
        profiles
            .remove(Some(&config_dir_text), "pg-renamed")
            .expect("remove profile");
        let removed = std::fs::read_to_string(config_dir.join("profiles.json"))
            .expect("registry after remove");
        assert!(!removed.contains("pg-renamed"), "{removed}");

        let mut reopened = pg_store(&url, &schema);
        let (database, vaults) = reopened
            .read_database_with_vaults("db_prm")
            .expect("remote data must still be readable")
            .expect("remote database row must still exist");
        assert_eq!(database.revision, 1);
        assert_eq!(
            vaults.len(),
            1,
            "remote vault row must survive profile removal"
        );
        drop(reopened);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
