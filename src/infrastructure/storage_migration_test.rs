//! End-to-end cross-provider storage migration evidence against real
//! servers. The shared `StorageMigrationService` is driven with real ports
//! (`LocalDatabaseStoreFactory` → file, MongoDB, and PostgreSQL adapters);
//! remote directions are gated on `TRVARU_TEST_POSTGRES_URL` /
//! `TRVARU_TEST_MONGO_URL` and skip honestly when unset. File-only tests run
//! unconditionally. Test secrets are synthetic; all artifacts live under
//! `target/trvaru-test-tmp/` and are removed at test end. Neon shares the
//! PostgreSQL adapter, so only its routing/TLS-policy path is exercised —
//! no live Neon endpoint evidence is claimed.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::infrastructure::crypto::RustCryptoPrimitives;
    use crate::infrastructure::filesystem::LocalProtectedFileSystem;
    use crate::infrastructure::locking::LocalLocking;
    use crate::infrastructure::storage::LocalDatabaseStoreFactory;
    use crate::modules::credential::domain::{
        CredentialFieldType, FieldValueInput, ValidationConstraints,
    };
    use crate::modules::credential::service::{
        CreateCredentialRequest, CredentialReference, CredentialService, CustomFieldInput,
        RevealFieldRequest, RevealedFieldValue, UnlockRequest,
    };
    use crate::modules::database::migration::{MigrationErrorCategory, StorageMigrationService};
    use crate::modules::database::remote::{
        PostgresFlavor, RemoteTarget, remote_target_for_datastore,
    };
    use crate::modules::database::store::{DatabaseStoreFactoryPort, DatabaseStorePort};
    use crate::modules::onboarding::application::OnboardingService;
    use crate::modules::onboarding::service::{
        InitializationRequest, NeverCancelled, OnboardingEngine, ProgressEvent, StorageSelection,
    };
    use crate::modules::profile::ProfileService;
    use crate::modules::profile::ProfileStorageInput;
    use crate::modules::vault::VaultService;
    use crate::security::secrets::SecretString;
    use crate::shared::paths::ProtectedPathBuf;

    const MASTER: &str = "owner-passphrase-16+";
    const RECOVERY: &str = "recovery-passphrase-16+";
    const MARKER: &str = "synthetic-migration-secret";
    const POSTGRES_URL_ENV: &str = "TRVARU_TEST_POSTGRES_URL";
    const MONGO_URL_ENV: &str = "TRVARU_TEST_MONGO_URL";
    const POSTGRES_NOPRIV_URL_ENV: &str = "TRVARU_TEST_POSTGRES_NOPRIV_URL";

    fn test_dir(tag: &str) -> std::path::PathBuf {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = format!(
            "storagemig-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
            NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(unique)
            .join(tag);
        std::fs::create_dir_all(&dir).expect("create test dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&dir);
        dir
    }

    fn env_url(name: &str) -> Option<String> {
        match std::env::var(name) {
            Ok(value) if !value.trim().is_empty() => Some(value),
            _ => {
                eprintln!("skipping test: {name} is unset");
                None
            }
        }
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

    fn pg_target(schema: &str) -> RemoteTarget {
        RemoteTarget::Postgres {
            flavor: PostgresFlavor::Standard,
            schema: schema.to_owned(),
        }
    }

    fn mongo_target(database: &str) -> RemoteTarget {
        RemoteTarget::MongoDb {
            database: database.to_owned(),
            database_collection: "databases".into(),
            vault_collection: "vaults".into(),
        }
    }

    /// Rebases a PostgreSQL URL onto another database in the same server.
    fn pg_url_for_database(url: &str, database: &str) -> String {
        mongo_url_for_database(url, database)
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

    struct Services {
        fs: Arc<LocalProtectedFileSystem>,
        stores: Arc<LocalDatabaseStoreFactory>,
        credentials: Arc<CredentialService>,
        migration: StorageMigrationService,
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
        let profiles = Arc::new(ProfileService::new(
            crypto.clone(),
            fs.clone(),
            locking.clone(),
            stores.clone(),
            onboarding,
            clock.clone(),
        ));
        let migration = StorageMigrationService::new(
            crypto.clone(),
            fs.clone(),
            locking.clone(),
            stores.clone(),
            profiles.clone(),
            clock.clone(),
        );
        let credentials = Arc::new(CredentialService::new(
            crypto.clone(),
            fs.clone(),
            stores.clone(),
            clock,
            locking,
        ));
        Services {
            fs,
            stores,
            credentials,
            migration,
        }
    }

    /// Initializes a real profile with one vault through the production
    /// onboarding engine; returns the generated profile id and database id.
    fn initialize(
        dir: &std::path::Path,
        storage: StorageSelection,
        database_url: Option<&str>,
    ) -> (String, String) {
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
                    vault_name: "Personal".into(),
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
        ("default".to_owned(), receipt.database_id)
    }

    fn seed_credential(
        services: &Services,
        config_dir: &std::path::Path,
        database_url: Option<&str>,
    ) -> String {
        seed_named_credential(services, config_dir, database_url, "migration-probe")
    }

    fn seed_named_credential(
        services: &Services,
        config_dir: &std::path::Path,
        database_url: Option<&str>,
        name: &str,
    ) -> String {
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
            .expect("unlock source");
        let created = services
            .credentials
            .create_credential(CreateCredentialRequest {
                vault_id: None,
                name: name.to_owned(),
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
                        MARKER.to_owned(),
                    ))),
                }],
            })
            .expect("seed credential");
        services.credentials.lock().expect("lock");
        created.credential_id
    }

    /// Reads the marker credential back through the routed storage after a
    /// migration — the same record the CLI `get --reveal` path decrypts.
    fn assert_marker_readable(
        services: &Services,
        config_dir: &std::path::Path,
        database_url: Option<&str>,
        credential_id: &str,
    ) {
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
            .expect("unlock migrated profile");
        let revealed = services
            .credentials
            .reveal_field(&RevealFieldRequest {
                vault_id: None,
                reference: CredentialReference::Id(credential_id.to_owned()),
                field_key: "password".into(),
                confirmed: true,
            })
            .expect("credential read-back on migrated storage");
        match revealed {
            RevealedFieldValue::Secret(secret) => {
                assert_eq!(secret.expose_secret(), MARKER);
            }
            _ => panic!("expected a revealed secret scalar"),
        }
        services.credentials.lock().expect("lock");
    }

    #[allow(clippy::too_many_arguments)]
    fn migration_request(
        profile_id: &str,
        destination: ProfileStorageInput,
        passphrase: &str,
        source_url: Option<&str>,
        destination_url: Option<&str>,
        backup_path: &std::path::Path,
        config_dir: &std::path::Path,
        confirmed: bool,
    ) -> crate::modules::database::migration::StorageMigrationRequest {
        crate::modules::database::migration::StorageMigrationRequest {
            profile_id: profile_id.to_owned(),
            destination,
            passphrase: SecretString::new(passphrase.to_owned()),
            source_database_url: source_url.map(|url| SecretString::new(url.to_owned())),
            destination_database_url: destination_url.map(|url| SecretString::new(url.to_owned())),
            backup_path: backup_path.to_string_lossy().into_owned(),
            config_dir: Some(config_dir.to_string_lossy().into_owned()),
            confirmed,
        }
    }

    fn file_destination(path: &std::path::Path) -> ProfileStorageInput {
        ProfileStorageInput::File {
            data_file: path.to_string_lossy().into_owned(),
        }
    }

    fn remote_destination(target: RemoteTarget) -> ProfileStorageInput {
        ProfileStorageInput::Remote {
            target,
            allow_insecure_transport: false,
        }
    }

    fn open_file_store<'a>(
        services: &'a Services,
        path: &std::path::Path,
    ) -> Box<dyn DatabaseStorePort + 'a> {
        services.stores.file_store(
            services.fs.as_ref(),
            ProtectedPathBuf::new(path).expect("store path"),
        )
    }

    /// File→file round trip: preview, confirmed run, routing switch, source
    /// preserved, credential readable on the destination.
    #[test]
    fn file_to_file_migration_round_trip_and_readback() {
        let dir = test_dir("f2f");
        let config_dir = dir.join("config");
        let source_file = dir.join("trvaru.vault");
        let destination_file = dir.join("migrated.vault");
        let backup = dir.join("backup.vault");
        let (profile_id, _database_id) = initialize(
            &dir,
            StorageSelection::File {
                data_file: source_file.to_string_lossy().into_owned(),
            },
            None,
        );
        let services = services();
        let credential_id = seed_credential(&services, &config_dir, None);

        let preview = services
            .migration
            .preview(&migration_request(
                &profile_id,
                file_destination(&destination_file),
                MASTER,
                None,
                None,
                &backup,
                &config_dir,
                false,
            ))
            .expect("preview");
        assert_eq!(preview.vault_count, 1);
        assert_eq!(
            preview.destination_state,
            crate::modules::database::migration::DestinationState::Empty
        );
        // A preview is read-only: the destination file must not exist.
        assert!(!destination_file.exists());

        let receipt = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    file_destination(&destination_file),
                    MASTER,
                    None,
                    None,
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("run");
        assert!(receipt.imported);
        assert!(receipt.backup_readback_verified);
        assert!(backup.exists());
        // Source is preserved; routing switched to the destination file.
        assert!(source_file.exists());
        let registry = std::fs::read_to_string(config_dir.join("profiles.json")).expect("registry");
        assert!(registry.contains("migrated.vault"), "{registry}");

        // The credential is readable through the new routing.
        assert_marker_readable(&services, &config_dir, None, &credential_id);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    fn set_vault_revision(
        vault: &mut crate::modules::database::documents::VaultDocument,
        revision: u64,
    ) {
        vault.revision = revision;
        vault.encrypted_payload.revision = revision;
    }

    /// Interruption retry: a destination already holding the identical
    /// snapshot (an earlier run committed the import) skips the copy and
    /// still completes verification plus the routing switch.
    #[test]
    fn interrupted_retry_identical_destination_skips_import() {
        let dir = test_dir("retry");
        let config_dir = dir.join("config");
        let source_file = dir.join("trvaru.vault");
        let destination_file = dir.join("migrated.vault");
        let backup = dir.join("backup.vault");
        let (profile_id, database_id) = initialize(
            &dir,
            StorageSelection::File {
                data_file: source_file.to_string_lossy().into_owned(),
            },
            None,
        );
        let services = services();

        // Simulate the committed-import half of an interrupted run: the
        // destination already holds this exact snapshot.
        let (database, vaults) = open_file_store(&services, &source_file)
            .read_database_with_vaults(&database_id)
            .expect("source read")
            .expect("source database");
        open_file_store(&services, &destination_file)
            .import_snapshot(&database, &vaults)
            .expect("seed destination with the identical snapshot");

        let preview = services
            .migration
            .preview(&migration_request(
                &profile_id,
                file_destination(&destination_file),
                MASTER,
                None,
                None,
                &backup,
                &config_dir,
                false,
            ))
            .expect("preview");
        assert_eq!(
            preview.destination_state,
            crate::modules::database::migration::DestinationState::Identical
        );

        let receipt = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    file_destination(&destination_file),
                    MASTER,
                    None,
                    None,
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("retry run");
        assert!(
            !receipt.imported,
            "identical destination must skip the import"
        );
        let registry = std::fs::read_to_string(config_dir.join("profiles.json")).expect("registry");
        assert!(registry.contains("migrated.vault"), "{registry}");
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// A conflicting destination (occupied file / divergent records for the
    /// same database id) aborts before anything is written.
    #[test]
    fn conflicting_destination_aborts_without_writes() {
        let dir = test_dir("conflict");
        let config_dir = dir.join("config");
        let source_file = dir.join("trvaru.vault");
        let destination_file = dir.join("occupied.vault");
        let backup = dir.join("backup.vault");
        let (profile_id, _database_id) = initialize(
            &dir,
            StorageSelection::File {
                data_file: source_file.to_string_lossy().into_owned(),
            },
            None,
        );
        let services = services();

        // An unrelated container occupying the destination path is a
        // conflicting destination — migration never overwrites it.
        let other_dir = test_dir("conflict-other");
        let (_, _) = initialize(
            &other_dir,
            StorageSelection::File {
                data_file: destination_file.to_string_lossy().into_owned(),
            },
            None,
        );

        let preview = services
            .migration
            .preview(&migration_request(
                &profile_id,
                file_destination(&destination_file),
                MASTER,
                None,
                None,
                &backup,
                &config_dir,
                false,
            ))
            .expect("preview");
        assert_eq!(
            preview.destination_state,
            crate::modules::database::migration::DestinationState::Conflicting
        );
        let error = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    file_destination(&destination_file),
                    MASTER,
                    None,
                    None,
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect_err("conflicting destination must abort");
        assert_eq!(error.category, MigrationErrorCategory::Conflict);
        assert!(!backup.exists(), "conflict aborts before the backup");
        let registry = std::fs::read_to_string(config_dir.join("profiles.json")).expect("registry");
        assert!(!registry.contains("occupied.vault"), "{registry}");
        std::fs::remove_dir_all(&dir).expect("cleanup");
        std::fs::remove_dir_all(&other_dir).expect("cleanup other");
    }

    /// Rollback contract: migrating back into the untouched old location is
    /// safe only while it is still Identical — the first write after the
    /// migration makes the old copy stale, so it classifies Conflicting and
    /// the run refuses to switch routing onto it. A fresh empty destination
    /// still accepts the migration.
    #[test]
    fn migrate_back_after_write_is_conflicting_and_fresh_destination_succeeds() {
        let dir = test_dir("rollback");
        let config_dir = dir.join("config");
        let file_a = dir.join("a.vault");
        let file_b = dir.join("b.vault");
        let file_c = dir.join("c.vault");
        let backup = dir.join("backup.vault");
        let backup2 = dir.join("backup2.vault");
        let backup3 = dir.join("backup3.vault");
        let (profile_id, _) = initialize(
            &dir,
            StorageSelection::File {
                data_file: file_a.to_string_lossy().into_owned(),
            },
            None,
        );
        let services = services();
        let credential_id = seed_credential(&services, &config_dir, None);

        // A → B: routing now points at B; A is untouched since.
        services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    file_destination(&file_b),
                    MASTER,
                    None,
                    None,
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("A → B run");

        // A write on the new storage advances the database revision past
        // the copy A holds.
        let _second = seed_named_credential(&services, &config_dir, None, "post-migration-write");

        // B → A classifies Conflicting and aborts: A's copy is stale and
        // must never be re-pointed at.
        let preview = services
            .migration
            .preview(&migration_request(
                &profile_id,
                file_destination(&file_a),
                MASTER,
                None,
                None,
                &backup2,
                &config_dir,
                false,
            ))
            .expect("B → A preview");
        assert_eq!(
            preview.destination_state,
            crate::modules::database::migration::DestinationState::Conflicting,
            "stale old copy must be conflicting"
        );
        let error = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    file_destination(&file_a),
                    MASTER,
                    None,
                    None,
                    &backup2,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect_err("migrating onto a stale copy must abort");
        assert_eq!(error.category, MigrationErrorCategory::Conflict);
        let registry = std::fs::read_to_string(config_dir.join("profiles.json")).expect("registry");
        assert!(
            !registry.contains("a.vault"),
            "routing must stay on B: {registry}"
        );

        // B → C fresh destination still works and serves the records.
        let receipt = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    file_destination(&file_c),
                    MASTER,
                    None,
                    None,
                    &backup3,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("B → C run");
        assert!(receipt.imported);
        assert_marker_readable(&services, &config_dir, None, &credential_id);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// A tampered source fails authentication before any destination write.
    #[test]
    fn tampered_source_fails_authentication() {
        let dir = test_dir("tamper");
        let config_dir = dir.join("config");
        let source_file = dir.join("trvaru.vault");
        let destination_file = dir.join("migrated.vault");
        let backup = dir.join("backup.vault");
        let (profile_id, _database_id) = initialize(
            &dir,
            StorageSelection::File {
                data_file: source_file.to_string_lossy().into_owned(),
            },
            None,
        );
        let services = services();

        // Corrupt the middle of the encrypted container payload.
        let mut bytes = std::fs::read(&source_file).expect("read source");
        assert!(bytes.len() > 256);
        let offset = bytes.len() / 2;
        bytes[offset] ^= 0xFF;
        bytes[offset + 1] ^= 0x01;
        std::fs::write(&source_file, bytes).expect("write tampered source");

        let error = services
            .migration
            .preview(&migration_request(
                &profile_id,
                file_destination(&destination_file),
                MASTER,
                None,
                None,
                &backup,
                &config_dir,
                false,
            ))
            .expect_err("tampered source must be rejected");
        assert!(
            matches!(
                error.category,
                MigrationErrorCategory::Authentication
                    | MigrationErrorCategory::Unsafe
                    | MigrationErrorCategory::AnchorMismatch
            ),
            "unexpected tamper category: {:?}",
            error.category
        );
        assert!(!destination_file.exists());
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// A wrong passphrase fails during source authentication; nothing is
    /// written and routing is unchanged.
    #[test]
    fn wrong_passphrase_fails_closed() {
        let dir = test_dir("wrongpass");
        let config_dir = dir.join("config");
        let source_file = dir.join("trvaru.vault");
        let destination_file = dir.join("migrated.vault");
        let backup = dir.join("backup.vault");
        let (profile_id, _) = initialize(
            &dir,
            StorageSelection::File {
                data_file: source_file.to_string_lossy().into_owned(),
            },
            None,
        );
        let services = services();
        let error = services
            .migration
            .preview(&migration_request(
                &profile_id,
                file_destination(&destination_file),
                "definitely-not-the-passphrase",
                None,
                None,
                &backup,
                &config_dir,
                false,
            ))
            .expect_err("wrong passphrase must fail");
        assert_eq!(error.category, MigrationErrorCategory::Authentication);
        assert!(!destination_file.exists());
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// A source write that lands between authentication and the routing
    /// switch aborts the migration without switching; the destination holds
    /// a stale copy the operator must inspect.
    #[test]
    fn concurrent_source_change_aborts_without_switch() {
        let dir = test_dir("concurrent");
        let config_dir = dir.join("config");
        let source_file = dir.join("trvaru.vault");
        let destination_file = dir.join("migrated.vault");
        let backup = dir.join("backup.vault");
        let (profile_id, database_id) = initialize(
            &dir,
            StorageSelection::File {
                data_file: source_file.to_string_lossy().into_owned(),
            },
            None,
        );
        let services = services();

        // Mutate the source through a second store handle (raw store writes
        // do not take the transition lock) the moment the import stage
        // begins, so the post-import source re-check sees a change.
        let fs = services.fs.clone();
        let stores = services.stores.clone();
        let path = source_file.clone();
        let db_id = database_id.clone();
        let mut touched = false;
        let mut sink = move |event: ProgressEvent| {
            if event.stage == "import-snapshot" && !touched {
                touched = true;
                let mut raw = stores.file_store(
                    fs.as_ref(),
                    ProtectedPathBuf::new(&path).expect("source path"),
                );
                let (database, mut vaults) = raw
                    .read_database_with_vaults(&db_id)
                    .expect("concurrent read")
                    .expect("source database");
                let vault = vaults.first_mut().expect("a vault");
                let expected = vault.revision;
                set_vault_revision(vault, expected + 1);
                let _ = database;
                raw.update_vault(vault, expected)
                    .expect("concurrent source write");
            }
        };

        let error = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    file_destination(&destination_file),
                    MASTER,
                    None,
                    None,
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                Some(&mut sink),
            )
            .expect_err("concurrent source change must abort");
        assert_eq!(error.category, MigrationErrorCategory::SourceChanged);
        assert!(destination_file.exists(), "destination holds a stale copy");
        let registry = std::fs::read_to_string(config_dir.join("profiles.json")).expect("registry");
        assert!(
            !registry.contains("migrated.vault"),
            "routing must not switch: {registry}"
        );
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// File → PostgreSQL and back, with multiple vaults; credentials are
    /// read through the migrated routing in both directions.
    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL against a live PostgreSQL server"]
    #[allow(clippy::too_many_lines)]
    fn file_to_postgres_and_back_round_trip() {
        let Some(url) = env_url(POSTGRES_URL_ENV) else {
            return;
        };
        let schema = unique_token("migpg");
        let dir = test_dir("f2pg");
        let config_dir = dir.join("config");
        let source_file = dir.join("trvaru.vault");
        let return_file = dir.join("returned.vault");
        let backup = dir.join("backup.vault");
        let backup2 = dir.join("backup2.vault");
        let (profile_id, _database_id) = initialize(
            &dir,
            StorageSelection::File {
                data_file: source_file.to_string_lossy().into_owned(),
            },
            None,
        );
        let services = services();
        let credential_id = seed_credential(&services, &config_dir, None);
        // Second vault → multi-vault snapshot.
        services
            .credentials
            .unlock(&UnlockRequest {
                passphrase: SecretString::new(MASTER.to_owned()),
                profile_id: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .expect("unlock for second vault");
        let vaults = VaultService::new(services.credentials.clone());
        vaults.create("Work", false, false).expect("second vault");
        services.credentials.lock().expect("lock");

        let preview = services
            .migration
            .preview(&migration_request(
                &profile_id,
                remote_destination(pg_target(&schema)),
                MASTER,
                None,
                Some(&url),
                &backup,
                &config_dir,
                false,
            ))
            .expect("preview to postgres");
        assert_eq!(preview.vault_count, 2);

        let receipt = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    remote_destination(pg_target(&schema)),
                    MASTER,
                    None,
                    Some(&url),
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("file → postgres run");
        assert!(receipt.imported);
        let registry = std::fs::read_to_string(config_dir.join("profiles.json")).expect("registry");
        assert!(registry.contains("\"postgresql\""), "{registry}");
        assert!(registry.contains(&schema), "{registry}");

        // Credentials decrypt against the migrated remote storage.
        services
            .credentials
            .unlock(&UnlockRequest {
                passphrase: SecretString::new(MASTER.to_owned()),
                profile_id: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: Some(SecretString::new(url.clone())),
                allow_insecure_transport: false,
            })
            .expect("unlock postgres profile");
        services.credentials.lock().expect("lock");
        assert_marker_readable(&services, &config_dir, Some(&url), &credential_id);

        // Migrate back: postgres → a new file container.
        let receipt = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    file_destination(&return_file),
                    MASTER,
                    Some(&url),
                    None,
                    &backup2,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("postgres → file run");
        assert!(receipt.imported);
        assert!(return_file.exists());
        assert_marker_readable(&services, &config_dir, None, &credential_id);

        // Drop the seeded schema via the adapter's own connection scope.
        drop_pg_schema(&schema);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// File → MongoDB and back through the running replica set.
    #[test]
    #[ignore = "requires TRVARU_TEST_MONGO_URL against a live replica set"]
    fn file_to_mongo_and_back_round_trip() {
        let Some(url) = env_url(MONGO_URL_ENV) else {
            return;
        };
        let database = unique_token("migmongo").to_lowercase();
        let mongo_url = mongo_url_for_database(&url, &database);
        let dir = test_dir("f2m");
        let config_dir = dir.join("config");
        let source_file = dir.join("trvaru.vault");
        let return_file = dir.join("returned.vault");
        let backup = dir.join("backup.vault");
        let backup2 = dir.join("backup2.vault");
        let (profile_id, _database_id) = initialize(
            &dir,
            StorageSelection::File {
                data_file: source_file.to_string_lossy().into_owned(),
            },
            None,
        );
        let services = services();
        let credential_id = seed_credential(&services, &config_dir, None);
        services
            .credentials
            .unlock(&UnlockRequest {
                passphrase: SecretString::new(MASTER.to_owned()),
                profile_id: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .expect("unlock for second vault");
        VaultService::new(services.credentials.clone())
            .create("Work", false, false)
            .expect("second vault");
        services.credentials.lock().expect("lock");

        let receipt = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    remote_destination(mongo_target(&database)),
                    MASTER,
                    None,
                    Some(&mongo_url),
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("file → mongo run");
        assert!(receipt.imported);
        let registry = std::fs::read_to_string(config_dir.join("profiles.json")).expect("registry");
        assert!(registry.contains("\"mongodb\""), "{registry}");

        services
            .credentials
            .unlock(&UnlockRequest {
                passphrase: SecretString::new(MASTER.to_owned()),
                profile_id: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: Some(SecretString::new(mongo_url.clone())),
                allow_insecure_transport: false,
            })
            .expect("unlock mongo profile");
        services.credentials.lock().expect("lock");
        assert_marker_readable(&services, &config_dir, Some(&mongo_url), &credential_id);

        let receipt = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    file_destination(&return_file),
                    MASTER,
                    Some(&mongo_url),
                    None,
                    &backup2,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("mongo → file run");
        assert!(receipt.imported);
        assert_marker_readable(&services, &config_dir, None, &credential_id);
        drop_mongo_database(&database);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// PostgreSQL → MongoDB: a profile initialized directly on postgres
    /// migrates to mongo without any file hop.
    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL and TRVARU_TEST_MONGO_URL"]
    fn postgres_to_mongo_migration() {
        let Some(pg_url) = env_url(POSTGRES_URL_ENV) else {
            return;
        };
        let Some(mongo_url_base) = env_url(MONGO_URL_ENV) else {
            return;
        };
        let schema = unique_token("migp2m");
        let database = unique_token("migp2m").to_lowercase();
        let mongo_url = mongo_url_for_database(&mongo_url_base, &database);
        let dir = test_dir("p2m");
        let config_dir = dir.join("config");
        let backup = dir.join("backup.vault");
        let (profile_id, _db) = initialize(
            &dir,
            StorageSelection::Remote {
                target: pg_target(&schema),
                allow_insecure_transport: false,
            },
            Some(&pg_url),
        );
        let services = services();
        let credential_id = seed_credential(&services, &config_dir, Some(&pg_url));

        let receipt = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    remote_destination(mongo_target(&database)),
                    MASTER,
                    Some(&pg_url),
                    Some(&mongo_url),
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("postgres → mongo run");
        assert!(receipt.imported);
        services
            .credentials
            .unlock(&UnlockRequest {
                passphrase: SecretString::new(MASTER.to_owned()),
                profile_id: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: Some(SecretString::new(mongo_url.clone())),
                allow_insecure_transport: false,
            })
            .expect("unlock mongo profile");
        services.credentials.lock().expect("lock");
        assert_marker_readable(&services, &config_dir, Some(&mongo_url), &credential_id);
        drop_pg_schema(&schema);
        drop_mongo_database(&database);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// MongoDB → PostgreSQL: the reverse cross-provider direction.
    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL and TRVARU_TEST_MONGO_URL"]
    fn mongo_to_postgres_migration() {
        let Some(pg_url) = env_url(POSTGRES_URL_ENV) else {
            return;
        };
        let Some(mongo_url_base) = env_url(MONGO_URL_ENV) else {
            return;
        };
        let schema = unique_token("migm2p");
        let database = unique_token("migm2p").to_lowercase();
        let mongo_url = mongo_url_for_database(&mongo_url_base, &database);
        let dir = test_dir("m2p");
        let config_dir = dir.join("config");
        let backup = dir.join("backup.vault");
        let (profile_id, _db) = initialize(
            &dir,
            StorageSelection::Remote {
                target: mongo_target(&database),
                allow_insecure_transport: false,
            },
            Some(&mongo_url),
        );
        let services = services();
        let credential_id = seed_credential(&services, &config_dir, Some(&mongo_url));

        let receipt = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    remote_destination(pg_target(&schema)),
                    MASTER,
                    Some(&mongo_url),
                    Some(&pg_url),
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("mongo → postgres run");
        assert!(receipt.imported);
        services
            .credentials
            .unlock(&UnlockRequest {
                passphrase: SecretString::new(MASTER.to_owned()),
                profile_id: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: Some(SecretString::new(pg_url.clone())),
                allow_insecure_transport: false,
            })
            .expect("unlock postgres profile");
        services.credentials.lock().expect("lock");
        assert_marker_readable(&services, &config_dir, Some(&pg_url), &credential_id);
        drop_pg_schema(&schema);
        drop_mongo_database(&database);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// Equal remote routing with different URLs must still migrate: two
    /// PostgreSQL databases on the test server share the schema name, so
    /// only the URL distinguishes the destination (server A → server B).
    /// Byte-equal URLs on equal routing remain refused as literally the
    /// same storage.
    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL"]
    fn postgres_to_postgres_same_routing_different_server_migration() {
        let Some(pg_url) = env_url(POSTGRES_URL_ENV) else {
            return;
        };
        let schema = unique_token("migsame");
        let second_url = pg_url_for_database(&pg_url, "trvaru_second");
        let dir = test_dir("p2p");
        let config_dir = dir.join("config");
        let backup = dir.join("backup.vault");
        let (profile_id, _db) = initialize(
            &dir,
            StorageSelection::Remote {
                target: pg_target(&schema),
                allow_insecure_transport: false,
            },
            Some(&pg_url),
        );
        let services = services();
        let credential_id = seed_credential(&services, &config_dir, Some(&pg_url));

        // Equal routing + byte-equal URL is literally the same storage and
        // is still refused.
        let error = services
            .migration
            .preview(&migration_request(
                &profile_id,
                remote_destination(pg_target(&schema)),
                MASTER,
                Some(&pg_url),
                Some(&pg_url),
                &backup,
                &config_dir,
                false,
            ))
            .expect_err("byte-equal URL on equal routing must be refused");
        assert_eq!(error.category, MigrationErrorCategory::Validation);

        // Same routing fields, different database in the URL: a different
        // server-side location for the same schema name.
        let receipt = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    remote_destination(pg_target(&schema)),
                    MASTER,
                    Some(&pg_url),
                    Some(&second_url),
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect("postgres → postgres same-routing different-server run");
        assert!(receipt.imported);
        assert_marker_readable(&services, &config_dir, Some(&second_url), &credential_id);
        drop_pg_schema_in("trvaru_test", &schema);
        drop_pg_schema_in("trvaru_second", &schema);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// A destination role without schema privileges is refused; nothing is
    /// imported and the profile routing is unchanged.
    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL and TRVARU_TEST_POSTGRES_NOPRIV_URL"]
    fn destination_without_privileges_is_refused() {
        let Some(_admin) = env_url(POSTGRES_URL_ENV) else {
            return;
        };
        let Some(nopriv) = env_url(POSTGRES_NOPRIV_URL_ENV) else {
            return;
        };
        let schema = unique_token("mignopriv");
        let dir = test_dir("nopriv");
        let config_dir = dir.join("config");
        let source_file = dir.join("trvaru.vault");
        let backup = dir.join("backup.vault");
        let (profile_id, _) = initialize(
            &dir,
            StorageSelection::File {
                data_file: source_file.to_string_lossy().into_owned(),
            },
            None,
        );
        let services = services();
        let error = services
            .migration
            .run(
                &migration_request(
                    &profile_id,
                    remote_destination(pg_target(&schema)),
                    MASTER,
                    None,
                    Some(&nopriv),
                    &backup,
                    &config_dir,
                    true,
                ),
                &NeverCancelled,
                None,
            )
            .expect_err("no-privilege destination must fail");
        assert!(
            matches!(
                error.category,
                MigrationErrorCategory::Connection
                    | MigrationErrorCategory::Unsupported
                    | MigrationErrorCategory::Unsafe
            ),
            "unexpected category for denied destination: {:?}",
            error.category
        );
        let registry = std::fs::read_to_string(config_dir.join("profiles.json")).expect("registry");
        assert!(
            !registry.contains(&schema),
            "routing must not switch: {registry}"
        );
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// Neon routing shares the PostgreSQL adapter; only its transport policy
    /// is exercised here (no live Neon endpoint evidence is claimed).
    /// Neon refuses plaintext URLs even on loopback and even when the caller
    /// explicitly asks for insecure transport.
    #[test]
    fn neon_transport_policy_refuses_plaintext() {
        let neon = remote_target_for_datastore("neon", None).expect("neon target");
        assert!(matches!(
            neon,
            RemoteTarget::Postgres {
                flavor: PostgresFlavor::Neon,
                ..
            }
        ));
        let services = services();
        for url in [
            "postgresql://127.0.0.1:55432/db?sslmode=disable",
            "postgres://localhost:55432/db",
        ] {
            for allow_insecure in [false, true] {
                let result = services.stores.remote_store(&neon, url, allow_insecure);
                assert!(
                    result.is_err(),
                    "Neon must refuse plaintext routing ({url}, insecure={allow_insecure})"
                );
            }
        }
    }

    fn drop_pg_schema(schema: &str) {
        drop_pg_schema_in("trvaru_test", schema);
    }

    fn drop_pg_schema_in(database: &str, schema: &str) {
        let Ok(url) = std::env::var("TRVARU_TEST_POSTGRES_ADMIN_URL") else {
            eprintln!("cannot drop {schema}: admin URL unset");
            return;
        };
        let url = pg_url_for_database(&url, database);
        if let Ok(mut client) = postgres::Client::connect(&url, postgres::NoTls) {
            let _ = client.execute(&format!("DROP SCHEMA \"{schema}\" CASCADE"), &[]);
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
}
