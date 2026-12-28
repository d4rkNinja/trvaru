//! Storage-provider benchmark harness: identical synthetic credential
//! workloads on the file, MongoDB, and PostgreSQL adapters. Populates each
//! cell in ONE sealed commit through the production `CredentialService`
//! mutation path (not per-credential calls), then times unlock+list, one
//! add, and one get-details over repeated runs, recording p50/p95 and the
//! stored encrypted payload size. Raw results are appended as JSON lines to
//! `target/trvaru-bench/results.jsonl`.
//!
//! Gated on `TRVARU_BENCH=1` plus `TRVARU_TEST_MONGO_URL` /
//! `TRVARU_TEST_POSTGRES_URL` for the remote backends; file runs without a
//! server. Run in release mode (`cargo test --release --locked
//! storage_bench -- --ignored --nocapture`); the file test also honors the
//! backend limit errors it observes instead of masking them.

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::sync::Arc;
    use std::time::Instant;

    use serde_json::{Value, json};

    use crate::infrastructure::crypto::RustCryptoPrimitives;
    use crate::infrastructure::filesystem::LocalProtectedFileSystem;
    use crate::infrastructure::locking::LocalLocking;
    use crate::infrastructure::storage::LocalDatabaseStoreFactory;
    use crate::modules::credential::domain::{
        CredentialFieldType, CredentialSort, FieldValueInput, SortDirection, TagMatch,
        ValidationConstraints,
    };
    use crate::modules::credential::legacy::{
        LegacyFieldDefinition, LegacyGroup, LegacyItem, LegacyStoredFieldValue, LegacyTemplate,
    };
    use crate::modules::credential::service::{
        CreateCredentialRequest, CredentialReference, CredentialService, CustomFieldInput,
        ListCredentialsRequest, UnlockRequest,
    };
    use crate::modules::database::documents::vault_document_to_json;
    use crate::modules::database::remote::{PostgresFlavor, RemoteTarget};
    use crate::modules::database::store::{DatabaseStoreFactoryPort, DatabaseStorePort};
    use crate::modules::onboarding::application::OnboardingService;
    use crate::modules::onboarding::service::{
        InitializationRequest, NeverCancelled, OnboardingEngine, StorageSelection,
    };
    use crate::modules::profile::ProfileService;
    use crate::security::secrets::SecretString;
    use crate::shared::serialization::canonical_json;

    const MASTER: &str = "owner-passphrase-16+";
    const RECOVERY: &str = "recovery-passphrase-16+";
    const SIZES: &[usize] = &[0, 100, 10_000, 100_000];
    const RUNS: usize = 11;
    const VALUE: &str = "bench-secret-value-0123456789abcdef0123456789abcdef";

    fn bench_enabled() -> bool {
        matches!(std::env::var("TRVARU_BENCH").as_deref(), Ok("1"))
    }

    fn results_path() -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-bench");
        std::fs::create_dir_all(&dir).expect("results dir");
        dir.join("results.jsonl")
    }

    fn record(result: &Value) {
        let mut line = canonical_json(result).expect("canonical result");
        line.push('\n');
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(results_path())
            .expect("open results file");
        file.write_all(line.as_bytes()).expect("append result");
    }

    fn test_dir(tag: &str) -> std::path::PathBuf {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(format!(
                "bench-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos()),
                NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ))
            .join(tag);
        std::fs::create_dir_all(&dir).expect("create test dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&dir);
        dir
    }

    fn unique_token(prefix: &str) -> String {
        format!(
            "{prefix}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.subsec_nanos())
        )
        .replace('-', "_")
    }

    struct Services {
        stores: Arc<LocalDatabaseStoreFactory>,
        credentials: Arc<CredentialService>,
    }

    fn services() -> Services {
        let crypto = Arc::new(RustCryptoPrimitives::new());
        let fs = Arc::new(LocalProtectedFileSystem::new());
        let stores = Arc::new(LocalDatabaseStoreFactory::new());
        let clock = Arc::new(crate::core::types::time::SystemClock);
        let locking = Arc::new(LocalLocking::new());
        let onboarding = Arc::new(OnboardingService::new(
            crypto.clone(),
            fs.clone(),
            locking.clone(),
            stores.clone(),
            clock.clone(),
        ));
        let _profiles = Arc::new(ProfileService::new(
            crypto.clone(),
            fs.clone(),
            locking.clone(),
            stores.clone(),
            onboarding,
            clock.clone(),
        ));
        let credentials = Arc::new(CredentialService::new(
            crypto,
            fs,
            stores.clone(),
            clock,
            locking,
        ));
        Services {
            stores,
            credentials,
        }
    }

    fn initialize(
        dir: &std::path::Path,
        storage: StorageSelection,
        database_url: Option<&str>,
    ) -> String {
        let crypto = RustCryptoPrimitives::new();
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
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&config_dir);
        let receipt = engine
            .onboarding_initialize(
                &InitializationRequest {
                    profile_id: None,
                    storage,
                    key_file: dir.join("trvaru.key").to_string_lossy().into_owned(),
                    recovery_file: dir.join("trvaru.recovery").to_string_lossy().into_owned(),
                    vault_name: "Bench".into(),
                    master_passphrase: SecretString::new(MASTER.to_owned()),
                    master_passphrase_confirmation: SecretString::new(MASTER.to_owned()),
                    recovery_passphrase: SecretString::new(RECOVERY.to_owned()),
                    recovery_passphrase_confirmation: SecretString::new(RECOVERY.to_owned()),
                    database_url: database_url.map(|url| SecretString::new(url.to_owned())),
                    config_dir: Some(config_dir.to_string_lossy().into_owned()),
                },
                &NeverCancelled,
                None,
            )
            .expect("initialization must succeed");
        receipt.database_id
    }

    fn unlock(services: &Services, config_dir: &std::path::Path, database_url: Option<&str>) {
        services
            .credentials
            .unlock(&UnlockRequest {
                passphrase: SecretString::new(MASTER.to_owned()),
                profile_id: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: database_url.map(|url| SecretString::new(url.to_owned())),
                allow_insecure_transport: false,
            })
            .expect("unlock");
    }

    /// One custom-field credential item in the exact wire shape
    /// `CredentialService::create_credential` emits (custom group, custom
    /// template, one sensitive password field with a present value).
    fn bench_item(index: usize, vault_id: &str, timestamp: &str) -> LegacyItem {
        let field_id = format!("field_bench_{index:06}");
        LegacyItem {
            version: 1,
            id: format!("item_bench_{index:06}"),
            vault_id: vault_id.to_owned(),
            group_id: crate::modules::credential::service::CUSTOM_GROUP_ID.to_owned(),
            folder_id: None,
            tag_ids: vec![],
            template_id: "template.custom".to_owned(),
            title: format!("bench-cred-{index:06}"),
            slug: None,
            aliases: vec![],
            subtitle: None,
            template_version: 1,
            template_values: vec![],
            item_fields: vec![LegacyFieldDefinition {
                id: field_id.clone(),
                stable_key: "password".to_owned(),
                label: "password".to_owned(),
                description: None,
                field_type: "password".to_owned(),
                required: true,
                sensitive: true,
                repeatable: false,
                copyable: true,
                searchable_locally: false,
                show_in_preview: false,
                default_value: None,
                placeholder: None,
                validation_rules: None,
                select_options: None,
                environment_variable_name: None,
                copy_policy: "allowed".to_owned(),
                reveal_policy: "confirm".to_owned(),
                reauthentication_policy: "after-lock".to_owned(),
                export_policy: "guarded".to_owned(),
                sort_order: 0,
                created_at: timestamp.to_owned(),
                updated_at: timestamp.to_owned(),
            }],
            item_values: vec![LegacyStoredFieldValue {
                field_id,
                stable_key: "password".to_owned(),
                value: json!({"version":1,"state":"present","content":{"cardinality":"single","value":{"kind":"secret","value":VALUE}}}),
                updated_at: timestamp.to_owned(),
            }],
            archived_field_values: vec![],
            notes: vec![],
            tags: vec![],
            favorite: false,
            environment: None,
            owner: None,
            purpose: None,
            production_sensitive: true,
            expires_at: None,
            rotation_interval_days: None,
            last_rotated_at: None,
            last_verified_at: None,
            related_item_ids: vec![],
            attachment_ids: vec![],
            copy_sequences: vec![],
            revision: 0,
            created_at: timestamp.to_owned(),
            updated_at: timestamp.to_owned(),
            archived_at: None,
            deleted_at: None,
        }
    }

    /// The custom group every new credential belongs to, matching
    /// `CredentialService`'s wire shape.
    fn bench_custom_group(vault_id: &str, timestamp: &str) -> LegacyGroup {
        LegacyGroup {
            id: crate::modules::credential::service::CUSTOM_GROUP_ID.to_owned(),
            vault_id: vault_id.to_owned(),
            project_context_id: "project.default".to_owned(),
            name: "Custom credential".to_owned(),
            slug: None,
            aliases: Vec::new(),
            description: Some("A credential composed entirely of inline fields.".to_owned()),
            icon: None,
            color_token: None,
            tags: Vec::new(),
            notes: Vec::new(),
            template: LegacyTemplate {
                id: "template.custom".to_owned(),
                name: "Custom credential".to_owned(),
                version: 1,
                fields: Vec::new(),
                created_at: timestamp.to_owned(),
                updated_at: timestamp.to_owned(),
            },
            sort_order: 1,
            revision: 0,
            created_at: timestamp.to_owned(),
            updated_at: timestamp.to_owned(),
            archived_at: None,
            deleted_at: None,
        }
    }

    /// Populates `count` credentials in ONE sealed vault commit through the
    /// production mutation path. Returns the error text when the sealed
    /// write is refused (format or backend limit) instead of masking it.
    fn seed(services: &Services, count: usize) -> Result<(), String> {
        if count == 0 {
            return Ok(());
        }
        services
            .credentials
            .mutate(None, move |payload, timestamp, _crypto| {
                if !payload
                    .groups
                    .iter()
                    .any(|group| group.id == crate::modules::credential::service::CUSTOM_GROUP_ID)
                {
                    payload
                        .groups
                        .push(bench_custom_group(&payload.vault_id, timestamp));
                }
                for index in 0..count {
                    payload
                        .items
                        .push(bench_item(index, &payload.vault_id, timestamp));
                }
                // Same v3 organization-schema bump the real mutation path
                // performs (via ensure_tag_ids) so snapshot recording can
                // attach the snapshots section.
                crate::modules::credential::organization::ensure_organization_version(payload);
                Ok(())
            })
            .map(|_| ())
            .map_err(|error| format!("{error:?}"))
    }

    fn list_request() -> ListCredentialsRequest {
        ListCredentialsRequest {
            vault_id: None,
            query: None,
            case_sensitive: false,
            tags: vec![],
            tag_match: TagMatch::Any,
            without_tags: false,
            folder: None,
            unfiled: false,
            include_descendants: false,
            include_removed: false,
            sort: CredentialSort::Name,
            direction: SortDirection::Ascending,
            offset: 0,
            limit: 100,
        }
    }

    /// Nearest-rank percentile: `numerator`/`denominator` is the rank (for
    /// example 95/100). Integer math keeps the harness cast-free.
    fn percentile(sorted: &[f64], numerator: usize, denominator: usize) -> f64 {
        let index = (numerator * sorted.len())
            .div_ceil(denominator)
            .saturating_sub(1);
        sorted[index.min(sorted.len() - 1)]
    }

    fn timings(mut samples: Vec<f64>) -> Value {
        samples.sort_by(f64::total_cmp);
        json!({
            "runs": samples.len(),
            "p50ms": percentile(&samples, 50, 100),
            "p95ms": percentile(&samples, 95, 100),
            "samples": samples,
        })
    }

    /// Serialized stored-document byte count for the vault plus the raw
    /// ciphertext length, measured through the routed store.
    fn stored_sizes(
        services: &Services,
        storage: &StorageSelection,
        database_url: Option<&str>,
        database_id: &str,
        data_file: Option<&std::path::Path>,
    ) -> (u64, u64) {
        let fs = LocalProtectedFileSystem::new();
        let mut store: Box<dyn DatabaseStorePort> = match storage {
            StorageSelection::File { .. } => services.stores.file_store(
                &fs,
                crate::shared::paths::ProtectedPathBuf::new(
                    data_file.expect("file backend").to_string_lossy().as_ref(),
                )
                .expect("data file path"),
            ),
            StorageSelection::Remote { target, .. } => services
                .stores
                .remote_store(target, database_url.expect("remote url"), false)
                .expect("remote store"),
        };
        let (_db, vaults) = store
            .read_database_with_vaults(database_id)
            .expect("read back")
            .expect("database present");
        let ciphertext: u64 = vaults
            .iter()
            .map(|vault| vault.encrypted_payload.ciphertext.len() as u64)
            .sum();
        let stored: u64 = match data_file {
            Some(path) => std::fs::metadata(path).expect("file size").len(),
            None => vaults
                .iter()
                .map(|vault| {
                    canonical_json(&vault_document_to_json(vault))
                        .expect("json")
                        .len() as u64
                })
                .sum(),
        };
        (stored, ciphertext)
    }

    #[allow(clippy::too_many_arguments)]
    fn run_cell(
        backend: &str,
        size: usize,
        dir: &std::path::Path,
        storage: &StorageSelection,
        database_url: Option<&str>,
        data_file: Option<&std::path::Path>,
    ) {
        let config_dir = dir.join("config");
        let database_id = initialize(dir, storage.clone(), database_url);
        let services = services();
        unlock(&services, &config_dir, database_url);

        let seed_result = seed(&services, size);
        let (stored_bytes, ciphertext_bytes) = match &seed_result {
            Ok(()) => stored_sizes(&services, storage, database_url, &database_id, data_file),
            Err(_) => (0, 0),
        };
        let mut base = json!({
            "backend": backend,
            "credentials": size,
            "storedDocumentBytes": stored_bytes,
            "payloadCiphertextBytes": ciphertext_bytes,
            "runs": RUNS,
        });
        if let Err(error) = seed_result {
            base["seedError"] = json!(error);
            record(&base);
            eprintln!("bench {backend} size={size}: seed failed: {error}");
            services.credentials.lock().expect("lock");
            return;
        }

        // unlock + list: each run re-locks, re-unlocks (Argon2id + full
        // payload authenticate/decrypt/parse), and lists one page.
        let mut unlock_list = Vec::with_capacity(RUNS);
        for _ in 0..RUNS {
            let started = Instant::now();
            unlock(&services, &config_dir, database_url);
            let page = services
                .credentials
                .list_credentials(&list_request())
                .expect("list");
            assert_eq!(page.total, size);
            unlock_list.push(started.elapsed().as_secs_f64() * 1000.0);
            services.credentials.lock().expect("lock");
        }
        unlock(&services, &config_dir, database_url);

        // Single add through the production create path.
        let mut add = Vec::with_capacity(RUNS);
        for index in 0..RUNS {
            let started = Instant::now();
            let created = services
                .credentials
                .create_credential(CreateCredentialRequest {
                    vault_id: None,
                    name: format!("bench-add-{index}"),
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
                        value: Some(FieldValueInput::Secret(SecretString::new(VALUE.to_owned()))),
                    }],
                });
            add.push(started.elapsed().as_secs_f64() * 1000.0);
            if let Err(error) = created {
                base["addError"] = json!(format!("{error}"));
                break;
            }
        }

        // Single get-details on a seeded (or the first) credential.
        let get_target = if size > 0 {
            format!("bench-cred-{:06}", size / 2)
        } else {
            "bench-add-0".to_owned()
        };
        let mut get = Vec::with_capacity(RUNS);
        for _ in 0..RUNS {
            let started = Instant::now();
            let result = services
                .credentials
                .get_credential_details(None, &CredentialReference::Name(get_target.clone()));
            get.push(started.elapsed().as_secs_f64() * 1000.0);
            if let Err(error) = result {
                base["getError"] = json!(format!("{error}"));
                break;
            }
        }
        services.credentials.lock().expect("lock");

        base["unlockAndList"] = timings(unlock_list);
        base["singleAdd"] = timings(add);
        base["singleGet"] = timings(get);
        record(&base);
        eprintln!(
            "bench {backend} size={size}: stored={stored_bytes}B list_p50={}ms add_p50={}ms get_p50={}ms",
            base["unlockAndList"]["p50ms"], base["singleAdd"]["p50ms"], base["singleGet"]["p50ms"]
        );
    }

    #[test]
    #[ignore = "requires TRVARU_BENCH=1; run with cargo test --release --locked"]
    fn benchmark_file_backend() {
        if !bench_enabled() {
            eprintln!("skipping: TRVARU_BENCH=1 unset");
            return;
        }
        for &size in SIZES {
            let dir = test_dir("file");
            let data_file = dir.join("trvaru.vault");
            let storage = StorageSelection::File {
                data_file: data_file.to_string_lossy().into_owned(),
            };
            run_cell("file", size, &dir, &storage, None, Some(&data_file));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    #[ignore = "requires TRVARU_BENCH=1 and TRVARU_TEST_MONGO_URL against a live replica set"]
    fn benchmark_mongodb_backend() {
        if !bench_enabled() {
            eprintln!("skipping: TRVARU_BENCH=1 unset");
            return;
        }
        let Ok(url) = std::env::var("TRVARU_TEST_MONGO_URL") else {
            eprintln!("skipping: TRVARU_TEST_MONGO_URL unset");
            return;
        };
        for &size in SIZES {
            let database = unique_token("benchdb");
            let cell_url = mongo_url_for_database(&url, &database);
            let dir = test_dir("mongo");
            let storage = StorageSelection::Remote {
                target: RemoteTarget::MongoDb {
                    database: database.clone(),
                    database_collection: "databases".into(),
                    vault_collection: "vaults".into(),
                },
                allow_insecure_transport: false,
            };
            run_cell("mongodb", size, &dir, &storage, Some(&cell_url), None);
            drop_mongo_database(&database);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    #[ignore = "requires TRVARU_BENCH=1 and TRVARU_TEST_POSTGRES_URL against a live server"]
    fn benchmark_postgresql_backend() {
        if !bench_enabled() {
            eprintln!("skipping: TRVARU_BENCH=1 unset");
            return;
        }
        let Ok(url) = std::env::var("TRVARU_TEST_POSTGRES_URL") else {
            eprintln!("skipping: TRVARU_TEST_POSTGRES_URL unset");
            return;
        };
        for &size in SIZES {
            let schema = unique_token("benchpg");
            let dir = test_dir("pg");
            let storage = StorageSelection::Remote {
                target: RemoteTarget::Postgres {
                    flavor: PostgresFlavor::Standard,
                    schema: schema.clone(),
                },
                allow_insecure_transport: false,
            };
            run_cell("postgresql", size, &dir, &storage, Some(&url), None);
            drop_pg_schema(&schema);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Rebases a MongoDB URL onto another database in the same server.
    fn mongo_url_for_database(url: &str, database: &str) -> String {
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

    fn drop_mongo_database(database: &str) {
        let Ok(url) = std::env::var("TRVARU_TEST_MONGO_ADMIN_URL") else {
            eprintln!("cannot drop {database}: admin URL unset");
            return;
        };
        if let Ok(options) = mongodb::options::ClientOptions::parse(&url).run()
            && let Ok(client) = mongodb::sync::Client::with_options(options)
        {
            let _ = client.database(database).drop().run();
        }
    }

    fn drop_pg_schema(schema: &str) {
        let Ok(url) = std::env::var("TRVARU_TEST_POSTGRES_ADMIN_URL") else {
            eprintln!("cannot drop {schema}: admin URL unset");
            return;
        };
        if let Ok(mut client) = postgres::Client::connect(&url, postgres::NoTls) {
            let _ = client.execute(&format!("DROP SCHEMA \"{schema}\" CASCADE"), &[]);
        }
    }
}
