//! End-to-end key lifecycle tests over disposable encrypted file databases.
//! All secrets are synthetic and artifacts stay under `target/trvaru-test-tmp/`.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::infrastructure::crypto::RustCryptoPrimitives;
    use crate::infrastructure::filesystem::LocalProtectedFileSystem;
    use crate::infrastructure::locking::LocalLocking;
    use crate::infrastructure::storage::LocalDatabaseStoreFactory;
    use crate::modules::credential::service::{CredentialService, UnlockRequest};
    use crate::modules::database::store::DatabaseStoreFactoryPort;
    use crate::modules::key::{KeyContextRequest, KeyErrorCategory, KeyService};
    use crate::modules::onboarding::service::{
        InitializationRequest, NeverCancelled, OnboardingEngine, StorageSelection,
    };
    use crate::security::protection::LockPort;
    use crate::security::secrets::SecretString;

    const OWNER: &str = "owner-passphrase-16+";
    const OWNER_NEW: &str = "owner-new-passphrase-16+";
    const COPY: &str = "copy-passphrase-16+";
    const SHARE: &str = "share-passphrase-16+";

    fn test_dir() -> std::path::PathBuf {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = format!(
            "key-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos()),
            NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(unique);
        std::fs::create_dir_all(&dir).expect("create test dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&dir);
        dir
    }

    struct Fixture {
        dir: std::path::PathBuf,
        service: KeyService,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = test_dir();
            let crypto = Arc::new(RustCryptoPrimitives::new());
            let fs = Arc::new(LocalProtectedFileSystem::new());
            let stores = Arc::new(LocalDatabaseStoreFactory::new());
            let clock = Arc::new(crate::core::types::time::SystemClock);
            let locking = LocalLocking::new();
            let engine = OnboardingEngine {
                crypto: crypto.as_ref(),
                fs: fs.as_ref(),
                locking: &locking,
                stores: stores.as_ref(),
                clock: clock.as_ref(),
            };
            let config_dir = dir.join("config");
            std::fs::create_dir_all(&config_dir).expect("config dir");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(&config_dir, std::fs::Permissions::from_mode(0o700))
                    .expect("chmod config");
            }
            crate::infrastructure::windows_acl::harden_test_dir_for_windows(&config_dir);
            let request = InitializationRequest {
                profile_id: None,
                storage: StorageSelection::File {
                    data_file: dir.join("trvaru.vault").to_string_lossy().into_owned(),
                },
                key_file: dir.join("trvaru.key").to_string_lossy().into_owned(),
                recovery_file: dir.join("trvaru.recovery").to_string_lossy().into_owned(),
                vault_name: "Personal".into(),
                master_passphrase: SecretString::new(OWNER.to_owned()),
                master_passphrase_confirmation: SecretString::new(OWNER.to_owned()),
                recovery_passphrase: SecretString::new("recovery-passphrase-16+".to_owned()),
                recovery_passphrase_confirmation: SecretString::new(
                    "recovery-passphrase-16+".to_owned(),
                ),
                database_url: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
            };
            engine
                .onboarding_initialize(&request, &NeverCancelled, None)
                .expect("initialization must succeed");
            Self {
                dir,
                service: KeyService::new(
                    crypto,
                    fs,
                    stores,
                    clock,
                    Arc::new(crate::infrastructure::locking::LocalLocking::new()),
                ),
            }
        }

        fn context(&self) -> KeyContextRequest {
            KeyContextRequest {
                profile_id: None,
                config_dir: Some(self.dir.join("config").to_string_lossy().into_owned()),
                key_file_override: None,
                database_url: None,
                allow_insecure_transport: false,
            }
        }

        fn path(&self, name: &str) -> String {
            self.dir.join(name).to_string_lossy().into_owned()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            if self.dir.exists() {
                let _ = std::fs::remove_dir_all(&self.dir);
            }
        }
    }

    fn secret(value: &str) -> SecretString {
        SecretString::new(value.to_owned())
    }

    #[test]
    fn owner_key_status_and_full_verification_succeed() {
        let fixture = Fixture::new();
        let status = fixture
            .service
            .status(&fixture.context())
            .expect("status must succeed");
        assert!(status.file_exists);
        assert!(status.file_protected);
        assert!(status.armor_valid);
        assert_eq!(status.format_version, Some(1));
        assert!(status.anchor_exists);
        assert!(status.anchor_protected);
        assert_eq!(status.authentication, "not-run");

        let verified = fixture
            .service
            .verify(&fixture.context(), &secret(OWNER))
            .expect("verification must succeed");
        assert!(verified.file_validated);
        assert!(verified.passphrase_authenticated);
        assert!(verified.binding_verified);
        assert!(verified.database_access_verified);
        assert!(verified.catalog_verified);
        assert!(verified.vaults_verified);
        assert!(verified.anchor_verified);
        assert_eq!(verified.vault_count, 1);
    }

    #[test]
    fn wrong_passphrase_fails_without_partial_verification() {
        let fixture = Fixture::new();
        let error = fixture
            .service
            .verify(&fixture.context(), &secret("wrong-passphrase-16+"))
            .expect_err("wrong passphrase must fail");
        assert_eq!(error.category, KeyErrorCategory::Authentication);
    }

    #[test]
    fn passphrase_rewrap_preserves_database_access_and_is_not_rotation() {
        let fixture = Fixture::new();
        let before = fixture
            .service
            .verify(&fixture.context(), &secret(OWNER))
            .expect("initial verification");
        let receipt = fixture
            .service
            .change_passphrase(
                &fixture.context(),
                &secret(OWNER),
                &secret(OWNER_NEW),
                &secret(OWNER_NEW),
            )
            .expect("rewrap must succeed");
        assert_eq!(receipt.semantics, "passphrase-rewrap-not-key-rotation");
        assert_eq!(receipt.key_slot_id, before.key_slot_id);
        let error = fixture
            .service
            .verify(&fixture.context(), &secret(OWNER))
            .expect_err("old passphrase must no longer open the same file");
        assert_eq!(error.category, KeyErrorCategory::Authentication);
        let after = fixture
            .service
            .verify(&fixture.context(), &secret(OWNER_NEW))
            .expect("new passphrase must verify");
        assert_eq!(after.database_revision, before.database_revision);
        assert_eq!(after.key_slot_id, before.key_slot_id);
    }

    #[test]
    fn protected_copy_requires_overwrite_and_verifies_independently() {
        let fixture = Fixture::new();
        let destination = fixture.path("copied.key");
        let receipt = fixture
            .service
            .copy_protected_key(
                &fixture.context(),
                &secret(OWNER),
                &destination,
                &secret(COPY),
                &secret(COPY),
                false,
            )
            .expect("copy must succeed");
        assert_eq!(receipt.semantics, "protected-copy-same-database-authority");
        let mut copy_context = fixture.context();
        copy_context.key_file_override = Some(destination.clone());
        let verified = fixture
            .service
            .verify(&copy_context, &secret(COPY))
            .expect("copied key must verify");
        assert!(verified.binding_verified);
        let conflict = fixture
            .service
            .copy_protected_key(
                &fixture.context(),
                &secret(OWNER),
                &destination,
                &secret(COPY),
                &secret(COPY),
                false,
            )
            .expect_err("copy must not overwrite implicitly");
        assert_eq!(conflict.category, KeyErrorCategory::Conflict);

        // Overwrite is intentionally narrow: an arbitrary protected artifact is
        // not a valid target even when the caller explicitly requests overwrite.
        for artifact in ["trvaru.vault", "trvaru.key.database-anchor"] {
            let artifact_path = fixture.path(artifact);
            let before = std::fs::read(&artifact_path).expect("artifact bytes");
            let rejected = fixture
                .service
                .copy_protected_key(
                    &fixture.context(),
                    &secret(OWNER),
                    &artifact_path,
                    &secret(COPY),
                    &secret(COPY),
                    true,
                )
                .expect_err("non-key protected artifact must not be overwritten");
            assert_eq!(rejected.category, KeyErrorCategory::Validation);
            assert_eq!(
                std::fs::read(&artifact_path).expect("artifact bytes after"),
                before,
                "{artifact} must remain byte-identical"
            );
        }

        fixture
            .service
            .copy_protected_key(
                &fixture.context(),
                &secret(OWNER),
                &destination,
                &secret(COPY),
                &secret(COPY),
                true,
            )
            .expect("valid same-database owner key copy may be overwritten explicitly");
    }

    #[test]
    fn share_key_is_v2_and_carries_exact_snapshot_bootstrap() {
        let fixture = Fixture::new();
        let destination = fixture.path("share.key");
        let receipt = fixture
            .service
            .create_share_key(
                &fixture.context(),
                &secret(OWNER),
                &destination,
                &secret(SHARE),
                &secret(SHARE),
            )
            .expect("share-key creation must succeed");
        assert_eq!(receipt.format_version, 2);
        assert_eq!(
            receipt.semantics,
            "whole-database-share-key-one-time-bootstrap"
        );
        let bytes = std::fs::read(&destination).expect("share key");
        let parsed = crate::modules::database::keyfile::parse_key_file(&bytes)
            .expect("share armor must parse");
        assert_eq!(parsed.format_version, 2);
        let opened = crate::modules::database::keyfile::open_key_file_rich(
            &RustCryptoPrimitives::new(),
            &bytes,
            SHARE.as_bytes(),
        )
        .expect("share key must open");
        assert!(matches!(
            opened.payload_kind,
            crate::modules::database::keyfile::KeyFilePayloadKind::LocalShare {
                bootstrap: Some(_)
            }
        ));
    }

    #[test]
    fn recovery_reset_rotates_owner_slot_and_new_passphrase_unlocks() {
        let fixture = Fixture::new();
        let before = fixture
            .service
            .verify(&fixture.context(), &secret(OWNER))
            .expect("initial verification");
        let key_before = std::fs::read(fixture.path("trvaru.key")).expect("owner key before");
        // Advance the catalog through a real vault mutation before recovery.
        // The recovery slot is intentionally not rewrapped by catalog-only
        // revisions, so this exercises disaster recovery after revision 2.
        let credentials = Arc::new(CredentialService::new(
            Arc::new(RustCryptoPrimitives::new()),
            Arc::new(LocalProtectedFileSystem::new()),
            Arc::new(LocalDatabaseStoreFactory::new()),
            Arc::new(crate::core::types::time::SystemClock),
            Arc::new(crate::infrastructure::locking::LocalLocking::new()),
        ));
        credentials
            .unlock(&UnlockRequest {
                passphrase: secret(OWNER),
                profile_id: None,
                config_dir: Some(fixture.dir.join("config").to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .expect("owner unlock before vault rename");
        let vaults = crate::modules::vault::VaultService::new(credentials.clone());
        vaults
            .rename("Personal", "Personal Renamed")
            .expect("vault rename must advance database revision");
        credentials.lock().expect("lock after vault rename");
        let receipt = fixture
            .service
            .reset_passphrase_with_recovery(
                &fixture.context(),
                &fixture.path("trvaru.recovery"),
                &secret("recovery-passphrase-16+"),
                &secret("reset-8chr"),
                &secret("reset-8chr"),
            )
            .expect("recovery-authenticated reset must succeed");
        assert_eq!(
            receipt.semantics,
            "recovery-owner-key-rotation-not-database-root-rotation"
        );
        assert_ne!(receipt.key_slot_id, before.key_slot_id);
        assert_ne!(
            std::fs::read(fixture.path("trvaru.key")).expect("owner key after"),
            key_before
        );
        let old = fixture
            .service
            .verify(&fixture.context(), &secret(OWNER))
            .expect_err("old passphrase must fail after owner replacement");
        assert_eq!(old.category, KeyErrorCategory::Authentication);
        let after = fixture
            .service
            .verify(&fixture.context(), &secret("reset-8chr"))
            .expect("new passphrase must verify");
        assert_eq!(after.key_slot_id, receipt.key_slot_id);
        assert_eq!(after.database_revision, before.database_revision + 2);
    }

    #[test]
    fn recovery_reset_rejects_wrong_or_tampered_recovery_input_without_mutation() {
        for (passphrase, tamper) in [
            ("wrong-recovery-16+", false),
            ("recovery-passphrase-16+", true),
        ] {
            let fixture = Fixture::new();
            let revision = fixture
                .service
                .verify(&fixture.context(), &secret(OWNER))
                .expect("initial verification")
                .database_revision;
            let key_before = std::fs::read(fixture.path("trvaru.key")).expect("owner key before");
            let recovery_path = fixture.path("trvaru.recovery");
            let original_recovery = std::fs::read(&recovery_path).expect("recovery kit");
            if tamper {
                let mut damaged = original_recovery.clone();
                let index = damaged.len().saturating_sub(30);
                damaged[index] = if damaged[index] == b'A' { b'B' } else { b'A' };
                std::fs::write(&recovery_path, damaged).expect("write tampered recovery");
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    std::fs::set_permissions(
                        &recovery_path,
                        std::fs::Permissions::from_mode(0o600),
                    )
                    .expect("chmod recovery");
                }
            }
            let error = fixture
                .service
                .reset_passphrase_with_recovery(
                    &fixture.context(),
                    &recovery_path,
                    &secret(passphrase),
                    &secret("reset-8chr"),
                    &secret("reset-8chr"),
                )
                .expect_err("invalid recovery input must fail");
            assert_eq!(error.category, KeyErrorCategory::Authentication);
            assert_eq!(
                std::fs::read(fixture.path("trvaru.key")).expect("owner key after"),
                key_before
            );
            assert_eq!(
                fixture
                    .service
                    .verify(&fixture.context(), &secret(OWNER))
                    .expect("owner access must survive rejected reset")
                    .database_revision,
                revision
            );
            if tamper {
                std::fs::write(&recovery_path, original_recovery).expect("restore recovery");
            }
        }
    }

    #[test]
    fn recovery_reset_rejects_binding_mismatch_and_confirmation_mismatch() {
        let fixture = Fixture::new();
        let other = Fixture::new();
        let before = fixture
            .service
            .verify(&fixture.context(), &secret(OWNER))
            .expect("initial verification");
        let mismatched = fixture
            .service
            .reset_passphrase_with_recovery(
                &fixture.context(),
                &other.path("trvaru.recovery"),
                &secret("recovery-passphrase-16+"),
                &secret("reset-8chr"),
                &secret("reset-8chr"),
            )
            .expect_err("foreign recovery kit must fail binding validation");
        assert_eq!(mismatched.category, KeyErrorCategory::Binding);
        let confirmation = fixture
            .service
            .reset_passphrase_with_recovery(
                &fixture.context(),
                &fixture.path("trvaru.recovery"),
                &secret("recovery-passphrase-16+"),
                &secret("reset-8chr"),
                &secret("different-8"),
            )
            .expect_err("mismatched confirmation must fail validation");
        assert_eq!(confirmation.category, KeyErrorCategory::Validation);
        let after = fixture
            .service
            .verify(&fixture.context(), &secret(OWNER))
            .expect("rejected resets must not mutate owner access");
        assert_eq!(after.database_revision, before.database_revision);
        assert_eq!(after.key_slot_id, before.key_slot_id);
    }

    #[test]
    fn recovery_reset_observes_transition_lock_and_rejects_non_key_occupant() {
        let fixture = Fixture::new();
        let transition_lock_path = crate::shared::paths::ProtectedPathBuf::new(
            fixture.dir.join("trvaru.vault.transition.lock"),
        )
        .expect("transition lock path");
        let held = LocalLocking::new()
            .try_acquire(
                &transition_lock_path,
                b"{\"ownerPid\":1,\"purpose\":\"test\"}",
            )
            .expect("test lock acquisition");
        let conflict = fixture
            .service
            .reset_passphrase_with_recovery(
                &fixture.context(),
                &fixture.path("trvaru.recovery"),
                &secret("recovery-passphrase-16+"),
                &secret("reset-8chr"),
                &secret("reset-8chr"),
            )
            .expect_err("held transition lock must serialize reset");
        assert_eq!(conflict.category, KeyErrorCategory::Conflict);
        drop(held);

        let key_path = fixture.path("trvaru.key");
        let original_key = std::fs::read(&key_path).expect("owner key");
        std::fs::write(
            &key_path,
            std::fs::read(fixture.path("trvaru.vault")).expect("vault"),
        )
        .expect("replace key with non-key bytes");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600))
                .expect("chmod key");
        }
        let invalid = fixture
            .service
            .reset_passphrase_with_recovery(
                &fixture.context(),
                &fixture.path("trvaru.recovery"),
                &secret("recovery-passphrase-16+"),
                &secret("reset-8chr"),
                &secret("reset-8chr"),
            )
            .expect_err("non-key occupant must not be overwritten");
        assert_eq!(invalid.category, KeyErrorCategory::Validation);
        assert_ne!(
            std::fs::read(&key_path).expect("occupant unchanged"),
            original_key,
            "non-key occupant must remain untouched"
        );
    }

    #[test]
    fn malformed_or_tampered_key_file_fails_closed() {
        let fixture = Fixture::new();
        let bytes = std::fs::read(fixture.path("trvaru.key")).expect("key file");
        let mut tampered = bytes.clone();
        let position = tampered.len().saturating_sub(30);
        tampered[position] = if tampered[position] == b'A' {
            b'B'
        } else {
            b'A'
        };
        let tampered_path = fixture.path("tampered.key");
        std::fs::write(&tampered_path, tampered).expect("write tampered");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&tampered_path, std::fs::Permissions::from_mode(0o600))
                .expect("chmod tampered");
        }
        let mut context = fixture.context();
        context.key_file_override = Some(tampered_path);
        let error = fixture
            .service
            .verify(&context, &secret(OWNER))
            .expect_err("tampered key file must fail");
        assert!(matches!(
            error.category,
            KeyErrorCategory::Authentication | KeyErrorCategory::Unsafe
        ));
        assert!(bytes.len() > 100);
    }

    /// Builds a credential service. `config_dir` selects the profile
    /// registry, so two services with different registries/key files can
    /// act as two independently enrolled clients of one shared store.
    fn client(_config_dir: &std::path::Path) -> CredentialService {
        CredentialService::new(
            Arc::new(RustCryptoPrimitives::new()),
            Arc::new(LocalProtectedFileSystem::new()),
            Arc::new(LocalDatabaseStoreFactory::new()),
            Arc::new(crate::core::types::time::SystemClock),
            Arc::new(crate::infrastructure::locking::LocalLocking::new()),
        )
    }

    /// Brings a fixture-written file to the owner-only shape the protected
    /// reader requires on every platform: DACL hardening on Windows, mode
    /// 0600 on Unix (`fs::write` inherits the umask, usually 0644, which the
    /// reader rejects as exposed off Windows).
    fn harden_fixture_file_owner_only(path: &std::path::Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                .expect("chmod fixture file");
        }
        #[cfg(windows)]
        {
            crate::infrastructure::windows_acl::harden_owner_only(path)
                .expect("harden fixture file");
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = path;
        }
    }

    /// Unlocks `service` against registry/config under `config_dir` using
    /// the passphrase for the key file that registry profile references.
    fn unlock_client(service: &CredentialService, config_dir: &std::path::Path, passphrase: &str) {
        service
            .unlock(&UnlockRequest {
                passphrase: secret(passphrase),
                profile_id: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .unwrap_or_else(|error| panic!("client unlock must succeed: {error:?}"));
    }

    /// Enrolls a share-key client: creates the share key file, then a
    /// separate profile registry identical to the owner's except it points
    /// at the share key. Returns (`share_config_dir`, `share_key_path`). The
    /// share client has no local anchor until its first unlock heals one
    /// from the bootstrap snapshot.
    fn enroll_share_client(fixture: &Fixture) -> (std::path::PathBuf, String) {
        let share_key = fixture.path("share.key");
        fixture
            .service
            .create_share_key(
                &fixture.context(),
                &secret(OWNER),
                &share_key,
                &secret(SHARE),
                &secret(SHARE),
            )
            .expect("share-key creation must succeed");
        let owner_config = fixture.dir.join("config");
        let share_config = fixture.dir.join("config-share");
        std::fs::create_dir_all(&share_config).expect("share config dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&share_config);
        let owner_registry =
            std::fs::read_to_string(owner_config.join("profiles.json")).expect("owner registry");
        let owner_key_pattern = fixture.path("trvaru.key").replace('\\', "\\\\");
        let share_key_pattern = share_key.replace('\\', "\\\\");
        let share_registry = owner_registry.replace(&owner_key_pattern, &share_key_pattern);
        assert_ne!(
            share_registry, owner_registry,
            "registry must reference owner key"
        );
        let share_registry_path = share_config.join("profiles.json");
        std::fs::write(&share_registry_path, &share_registry).expect("write share registry");
        harden_fixture_file_owner_only(&share_registry_path);
        (share_config, share_key)
    }

    fn create_text_credential(
        service: &CredentialService,
        name: &str,
        value: &str,
    ) -> crate::modules::credential::service::CredentialMutationReceipt {
        use crate::modules::credential::domain::{
            CredentialFieldType, FieldValueInput, ValidationConstraints,
        };
        use crate::modules::credential::service::{CreateCredentialRequest, CustomFieldInput};
        service
            .create_credential(CreateCredentialRequest {
                vault_id: None,
                name: name.into(),
                description: None,
                folder: None,
                tags: vec![],
                expires_at: None,
                rotation_interval_days: None,
                custom_fields: vec![CustomFieldInput {
                    key: "value".into(),
                    label: "Value".into(),
                    description: None,
                    field_type: CredentialFieldType::Text,
                    required: true,
                    repeatable: false,
                    sensitive: Some(false),
                    validation: ValidationConstraints::default(),
                    value: Some(FieldValueInput::Text(value.to_owned())),
                }],
            })
            .expect("create credential must succeed")
    }

    fn credential_names(service: &CredentialService) -> Vec<String> {
        use crate::modules::credential::service::ListCredentialsRequest;
        let page = service
            .list_credentials(&ListCredentialsRequest {
                vault_id: None,
                query: None,
                case_sensitive: false,
                folder: None,
                unfiled: false,
                tags: vec![],
                tag_match: crate::modules::credential::domain::TagMatch::All,
                without_tags: false,
                include_descendants: false,
                include_removed: false,
                limit: 100,
                offset: 0,
                sort: crate::modules::credential::domain::CredentialSort::UpdatedAt,
                direction: crate::modules::credential::domain::SortDirection::Descending,
            })
            .expect("list credentials must succeed");
        page.items.iter().map(|item| item.name.clone()).collect()
    }

    /// M-06: two independently enrolled clients (owner key and a share key,
    /// each behind its own profile registry and local anchor) of one shared
    /// database must read each other's writes in both directions after a
    /// lock/unlock cycle. Exact-anchor adoption of a monotonically newer
    /// authenticated state is the sanctioned path; rollback still fails.
    #[test]
    fn independently_enrolled_clients_read_each_others_writes_both_directions() {
        let fixture = Fixture::new();
        let owner_config = fixture.dir.join("config");

        // Enroll a second client: share key file + its own config registry
        // pointing at the same data file, with no anchor of its own yet.
        let share_key = fixture.path("share.key");
        fixture
            .service
            .create_share_key(
                &fixture.context(),
                &secret(OWNER),
                &share_key,
                &secret(SHARE),
                &secret(SHARE),
            )
            .expect("share-key creation must succeed");
        let share_config = fixture.dir.join("config-share");
        std::fs::create_dir_all(&share_config).expect("share config dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&share_config);
        let owner_registry =
            std::fs::read_to_string(owner_config.join("profiles.json")).expect("owner registry");
        let owner_key_pattern = fixture.path("trvaru.key").replace('\\', "\\\\");
        let share_key_pattern = share_key.replace('\\', "\\\\");
        let share_registry = owner_registry.replace(&owner_key_pattern, &share_key_pattern);
        assert_ne!(
            share_registry, owner_registry,
            "registry must reference owner key"
        );
        // The registry is an owner-only protected file: write then harden
        // it the same way initialization hardens the owner registry, or the
        // protected reader rejects it as exposed.
        let share_registry_path = share_config.join("profiles.json");
        std::fs::write(&share_registry_path, &share_registry).expect("write share registry");
        harden_fixture_file_owner_only(&share_registry_path);

        // The share bootstrap snapshot was taken at share-key creation, so
        // B enrolls against that exact state before A writes newer state.
        let client_b = client(&share_config);
        unlock_client(&client_b, &share_config, SHARE);
        client_b.lock().expect("lock B enrollment");

        // Owner (client A) writes; B re-unlocks and must read A's write.
        let client_a = client(&owner_config);
        unlock_client(&client_a, &owner_config, OWNER);
        create_text_credential(&client_a, "written-by-a", "a-value");
        client_a.lock().expect("lock A");
        unlock_client(&client_b, &share_config, SHARE);
        let names = credential_names(&client_b);
        assert!(
            names.iter().any(|name| name == "written-by-a"),
            "B must read A's write after enrollment, got: {names:?}"
        );
        // B writes while unlocked; A must read it after re-unlock.
        create_text_credential(&client_b, "written-by-b", "b-value");
        client_b.lock().expect("lock B");

        unlock_client(&client_a, &owner_config, OWNER);
        let names = credential_names(&client_a);
        assert!(
            names.iter().any(|name| name == "written-by-a"),
            "A must still read its own write, got: {names:?}"
        );
        assert!(
            names.iter().any(|name| name == "written-by-b"),
            "A must read B's write after re-unlock, got: {names:?}"
        );
        // And the reverse direction again from a fresh B unlock.
        client_a.lock().expect("lock A second");
        unlock_client(&client_b, &share_config, SHARE);
        create_text_credential(&client_b, "written-by-b-2", "b-value-2");
        client_b.lock().expect("lock B second");

        unlock_client(&client_a, &owner_config, OWNER);
        let names = credential_names(&client_a);
        assert!(
            names.iter().any(|name| name == "written-by-b-2"),
            "A must read B's second write, got: {names:?}"
        );
        client_a.lock().expect("final lock A");

        unlock_client(&client_b, &share_config, SHARE);
        let names = credential_names(&client_b);
        assert!(
            names.iter().any(|name| name == "written-by-b-2"),
            "B must read its own second write, got: {names:?}"
        );
        client_b.lock().expect("final lock B");
    }

    /// Regression (shared-storage sync): enrollment must survive the owner
    /// committing writes AND creating a new vault between share issuance
    /// and the share client's first unlock (bootstrap heal accepts a
    /// monotonic successor, not only the exact issuance snapshot), and a
    /// synced client trailing a peer's vault creation must advance its
    /// anchor instead of failing authentication.
    #[test]
    fn independent_clients_survive_enrollment_after_writes_and_peer_vault_creation() {
        let fixture = Fixture::new();
        let owner_config = fixture.dir.join("config");

        let client_a = Arc::new(client(&owner_config));
        unlock_client(&client_a, &owner_config, OWNER);
        create_text_credential(&client_a, "a-first", "first-value");
        client_a.lock().expect("lock A first");

        // Issue the share key, then keep writing as the owner: a credential
        // write and a whole new vault land before B ever unlocks.
        let (share_config, _share_key) = enroll_share_client(&fixture);
        unlock_client(&client_a, &owner_config, OWNER);
        create_text_credential(&client_a, "a-after-share", "after-value");
        let vaults = crate::modules::vault::VaultService::new(client_a.clone());
        let second = vaults
            .create("Second", false, false)
            .expect("owner creates second vault");
        assert_eq!(second.vault_revision, Some(0));
        client_a.lock().expect("lock A second");

        // B's first unlock heals from a bootstrap snapshot that is now
        // behind observed state (newer write + larger vault set).
        let client_b = Arc::new(client(&share_config));
        unlock_client(&client_b, &share_config, SHARE);
        let names = credential_names(&client_b);
        assert!(
            names.iter().any(|name| name == "a-first"),
            "B must see pre-share writes, got: {names:?}"
        );
        assert!(
            names.iter().any(|name| name == "a-after-share"),
            "B must see post-share writes at enrollment, got: {names:?}"
        );
        client_b.lock().expect("lock B enrollment");

        // A creates a third vault; B (synced, trailing) must advance past
        // the vault-set change on its next unlock, then write back.
        unlock_client(&client_a, &owner_config, OWNER);
        vaults
            .create("Third", false, false)
            .expect("owner creates third vault");
        client_a.lock().expect("lock A third");

        unlock_client(&client_b, &share_config, SHARE);
        create_text_credential(&client_b, "written-by-b", "b-value");
        client_b.lock().expect("lock B write");

        unlock_client(&client_a, &owner_config, OWNER);
        let names = credential_names(&client_a);
        assert!(
            names.iter().any(|name| name == "written-by-b"),
            "A must read B's write after peer vault creations, got: {names:?}"
        );
        create_text_credential(&client_a, "a-third", "third-value");
        client_a.lock().expect("lock A final");

        unlock_client(&client_b, &share_config, SHARE);
        let names = credential_names(&client_b);
        assert!(
            names.iter().any(|name| name == "a-third"),
            "B must read A's latest write, got: {names:?}"
        );
        client_b.lock().expect("final lock B");
    }

    /// Both clients unlocked at once, interleaving mutations: each write
    /// re-reads the latest committed payload under the transition lock, so
    /// neither client's commit is lost; a duplicate-name race fails closed
    /// at the operation instead of overwriting the winner.
    #[test]
    fn interleaved_independent_client_mutations_never_lose_commits() {
        let fixture = Fixture::new();
        let owner_config = fixture.dir.join("config");
        let (share_config, _share_key) = enroll_share_client(&fixture);

        let client_a = Arc::new(client(&owner_config));
        let client_b = Arc::new(client(&share_config));
        unlock_client(&client_a, &owner_config, OWNER);
        unlock_client(&client_b, &share_config, SHARE);

        create_text_credential(&client_a, "race-a", "a-value");
        // B's session still holds the pre-A revision position; its write
        // must apply onto A's committed payload, not over it.
        create_text_credential(&client_b, "race-b", "b-value");
        create_text_credential(&client_a, "race-a-2", "a2-value");
        create_text_credential(&client_b, "race-b-2", "b2-value");

        // Duplicate-name race: A commits first; B's identical create must
        // fail closed without disturbing A's item.
        create_text_credential(&client_a, "dup-name", "winner-value");
        let duplicate = try_create_text_credential(&client_b, "dup-name", "loser-value");
        assert!(
            matches!(
                duplicate,
                Err(
                    crate::modules::credential::domain::CredentialError::DuplicateName
                        | crate::modules::credential::domain::CredentialError::Conflict
                )
            ),
            "duplicate race must fail closed, got success: {duplicate:?}"
        );

        for (label, service) in [("A", &client_a), ("B", &client_b)] {
            let names = credential_names(service);
            for expected in ["race-a", "race-b", "race-a-2", "race-b-2", "dup-name"] {
                assert!(
                    names.iter().any(|name| name == expected),
                    "client {label} must see {expected}, got: {names:?}"
                );
            }
        }
        client_a.lock().expect("lock A");
        client_b.lock().expect("lock B");

        // Fresh unlocks from both sides still converge on the same reads.
        unlock_client(&client_a, &owner_config, OWNER);
        let names = credential_names(&client_a);
        assert!(
            names.iter().any(|name| name == "race-b-2"),
            "A must see B's interleaved write after re-unlock, got: {names:?}"
        );
        client_a.lock().expect("lock A final");
        unlock_client(&client_b, &share_config, SHARE);
        let names = credential_names(&client_b);
        assert!(
            names.iter().any(|name| name == "race-a-2"),
            "B must see A's interleaved write after re-unlock, got: {names:?}"
        );
        client_b.lock().expect("lock B final");
    }

    /// A wrong passphrase is an authentication failure — immediately, from
    /// key-open — and must never be reported as (or retried into) a revision
    /// anchor mismatch, for either key kind.
    #[test]
    fn wrong_passphrase_is_authentication_not_anchor_mismatch() {
        use crate::modules::credential::domain::CredentialError;

        let fixture = Fixture::new();
        let owner_config = fixture.dir.join("config");
        let (share_config, _share_key) = enroll_share_client(&fixture);

        let client_b = client(&share_config);
        unlock_client(&client_b, &share_config, SHARE);
        client_b.lock().expect("lock B enrollment");

        let wrong_b = client_b
            .unlock(&UnlockRequest {
                passphrase: secret("share-WRONG-passphrase-16+"),
                profile_id: None,
                config_dir: Some(share_config.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .expect_err("wrong share passphrase must fail");
        assert!(
            matches!(wrong_b, CredentialError::Authentication),
            "wrong share passphrase must be Authentication, got: {wrong_b:?}"
        );

        let client_a = client(&owner_config);
        let wrong_a = client_a
            .unlock(&UnlockRequest {
                passphrase: secret("owner-WRONG-passphrase-16+"),
                profile_id: None,
                config_dir: Some(owner_config.to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .expect_err("wrong owner passphrase must fail");
        assert!(
            matches!(wrong_a, CredentialError::Authentication),
            "wrong owner passphrase must be Authentication, got: {wrong_a:?}"
        );
    }

    /// Rollback protection survives the sync changes: state restored to an
    /// older revision than this device's anchor proves is rejected as an
    /// anchor mismatch (never served, never silently adopted).
    #[test]
    fn rollback_below_anchor_fails_closed() {
        use crate::modules::credential::domain::CredentialError;

        let fixture = Fixture::new();
        let owner_config = fixture.dir.join("config");
        let (share_config, share_key) = enroll_share_client(&fixture);

        // B enrolls and syncs; snapshot the data file at this revision.
        let client_b = client(&share_config);
        unlock_client(&client_b, &share_config, SHARE);
        client_b.lock().expect("lock B enrollment");
        let data_file = fixture.path("trvaru.vault");
        let rolled_back_bytes = std::fs::read(&data_file).expect("read data file snapshot");

        // A advances the database; B syncs so its anchor proves the newer
        // revision.
        let client_a = client(&owner_config);
        unlock_client(&client_a, &owner_config, OWNER);
        create_text_credential(&client_a, "newer-than-rollback", "v");
        client_a.lock().expect("lock A write");
        unlock_client(&client_b, &share_config, SHARE);
        client_b.lock().expect("lock B sync");

        // Attack: restore the older container bytes under B's newer anchor.
        std::fs::write(&data_file, &rolled_back_bytes).expect("restore older container");

        // Prove through the same exact-anchor verification unlock performs:
        // derive the database root exactly as unlock does (open B's key,
        // verify the owner slot) and check the restored observed state
        // against B's anchor.
        let crypto = RustCryptoPrimitives::new();
        let key_bytes = std::fs::read(&share_key).expect("read share key");
        let opened = crate::modules::database::keyfile::open_key_file_rich(
            &crypto,
            &key_bytes,
            SHARE.as_bytes(),
        )
        .expect("share key opens");
        let fs = LocalProtectedFileSystem::new();
        let stores = LocalDatabaseStoreFactory::new();
        let mut store = stores.file_store(
            &fs,
            crate::shared::paths::ProtectedPathBuf::new(&data_file).expect("data path"),
        );
        let (database, vaults) = store
            .read_database_with_vaults(&opened.database_id)
            .expect("read restored database")
            .expect("restored database exists");
        let root = crate::modules::database::factory::verify_owner_slot(
            &crypto,
            &database,
            opened.portable_key.expose_secret(),
        )
        .expect("owner slot verifies against restored state");
        let mut database_root = [0u8; 32];
        database_root.copy_from_slice(root.expose_secret());
        let verdict =
            client_b.verify_anchor_for_state(&share_key, &database, &vaults, &database_root);
        assert!(
            matches!(verdict, Err(CredentialError::AnchorMismatch)),
            "rollback below anchor must be AnchorMismatch, got: {verdict:?}"
        );
    }

    /// A tampered local anchor is a revision-integrity failure, surfaced
    /// distinctly from authentication after the bounded snapshot budget —
    /// the passphrase is correct, so the error must say freshness failed.
    /// (Slow by design: unlock retries transient mixed snapshots for the
    /// full budget before reporting stable divergence.)
    #[test]
    fn tampered_anchor_is_anchor_mismatch_not_authentication() {
        use crate::modules::credential::domain::CredentialError;

        let fixture = Fixture::new();
        let (share_config, share_key) = enroll_share_client(&fixture);
        let client_b = client(&share_config);
        unlock_client(&client_b, &share_config, SHARE);
        client_b.lock().expect("lock B enrollment");

        // Flip one byte inside the anchor document; its HMAC no longer
        // verifies, so released anchor state is unproven.
        let anchor_path = format!("{share_key}.database-anchor");
        let mut anchor_bytes =
            std::str::from_utf8(&std::fs::read(&anchor_path).expect("read anchor"))
                .expect("anchor is utf8")
                .to_owned();
        let flip_at = anchor_bytes.len() / 2;
        let original = anchor_bytes.as_bytes()[flip_at] as char;
        let replacement = if original == 'A' { 'B' } else { 'A' };
        anchor_bytes.replace_range(flip_at..=flip_at, &replacement.to_string());
        std::fs::write(&anchor_path, &anchor_bytes).expect("write tampered anchor");

        let verdict = client_b.unlock(&UnlockRequest {
            passphrase: secret(SHARE),
            profile_id: None,
            config_dir: Some(share_config.to_string_lossy().into_owned()),
            vault_id: None,
            database_url: None,
            allow_insecure_transport: false,
        });
        assert!(
            matches!(verdict, Err(CredentialError::AnchorMismatch)),
            "tampered anchor must be AnchorMismatch, got: {verdict:?}"
        );
    }

    /// `try_create_text_credential` without the success expectation, for
    /// fail-closed duplicate races.
    fn try_create_text_credential(
        service: &CredentialService,
        name: &str,
        value: &str,
    ) -> Result<
        crate::modules::credential::service::CredentialMutationReceipt,
        crate::modules::credential::domain::CredentialError,
    > {
        use crate::modules::credential::domain::{
            CredentialFieldType, FieldValueInput, ValidationConstraints,
        };
        use crate::modules::credential::service::{CreateCredentialRequest, CustomFieldInput};
        service.create_credential(CreateCredentialRequest {
            vault_id: None,
            name: name.into(),
            description: None,
            folder: None,
            tags: vec![],
            expires_at: None,
            rotation_interval_days: None,
            custom_fields: vec![CustomFieldInput {
                key: "value".into(),
                label: "Value".into(),
                description: None,
                field_type: CredentialFieldType::Text,
                required: true,
                repeatable: false,
                sensitive: Some(false),
                validation: ValidationConstraints::default(),
                value: Some(FieldValueInput::Text(value.to_owned())),
            }],
        })
    }

    #[test]
    fn share_key_first_unlock_creates_anchor_and_consumes_bootstrap_once() {
        let fixture = Fixture::new();
        let destination = fixture.path("share-first-use.key");
        fixture
            .service
            .create_share_key(
                &fixture.context(),
                &secret(OWNER),
                &destination,
                &secret(SHARE),
                &secret(SHARE),
            )
            .expect("share-key creation must succeed");
        assert!(!std::path::Path::new(&format!("{destination}.database-anchor")).exists());

        // Repoint the disposable profile registry at the recipient's share key.
        let registry_path = fixture.dir.join("config").join("profiles.json");
        let registry = std::fs::read_to_string(&registry_path).expect("registry");
        let owner_path = fixture.path("trvaru.key");
        // The registry is JSON: on Windows the stored path carries escaped
        // backslashes, so match the escaped form there.
        let owner_pattern = owner_path.replace('\\', "\\\\");
        let destination_pattern = destination.replace('\\', "\\\\");
        let repointed = registry.replace(&owner_pattern, &destination_pattern);
        assert_ne!(repointed, registry, "registry must reference the owner key");
        std::fs::write(&registry_path, repointed).expect("repoint registry");

        let crypto = Arc::new(RustCryptoPrimitives::new());
        let fs = Arc::new(LocalProtectedFileSystem::new());
        let stores = Arc::new(LocalDatabaseStoreFactory::new());
        let clock = Arc::new(crate::core::types::time::SystemClock);
        let credentials = CredentialService::new(
            crypto,
            fs,
            stores,
            clock,
            Arc::new(crate::infrastructure::locking::LocalLocking::new()),
        );
        let unlock = || {
            credentials.unlock(&UnlockRequest {
                passphrase: secret(SHARE),
                profile_id: None,
                config_dir: Some(fixture.dir.join("config").to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
        };
        let transition_lock_path = crate::shared::paths::ProtectedPathBuf::new(
            fixture.dir.join("trvaru.vault.transition.lock"),
        )
        .expect("transition lock path");
        let transition_lock_metadata = format!(
            "{{\"ownerPid\":{},\"purpose\":\"test\"}}",
            std::process::id()
        );
        let held_transition_lock = LocalLocking::new()
            .try_acquire(&transition_lock_path, transition_lock_metadata.as_bytes())
            .expect("test transition lock acquisition");
        let locked_bootstrap =
            unlock().expect_err("share bootstrap must not bypass a held transition lock");
        assert!(matches!(
            locked_bootstrap,
            crate::modules::credential::domain::CredentialError::VaultContention
        ));
        drop(held_transition_lock);
        unlock().expect("first share-key unlock must bootstrap");
        assert!(std::path::Path::new(&format!("{destination}.database-anchor")).exists());
        let bytes = std::fs::read(&destination).expect("share key after use");
        let opened = crate::modules::database::keyfile::open_key_file_rich(
            &RustCryptoPrimitives::new(),
            &bytes,
            SHARE.as_bytes(),
        )
        .expect("share key must still open");
        assert!(matches!(
            opened.payload_kind,
            crate::modules::database::keyfile::KeyFilePayloadKind::LocalShare { bootstrap: None }
        ));
        credentials.lock().expect("lock");
        unlock().expect("second share-key unlock must use the created anchor");
    }

    #[test]
    fn file_store_database_and_vault_creation_mutations_observe_container_lock() {
        let fixture = Fixture::new();
        let fs = LocalProtectedFileSystem::new();
        let stores = LocalDatabaseStoreFactory::new();
        let data_file = fixture.path("trvaru.vault");
        let store_path = crate::shared::paths::ProtectedPathBuf::new(&data_file)
            .expect("database path must be protected");
        let mut store = stores.file_store(&fs, store_path);
        let inspection = store.inspect_contents().expect("inspect initialized store");
        let database = inspection
            .database_records
            .first()
            .expect("initialized database")
            .clone();
        let vault = inspection
            .vault_records
            .first()
            .expect("initialized vault")
            .clone();
        let mut next_database = database.clone();
        next_database.revision = database.revision + 1;
        let mut new_vault = vault.clone();
        new_vault.id = "vault_regression_additional".into();

        let lock_path = crate::shared::paths::ProtectedPathBuf::new(format!("{data_file}.lock"))
            .expect("lock path must be protected");
        let held_lock = LocalLocking::new()
            .try_acquire(&lock_path, b"{\"ownerPid\":1,\"purpose\":\"test\"}")
            .expect("test lock acquisition");
        let update_result = store.update_database(&next_database, database.revision);
        assert_eq!(
            update_result,
            Err(crate::modules::database::store::StoreError::Conflict),
            "database update must not bypass a held container mutation lock"
        );
        let create_result =
            store.create_vault_transactional(&next_database, database.revision, &new_vault);
        assert_eq!(
            create_result,
            Err(crate::modules::database::store::StoreError::Conflict),
            "vault creation must not bypass a held container mutation lock"
        );
        drop(held_lock);
        store
            .update_database(&next_database, database.revision)
            .expect("database update must proceed after the test lock is released");
    }

    #[test]
    fn key_operation_results_and_errors_do_not_expose_secret_canaries() {
        let fixture = Fixture::new();
        let status = fixture
            .service
            .status(&fixture.context())
            .expect("status succeeds without authentication");
        let wrong = fixture
            .service
            .verify(&fixture.context(), &secret("wrong-passphrase-canary-001"))
            .expect_err("wrong passphrase must fail");
        let combined = format!(
            "status={status:?}; error={wrong:?}; error-display={wrong}; verification-input-canary={}",
            "wrong-passphrase-canary-001"
        );
        assert!(!format!("{status:?}").contains(OWNER));
        assert!(!format!("{wrong:?}").contains("wrong-passphrase-canary-001"));
        assert!(combined.contains("verification-input-canary")); // test construction sanity only
    }
}
