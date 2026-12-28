//! End-to-end credential-engine tests over the concrete protected file store.
//! Test secrets are synthetic and all artifacts stay under
//! `target/trvaru-test-tmp/` and are removed at test end.

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::infrastructure::crypto::RustCryptoPrimitives;
    use crate::infrastructure::filesystem::LocalProtectedFileSystem;
    use crate::infrastructure::storage::{FileDatabaseStore, LocalDatabaseStoreFactory};
    use crate::modules::credential::domain::CredentialError;
    use crate::modules::credential::domain::{
        CredentialFieldType, CredentialSort, FieldValueInput, MaskedUpdate, SortDirection,
        TagMatch, ValidationConstraints,
    };
    use crate::modules::credential::history::{
        FieldChangeStatus, HistoryCompareRequest, HistoryEndpoint, HistoryListRequest,
        HistoryRestoreFieldsRequest, HistoryRestoreRequest, HistoryVersionRequest,
    };
    use crate::modules::credential::service::{
        AddFieldRequest, CreateCredentialRequest, CredentialReference, CredentialService,
        DuplicateCredentialRequest, FieldValueUpdate, ListCredentialsRequest,
        RemoveCredentialRequest, RemoveFieldRequest, RenameCredentialRequest, ReorderFieldsRequest,
        RevealFieldRequest, RevealedFieldValue, UnlockRequest, UpdateCredentialRequest,
        UpdateCustomFieldLabelRequest, UpdateFieldRequest,
    };
    use crate::modules::database::store::{DatabaseStorePort, DatabaseVaultRead};
    use crate::modules::onboarding::service::{
        InitializationRequest, NeverCancelled, OnboardingEngine, StorageSelection,
    };
    use crate::security::protection::{
        LockPort, PathOccupant, ProtectedFileSystemPort, ProtectionError,
    };
    use crate::security::secrets::SecretString;
    use crate::shared::paths::ProtectedPathBuf;

    fn test_dir() -> std::path::PathBuf {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = format!(
            "cred-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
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
        service: Arc<CredentialService>,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = test_dir();
            let crypto = Arc::new(RustCryptoPrimitives::new());
            let fs = Arc::new(LocalProtectedFileSystem::new());
            let stores = Arc::new(LocalDatabaseStoreFactory::new());
            let clock = Arc::new(crate::core::types::time::SystemClock);
            let locking = crate::infrastructure::locking::LocalLocking::new();
            let engine = OnboardingEngine {
                crypto: crypto.as_ref(),
                fs: fs.as_ref(),
                locking: &locking,
                stores: stores.as_ref(),
                clock: clock.as_ref(),
            };
            let request = InitializationRequest {
                profile_id: None,
                storage: StorageSelection::File {
                    data_file: dir.join("trvaru.vault").to_string_lossy().into_owned(),
                },
                key_file: dir.join("trvaru.key").to_string_lossy().into_owned(),
                recovery_file: dir.join("trvaru.recovery").to_string_lossy().into_owned(),
                vault_name: "Personal".into(),
                master_passphrase: SecretString::new("owner-passphrase-16+".to_string()),
                master_passphrase_confirmation: SecretString::new(
                    "owner-passphrase-16+".to_string(),
                ),
                recovery_passphrase: SecretString::new("recovery-passphrase-16+".to_string()),
                recovery_passphrase_confirmation: SecretString::new(
                    "recovery-passphrase-16+".to_string(),
                ),
                database_url: None,
                config_dir: Some(dir.join("config").to_string_lossy().into_owned()),
            };
            engine
                .onboarding_initialize(&request, &NeverCancelled, None)
                .expect("initialization must succeed");
            let service = Arc::new(CredentialService::new(
                crypto,
                fs,
                stores,
                clock,
                Arc::new(crate::infrastructure::locking::LocalLocking::new()),
            ));
            service
                .unlock(&UnlockRequest {
                    passphrase: SecretString::new("owner-passphrase-16+".to_string()),
                    profile_id: None,
                    config_dir: Some(dir.join("config").to_string_lossy().into_owned()),
                    vault_id: None,
                    database_url: None,
                    allow_insecure_transport: false,
                })
                .expect("unlock must succeed");
            Self { dir, service }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = self
                .dir
                .exists()
                .then(|| std::fs::remove_dir_all(&self.dir));
        }
    }

    /// Builds a fresh service instance over the fixture's initialized
    /// database and registry, unlocked with the owner passphrase. A second
    /// instance models a separately enrolled peer profile (or a newly
    /// registered owner profile) resolving the same config directory.
    fn relocked_service(fixture: &Fixture, profile_id: Option<&str>) -> Arc<CredentialService> {
        let service = Arc::new(CredentialService::new(
            Arc::new(RustCryptoPrimitives::new()),
            Arc::new(LocalProtectedFileSystem::new()),
            Arc::new(LocalDatabaseStoreFactory::new()),
            Arc::new(crate::core::types::time::SystemClock),
            Arc::new(crate::infrastructure::locking::LocalLocking::new()),
        ));
        let status = service
            .unlock(&UnlockRequest {
                passphrase: SecretString::new("owner-passphrase-16+".to_string()),
                profile_id: profile_id.map(str::to_owned),
                config_dir: Some(fixture.dir.join("config").to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .expect("fresh unlock must succeed");
        let _ = status;
        service
    }

    /// Registers an additional peer profile for the fixture database.
    /// Registration always stores no default vault, matching separately
    /// enrolled peers and freshly registered owner profiles.
    fn register_peer_profile(fixture: &Fixture, profile_id: &str) {
        let crypto = Arc::new(RustCryptoPrimitives::new());
        let fs = Arc::new(LocalProtectedFileSystem::new());
        let stores = Arc::new(LocalDatabaseStoreFactory::new());
        let clock = Arc::new(crate::core::types::time::SystemClock);
        let locking = Arc::new(crate::infrastructure::locking::LocalLocking::new());
        let onboarding = Arc::new(
            crate::modules::onboarding::application::OnboardingService::new(
                crypto.clone(),
                fs.clone(),
                locking.clone(),
                stores.clone(),
                clock.clone(),
            ),
        );
        let profiles = crate::modules::profile::ProfileService::new(
            crypto, fs, locking, stores, onboarding, clock,
        );
        profiles
            .register_existing(crate::modules::profile::RegisterProfileRequest {
                profile_id: profile_id.to_owned(),
                storage: crate::modules::profile::ProfileStorageInput::File {
                    data_file: fixture
                        .dir
                        .join("trvaru.vault")
                        .to_string_lossy()
                        .into_owned(),
                },
                key_file: fixture
                    .dir
                    .join("trvaru.key")
                    .to_string_lossy()
                    .into_owned(),
                passphrase: SecretString::new("owner-passphrase-16+".to_string()),
                database_url: None,
                config_dir: Some(fixture.dir.join("config").to_string_lossy().into_owned()),
                select: false,
            })
            .expect("peer profile registration must succeed");
    }

    fn login_create(name: &str, password: &str) -> CreateCredentialRequest {
        CreateCredentialRequest {
            vault_id: None,
            name: name.into(),
            description: Some("synthetic test login".into()),
            folder: None,
            tags: vec!["test".into()],
            expires_at: None,
            rotation_interval_days: None,
            custom_fields: vec![
                crate::modules::credential::service::CustomFieldInput {
                    key: "username".into(),
                    label: "Username".into(),
                    description: None,
                    field_type: CredentialFieldType::Text,
                    required: false,
                    repeatable: false,
                    sensitive: Some(false),
                    validation: ValidationConstraints::default(),
                    value: Some(FieldValueInput::Text("alice@example.test".into())),
                },
                crate::modules::credential::service::CustomFieldInput {
                    key: "password".into(),
                    label: "Password".into(),
                    description: None,
                    field_type: CredentialFieldType::Password,
                    required: true,
                    repeatable: false,
                    sensitive: Some(true),
                    validation: ValidationConstraints::default(),
                    value: Some(FieldValueInput::Secret(SecretString::new(
                        password.to_owned(),
                    ))),
                },
            ],
        }
    }

    fn generated_key_field(
        key: &str,
        label: &str,
        field_type: CredentialFieldType,
        required: bool,
        value: &str,
    ) -> crate::modules::credential::service::CustomFieldInput {
        crate::modules::credential::service::CustomFieldInput {
            key: key.into(),
            label: label.into(),
            description: None,
            field_type,
            required,
            repeatable: false,
            sensitive: None,
            validation: ValidationConstraints::default(),
            value: Some(FieldValueInput::Secret(SecretString::new(value.to_owned()))),
        }
    }

    /// Full path: empty keys are generated collision-checked by the service.
    /// A label that already satisfies the stable-key grammar becomes the key;
    /// any other label gets an opaque generated key. Two fields of the same
    /// type with the same label therefore coexist under distinct keys.
    #[test]
    fn create_generates_stable_keys_for_empty_key_fields() {
        let fixture = Fixture::new();
        let receipt = fixture
            .service
            .create_credential(CreateCredentialRequest {
                vault_id: None,
                name: "Generated keys".into(),
                description: None,
                folder: None,
                tags: vec![],
                expires_at: None,
                rotation_interval_days: None,
                custom_fields: vec![
                    generated_key_field(
                        "",
                        "password",
                        CredentialFieldType::Password,
                        true,
                        "synthetic-primary",
                    ),
                    generated_key_field(
                        "",
                        "password",
                        CredentialFieldType::Password,
                        false,
                        "synthetic-secondary",
                    ),
                    generated_key_field(
                        "",
                        "Recovery Phrase 2026",
                        CredentialFieldType::ApiKey,
                        false,
                        "synthetic-third",
                    ),
                ],
            })
            .expect("create with generated keys must succeed");
        let details = fixture
            .service
            .get_credential_details(
                None,
                &CredentialReference::Id(receipt.credential_id.clone()),
            )
            .expect("details read-back");
        assert_eq!(details.fields.len(), 3);
        let keys: Vec<&str> = details
            .fields
            .iter()
            .map(|field| field.key.as_str())
            .collect();
        assert_eq!(keys[0], "password", "grammar-valid label becomes the key");
        assert_ne!(keys[1], keys[0], "duplicate label must not reuse the key");
        assert!(
            keys[2].starts_with("field"),
            "non-grammar label gets an opaque generated key: {}",
            keys[2]
        );
        assert_eq!(
            keys.iter().collect::<std::collections::BTreeSet<_>>().len(),
            3,
            "all generated keys are unique"
        );
    }

    #[test]
    fn explicit_duplicate_keys_still_fail_closed() {
        let fixture = Fixture::new();
        let text_field = |label: &str| crate::modules::credential::service::CustomFieldInput {
            key: "same".into(),
            label: label.into(),
            description: None,
            field_type: CredentialFieldType::Text,
            required: false,
            repeatable: false,
            sensitive: Some(false),
            validation: ValidationConstraints::default(),
            value: None,
        };
        let duplicate = fixture.service.create_credential(CreateCredentialRequest {
            vault_id: None,
            name: "Duplicate keys".into(),
            description: None,
            folder: None,
            tags: vec![],
            expires_at: None,
            rotation_interval_days: None,
            custom_fields: vec![text_field("One"), text_field("Two")],
        });
        assert!(
            matches!(duplicate, Err(CredentialError::DuplicateFieldKey)),
            "explicit duplicate keys must be rejected"
        );
    }

    #[test]
    fn add_field_generates_key_against_existing_fields() {
        let fixture = Fixture::new();
        let receipt = fixture
            .service
            .create_credential(CreateCredentialRequest {
                vault_id: None,
                name: "Add generation".into(),
                description: None,
                folder: None,
                tags: vec![],
                expires_at: None,
                rotation_interval_days: None,
                custom_fields: vec![generated_key_field(
                    "password",
                    "Password",
                    CredentialFieldType::Password,
                    true,
                    "synthetic-primary",
                )],
            })
            .expect("seed credential must be created");
        // add_field with an empty key generates against existing field keys.
        let added = fixture
            .service
            .add_field(AddFieldRequest {
                vault_id: None,
                reference: CredentialReference::Id(receipt.credential_id.clone()),
                expected_revision: receipt.credential_revision,
                field: generated_key_field(
                    "",
                    "password",
                    CredentialFieldType::Password,
                    false,
                    "synthetic-added",
                ),
            })
            .expect("add with generated key must succeed");
        let details = fixture
            .service
            .get_credential_details(None, &CredentialReference::Id(receipt.credential_id))
            .expect("details read-back after add");
        assert_eq!(details.fields.len(), 2);
        assert_eq!(details.revision, added.credential_revision);
        let all_keys: std::collections::BTreeSet<&str> = details
            .fields
            .iter()
            .map(|field| field.key.as_str())
            .collect();
        assert_eq!(all_keys.len(), 2, "generated add key must not collide");
        assert!(all_keys.contains("password"));
    }

    fn independently_unlocked_service(dir: &std::path::Path) -> Arc<CredentialService> {
        let service = Arc::new(CredentialService::new(
            Arc::new(RustCryptoPrimitives::new()),
            Arc::new(LocalProtectedFileSystem::new()),
            Arc::new(LocalDatabaseStoreFactory::new()),
            Arc::new(crate::core::types::time::SystemClock),
            Arc::new(crate::infrastructure::locking::LocalLocking::new()),
        ));
        service
            .unlock(&UnlockRequest {
                passphrase: SecretString::new("owner-passphrase-16+".to_owned()),
                profile_id: None,
                config_dir: Some(dir.join("config").to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .expect("independent unlock");
        service
    }

    #[test]
    fn concurrent_file_store_vault_creation_never_reports_a_lost_success() {
        let fixture = Fixture::new();
        let second_service = independently_unlocked_service(&fixture.dir);
        let first_vaults = crate::modules::vault::VaultService::new(fixture.service.clone());
        let second_vaults = crate::modules::vault::VaultService::new(second_service);
        let (first, second) = std::thread::scope(|scope| {
            let first = scope.spawn(|| first_vaults.create("Concurrent Alpha", false, false));
            let second = scope.spawn(|| second_vaults.create("Concurrent Beta", false, false));
            (
                first.join().expect("first creation thread"),
                second.join().expect("second creation thread"),
            )
        });
        assert!(
            first.is_ok() || second.is_ok(),
            "at least one serialized creation must succeed"
        );
        let successful_names = [
            ("Concurrent Alpha", first.is_ok()),
            ("Concurrent Beta", second.is_ok()),
        ]
        .into_iter()
        .filter_map(|(name, succeeded)| succeeded.then_some(name))
        .collect::<Vec<_>>();
        let final_names = first_vaults
            .list()
            .expect("list final vaults")
            .into_iter()
            .map(|vault| vault.name)
            .collect::<Vec<_>>();
        for name in successful_names {
            assert!(
                final_names.iter().any(|final_name| final_name == name),
                "successful creation of {name} must survive in the final catalog: {final_names:?}"
            );
        }
    }

    #[test]
    fn payload_mutations_observe_revision_transition_lock() {
        let fixture = Fixture::new();
        let lock_path = crate::shared::paths::ProtectedPathBuf::new(
            fixture.dir.join("trvaru.vault.transition.lock"),
        )
        .expect("transition lock path");
        let held_lock = crate::infrastructure::locking::LocalLocking::new()
            .try_acquire(&lock_path, b"{\"ownerPid\":1,\"purpose\":\"test\"}")
            .expect("test transition lock acquisition");
        let conflict = fixture
            .service
            .mutate(None, |payload, _timestamp, _crypto| {
                payload
                    .items
                    .push(payload.items.first().cloned().expect("seed item"));
                Ok(())
            })
            .expect_err("mutation must not bypass a held transition lock");
        // A held transition lock is vault-level contention, not a revision
        // conflict on the addressed credential.
        assert!(matches!(conflict, CredentialError::VaultContention));
        drop(held_lock);
        fixture
            .service
            .create_credential(login_create("locked-transition", "synthetic-password"))
            .expect("mutation succeeds after the test transition lock is released");
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn file_store_credential_crud_reveal_and_revision_guards() {
        let fixture = Fixture::new();
        assert!(!fixture.service.status().expect("status").locked);

        let created = fixture
            .service
            .create_credential(login_create("example-login", "synthetic-password"))
            .expect("create credential");
        assert_eq!(created.credential_revision, 0);
        assert!(created.vault_revision > 0);

        let reference = CredentialReference::Id(created.credential_id.clone());
        let details = fixture
            .service
            .get_credential_details(None, &reference)
            .expect("details");
        assert_eq!(details.name, "example-login");
        assert_eq!(details.template_id.as_str(), "custom");
        assert!(details.fields.iter().all(|field| !matches!(field.value_state, crate::modules::credential::domain::FieldValueState::Present { redacted: false, .. } if field.sensitive)));
        let debug = format!("{details:?}");
        assert!(!debug.contains("synthetic-password"));

        let duplicate = fixture
            .service
            .create_credential(login_create("example-login", "other"));
        assert!(matches!(duplicate, Err(CredentialError::DuplicateName)));

        let list = |query: &str, case_sensitive: bool| ListCredentialsRequest {
            vault_id: None,
            case_sensitive,
            query: Some(query.into()),

            tags: vec!["test".into()],
            tag_match: TagMatch::All,
            without_tags: false,
            folder: None,
            unfiled: false,
            include_descendants: false,
            include_removed: false,
            sort: CredentialSort::Name,
            direction: SortDirection::Ascending,
            offset: 0,
            limit: 10,
        };
        // The query is folded too, so an upper-case pattern still matches in
        // the default case-insensitive mode.
        let page = fixture
            .service
            .list_credentials(&list("EXAMPLE", false))
            .expect("list");
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].name, "example-login");
        let exact_upper = fixture
            .service
            .list_credentials(&list("EXAMPLE", true))
            .expect("list");
        assert_eq!(exact_upper.total, 0);
        let exact_lower = fixture
            .service
            .list_credentials(&list("example", true))
            .expect("list");
        assert_eq!(exact_lower.total, 1);
        // Glob patterns match the same records as their substring prefix.
        let glob = fixture
            .service
            .list_credentials(&list("EXAMPLE-*", false))
            .expect("glob list");
        assert_eq!(glob.total, 1);
        assert_eq!(glob.items[0].name, "example-login");
        let glob_case_sensitive = fixture
            .service
            .list_credentials(&list("EXAMPLE-*", true))
            .expect("glob list");
        assert_eq!(glob_case_sensitive.total, 0);
        let single_character = fixture
            .service
            .list_credentials(&list("example-?????", true))
            .expect("question-mark glob");
        assert_eq!(single_character.total, 1);
        let too_short = fixture
            .service
            .list_credentials(&list("example-?", true))
            .expect("question-mark glob");
        assert_eq!(too_short.total, 0);

        // Accented names fold on both sides: every typed case of the query
        // matches "Éclair QA" in case-insensitive mode (previously the
        // lowercase query "écl" missed because ASCII folding left É
        // uppercase in the stored name), while case-sensitive mode stays
        // exact.
        fixture
            .service
            .create_credential(login_create("Éclair QA", "synthetic-password"))
            .expect("create accented credential");
        for query in ["écl", "ÉCL", "Écl", "éCLAIR", "Éclair QA"] {
            let page = fixture
                .service
                .list_credentials(&list(query, false))
                .expect("accented list");
            assert_eq!(
                page.total, 1,
                "query {query:?} must match Éclair QA case-insensitively"
            );
            assert_eq!(page.items[0].name, "Éclair QA");
        }
        let exact_accent = fixture
            .service
            .list_credentials(&list("écl", true))
            .expect("accented exact list");
        assert_eq!(exact_accent.total, 0);
        let exact_accent_upper = fixture
            .service
            .list_credentials(&list("Écl", true))
            .expect("accented exact list");
        assert_eq!(exact_accent_upper.total, 1);

        let denied = fixture.service.reveal_field(&RevealFieldRequest {
            vault_id: None,
            reference: reference.clone(),
            field_key: "password".into(),
            confirmed: false,
        });
        assert!(matches!(denied, Err(CredentialError::ConfirmationRequired)));
        let revealed = fixture
            .service
            .reveal_field(&RevealFieldRequest {
                vault_id: None,
                reference: reference.clone(),
                field_key: "password".into(),
                confirmed: true,
            })
            .expect("confirmed reveal");
        match revealed {
            RevealedFieldValue::Secret(secret) => {
                assert_eq!(secret.expose_secret(), "synthetic-password");
            }
            _ => panic!("password must reveal as a secret scalar"),
        }

        let stale = fixture.service.update_credential(UpdateCredentialRequest {
            vault_id: None,
            reference: reference.clone(),
            expected_revision: 99,
            name: MaskedUpdate::Keep,
            description: MaskedUpdate::Keep,
            tags: MaskedUpdate::Keep,
            expires_at: MaskedUpdate::Keep,
            rotation_interval_days: MaskedUpdate::Keep,
            field_updates: vec![],
        });
        assert!(matches!(stale, Err(CredentialError::Conflict)));

        let updated = fixture
            .service
            .update_credential(UpdateCredentialRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 0,
                name: MaskedUpdate::Keep,
                description: MaskedUpdate::Clear,
                tags: MaskedUpdate::Keep,
                expires_at: MaskedUpdate::Keep,
                rotation_interval_days: MaskedUpdate::Keep,
                field_updates: vec![FieldValueUpdate {
                    key: "password".into(),
                    value: MaskedUpdate::Replace(FieldValueInput::Secret(SecretString::new(
                        "replacement-password".to_owned(),
                    ))),
                }],
            })
            .expect("masked replace update");
        assert_eq!(updated.credential_revision, 1);
        let revealed = fixture
            .service
            .reveal_field(&RevealFieldRequest {
                vault_id: None,
                reference: reference.clone(),
                field_key: "password".into(),
                confirmed: true,
            })
            .expect("replacement reveal");
        match revealed {
            RevealedFieldValue::Secret(secret) => {
                assert_eq!(secret.expose_secret(), "replacement-password");
            }
            _ => panic!("password must remain a secret scalar"),
        }

        let renamed = fixture
            .service
            .rename_credential(RenameCredentialRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 1,
                new_name: "renamed-login".into(),
            })
            .expect("rename");
        assert_eq!(renamed.credential_revision, 2);

        let unauthorized_duplicate =
            fixture
                .service
                .duplicate_credential(&DuplicateCredentialRequest {
                    vault_id: None,
                    reference: reference.clone(),
                    new_name: "copied-login".into(),
                    explicitly_authorized: false,
                });
        assert!(matches!(
            unauthorized_duplicate,
            Err(CredentialError::AuthorizationDenied)
        ));
        let copy = fixture
            .service
            .duplicate_credential(&DuplicateCredentialRequest {
                vault_id: None,
                reference: reference.clone(),
                new_name: "copied-login".into(),
                explicitly_authorized: true,
            })
            .expect("authorized duplicate");
        assert_ne!(copy.credential_id, created.credential_id);

        let remove_without_confirmation =
            fixture.service.remove_credential(&RemoveCredentialRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 2,
                confirmation_name: "wrong-name".into(),
            });
        assert!(matches!(
            remove_without_confirmation,
            Err(CredentialError::ConfirmationRequired)
        ));
        let removed = fixture
            .service
            .remove_credential(&RemoveCredentialRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 2,
                confirmation_name: "renamed-login".into(),
            })
            .expect("confirmed remove");
        assert_eq!(removed.credential_revision, 3);
        assert!(matches!(
            fixture.service.get_credential_metadata(None, &reference),
            Err(CredentialError::NotFound)
        ));

        fixture.service.lock().expect("lock");
        assert!(fixture.service.status().expect("locked status").locked);
        assert!(matches!(
            fixture.service.list_credentials(&ListCredentialsRequest {
                vault_id: None,
                case_sensitive: false,
                query: None,
                tags: vec![],
                tag_match: TagMatch::All,
                without_tags: false,
                folder: None,
                unfiled: false,
                include_descendants: false,
                include_removed: false,
                sort: CredentialSort::Name,
                direction: SortDirection::Ascending,
                offset: 0,
                limit: 10,
            }),
            Err(CredentialError::Locked)
        ));
    }

    #[test]
    fn collection_field_types_and_custom_fields_round_trip_redacted() {
        let fixture = Fixture::new();
        let created = fixture
            .service
            .create_credential(CreateCredentialRequest {
                vault_id: None,
                name: "application-env".into(),
                description: None,
                folder: None,
                tags: vec![],
                expires_at: None,
                rotation_interval_days: None,
                custom_fields: vec![crate::modules::credential::service::CustomFieldInput {
                    key: "variables".into(),
                    label: "Variables".into(),
                    description: None,
                    field_type: CredentialFieldType::EnvironmentMap,
                    required: true,
                    repeatable: false,
                    sensitive: Some(true),
                    validation: ValidationConstraints::default(),
                    value: Some(FieldValueInput::EnvironmentMap(vec![
                        crate::modules::credential::domain::EnvironmentMapEntryInput {
                            key: "APP_TOKEN".into(),
                            value: crate::modules::credential::domain::EnvironmentMapValueInput::Secret(
                                SecretString::new("synthetic-token".to_owned()),
                            ),
                        },
                    ])),
                }, crate::modules::credential::service::CustomFieldInput {
                    key: "notes".into(),
                    label: "Notes".into(),
                    description: None,
                    field_type: CredentialFieldType::MultilineText,
                    required: false,
                    repeatable: false,
                    sensitive: Some(false),
                    validation: ValidationConstraints::default(),
                    value: Some(FieldValueInput::Text("line one\nline two".into())),
                }],
            })
            .expect("create env credential");
        let reference = CredentialReference::Id(created.credential_id);
        let details = fixture
            .service
            .get_credential_details(None, &reference)
            .expect("details");
        assert!(
            details
                .fields
                .iter()
                .any(|field| field.key.as_str() == "notes")
        );
        let revealed = fixture
            .service
            .reveal_field(&RevealFieldRequest {
                vault_id: None,
                reference,
                field_key: "variables".into(),
                confirmed: true,
            })
            .expect("reveal environment map");
        match revealed {
            RevealedFieldValue::EnvironmentMap(entries) => {
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].key, "APP_TOKEN");
            }
            _ => panic!("environment map must retain its typed shape"),
        }
    }
    #[test]
    #[allow(clippy::too_many_lines)]
    fn field_lifecycle_reorder_cross_vault_and_corruption_fail_closed() {
        let fixture = Fixture::new();
        let created = fixture
            .service
            .create_credential(CreateCredentialRequest {
                vault_id: None,
                name: "field-lifecycle".into(),
                description: None,
                folder: None,
                tags: vec![],
                expires_at: None,
                rotation_interval_days: None,
                custom_fields: vec![crate::modules::credential::service::CustomFieldInput {
                    key: "value".into(),
                    label: "Value".into(),
                    description: None,
                    field_type: CredentialFieldType::Secret,
                    required: true,
                    repeatable: false,
                    sensitive: Some(true),
                    validation: ValidationConstraints::default(),
                    value: Some(FieldValueInput::Secret(SecretString::new(
                        "synthetic-secret".to_owned(),
                    ))),
                }],
            })
            .expect("create");
        let reference = CredentialReference::Id(created.credential_id.clone());

        let added = fixture
            .service
            .add_field(AddFieldRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 0,
                field: crate::modules::credential::service::CustomFieldInput {
                    key: "api_token".into(),
                    label: "API token".into(),
                    description: None,
                    field_type: CredentialFieldType::ApiKey,
                    required: false,
                    repeatable: false,
                    sensitive: None,
                    validation: ValidationConstraints::default(),
                    value: Some(FieldValueInput::Secret(SecretString::new(
                        "synthetic-api-token".to_owned(),
                    ))),
                },
            })
            .expect("add custom field");
        assert_eq!(added.credential_revision, 1);
        let before_relabel = fixture
            .service
            .get_credential_details(None, &reference)
            .expect("details before relabel");
        let original_field_id = before_relabel
            .fields
            .iter()
            .find(|field| field.key.as_str() == "api_token")
            .expect("custom field before relabel")
            .id
            .clone();

        let relabeled = fixture
            .service
            .update_custom_field_label(&UpdateCustomFieldLabelRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 1,
                field_key: "api_token".into(),
                new_label: "Secondary API token".into(),
            })
            .expect("relabel custom field");
        assert_eq!(relabeled.credential_revision, 2);
        let relabeled_details = fixture
            .service
            .get_credential_details(None, &reference)
            .expect("details after relabel");
        let relabeled_field = relabeled_details
            .fields
            .iter()
            .find(|field| field.key.as_str() == "api_token")
            .expect("custom field after relabel");
        assert_eq!(relabeled_field.id, original_field_id);
        assert_eq!(relabeled_field.label, "Secondary API token");
        // The primary inline field is relabelable like any other custom
        // field; the revision moves to 3.
        let relabeled_primary = fixture
            .service
            .update_custom_field_label(&UpdateCustomFieldLabelRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 2,
                field_key: "value".into(),
                new_label: "Primary value".into(),
            })
            .expect("relabel primary inline field");
        assert_eq!(relabeled_primary.credential_revision, 3);

        let cleared = fixture
            .service
            .update_field(UpdateFieldRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 3,
                field_key: "api_token".into(),
                value: MaskedUpdate::Clear,
            })
            .expect("clear optional custom field");
        assert_eq!(cleared.credential_revision, 4);
        let details = fixture
            .service
            .get_credential_details(None, &reference)
            .expect("details after clear");
        let field = details
            .fields
            .iter()
            .find(|field| field.key.as_str() == "api_token")
            .expect("field remains after clear");
        assert_eq!(
            field.value_state,
            crate::modules::credential::domain::FieldValueState::Empty
        );
        let empty_reveal = fixture
            .service
            .reveal_field(&RevealFieldRequest {
                vault_id: None,
                reference: reference.clone(),
                field_key: "api_token".into(),
                confirmed: true,
            })
            .expect("explicit empty state remains revealable as empty");
        assert!(matches!(empty_reveal, RevealedFieldValue::Empty));

        let removed = fixture
            .service
            .remove_field(&RemoveFieldRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 4,
                field_key: "api_token".into(),
                confirmed: true,
            })
            .expect("remove custom field");
        assert_eq!(removed.credential_revision, 5);
        let details = fixture
            .service
            .get_credential_details(None, &reference)
            .expect("details after remove");
        assert!(
            !details
                .fields
                .iter()
                .any(|field| field.key.as_str() == "api_token")
        );

        let added_notes = fixture
            .service
            .add_field(AddFieldRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 5,
                field: crate::modules::credential::service::CustomFieldInput {
                    key: "notes".into(),
                    label: "Notes".into(),
                    description: None,
                    field_type: CredentialFieldType::MultilineText,
                    required: false,
                    repeatable: false,
                    sensitive: Some(false),
                    validation: ValidationConstraints::default(),
                    value: Some(FieldValueInput::Text("synthetic note".to_owned())),
                },
            })
            .expect("add notes field");
        assert_eq!(added_notes.credential_revision, 6);

        let reordered = fixture
            .service
            .reorder_fields(&ReorderFieldsRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 6,
                ordered_keys: vec!["notes".into(), "value".into()],
            })
            .expect("reorder active fields");
        assert_eq!(reordered.credential_revision, 7);
        let details = fixture
            .service
            .get_credential_details(None, &reference)
            .expect("details after reorder");
        let keys = details
            .fields
            .iter()
            .map(|field| field.key.as_str().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(keys, vec!["notes", "value"]);

        let foreign_vault = "vault_00000000-0000-4000-8000-000000000000";
        assert!(matches!(
            fixture
                .service
                .get_credential_details(Some(foreign_vault), &reference),
            Err(CredentialError::CrossVault)
        ));
        let mut invalid_create = login_create("invalid-expiration", "synthetic-password");
        invalid_create.expires_at = Some("not-a-timestamp".into());
        assert!(matches!(
            fixture.service.create_credential(invalid_create),
            Err(CredentialError::Validation(_))
        ));

        // Corrupt the protected container after unlocking. Every subsequent
        // operation must fail closed; no error may carry plaintext and no
        // partial credential projection may be returned.
        let data_file = fixture.dir.join("trvaru.vault");
        let mut bytes = std::fs::read(&data_file).expect("read container");
        let midpoint = bytes.len() / 2;
        bytes[midpoint] ^= 0x01;
        std::fs::write(&data_file, bytes).expect("write corrupted container");
        assert!(
            fixture
                .service
                .get_credential_details(None, &reference)
                .is_err()
        );
    }

    #[test]
    fn create_rejects_active_field_count_bound_before_write() {
        let fixture = Fixture::new();
        let custom_fields = (0..101)
            .map(
                |index| crate::modules::credential::service::CustomFieldInput {
                    key: format!("field_{index}"),
                    label: format!("Field {index}"),
                    description: None,
                    field_type: CredentialFieldType::Text,
                    required: false,
                    repeatable: false,
                    sensitive: Some(false),
                    validation: ValidationConstraints::default(),
                    value: None,
                },
            )
            .collect::<Vec<_>>();
        let result = fixture.service.create_credential(CreateCredentialRequest {
            vault_id: None,
            name: "too-many-fields".into(),
            description: None,
            folder: None,
            tags: vec![],
            expires_at: None,
            rotation_interval_days: None,
            custom_fields,
        });
        assert!(matches!(result, Err(CredentialError::Validation(_))));
        let page = fixture
            .service
            .list_credentials(&ListCredentialsRequest {
                vault_id: None,
                case_sensitive: false,
                query: None,
                tags: vec![],
                tag_match: TagMatch::All,
                without_tags: false,
                folder: None,
                unfiled: false,
                include_descendants: false,
                include_removed: false,
                sort: CredentialSort::Name,
                direction: SortDirection::Ascending,
                offset: 0,
                limit: 10,
            })
            .expect("list after rejected create");
        assert_eq!(page.total, 0);
    }

    struct RecordingClipboard {
        copied: std::sync::Mutex<Option<SecretString>>,
    }

    impl crate::modules::credential::clipboard::ClipboardPort for RecordingClipboard {
        fn copy_text(
            &self,
            text: &SecretString,
            clear_after_seconds: Option<u64>,
        ) -> Result<(), CredentialError> {
            let _ = clear_after_seconds;
            *self.copied.lock().expect("clipboard lock") = Some(text.clone_secret());
            Ok(())
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn draft_validation_copy_and_structured_paths() {
        let fixture = Fixture::new();

        // Draft validation aggregates sanitized findings over inline fields.
        let invalid_draft = fixture.service.validate_draft(
            crate::modules::credential::service::CredentialDraftRequest {
                name: Some("  ".into()),
                custom_fields: vec![
                    crate::modules::credential::service::CustomFieldInput {
                        key: "username".into(),
                        label: "Username".into(),
                        description: None,
                        field_type: CredentialFieldType::Text,
                        required: false,
                        repeatable: false,
                        sensitive: Some(false),
                        validation: ValidationConstraints::default(),
                        value: Some(FieldValueInput::Text("alice@example.test".into())),
                    },
                    crate::modules::credential::service::CustomFieldInput {
                        key: "username".into(),
                        label: "Username again".into(),
                        description: None,
                        field_type: CredentialFieldType::Text,
                        required: false,
                        repeatable: false,
                        sensitive: Some(false),
                        validation: ValidationConstraints::default(),
                        value: Some(FieldValueInput::Text("bob@example.test".into())),
                    },
                    crate::modules::credential::service::CustomFieldInput {
                        key: "password".into(),
                        label: "Password".into(),
                        description: None,
                        field_type: CredentialFieldType::Password,
                        required: true,
                        repeatable: false,
                        sensitive: Some(true),
                        validation: ValidationConstraints::default(),
                        value: None,
                    },
                ],
            },
        );
        assert!(!invalid_draft.valid);
        assert!(
            invalid_draft
                .issues
                .iter()
                .any(|issue| issue.code == "INVALID_NAME")
        );
        assert!(
            invalid_draft
                .issues
                .iter()
                .any(|issue| issue.code == "DUPLICATE_FIELD_KEY")
        );
        assert!(
            invalid_draft
                .issues
                .iter()
                .any(|issue| issue.code == "REQUIRED_FIELD_MISSING")
        );
        let debug = format!("{invalid_draft:?}");
        assert!(!debug.contains("alice@example.test"));

        let valid_draft = fixture.service.validate_draft(
            crate::modules::credential::service::CredentialDraftRequest {
                name: Some("draft-login".into()),
                custom_fields: vec![
                    crate::modules::credential::service::CustomFieldInput {
                        key: "username".into(),
                        label: "Username".into(),
                        description: None,
                        field_type: CredentialFieldType::Text,
                        required: false,
                        repeatable: false,
                        sensitive: Some(false),
                        validation: ValidationConstraints::default(),
                        value: Some(FieldValueInput::Text("alice@example.test".into())),
                    },
                    crate::modules::credential::service::CustomFieldInput {
                        key: "password".into(),
                        label: "Password".into(),
                        description: None,
                        field_type: CredentialFieldType::Password,
                        required: true,
                        repeatable: false,
                        sensitive: Some(true),
                        validation: ValidationConstraints::default(),
                        value: Some(FieldValueInput::Secret(SecretString::new(
                            "synthetic-password".to_owned(),
                        ))),
                    },
                ],
            },
        );
        assert!(valid_draft.valid);
        let empty_draft = fixture.service.validate_draft(
            crate::modules::credential::service::CredentialDraftRequest {
                name: Some("empty-draft".into()),
                custom_fields: vec![],
            },
        );
        assert!(!empty_draft.valid);
        assert!(
            empty_draft
                .issues
                .iter()
                .any(|issue| issue.code == "REQUIRED_FIELD_MISSING")
        );
        // Vault selector metadata is secret-free and reflects the profile vault.
        let vaults = fixture.service.list_vaults().expect("list vaults");
        assert_eq!(vaults.len(), 1);
        assert!(vaults[0].id.starts_with("vault_"));

        // Duplicate-name reporting backs the pre-create duplicate check.
        assert_eq!(
            fixture
                .service
                .duplicate_name_report(None, "dup-check")
                .expect("empty report"),
            []
        );
        let created = fixture
            .service
            .create_credential(login_create("dup-check", "synthetic-password"))
            .expect("create");
        let report = fixture
            .service
            .duplicate_name_report(None, "dup-check")
            .expect("report");
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].id.as_str(), created.credential_id);

        // Legacy structured addressing resolves through context/group names.
        // New credentials live in the "Custom credential" group.
        let structured = CredentialReference::Structured {
            context: "Default project".into(),
            service: "Custom credential".into(),
            item: "dup-check".into(),
        };
        let details = fixture
            .service
            .get_credential_details(None, &structured)
            .expect("structured resolution");
        assert_eq!(details.name, "dup-check");
        assert!(matches!(
            fixture.service.get_credential_details(
                None,
                &CredentialReference::Structured {
                    context: "missing".into(),
                    service: "Custom credential".into(),
                    item: "dup-check".into(),
                },
            ),
            Err(CredentialError::NotFound)
        ));

        // Clipboard copy enforces policy without returning plaintext.
        assert!(matches!(
            fixture
                .service
                .copy_field(&crate::modules::credential::service::CopyFieldRequest {
                    vault_id: None,
                    reference: structured.clone(),
                    field_key: "password".into(),
                    confirmed: true,
                    auto_clear_seconds: None,
                },),
            Err(CredentialError::Unsupported)
        ));
        let mut service = CredentialService::new(
            Arc::new(RustCryptoPrimitives::new()),
            Arc::new(LocalProtectedFileSystem::new()),
            Arc::new(LocalDatabaseStoreFactory::new()),
            Arc::new(crate::core::types::time::SystemClock),
            Arc::new(crate::infrastructure::locking::LocalLocking::new()),
        );
        service
            .unlock(&UnlockRequest {
                passphrase: SecretString::new("owner-passphrase-16+".to_string()),
                profile_id: None,
                config_dir: Some(fixture.dir.join("config").to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .expect("unlock second service");
        let clipboard = Arc::new(RecordingClipboard {
            copied: std::sync::Mutex::new(None),
        });
        service.set_clipboard_port(clipboard.clone());
        let unconfirmed =
            service.copy_field(&crate::modules::credential::service::CopyFieldRequest {
                vault_id: None,
                reference: structured.clone(),
                field_key: "password".into(),
                confirmed: false,
                auto_clear_seconds: None,
            });
        assert!(matches!(
            unconfirmed,
            Err(CredentialError::ConfirmationRequired)
        ));
        service
            .copy_field(&crate::modules::credential::service::CopyFieldRequest {
                vault_id: None,
                reference: structured,
                field_key: "password".into(),
                confirmed: true,
                auto_clear_seconds: None,
            })
            .expect("confirmed copy");
        let copied = clipboard.copied.lock().expect("copied");
        assert_eq!(
            copied
                .as_ref()
                .map(|value| value.expose_secret().to_owned()),
            Some("synthetic-password".to_owned())
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn folder_hierarchy_movement_filtering_and_removal_are_atomic() {
        use crate::modules::credential::folders::{
            CreateFolderRequest, FolderRemoveStrategy, FolderService, MoveCredentialsRequest,
            RemoveFolderRequest, UpdateFolderRequest,
        };

        let fixture = Fixture::new();
        let folders = FolderService::new(fixture.service.clone());
        let development = folders
            .create(CreateFolderRequest {
                vault_id: None,
                parent: None,
                name: "Development".into(),
                description: Some("synthetic folder".into()),
                icon: Some("folder".into()),
                color: Some("blue".into()),
                sort_order: 0,
            })
            .expect("create root folder");
        assert_eq!(development.folder_revision, 0);
        let production = folders
            .create(CreateFolderRequest {
                vault_id: None,
                parent: Some("Development".into()),
                name: "Production".into(),
                description: None,
                icon: None,
                color: None,
                sort_order: 0,
            })
            .expect("create nested folder");
        assert_eq!(
            folders
                .get(None, "Development/Production")
                .expect("path resolution")
                .id,
            production.folder_id
        );
        assert!(
            folders
                .create(CreateFolderRequest {
                    vault_id: None,
                    parent: None,
                    name: "development".into(),
                    description: None,
                    icon: None,
                    color: None,
                    sort_order: 0,
                })
                .is_err()
        );
        assert!(
            folders
                .move_folder(None, "Development", 0, Some("Development/Production"))
                .is_err()
        );

        let mut create = login_create("foldered-login", "synthetic-password");
        create.tags.clear();
        create.folder = Some("Development/Production".into());
        let credential = fixture
            .service
            .create_credential(create)
            .expect("create foldered credential");
        let page = fixture
            .service
            .list_credentials(&ListCredentialsRequest {
                vault_id: None,
                case_sensitive: false,
                query: None,
                tags: vec![],
                tag_match: TagMatch::All,
                without_tags: false,
                folder: Some("Development".into()),
                unfiled: false,
                include_descendants: true,
                include_removed: false,
                sort: CredentialSort::Name,
                direction: SortDirection::Ascending,
                offset: 0,
                limit: 10,
            })
            .expect("folder-filtered list");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].id.as_str(), credential.credential_id);

        let moved = folders
            .move_credentials(MoveCredentialsRequest {
                vault_id: None,
                references: vec![CredentialReference::Id(credential.credential_id.clone())],
                expected_revisions: vec![None],
                target_folder: None,
            })
            .expect("move credential to root");
        assert_eq!(moved.credential_ids, vec![credential.credential_id.clone()]);
        let unfiled = fixture
            .service
            .list_credentials(&ListCredentialsRequest {
                vault_id: None,
                case_sensitive: false,
                query: None,
                tags: vec![],
                tag_match: TagMatch::All,
                without_tags: false,
                folder: None,
                unfiled: true,
                include_descendants: false,
                include_removed: false,
                sort: CredentialSort::Name,
                direction: SortDirection::Ascending,
                offset: 0,
                limit: 10,
            })
            .expect("unfiled list");
        assert_eq!(unfiled.items.len(), 1);

        folders
            .move_credentials(MoveCredentialsRequest {
                vault_id: None,
                references: vec![CredentialReference::Id(credential.credential_id.clone())],
                expected_revisions: vec![None],
                target_folder: Some("Development/Production".into()),
            })
            .expect("move credential back");
        let renamed = folders
            .update(UpdateFolderRequest {
                vault_id: None,
                reference: "Development".into(),
                expected_revision: 0,
                name: MaskedUpdate::Replace("Engineering".into()),
                description: MaskedUpdate::Keep,
                icon: MaskedUpdate::Keep,
                color: MaskedUpdate::Keep,
                sort_order: MaskedUpdate::Keep,
            })
            .expect("rename folder");
        assert_eq!(renamed.folder_revision, 1);
        assert_eq!(
            folders
                .get(None, "Engineering/Production")
                .expect("moved path")
                .id,
            production.folder_id
        );
        assert!(
            folders
                .remove(RemoveFolderRequest {
                    vault_id: None,
                    reference: "Engineering/Production".into(),
                    expected_revision: 0,
                    strategy: FolderRemoveStrategy::Empty,
                    confirmed: false,
                })
                .is_err()
        );
        let removed = folders
            .remove(RemoveFolderRequest {
                vault_id: None,
                reference: "Engineering/Production".into(),
                expected_revision: 0,
                strategy: FolderRemoveStrategy::MoveContentsToParent,
                confirmed: false,
            })
            .expect("non-destructive folder removal");
        assert_eq!(removed.affected_credentials, 1);
        let details = fixture
            .service
            .get_credential_metadata(
                None,
                &CredentialReference::Id(credential.credential_id.clone()),
            )
            .expect("credential survives folder removal");
        assert_eq!(
            details.folder_id.as_deref(),
            Some(development.folder_id.as_str())
        );
        assert!(
            folders
                .remove(RemoveFolderRequest {
                    vault_id: None,
                    reference: "Engineering".into(),
                    expected_revision: 1,
                    strategy: FolderRemoveStrategy::Recursive,
                    confirmed: false,
                })
                .is_err()
        );
        let recursive = folders
            .remove(RemoveFolderRequest {
                vault_id: None,
                reference: "Engineering".into(),
                expected_revision: 1,
                strategy: FolderRemoveStrategy::Recursive,
                confirmed: true,
            })
            .expect("confirmed recursive removal");
        assert_eq!(recursive.affected_credentials, 1);
        let tombstoned = fixture
            .service
            .get_credential_metadata(None, &CredentialReference::Id(credential.credential_id));
        assert!(matches!(tombstoned, Err(CredentialError::NotFound)));
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn managed_tags_normalize_assign_filter_merge_and_preserve_credentials() {
        use crate::modules::credential::tags::{CreateTagRequest, TagService, UpdateTagRequest};

        let fixture = Fixture::new();
        let tags = TagService::new(fixture.service.clone());
        let production = tags
            .create(CreateTagRequest {
                vault_id: None,
                name: "production".into(),
                color: Some("red".into()),
            })
            .expect("create tag");
        assert!(
            tags.create(CreateTagRequest {
                vault_id: None,
                name: "Production".into(),
                color: None,
            })
            .is_err()
        );

        let mut create = login_create("tagged-login", "synthetic-password");
        create.tags = vec!["production".into(), "api-key".into()];
        let credential = fixture
            .service
            .create_credential(create)
            .expect("create tagged credential");
        let reference = CredentialReference::Id(credential.credential_id.clone());
        let details = fixture
            .service
            .get_credential_details(None, &reference)
            .expect("tagged details");
        assert!(details.tags.contains(&"production".to_owned()));
        assert!(details.tags.contains(&"api-key".to_owned()));
        assert_eq!(details.tag_ids.len(), 2);

        tags.assign(None, &reference, None, &["rotation-required".into()])
            .expect("assign creates missing tag");
        let all = fixture
            .service
            .list_credentials(&ListCredentialsRequest {
                vault_id: None,
                case_sensitive: false,
                query: None,
                tags: vec!["production".into(), "api-key".into()],
                tag_match: TagMatch::All,
                without_tags: false,
                folder: None,
                unfiled: false,
                include_descendants: false,
                include_removed: false,
                sort: CredentialSort::Name,
                direction: SortDirection::Ascending,
                offset: 0,
                limit: 10,
            })
            .expect("match-all list");
        assert_eq!(all.items.len(), 1);
        let any = fixture.service.list_credentials(&ListCredentialsRequest {
            vault_id: None,
            case_sensitive: false,
            query: None,
            tags: vec!["production".into(), "missing-tag".into()],
            tag_match: TagMatch::Any,
            without_tags: false,
            folder: None,
            unfiled: false,
            include_descendants: false,
            include_removed: false,
            sort: CredentialSort::Name,
            direction: SortDirection::Ascending,
            offset: 0,
            limit: 10,
        });
        assert!(matches!(any, Err(CredentialError::NotFound)));
        let renamed = tags
            .update(UpdateTagRequest {
                vault_id: None,
                reference: "production".into(),
                expected_revision: production.tag_revision,
                name: MaskedUpdate::Replace("live".into()),
                color: MaskedUpdate::Keep,
            })
            .expect("rename tag");
        assert_eq!(renamed.tag_revision, 1);
        tags.create(CreateTagRequest {
            vault_id: None,
            name: "prod".into(),
            color: None,
        })
        .expect("create merge target");
        tags.merge(None, "live", "prod", 1)
            .expect("merge tags transactionally");
        let details = fixture
            .service
            .get_credential_details(None, &reference)
            .expect("details after merge");
        assert_eq!(
            details
                .tag_ids
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            details.tag_ids.len(),
            "merge must deduplicate tag associations"
        );
        let prod = tags.get(None, "prod").expect("merge target details");
        assert!(prod.usage_count <= 1);
        assert!(tags.remove(None, "prod", 0, true).is_err());
        let current = tags.get(None, "prod").expect("current prod");
        tags.remove(None, "prod", current.revision, true)
            .expect("confirmed tag removal");
        assert!(
            fixture
                .service
                .get_credential_metadata(None, &reference)
                .is_ok()
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn secure_notes_are_unified_masked_revisable_and_credential_scoped() {
        use crate::modules::credential::folders::{CreateFolderRequest, FolderService};
        use crate::modules::note::{
            CreateNoteRequest, ListNotesRequest, NoteFormat, NoteReference, NoteSensitivity,
            NoteService, UpdateNoteRequest,
        };

        let fixture = Fixture::new();
        let notes = NoteService::new(fixture.service.clone());
        let folders = FolderService::new(fixture.service.clone());
        folders
            .create(CreateFolderRequest {
                vault_id: None,
                parent: None,
                name: "Runbooks".into(),
                description: None,
                icon: None,
                color: None,
                sort_order: 0,
            })
            .expect("note folder");
        let reference = NoteReference {
            reference: "Deployment instructions".into(),
            credential: None,
        };
        let created = notes
            .create(CreateNoteRequest {
                vault_id: None,
                title: "Deployment instructions".into(),
                content: SecretString::new("# Deploy\nUse synthetic secret material"),
                format: NoteFormat::Markdown,
                sensitivity: NoteSensitivity::Sensitive,
                credential: None,
                folder: Some("Runbooks".into()),
                tags: vec!["production".into()],
                pinned: false,
            })
            .expect("create standalone note");
        assert_eq!(created.note_revision, 0);
        assert!(matches!(
            notes.reveal_content(None, &reference, false),
            Err(CredentialError::ConfirmationRequired)
        ));
        let revealed = notes
            .reveal_content(None, &reference, true)
            .expect("confirmed reveal");
        assert_eq!(
            revealed.expose_secret(),
            "# Deploy\nUse synthetic secret material"
        );
        let metadata = notes.get_metadata(None, &reference).expect("note metadata");
        assert_eq!(metadata.format, "markdown");
        assert_eq!(metadata.sensitivity, "sensitive");
        assert!(metadata.folder_id.is_some());
        assert_eq!(metadata.tags, vec!["production".to_owned()]);

        let updated = notes.update(UpdateNoteRequest {
            vault_id: None,
            reference: reference.clone(),
            expected_revision: metadata.revision,
            title: MaskedUpdate::Replace("Deployment runbook".into()),
            content: MaskedUpdate::Replace(SecretString::new("updated\ncontent")),
            format: MaskedUpdate::Keep,
            sensitivity: MaskedUpdate::Replace(NoteSensitivity::Standard),
            folder: MaskedUpdate::Keep,
            tags: MaskedUpdate::Keep,
            pinned: MaskedUpdate::Keep,
            confirm_sensitivity_downgrade: false,
        });
        assert!(matches!(
            updated,
            Err(CredentialError::ConfirmationRequired)
        ));
        notes
            .update(UpdateNoteRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: metadata.revision,
                title: MaskedUpdate::Replace("Deployment runbook".into()),
                content: MaskedUpdate::Replace(SecretString::new("updated\ncontent")),
                format: MaskedUpdate::Keep,
                sensitivity: MaskedUpdate::Replace(NoteSensitivity::Standard),
                folder: MaskedUpdate::Keep,
                tags: MaskedUpdate::Keep,
                pinned: MaskedUpdate::Keep,
                confirm_sensitivity_downgrade: true,
            })
            .expect("confirmed note edit");
        let edited_reference = NoteReference {
            reference: "Deployment runbook".into(),
            credential: None,
        };
        assert_eq!(
            notes
                .reveal_content(None, &edited_reference, false)
                .expect("standard notes do not require reveal confirmation")
                .expose_secret(),
            "updated\ncontent"
        );
        notes.pin(None, &edited_reference, true).expect("pin note");
        let mut credential_create = login_create("note-owner", "synthetic-password");
        credential_create.tags.clear();
        let credential = fixture
            .service
            .create_credential(credential_create)
            .expect("credential owner");
        let credential_reference = CredentialReference::Id(credential.credential_id.clone());
        notes
            .create(CreateNoteRequest {
                vault_id: None,
                title: "Rotation instructions".into(),
                content: SecretString::new("Rotate using the synthetic runbook"),
                format: NoteFormat::Plain,
                sensitivity: NoteSensitivity::Sensitive,
                credential: Some(credential_reference.clone()),
                folder: None,
                tags: vec![],
                pinned: false,
            })
            .expect("create attached note");
        assert_eq!(
            notes
                .list_for_credential(None, &credential_reference)
                .expect("attached list")
                .len(),
            1
        );
        let standalone = notes
            .list(&ListNotesRequest {
                vault_id: None,
                credential: None,
                folder: Some("Runbooks".into()),
                tags: vec!["production".into()],
                pinned_only: true,
                query: None,
                include_archived: false,
                sort: crate::modules::note::NoteSort::Updated,
                limit: 10,
            })
            .expect("filtered standalone list");
        assert_eq!(standalone.len(), 1);
        assert!(standalone[0].pinned);

        let current = fixture
            .service
            .get_credential_metadata(None, &credential_reference)
            .expect("owner metadata");
        fixture
            .service
            .remove_credential(&RemoveCredentialRequest {
                vault_id: None,
                reference: credential_reference,
                expected_revision: current.revision,
                confirmation_name: "note-owner".into(),
            })
            .expect("remove owner");
        assert!(matches!(
            notes.list_for_credential(None, &CredentialReference::Id(credential.credential_id)),
            Err(CredentialError::NotFound)
        ));
        assert_eq!(
            notes
                .list(&ListNotesRequest {
                    vault_id: None,
                    credential: None,
                    folder: None,
                    tags: vec![],
                    pinned_only: false,
                    query: Some("Rotation".into()),
                    include_archived: false,
                    sort: crate::modules::note::NoteSort::Updated,
                    limit: 10,
                })
                .expect("active note list after owner removal")
                .len(),
            0
        );
        notes
            .remove(None, &edited_reference, 2, true)
            .expect("confirmed note removal");
        assert_eq!(
            notes
                .list(&ListNotesRequest {
                    vault_id: None,
                    credential: None,
                    folder: None,
                    tags: vec![],
                    pinned_only: false,
                    query: Some("Deployment".into()),
                    include_archived: false,
                    sort: crate::modules::note::NoteSort::Updated,
                    limit: 10,
                })
                .expect("post-removal list")
                .len(),
            0
        );
    }

    fn generation_note_reference(id: &str) -> crate::modules::note::NoteReference {
        crate::modules::note::NoteReference {
            reference: id.to_owned(),
            credential: None,
        }
    }

    fn live_generation_request(
        sort: crate::modules::note::NoteSort,
        query: Option<&str>,
    ) -> crate::modules::note::ListNotesRequest {
        crate::modules::note::ListNotesRequest {
            vault_id: None,
            credential: None,
            folder: None,
            tags: vec![],
            pinned_only: false,
            query: query.map(str::to_owned),
            include_archived: false,
            sort,
            limit: 100,
        }
    }

    fn archived_generation_request(
        sort: crate::modules::note::NoteSort,
    ) -> crate::modules::note::ListArchivedNotesRequest {
        crate::modules::note::ListArchivedNotesRequest {
            vault_id: None,
            credential: None,
            folder: None,
            tags: vec![],
            pinned_only: false,
            query: None,
            sort,
            limit: 100,
        }
    }

    /// Walks one supposedly consistent result set and proves the generation,
    /// offsets, filter-wide total, exact stable-id set, duplicate freedom, and
    /// content-free serialization. The expected set is explicit test data; the
    /// walk itself never uses ids embedded in cursors as membership evidence.
    fn assert_consistent_note_pages(
        mut fetch_page: impl FnMut(
            Option<&str>,
        )
            -> Result<crate::modules::note::NoteListPage, CredentialError>,
        expected_ids: &std::collections::BTreeSet<String>,
    ) -> u64 {
        let mut cursor: Option<String> = None;
        let mut generation: Option<u64> = None;
        let mut expected_offset = 0usize;
        let mut seen = std::collections::BTreeSet::new();
        let mut finished = false;
        for _ in 0..100 {
            let page = fetch_page(cursor.as_deref()).expect("consistent page");
            assert_eq!(page.total, expected_ids.len(), "filter-wide total");
            assert_eq!(page.offset, expected_offset, "contiguous offset");
            assert!(page.items.len() <= page.limit);
            assert!(page.offset.saturating_add(page.items.len()) <= page.total);
            assert!(
                !format!("{page:?}").contains("generation-matrix-body"),
                "page metadata must not carry synthetic note content"
            );
            match generation {
                Some(established) => assert_eq!(
                    page.vault_revision, established,
                    "every page in a result set must share one generation"
                ),
                None => generation = Some(page.vault_revision),
            }
            for item in &page.items {
                assert!(
                    seen.insert(item.id.clone()),
                    "duplicate stable note id in one generation"
                );
            }
            expected_offset = expected_offset.saturating_add(page.items.len());
            if let Some(next) = page.next_cursor {
                cursor = Some(next);
            } else {
                finished = true;
                break;
            }
        }
        assert!(finished, "pagination did not terminate consistently");
        assert!(
            seen.len() <= expected_ids.len(),
            "displayed count exceeds total"
        );
        assert_eq!(&seen, expected_ids, "exact stable-id result set");
        generation.expect("a consistent result set always has a first page")
    }

    fn assert_stale_live_rebuild(
        notes: &crate::modules::note::NoteService,
        request: &crate::modules::note::ListNotesRequest,
        cursor: &str,
        issued_revision: u64,
        expected_ids: &std::collections::BTreeSet<String>,
    ) -> u64 {
        match notes.list_page(request, Some(cursor)) {
            Err(CredentialError::StaleCursor {
                cursor_revision,
                current_revision,
            }) => {
                assert_eq!(cursor_revision, issued_revision);
                assert!(
                    current_revision > issued_revision,
                    "a committed second-client mutation must advance the generation"
                );
            }
            other => panic!("expected typed stale cursor, got {other:?}"),
        }
        assert_consistent_note_pages(
            |continuation| notes.list_page(request, continuation),
            expected_ids,
        )
    }

    fn assert_stale_archived_rebuild(
        notes: &crate::modules::note::NoteService,
        request: &crate::modules::note::ListArchivedNotesRequest,
        cursor: &str,
        issued_revision: u64,
        expected_ids: &std::collections::BTreeSet<String>,
    ) -> u64 {
        match notes.list_archived_page(request, Some(cursor)) {
            Err(CredentialError::StaleCursor {
                cursor_revision,
                current_revision,
            }) => {
                assert_eq!(cursor_revision, issued_revision);
                assert!(current_revision > issued_revision);
            }
            other => panic!("expected typed stale archived cursor, got {other:?}"),
        }
        assert_consistent_note_pages(
            |continuation| notes.list_archived_page(request, continuation),
            expected_ids,
        )
    }

    fn pin_generation_note(notes: &crate::modules::note::NoteService, id: &str, pinned: bool) {
        notes
            .pin(None, &generation_note_reference(id), pinned)
            .expect("pin generation note");
    }

    fn update_generation_note(
        notes: &crate::modules::note::NoteService,
        id: &str,
        title: crate::modules::credential::domain::MaskedUpdate<String>,
        content: crate::modules::credential::domain::MaskedUpdate<SecretString>,
    ) {
        let metadata = notes
            .get_metadata(None, &generation_note_reference(id))
            .expect("generation note metadata");
        notes
            .update(crate::modules::note::UpdateNoteRequest {
                vault_id: None,
                reference: generation_note_reference(id),
                expected_revision: metadata.revision,
                title,
                content,
                format: MaskedUpdate::Keep,
                sensitivity: MaskedUpdate::Keep,
                folder: MaskedUpdate::Keep,
                tags: MaskedUpdate::Keep,
                pinned: MaskedUpdate::Keep,
                confirm_sensitivity_downgrade: false,
            })
            .expect("update generation note");
    }

    #[test]
    #[allow(clippy::too_many_lines)] // One cross-client generation matrix keeps the 113-note fixture cost bounded.
    fn note_generation_cursors_rebuild_exactly_across_mutations_sorts_filters_and_clients() {
        use crate::modules::note::{
            CreateNoteRequest, NoteFormat, NoteSensitivity, NoteService, NoteSort,
        };

        let fixture = Fixture::new();
        register_peer_profile(&fixture, "note-generation-peer-a");
        register_peer_profile(&fixture, "note-generation-peer-b");
        let notes = NoteService::new(fixture.service.clone());
        let peer_a = NoteService::new(relocked_service(&fixture, Some("note-generation-peer-a")));
        let peer_b = NoteService::new(relocked_service(&fixture, Some("note-generation-peer-b")));
        let mut expected_live = std::collections::BTreeSet::new();
        for index in 0..113 {
            let id = notes
                .create(CreateNoteRequest {
                    vault_id: None,
                    title: format!("generation note {index:03}"),
                    content: SecretString::new(format!("generation-matrix-body {index:03}")),
                    format: NoteFormat::Plain,
                    sensitivity: NoteSensitivity::Standard,
                    credential: None,
                    folder: None,
                    tags: vec![],
                    pinned: false,
                })
                .expect("create generation matrix note")
                .note_id;
            expected_live.insert(id);
        }
        assert_eq!(expected_live.len(), 113);

        for sort in [NoteSort::Updated, NoteSort::Title, NoteSort::Created] {
            // Pin the page-one boundary row. The old cursor must be rejected
            // even when the anchor row still exists, because its ordering moved.
            let request = live_generation_request(sort, None);
            let first = notes.list_page(&request, None).expect("first live page");
            assert_eq!(first.items.len(), 100);
            let cursor = first.next_cursor.clone().expect("live continuation");
            let boundary = first.items[99].clone();
            pin_generation_note(&peer_a, &boundary.id, true);
            assert_stale_live_rebuild(
                &notes,
                &request,
                &cursor,
                first.vault_revision,
                &expected_live,
            );

            // Unpinning is an ordering mutation too, not merely a boolean flag.
            let first = notes.list_page(&request, None).expect("fresh unpin page");
            let cursor = first.next_cursor.clone().expect("unpin continuation");
            pin_generation_note(&peer_b, &boundary.id, false);
            assert_stale_live_rebuild(
                &notes,
                &request,
                &cursor,
                first.vault_revision,
                &expected_live,
            );

            // Pin a note whose first row is on page two. Moving it forward
            // must not silently skip the rows it jumped over.
            let first = notes
                .list_page(&request, None)
                .expect("fresh page-two base");
            let cursor = first.next_cursor.clone().expect("page-two continuation");
            let second = notes
                .list_page(&request, Some(&cursor))
                .expect("valid page-two read before mutation");
            let page_two_target = second
                .items
                .iter()
                .find(|item| !item.pinned)
                .expect("an unpinned page-two target")
                .clone();
            pin_generation_note(&peer_a, &page_two_target.id, true);
            assert_stale_live_rebuild(
                &notes,
                &request,
                &cursor,
                first.vault_revision,
                &expected_live,
            );
            pin_generation_note(&peer_a, &page_two_target.id, false);

            // Archive the boundary: live filter membership changes and the
            // total shrinks. Restore is independently generation-binding.
            let first = notes.list_page(&request, None).expect("fresh archive base");
            let cursor = first.next_cursor.clone().expect("archive continuation");
            let boundary = first.items[99].clone();
            let metadata = notes
                .get_metadata(None, &generation_note_reference(&boundary.id))
                .expect("archive candidate metadata");
            let archived_receipt = peer_a
                .remove(
                    None,
                    &generation_note_reference(&boundary.id),
                    metadata.revision,
                    true,
                )
                .expect("archive boundary note");
            expected_live.remove(&boundary.id);
            assert_stale_live_rebuild(
                &notes,
                &request,
                &cursor,
                first.vault_revision,
                &expected_live,
            );
            let archived_base = notes
                .list_page(&request, None)
                .expect("post-archive first page");
            let archived_cursor = archived_base
                .next_cursor
                .clone()
                .expect("post-archive continuation");
            peer_b
                .restore_archived(
                    None,
                    &generation_note_reference(&boundary.id),
                    archived_receipt.note_revision,
                    true,
                )
                .expect("restore boundary note");
            expected_live.insert(boundary.id.clone());
            assert_stale_live_rebuild(
                &notes,
                &request,
                &archived_cursor,
                archived_base.vault_revision,
                &expected_live,
            );

            // The remaining mutation classes are proved once per sort because
            // the generation check is shared, while the required boundary
            // scenarios above repeat across every ordering.
            let filtered = live_generation_request(sort, Some("generation"));
            let first = notes
                .list_page(&filtered, None)
                .expect("filtered first page");
            let cursor = first.next_cursor.clone().expect("filtered continuation");
            let renamed = first.items[99].clone();
            let original_title = renamed.title.clone();
            update_generation_note(
                &peer_a,
                &renamed.id,
                MaskedUpdate::Replace(format!("membership moved {}", renamed.id)),
                MaskedUpdate::Keep,
            );
            let mut expected_filtered = expected_live.clone();
            expected_filtered.remove(&renamed.id);
            assert_stale_live_rebuild(
                &notes,
                &filtered,
                &cursor,
                first.vault_revision,
                &expected_filtered,
            );
            let renamed_base = notes
                .list_page(&filtered, None)
                .expect("post-rename filtered first page");
            let renamed_cursor = renamed_base
                .next_cursor
                .clone()
                .expect("post-rename filtered continuation");
            update_generation_note(
                &peer_b,
                &renamed.id,
                MaskedUpdate::Replace(original_title),
                MaskedUpdate::Keep,
            );
            assert_stale_live_rebuild(
                &notes,
                &filtered,
                &renamed_cursor,
                renamed_base.vault_revision,
                &expected_live,
            );

            // Editing content changes the row revision and updated ordering;
            // note content itself remains masked out of every page assertion.
            let first = notes.list_page(&request, None).expect("fresh edit base");
            let cursor = first.next_cursor.clone().expect("edit continuation");
            let edited = first.items[99].clone();
            update_generation_note(
                &peer_a,
                &edited.id,
                MaskedUpdate::Keep,
                MaskedUpdate::Replace(SecretString::new(format!(
                    "generation-matrix-body edited {sort:?}"
                ))),
            );
            assert_stale_live_rebuild(
                &notes,
                &request,
                &cursor,
                first.vault_revision,
                &expected_live,
            );

            // Creation inserts before the cursor in every ordering. Rebuild
            // equality includes exactly the new stable id and no duplicate.
            let first = notes.list_page(&request, None).expect("fresh create base");
            let cursor = first.next_cursor.clone().expect("create continuation");
            let created = peer_b
                .create(CreateNoteRequest {
                    vault_id: None,
                    title: format!("generation created {sort:?}"),
                    content: SecretString::new(format!("generation-matrix-body created {sort:?}")),
                    format: NoteFormat::Plain,
                    sensitivity: NoteSensitivity::Standard,
                    credential: None,
                    folder: None,
                    tags: vec![],
                    pinned: false,
                })
                .expect("create concurrent matrix note")
                .note_id;
            expected_live.insert(created);
            assert_stale_live_rebuild(
                &notes,
                &request,
                &cursor,
                first.vault_revision,
                &expected_live,
            );

            // Two separately unlocked shared clients update distinct notes at
            // the same time. Both commits must be reflected in the generation;
            // there is no "first writer wins silently" pagination path.
            let first = notes
                .list_page(&request, None)
                .expect("concurrent base page");
            let cursor = first.next_cursor.clone().expect("concurrent continuation");
            let second = notes
                .list_page(&request, Some(&cursor))
                .expect("valid concurrent page-two read");
            let first_target = first.items[99].clone();
            let second_target = second.items[0].clone();
            let restore_targets = [first_target.clone(), second_target.clone()];
            let mut workers = Vec::new();
            for (service, target) in [
                (peer_a.clone(), first_target),
                (peer_b.clone(), second_target),
            ] {
                workers.push(std::thread::spawn(move || {
                    pin_generation_note(&service, &target.id, !target.pinned);
                }));
            }
            for worker in workers {
                worker.join().expect("concurrent pin worker");
            }
            let rebuilt_generation = assert_stale_live_rebuild(
                &notes,
                &request,
                &cursor,
                first.vault_revision,
                &expected_live,
            );
            assert!(
                rebuilt_generation >= first.vault_revision.saturating_add(2),
                "both concurrent mutations must advance the rebuilt generation"
            );
            for target in restore_targets {
                pin_generation_note(&peer_a, &target.id, false);
            }
        }

        // Archive enough of the large set for the archived facet itself to
        // span a page boundary. Restore changes archived-filter membership;
        // pinning a page-two archived row still invalidates the generation
        // even where historic archived ordering does not prioritize pins.
        let archive_ids = expected_live.iter().take(101).cloned().collect::<Vec<_>>();
        for id in &archive_ids {
            let metadata = notes
                .get_metadata(None, &generation_note_reference(id))
                .expect("bulk archive metadata");
            notes
                .remove(
                    None,
                    &generation_note_reference(id),
                    metadata.revision,
                    true,
                )
                .expect("bulk archive generation note");
        }
        let expected_archived = archive_ids
            .iter()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        for sort in [NoteSort::Updated, NoteSort::Title, NoteSort::Created] {
            let request = archived_generation_request(sort);
            let first = notes
                .list_archived_page(&request, None)
                .expect("first archived page");
            assert_eq!(first.items.len(), 100);
            let cursor = first.next_cursor.clone().expect("archived continuation");
            let second = notes
                .list_archived_page(&request, Some(&cursor))
                .expect("valid archived page-two read");
            assert_eq!(second.items.len(), 1);
            // Archived rows themselves are not pin-addressable by design, so
            // the pin mutation is performed on a live row outside this filter.
            // Because the generation is vault-wide, even that cross-filter pin
            // must invalidate the archived continuation rather than silently
            // shifting a same-filter page set.
            let live_pin_id = expected_live
                .iter()
                .find(|id| !expected_archived.contains(*id))
                .expect("a live row outside the archived page set")
                .clone();
            let live_pin_metadata = notes
                .get_metadata(None, &generation_note_reference(&live_pin_id))
                .expect("live cross-filter pin metadata");
            pin_generation_note(&peer_a, &live_pin_id, !live_pin_metadata.pinned);
            assert_stale_archived_rebuild(
                &notes,
                &request,
                &cursor,
                first.vault_revision,
                &expected_archived,
            );

            let first = notes
                .list_archived_page(&request, None)
                .expect("fresh archived restore base");
            let cursor = first
                .next_cursor
                .clone()
                .expect("archived restore continuation");
            let boundary = first.items[99].clone();
            let metadata = notes
                .get_archived_metadata(None, &generation_note_reference(&boundary.id))
                .expect("archived boundary metadata");
            peer_b
                .restore_archived(
                    None,
                    &generation_note_reference(&boundary.id),
                    metadata.revision,
                    true,
                )
                .expect("restore archived boundary");
            let mut remaining_archived = expected_archived.clone();
            remaining_archived.remove(&boundary.id);
            assert_stale_archived_rebuild(
                &notes,
                &request,
                &cursor,
                first.vault_revision,
                &remaining_archived,
            );
            let live_metadata = notes
                .get_metadata(None, &generation_note_reference(&boundary.id))
                .expect("restored boundary metadata");
            notes
                .remove(
                    None,
                    &generation_note_reference(&boundary.id),
                    live_metadata.revision,
                    true,
                )
                .expect("return boundary to archive for the next sort");
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)] // One ordered enumeration proof across both filter modes.
    fn note_list_pages_enumerate_every_note_once_with_equal_sort_keys() {
        use crate::modules::note::{
            CreateNoteRequest, ListNotesRequest, NoteFormat, NoteReference, NoteSensitivity,
            NoteService,
        };

        let fixture = Fixture::new();
        let notes = NoteService::new(fixture.service.clone());
        for index in 0..220 {
            // Repeated titles and burst creation produce equal sort keys;
            // the id tiebreaker must still make the order total.
            let title = if index % 11 == 0 {
                format!("Shared title {}", index % 3)
            } else {
                format!("Note {index:03}")
            };
            notes
                .create(CreateNoteRequest {
                    vault_id: None,
                    title,
                    content: SecretString::new(format!("synthetic body {index}")),
                    format: NoteFormat::Plain,
                    sensitivity: NoteSensitivity::Standard,
                    credential: None,
                    folder: None,
                    tags: vec![],
                    pinned: index % 17 == 0,
                })
                .expect("create paged note");
        }

        let base = |include_archived: bool, limit: usize| ListNotesRequest {
            vault_id: None,
            credential: None,
            folder: None,
            tags: vec![],
            pinned_only: false,
            query: None,
            include_archived,
            sort: crate::modules::note::NoteSort::Updated,
            limit,
        };

        // Archive a slice: the default listing excludes it while the
        // include-archived walk still reaches it.
        let initial = notes
            .list_page(&base(true, 100), None)
            .expect("initial page");
        assert_eq!(initial.total, 220);
        for item in initial.items.iter().take(10) {
            notes
                .remove(
                    None,
                    &NoteReference {
                        reference: item.id.clone(),
                        credential: None,
                    },
                    item.revision,
                    true,
                )
                .expect("archive note");
        }

        for include_archived in [false, true] {
            let expected_count = if include_archived { 220 } else { 210 };
            for &limit in &[7usize, 50, 100] {
                let mut cursor: Option<String> = None;
                let mut seen = std::collections::BTreeSet::new();
                let mut pages = 0usize;
                let mut ordered: Vec<String> = Vec::new();
                let mut page_revision: Option<u64> = None;
                loop {
                    let page = notes
                        .list_page(&base(include_archived, limit), cursor.as_deref())
                        .expect("page");
                    assert_eq!(page.total, expected_count, "total is filter-wide");
                    assert_eq!(page.limit, limit);
                    if let Some(revision) = page_revision {
                        assert_eq!(revision, page.vault_revision);
                    } else {
                        page_revision = Some(page.vault_revision);
                    }
                    assert!(page.items.len() <= limit);
                    for item in &page.items {
                        assert!(
                            seen.insert(item.id.clone()),
                            "note {} appeared twice",
                            item.id
                        );
                        ordered.push(item.id.clone());
                    }
                    pages += 1;
                    match page.next_cursor {
                        Some(next) => cursor = Some(next),
                        None => break,
                    }
                    assert!(pages < 300, "pagination must terminate");
                }
                assert_eq!(seen.len(), expected_count, "every note must be enumerated");
                assert_eq!(
                    pages,
                    expected_count.div_ceil(limit),
                    "page count for limit {limit}"
                );
                if include_archived && limit == 100 {
                    let final_id = ordered.last().expect("final ordered note");
                    let final_cursor =
                        format!("n1:{}:{final_id}", page_revision.expect("page generation"));
                    let exhausted = notes
                        .list_page(&base(true, 10), Some(final_cursor.as_str()))
                        .expect("exhausted cursor");
                    assert_eq!(
                        exhausted.items.len(),
                        0,
                        "no rows may follow the final cursor"
                    );
                    assert!(exhausted.next_cursor.is_none());
                    assert_eq!(exhausted.offset, 220);
                }
            }
        }

        // The one-row boundary runs on a small filtered set: every page still
        // re-reads and decrypts the payload, so walking all 220 notes at limit
        // 1 would add minutes without covering another code path.
        let mut one_row = base(true, 1);
        one_row.query = Some("Shared title 0".to_owned());
        let mut cursor: Option<String> = None;
        let mut one_row_pages = 0usize;
        loop {
            let page = notes
                .list_page(&one_row, cursor.as_deref())
                .expect("one-row page");
            assert_eq!(page.total, 7);
            assert_eq!(page.items.len(), 1);
            one_row_pages += 1;
            match page.next_cursor {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        assert_eq!(one_row_pages, 7);

        // Pinned notes lead; equal keys stay in one stable total order.
        let first = notes.list_page(&base(true, 100), None).expect("first page");
        let pinned = first.items.iter().filter(|note| note.pinned).count();
        assert!(pinned > 0);
        assert!(first.items[..pinned].iter().all(|note| note.pinned));
        assert!(first.items[pinned..].iter().all(|note| !note.pinned));
        assert!(
            !format!("{first:?}").contains("synthetic body"),
            "list output must not carry note content"
        );

        assert!(matches!(
            notes.list_page(&base(true, 10), Some("note_missing")),
            Err(CredentialError::Validation(_))
        ));
    }

    #[test]
    #[allow(clippy::too_many_lines)] // One ordered 104/101-row pagination proof.
    fn note_pages_cover_104_live_and_101_archived_rows_in_every_sort_mode() {
        use crate::modules::note::{
            CreateNoteRequest, ListNotesRequest, NoteFormat, NoteReference, NoteSensitivity,
            NoteService, NoteSort,
        };

        let fixture = Fixture::new();
        let notes = NoteService::new(fixture.service.clone());
        let mut created = Vec::new();
        for index in 0..104 {
            let id = notes
                .create(CreateNoteRequest {
                    vault_id: None,
                    // The alphabetically first title belongs to the oldest
                    // note, so title sorting must reach it on the last page.
                    title: if index == 0 {
                        "Aardvark oldest".to_owned()
                    } else {
                        format!("Note {index:03}")
                    },
                    content: SecretString::new(format!("paged body {index}")),
                    format: NoteFormat::Plain,
                    sensitivity: NoteSensitivity::Standard,
                    credential: None,
                    folder: None,
                    tags: vec![],
                    pinned: false,
                })
                .expect("create live note")
                .note_id;
            created.push(id);
        }
        // The oldest note has the earliest created_at; keep its id so the
        // title-sorted walk proves it was not dropped after the first 100.
        let oldest_id = created[0].clone();

        for sort in [NoteSort::Updated, NoteSort::Title, NoteSort::Created] {
            let request = |limit| ListNotesRequest {
                vault_id: None,
                credential: None,
                folder: None,
                tags: vec![],
                pinned_only: false,
                query: None,
                include_archived: false,
                sort,
                limit,
            };
            let mut cursor = None;
            let mut seen = std::collections::BTreeSet::new();
            let mut ordered = Vec::new();
            loop {
                let page = notes
                    .list_page(&request(100), cursor.as_deref())
                    .expect("live page");
                assert_eq!(page.total, 104);
                for item in &page.items {
                    assert!(seen.insert(item.id.clone()), "duplicate live row");
                    ordered.push(item.id.clone());
                }
                match page.next_cursor {
                    Some(next) => cursor = Some(next),
                    None => break,
                }
            }
            assert_eq!(seen.len(), 104, "live rows missing for {sort:?}");
            assert!(seen.contains(&oldest_id));
            if sort == NoteSort::Title {
                assert_eq!(
                    ordered.first(),
                    Some(&oldest_id),
                    "oldest note must be the first title-sorted row"
                );
                // A fresh walk at a small page size must apply title order
                // to the full set before cutting pages, not reorder each
                // 100-row slice independently.
                let small = notes
                    .list_page(&request(7), None)
                    .expect("small title page");
                assert_eq!(
                    small.items.first().map(|item| item.id.clone()),
                    Some(oldest_id.clone()),
                    "the global title-first row leads every page size"
                );
            }
        }

        // Archive the first 101 notes (the oldest records), leaving three
        // live. The archived view must still enumerate all 101.
        for id in created.iter().take(101) {
            let metadata = notes
                .get_metadata(
                    None,
                    &NoteReference {
                        reference: id.clone(),
                        credential: None,
                    },
                )
                .expect("archived candidate");
            notes
                .remove(
                    None,
                    &NoteReference {
                        reference: id.clone(),
                        credential: None,
                    },
                    metadata.revision,
                    true,
                )
                .expect("archive note");
        }

        for sort in [NoteSort::Updated, NoteSort::Title, NoteSort::Created] {
            let mut cursor = None;
            let mut seen = std::collections::BTreeSet::new();
            let mut pages = 0;
            loop {
                let page = notes
                    .list_archived_page(
                        &crate::modules::note::ListArchivedNotesRequest {
                            vault_id: None,
                            credential: None,
                            folder: None,
                            tags: vec![],
                            pinned_only: false,
                            query: None,
                            sort,
                            limit: 100,
                        },
                        cursor.as_deref(),
                    )
                    .expect("archived page");
                assert_eq!(page.total, 101);
                for item in &page.items {
                    assert!(seen.insert(item.id.clone()), "duplicate archived row");
                    assert!(item.archived_at.is_some());
                }
                pages += 1;
                match page.next_cursor {
                    Some(next) => cursor = Some(next),
                    None => break,
                }
            }
            assert_eq!(seen.len(), 101, "archived rows missing for {sort:?}");
            assert_eq!(pages, 2);
            assert!(seen.contains(&oldest_id));
        }

        // The default live list only sees the remaining three, while the
        // include-archived cursor still reaches every live and archived row.
        let mut cursor = None;
        let mut seen = std::collections::BTreeSet::new();
        loop {
            let page = notes
                .list_page(
                    &ListNotesRequest {
                        vault_id: None,
                        credential: None,
                        folder: None,
                        tags: vec![],
                        pinned_only: false,
                        query: None,
                        include_archived: true,
                        sort: NoteSort::Title,
                        limit: 100,
                    },
                    cursor.as_deref(),
                )
                .expect("include-archived page");
            assert_eq!(page.total, 104);
            for item in &page.items {
                assert!(seen.insert(item.id.clone()));
            }
            match page.next_cursor {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        assert_eq!(seen.len(), 104);
        assert!(seen.contains(&oldest_id));
        assert_eq!(
            notes
                .list(&ListNotesRequest {
                    vault_id: None,
                    credential: None,
                    folder: None,
                    tags: vec![],
                    pinned_only: false,
                    query: None,
                    include_archived: false,
                    sort: NoteSort::Updated,
                    limit: 100,
                })
                .expect("live list")
                .len(),
            3
        );

        // Archived full-set filters use the same semantics as live lists and
        // reset the cursor to the first matching page.
        let folders =
            crate::modules::credential::folders::FolderService::new(fixture.service.clone());
        let folder = folders
            .create(crate::modules::credential::folders::CreateFolderRequest {
                vault_id: None,
                parent: None,
                name: "archive-filter".into(),
                description: None,
                icon: None,
                color: None,
                sort_order: 0,
            })
            .expect("create folder");
        notes
            .create(CreateNoteRequest {
                vault_id: None,
                title: "Aardvark filtered archive".into(),
                content: SecretString::new("filtered archive body".to_owned()),
                format: NoteFormat::Plain,
                sensitivity: NoteSensitivity::Standard,
                credential: None,
                folder: Some(folder.folder_id.clone()),
                tags: vec!["archive-filter".into()],
                pinned: true,
            })
            .expect("create filtered archived candidate");
        let filtered_id = notes
            .list_page(
                &ListNotesRequest {
                    vault_id: None,
                    credential: None,
                    folder: Some(folder.folder_id.clone()),
                    tags: vec!["archive-filter".into()],
                    pinned_only: true,
                    query: Some("Aardvark".into()),
                    include_archived: false,
                    sort: NoteSort::Title,
                    limit: 10,
                },
                None,
            )
            .expect("find filtered live row")
            .items[0]
            .id
            .clone();
        notes
            .remove(
                None,
                &NoteReference {
                    reference: filtered_id.clone(),
                    credential: None,
                },
                0,
                true,
            )
            .expect("archive filtered row");
        let filtered = notes
            .list_archived_page(
                &crate::modules::note::ListArchivedNotesRequest {
                    vault_id: None,
                    credential: None,
                    folder: Some(folder.folder_id),
                    tags: vec!["archive-filter".into()],
                    pinned_only: true,
                    query: Some("Aardvark".into()),
                    sort: NoteSort::Title,
                    limit: 100,
                },
                None,
            )
            .expect("filtered archived page");
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.items[0].id, filtered_id);
        assert!(filtered.next_cursor.is_none());
    }

    #[test]
    fn note_title_search_is_canonically_equivalent_without_rewriting_titles() {
        use crate::modules::note::{
            CreateNoteRequest, ListNotesRequest, NoteFormat, NoteReference, NoteSensitivity,
            NoteService,
        };

        let fixture = Fixture::new();
        let notes = NoteService::new(fixture.service.clone());
        let composed = "Café Résumé QA".to_owned();
        let decomposed = "Cafe\u{301} Re\u{301}sume\u{301} QA".to_owned();
        let create = |title: &str| {
            notes
                .create(CreateNoteRequest {
                    vault_id: None,
                    title: title.to_owned(),
                    content: SecretString::new("synthetic unicode note".to_owned()),
                    format: NoteFormat::Plain,
                    sensitivity: NoteSensitivity::Standard,
                    credential: None,
                    folder: None,
                    tags: vec![],
                    pinned: false,
                })
                .expect("create unicode note")
                .note_id
        };
        let composed_id = create(&composed);
        // Display text round-trips exactly as entered.
        let stored = notes
            .get_metadata(
                None,
                &NoteReference {
                    reference: composed_id.clone(),
                    credential: None,
                },
            )
            .expect("stored metadata");
        assert_eq!(stored.title, composed);

        let search = |query: &str| {
            notes
                .list_page(
                    &ListNotesRequest {
                        vault_id: None,
                        credential: None,
                        folder: None,
                        tags: vec![],
                        pinned_only: false,
                        query: Some(query.to_owned()),
                        include_archived: false,
                        sort: crate::modules::note::NoteSort::Updated,
                        limit: 50,
                    },
                    None,
                )
                .expect("search page")
                .total
        };
        for query in [
            composed.as_str(),
            decomposed.as_str(),
            "CAFÉ RÉSUMÉ",
            "cafe\u{301} re\u{301}sume\u{301}",
        ] {
            assert_eq!(search(query), 1, "query {query:?} must find the note");
        }
        assert_eq!(search("Cafe Resume QA"), 0, "search must not strip accents");

        // The canonically equivalent spelling is a distinct stored title:
        // search finds both, while exact-title resolution keeps its existing
        // uniqueness semantics.
        let decomposed_id = create(&decomposed);
        assert_eq!(search(&composed), 2);
        assert_eq!(
            notes
                .get_metadata(
                    None,
                    &NoteReference {
                        reference: composed.clone(),
                        credential: None,
                    },
                )
                .expect("exact composed resolution")
                .id,
            composed_id
        );
        assert_eq!(
            notes
                .get_metadata(
                    None,
                    &NoteReference {
                        reference: decomposed.clone(),
                        credential: None,
                    },
                )
                .expect("exact decomposed resolution")
                .id,
            decomposed_id
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn secure_note_history_duplicate_and_restore_are_revision_safe() {
        use crate::modules::note::{
            CreateNoteRequest, NoteFormat, NoteHistoryListRequest, NoteHistoryRestoreRequest,
            NoteHistoryVersionRequest, NoteReference, NoteSensitivity, NoteService,
            UpdateNoteRequest,
        };

        let fixture = Fixture::new();
        let notes = NoteService::new(fixture.service.clone());
        let reference = NoteReference {
            reference: "Runbook".into(),
            credential: None,
        };
        let created = notes
            .create(CreateNoteRequest {
                vault_id: None,
                title: "Runbook".into(),
                content: SecretString::new("version one"),
                format: NoteFormat::Markdown,
                sensitivity: NoteSensitivity::Sensitive,
                credential: None,
                folder: None,
                tags: vec![],
                pinned: false,
            })
            .expect("create sensitive note");
        assert_eq!(created.note_revision, 0);
        // Duplicate of a sensitive note requires explicit confirmation and
        // never returns plaintext to the caller.
        assert!(matches!(
            notes.duplicate(None, &reference, None, false),
            Err(CredentialError::ConfirmationRequired)
        ));
        let copy = notes
            .duplicate(None, &reference, None, true)
            .expect("confirmed duplicate");
        assert_eq!(copy.note_revision, 0);
        let copy_reference = NoteReference {
            reference: copy.note_id.clone(),
            credential: None,
        };
        let copy_metadata = notes
            .get_metadata(None, &copy_reference)
            .expect("copy metadata");
        assert_eq!(copy_metadata.title, "Runbook (copy)");
        assert_eq!(copy_metadata.sensitivity, "sensitive");
        assert!(matches!(
            notes.reveal_content(None, &copy_reference, false),
            Err(CredentialError::ConfirmationRequired)
        ));
        assert_eq!(
            notes
                .reveal_content(None, &copy_reference, true)
                .expect("copy reveal")
                .expose_secret(),
            "version one"
        );

        // Editing captures the prior state as history.
        notes
            .update(UpdateNoteRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 0,
                title: MaskedUpdate::Keep,
                content: MaskedUpdate::Replace(SecretString::new("version two")),
                format: MaskedUpdate::Keep,
                sensitivity: MaskedUpdate::Keep,
                folder: MaskedUpdate::Keep,
                tags: MaskedUpdate::Keep,
                pinned: MaskedUpdate::Keep,
                confirm_sensitivity_downgrade: false,
            })
            .expect("edit note");
        let history = notes
            .history_list(&NoteHistoryListRequest {
                vault_id: None,
                reference: reference.clone(),
                include_archived: false,
                limit: 10,
            })
            .expect("history list");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].source_revision, 0);
        assert_eq!(history[0].changed_fields, vec!["content".to_owned()]);
        // Historical reveal keeps the sensitive gate.
        assert!(matches!(
            notes.history_reveal(&NoteHistoryVersionRequest {
                vault_id: None,
                reference: reference.clone(),
                version_id: history[0].version_id.clone(),
                include_archived: false,
                confirmed: false,
            }),
            Err(CredentialError::ConfirmationRequired)
        ));
        let historical = notes
            .history_reveal(&NoteHistoryVersionRequest {
                vault_id: None,
                reference: reference.clone(),
                version_id: history[0].version_id.clone(),
                include_archived: false,
                confirmed: true,
            })
            .expect("confirmed history reveal");
        assert_eq!(historical.expose_secret(), "version one");

        // Restore creates a new revision; the pre-restore state is captured
        // as the next history entry (undo chain).
        let restored = notes
            .history_restore(&NoteHistoryRestoreRequest {
                vault_id: None,
                reference: reference.clone(),
                version_id: history[0].version_id.clone(),
                expected_revision: 1,
                confirmed: true,
                include_archived: false,
            })
            .expect("history restore");
        assert_eq!(restored.note_revision, 2);
        assert_eq!(
            notes
                .reveal_content(None, &reference, true)
                .expect("restored reveal")
                .expose_secret(),
            "version one"
        );
        let after_restore = notes
            .history_list(&NoteHistoryListRequest {
                vault_id: None,
                reference: reference.clone(),
                include_archived: false,
                limit: 10,
            })
            .expect("history after restore");
        assert_eq!(after_restore.len(), 2);
        assert_eq!(after_restore[0].change_category, "restoration");
        assert_eq!(after_restore[0].source_revision, 1);

        // Archiving keeps content reachable only through history/unarchive.
        notes
            .remove(None, &reference, 2, true)
            .expect("archive note");
        assert!(matches!(
            notes.get_metadata(None, &reference),
            Err(CredentialError::NotFound)
        ));
        let archived = notes.list_archived(None, None, 10).expect("archived list");
        assert_eq!(archived.len(), 1);
        assert!(matches!(
            notes.restore_archived(None, &reference, 3, false),
            Err(CredentialError::ConfirmationRequired)
        ));
        let unarchived = notes
            .restore_archived(None, &reference, 3, true)
            .expect("unarchive");
        assert_eq!(unarchived.note_revision, 4);
        assert_eq!(
            notes
                .reveal_content(None, &reference, true)
                .expect("unarchived reveal")
                .expose_secret(),
            "version one"
        );
        let final_history = notes
            .history_list(&NoteHistoryListRequest {
                vault_id: None,
                reference: reference.clone(),
                include_archived: true,
                limit: 10,
            })
            .expect("final history");
        // edit, restore, archive, unarchive transitions were all captured.
        assert!(final_history.len() >= 4);
    }

    #[test]
    fn archived_restore_resolves_only_archived_titles_when_a_live_twin_exists() {
        use crate::modules::note::{
            CreateNoteRequest, NoteFormat, NoteReference, NoteSensitivity, NoteService,
        };

        let fixture = Fixture::new();
        let notes = NoteService::new(fixture.service.clone());
        let reference = NoteReference {
            reference: "Shared runbook".into(),
            credential: None,
        };
        let create = |content: &str| {
            notes
                .create(CreateNoteRequest {
                    vault_id: None,
                    title: "Shared runbook".into(),
                    content: SecretString::new(content.to_owned()),
                    format: NoteFormat::Plain,
                    sensitivity: NoteSensitivity::Standard,
                    credential: None,
                    folder: None,
                    tags: vec![],
                    pinned: false,
                })
                .expect("create note")
                .note_id
        };

        let archived_id = create("archived twin");
        notes
            .remove(None, &reference, 0, true)
            .expect("archive first note");
        let live_id = create("live twin");

        // The archived lookup sees only the archived twin, and the mutation
        // that consumes its revision must use the same scope. Resolving
        // through live+archived rows here would be Ambiguous.
        let archived = notes
            .get_archived_metadata(None, &reference)
            .expect("archived title resolves despite live twin");
        assert_eq!(archived.id, archived_id);
        let restored = notes
            .restore_archived(None, &reference, archived.revision, true)
            .expect("restore archived twin despite live twin");
        assert_eq!(restored.note_id, archived_id);
        assert_eq!(restored.note_revision, 2);
        assert_ne!(restored.note_id, live_id);

        // Both titles are live again; default resolution remains fail-closed.
        assert_eq!(
            notes
                .list(&crate::modules::note::ListNotesRequest {
                    vault_id: None,
                    credential: None,
                    folder: None,
                    tags: vec![],
                    pinned_only: false,
                    query: None,
                    include_archived: false,
                    sort: crate::modules::note::NoteSort::Updated,
                    limit: 100,
                })
                .expect("live rows")
                .len(),
            2
        );
        assert!(matches!(
            notes.get_metadata(None, &reference),
            Err(CredentialError::Ambiguous)
        ));

        // Multiple archived matches remain intentionally ambiguous.
        notes
            .remove(
                None,
                &NoteReference {
                    reference: archived_id.clone(),
                    credential: None,
                },
                2,
                true,
            )
            .expect("re-archive first note");
        // One archived match is unambiguous even while another live twin
        // exists; only multiple archived matches fail closed.
        let still_archived = notes
            .get_archived_metadata(None, &reference)
            .expect("one archived match stays unambiguous");
        assert_eq!(still_archived.id, archived_id);
        assert_ne!(live_id, archived_id);
        notes
            .remove(
                None,
                &NoteReference {
                    reference: live_id,
                    credential: None,
                },
                0,
                true,
            )
            .expect("archive second note");
        assert!(matches!(
            notes.get_archived_metadata(None, &reference),
            Err(CredentialError::Ambiguous)
        ));
        assert!(matches!(
            notes.restore_archived(None, &reference, 1, true),
            Err(CredentialError::Ambiguous)
        ));
    }

    #[test]
    #[allow(clippy::too_many_lines)] // End-to-end history evidence keeps setup, tampering, and restoration assertions ordered.
    fn automatic_history_compare_and_restore_are_revision_safe() {
        let fixture = Fixture::new();
        let created = fixture
            .service
            .create_credential(login_create("history-login", "first-secret"))
            .expect("create credential");
        let reference = CredentialReference::Id(created.credential_id.clone());
        let updated = fixture
            .service
            .update_credential(UpdateCredentialRequest {
                vault_id: None,
                reference: reference.clone(),
                expected_revision: 0,
                name: MaskedUpdate::Keep,
                description: MaskedUpdate::Keep,
                tags: MaskedUpdate::Keep,
                expires_at: MaskedUpdate::Keep,
                rotation_interval_days: MaskedUpdate::Keep,
                field_updates: vec![FieldValueUpdate {
                    key: "password".into(),
                    value: MaskedUpdate::Replace(FieldValueInput::Secret(SecretString::new(
                        "second-secret".to_owned(),
                    ))),
                }],
            })
            .expect("meaningful update");
        assert_eq!(updated.credential_revision, 1);

        let (versions, total) = fixture
            .service
            .history_list(&HistoryListRequest {
                vault_id: None,
                reference: reference.clone(),
                offset: 0,
                limit: 50,
            })
            .expect("history list");
        assert_eq!(total, 1);
        assert_eq!(versions.len(), 1);
        let version = &versions[0];
        assert_eq!(version.source_revision, 0);
        assert!(version.restorable);
        assert!(!version.metadata_only);
        assert_eq!(version.changed_fields, vec!["password".to_owned()]);
        assert!(!version.change_summary.contains("first-secret"));

        let comparison = fixture
            .service
            .history_compare(&HistoryCompareRequest {
                vault_id: None,
                reference: reference.clone(),
                left: HistoryEndpoint::Version(version.version_id.clone()),
                right: HistoryEndpoint::Current,
            })
            .expect("comparison");
        let password = comparison
            .fields
            .iter()
            .find(|field| field.key == "password")
            .expect("password row");
        assert_eq!(password.status, FieldChangeStatus::Modified);
        let username = comparison
            .fields
            .iter()
            .find(|field| field.key == "username")
            .expect("username row");
        assert_eq!(username.status, FieldChangeStatus::Unchanged);
        let debug = format!("{comparison:?}");
        assert!(!debug.contains("first-secret"));
        assert!(!debug.contains("second-secret"));

        let denied = fixture.service.history_restore(&HistoryRestoreRequest {
            vault_id: None,
            reference: reference.clone(),
            version_id: version.version_id.clone(),
            expected_revision: 1,
            confirmed: false,
        });
        assert!(matches!(denied, Err(CredentialError::ConfirmationRequired)));
        let restored = fixture
            .service
            .history_restore(&HistoryRestoreRequest {
                vault_id: None,
                reference: reference.clone(),
                version_id: version.version_id.clone(),
                expected_revision: 1,
                confirmed: true,
            })
            .expect("confirmed complete restore");
        assert_eq!(restored.credential_revision, 2);
        let revealed = fixture
            .service
            .reveal_field(&RevealFieldRequest {
                vault_id: None,
                reference: reference.clone(),
                field_key: "password".into(),
                confirmed: true,
            })
            .expect("post-restore reveal");
        match revealed {
            RevealedFieldValue::Secret(secret) => {
                assert_eq!(secret.expose_secret(), "first-secret");
            }
            _ => panic!("password must reveal as a scalar"),
        }

        let (versions_after, total_after) = fixture
            .service
            .history_list(&HistoryListRequest {
                vault_id: None,
                reference: reference.clone(),
                offset: 0,
                limit: 50,
            })
            .expect("post-restore history list");
        assert_eq!(total_after, 2);
        assert!(versions_after.iter().any(|entry| {
            entry.restored_from_version.as_deref() == Some(version.version_id.as_str())
        }));

        let latest_before_selective = versions_after
            .iter()
            .find(|entry| entry.source_revision == 1)
            .expect("pre-restoration state snapshot");
        let selective = fixture
            .service
            .history_restore_fields(&HistoryRestoreFieldsRequest {
                vault_id: None,
                reference: reference.clone(),
                version_id: latest_before_selective.version_id.clone(),
                expected_revision: 2,
                field_keys: vec!["password".into()],
                confirmed: true,
            })
            .expect("selective restore");
        assert_eq!(selective.credential_revision, 3);
        let preview = fixture
            .service
            .history_preview_restore(&HistoryVersionRequest {
                vault_id: None,
                reference,
                version_id: version.version_id.clone(),
            })
            .expect("restore preview");
        assert_eq!(preview.current_revision, 3);
        assert_ne!(preview.warning, "");
    }

    #[test]
    fn vault_remove_revalidates_active_and_confirmation_inside_transition() {
        let fixture = Fixture::new();
        let vaults = crate::modules::vault::VaultService::new(fixture.service.clone());
        vaults
            .create("Work", false, false)
            .expect("create removable vault");
        let preview = vaults.preview_remove("Work").expect("preview removal");
        vaults.select("Work").expect("select work vault");
        let active_rejection = vaults
            .remove("Work", "Work", preview.expected_vault_revision)
            .expect_err("active-vault predicate must be rechecked inside the mutation");
        assert!(matches!(active_rejection, CredentialError::Validation(_)));
        vaults.select("Personal").expect("reselect initial vault");
        vaults
            .rename("Work", "Infrastructure")
            .expect("rename after preview");
        let stale_confirmation = vaults
            .remove("Infrastructure", "Work", preview.expected_vault_revision)
            .expect_err("stale confirmation name must be rejected inside the mutation");
        assert!(matches!(
            stale_confirmation,
            CredentialError::ConfirmationRequired
        ));
        vaults
            .remove(
                "Infrastructure",
                "Infrastructure",
                preview.expected_vault_revision,
            )
            .expect("current confirmation succeeds after revalidation");
    }

    #[test]
    fn default_vault_registry_update_observes_profile_registry_lock() {
        let fixture = Fixture::new();
        let vaults = crate::modules::vault::VaultService::new(fixture.service.clone());
        vaults.create("Work", false, false).expect("create vault");
        let lock_path = crate::shared::paths::ProtectedPathBuf::new(
            fixture.dir.join("config").join("profiles.json.lock"),
        )
        .expect("registry lock path");
        let held_lock = crate::infrastructure::locking::LocalLocking::new()
            .try_acquire(&lock_path, b"{\"ownerPid\":1,\"purpose\":\"test\"}")
            .expect("test registry lock acquisition");
        let contention = vaults
            .set_default("Work")
            .expect_err("registry update must not bypass a held registry lock");
        assert!(matches!(contention, CredentialError::VaultContention));
        drop(held_lock);
        vaults
            .set_default("Work")
            .expect("default update succeeds after lock release");
    }

    #[test]
    fn vault_create_select_rename_default_verify_and_remove_are_safe() {
        let fixture = Fixture::new();
        let vaults = crate::modules::vault::VaultService::new(fixture.service.clone());
        let created = vaults
            .create("Work", true, false)
            .expect("create second vault");
        assert_eq!(created.vault_revision, Some(0));
        let active = fixture.service.status().expect("status");
        assert_eq!(active.vault_id.as_deref(), Some(created.vault_id.as_str()));

        fixture
            .service
            .create_credential(login_create("vault-scoped-login", "vault-secret"))
            .expect("create in selected vault");
        let metadata = vaults
            .verify_integrity(Some("Work"))
            .expect("verify created vault");
        assert_eq!(metadata.credential_count, 1);
        assert!(metadata.active);
        assert!(!metadata.default);

        vaults
            .rename("Work", "Infrastructure")
            .expect("rename vault");
        let renamed = vaults
            .verify_integrity(Some("Infrastructure"))
            .expect("verify renamed vault");
        assert_eq!(renamed.id, created.vault_id);
        assert_eq!(renamed.name, "Infrastructure");

        let removal = vaults
            .preview_remove("Infrastructure")
            .expect("preview removal");
        assert!(removal.active_vault);
        assert_eq!(removal.vault.credential_count, 1);
        let active_remove = vaults.remove(
            "Infrastructure",
            "Infrastructure",
            removal.expected_vault_revision,
        );
        assert!(matches!(active_remove, Err(CredentialError::Validation(_))));

        vaults.select("Personal").expect("select initial vault");
        vaults.set_default("Personal").expect("set initial default");
        let stale = vaults.remove(
            "Infrastructure",
            "Infrastructure",
            removal.expected_vault_revision.saturating_add(1),
        );
        assert!(matches!(stale, Err(CredentialError::Conflict)));
        let removed = vaults
            .remove(
                "Infrastructure",
                "Infrastructure",
                removal.expected_vault_revision,
            )
            .expect("confirmed vault removal");
        assert_eq!(removed.vault_id, created.vault_id);
        let remaining = vaults.list().expect("list after removal");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].name, "Personal");
        assert!(remaining[0].default);
    }

    /// Regression for the multi-vault no-default lockout: a peer enrolled
    /// while the database held one vault must keep working after the owner
    /// creates a second vault. Unlock opens the authenticated catalog,
    /// listing works before any selection, credential operations refuse
    /// until a vault is chosen, explicit selection resolves directly and
    /// persists as the peer profile's own default, and reopening resolves
    /// that default in both directions.
    #[test]
    fn peer_profile_without_default_lists_and_selects_after_second_vault() {
        let fixture = Fixture::new();
        register_peer_profile(&fixture, "peer-b");

        // One-vault era: the peer resolves the sole vault without a default.
        let peer = relocked_service(&fixture, Some("peer-b"));
        let peer_status = peer.status().expect("peer status");
        assert!(!peer_status.locked);
        assert!(!peer_status.vault_selection_required);
        assert!(peer_status.vault_id.is_some());

        // The original owner creates a second vault. The owner's own
        // profile keeps its default; the peer's profile gains none.
        let owner_vaults = crate::modules::vault::VaultService::new(fixture.service.clone());
        let owner_status = fixture.service.status().expect("owner status");
        let personal_id = owner_status.vault_id.expect("owner vault id");
        let work = owner_vaults
            .create("Work", false, false)
            .expect("create second vault");

        // The peer now unlocks into the catalog: listing works, credential
        // reads refuse until a vault is selected.
        let peer = relocked_service(&fixture, Some("peer-b"));
        let peer_status = peer.status().expect("peer status after second vault");
        assert!(!peer_status.locked);
        assert!(peer_status.vault_selection_required);
        assert_eq!(peer_status.vault_id, None);
        let blocked = peer.list_credentials(&ListCredentialsRequest {
            vault_id: None,
            query: None,
            case_sensitive: false,
            tags: Vec::new(),
            tag_match: TagMatch::All,
            without_tags: false,
            folder: None,
            unfiled: false,
            include_descendants: false,
            include_removed: false,
            sort: CredentialSort::Name,
            direction: SortDirection::Ascending,
            offset: 0,
            limit: 10,
        });
        assert!(matches!(
            blocked,
            Err(CredentialError::VaultSelectionRequired)
        ));

        let peer_vaults = crate::modules::vault::VaultService::new(peer.clone());
        let listed = peer_vaults
            .list()
            .expect("peer lists vaults without a default");
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|vault| !vault.active && !vault.default));
        assert!(listed.iter().any(|vault| vault.id == personal_id));
        assert!(listed.iter().any(|vault| vault.id == work.vault_id));

        // Explicit selection by id resolves directly and persists default.
        let selected = peer_vaults.select(&work.vault_id).expect("select by id");
        assert_eq!(selected.id, work.vault_id);
        assert!(selected.active);
        peer_vaults
            .set_default(&work.vault_id)
            .expect("persist peer default");

        // Reopening the peer resolves the persisted default, and switching
        // to the other supported id round-trips the same way.
        let peer = relocked_service(&fixture, Some("peer-b"));
        let reopened = peer.status().expect("peer reopened status");
        assert_eq!(reopened.vault_id.as_deref(), Some(work.vault_id.as_str()));
        assert!(!reopened.vault_selection_required);
        let peer_vaults = crate::modules::vault::VaultService::new(peer.clone());
        peer_vaults
            .select(&personal_id)
            .expect("select other vault");
        peer_vaults
            .set_default(&personal_id)
            .expect("persist other default");
        let peer = relocked_service(&fixture, Some("peer-b"));
        assert_eq!(
            peer.status()
                .expect("peer final status")
                .vault_id
                .as_deref(),
            Some(personal_id.as_str())
        );
    }

    /// Regression: a profile registered fresh into an already multi-vault
    /// database (new owner profile, or a peer enrolled late) starts with no
    /// default and must still list, select either vault, and reopen into
    /// the persisted selection.
    #[test]
    fn fresh_profile_in_multi_vault_database_lists_and_selects() {
        let fixture = Fixture::new();
        let owner_vaults = crate::modules::vault::VaultService::new(fixture.service.clone());
        let owner_status = fixture.service.status().expect("owner status");
        let personal_id = owner_status.vault_id.expect("owner vault id");
        let work = owner_vaults
            .create("Work", false, false)
            .expect("create second vault");

        register_peer_profile(&fixture, "fresh-c");
        let fresh = relocked_service(&fixture, Some("fresh-c"));
        let status = fresh.status().expect("fresh status");
        assert!(!status.locked);
        assert!(status.vault_selection_required);
        assert_eq!(status.vault_id, None);

        let fresh_vaults = crate::modules::vault::VaultService::new(fresh.clone());
        let listed = fresh_vaults.list().expect("fresh profile lists vaults");
        assert_eq!(listed.len(), 2);

        fresh_vaults
            .select(&personal_id)
            .expect("select personal by id");
        fresh_vaults
            .set_default(&personal_id)
            .expect("persist personal default");
        let reopened = relocked_service(&fixture, Some("fresh-c"));
        assert_eq!(
            reopened
                .status()
                .expect("fresh reopened status")
                .vault_id
                .as_deref(),
            Some(personal_id.as_str())
        );

        let reopened_vaults = crate::modules::vault::VaultService::new(reopened);
        reopened_vaults
            .select(&work.vault_id)
            .expect("select work by id");
        reopened_vaults
            .set_default(&work.vault_id)
            .expect("persist work default");
        let reopened = relocked_service(&fixture, Some("fresh-c"));
        assert_eq!(
            reopened
                .status()
                .expect("fresh final status")
                .vault_id
                .as_deref(),
            Some(work.vault_id.as_str())
        );
    }

    struct CountingFileSystem {
        inner: LocalProtectedFileSystem,
        reads: AtomicUsize,
    }

    impl CountingFileSystem {
        fn new() -> Self {
            Self {
                inner: LocalProtectedFileSystem::new(),
                reads: AtomicUsize::new(0),
            }
        }

        fn reads(&self) -> usize {
            self.reads.load(Ordering::Relaxed)
        }

        fn reset(&self) {
            self.reads.store(0, Ordering::Relaxed);
        }
    }

    impl ProtectedFileSystemPort for CountingFileSystem {
        fn validate_new_file_destination(
            &self,
            path: &ProtectedPathBuf,
        ) -> Result<(), ProtectionError> {
            self.inner.validate_new_file_destination(path)
        }

        fn validate_file_path_shape(&self, path: &ProtectedPathBuf) -> Result<(), ProtectionError> {
            self.inner.validate_file_path_shape(path)
        }

        fn validate_new_file_destination_with_creatable_parent(
            &self,
            path: &ProtectedPathBuf,
        ) -> Result<(), ProtectionError> {
            self.inner
                .validate_new_file_destination_with_creatable_parent(path)
        }

        fn validate_creatable_directory_chain(
            &self,
            directory: &ProtectedPathBuf,
        ) -> Result<(), ProtectionError> {
            self.inner.validate_creatable_directory_chain(directory)
        }

        fn inspect_path(&self, path: &ProtectedPathBuf) -> Result<PathOccupant, ProtectionError> {
            self.inner.inspect_path(path)
        }

        fn create_owner_only_file(
            &self,
            path: &ProtectedPathBuf,
            bytes: &[u8],
        ) -> Result<(), ProtectionError> {
            self.inner.create_owner_only_file(path, bytes)
        }

        fn replace_owner_only_file(
            &self,
            path: &ProtectedPathBuf,
            bytes: &[u8],
        ) -> Result<(), ProtectionError> {
            self.inner.replace_owner_only_file(path, bytes)
        }

        fn read_owner_only_file(
            &self,
            path: &ProtectedPathBuf,
            maximum_bytes: u64,
        ) -> Result<Vec<u8>, ProtectionError> {
            self.reads.fetch_add(1, Ordering::Relaxed);
            self.inner.read_owner_only_file(path, maximum_bytes)
        }

        fn ensure_owner_only_directory(
            &self,
            path: &ProtectedPathBuf,
        ) -> Result<(), ProtectionError> {
            self.inner.ensure_owner_only_directory(path)
        }

        fn delete_regular_file(&self, path: &ProtectedPathBuf) -> Result<(), ProtectionError> {
            self.inner.delete_regular_file(path)
        }

        fn remove_empty_directory(&self, path: &ProtectedPathBuf) -> Result<(), ProtectionError> {
            self.inner.remove_empty_directory(path)
        }

        fn canonicalize_for_comparison(
            &self,
            path: &Path,
        ) -> Result<std::path::PathBuf, ProtectionError> {
            self.inner.canonicalize_for_comparison(path)
        }

        fn canonicalize_operational(
            &self,
            path: &Path,
        ) -> Result<std::path::PathBuf, ProtectionError> {
            self.inner.canonicalize_operational(path)
        }
    }

    #[test]
    fn file_store_snapshot_reads_parse_the_container_once() {
        let fixture = Fixture::new();
        let status = fixture.service.status().expect("status");
        let database_id = status.database_id.expect("database id");
        let vault_id = status.vault_id.expect("vault id");
        let path = ProtectedPathBuf::new(fixture.dir.join("trvaru.vault")).expect("protected path");
        let fs = CountingFileSystem::new();

        {
            let mut store = FileDatabaseStore::new(&fs, path.clone());
            let database = store
                .read_database(&database_id)
                .expect("database read")
                .expect("database present");
            let vaults = store.list_vaults(&database_id).expect("vault list");
            let vault = store
                .read_vault(&database_id, &vault_id)
                .expect("vault read")
                .expect("vault present");
            assert_eq!(database.id, database_id);
            assert_eq!(vault.id, vault_id);
            assert_eq!(vaults.len(), 1);
            assert_eq!(fs.reads(), 3, "the narrow reads parse three times");
        }

        {
            fs.reset();
            let mut store = FileDatabaseStore::new(&fs, path.clone());
            let (database, vaults) = store
                .read_database_with_vaults(&database_id)
                .expect("snapshot read")
                .expect("snapshot present");
            assert_eq!(database.id, database_id);
            assert_eq!(vaults.len(), 1);
            assert_eq!(fs.reads(), 1, "the snapshot parses the container once");
        }

        {
            fs.reset();
            let mut store = FileDatabaseStore::new(&fs, path);
            let result = store
                .read_database_and_vault(&database_id, &vault_id)
                .expect("paired read");
            let DatabaseVaultRead::Found { database, vault } = result else {
                panic!("expected paired records");
            };
            assert_eq!(database.id, database_id);
            assert_eq!(vault.id, vault_id);
            assert_eq!(fs.reads(), 1, "the paired read parses the container once");
        }
    }

    #[test]
    fn missing_local_artifacts_are_reported_as_missing_not_authentication() {
        let fixture = Fixture::new();
        fixture.service.lock().expect("lock initialized fixture");

        let config_dir = fixture.dir.join("config").to_string_lossy().into_owned();
        let unlock = |service: &CredentialService| {
            service.unlock(&UnlockRequest {
                passphrase: SecretString::new("owner-passphrase-16+".to_owned()),
                profile_id: None,
                config_dir: Some(config_dir.clone()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
        };

        // Owner key removed first: unlock must identify the missing artifact
        // instead of blaming the (correct) passphrase.
        let key_file = fixture.dir.join("trvaru.key");
        std::fs::remove_file(&key_file).expect("remove owner key fixture");
        assert!(
            matches!(
                unlock(&fixture.service),
                Err(CredentialError::ArtifactMissing)
            ),
            "absent owner key file must not collapse into authentication failure"
        );

        // Restore the key by rebuilding the fixture artifacts is not possible
        // without reinitializing; use a fresh fixture for the vault-file case.
        drop(fixture);
        let fixture = Fixture::new();
        fixture.service.lock().expect("lock second fixture");
        let config_dir = fixture.dir.join("config").to_string_lossy().into_owned();
        std::fs::remove_file(fixture.dir.join("trvaru.vault")).expect("remove vault fixture");
        let error = fixture
            .service
            .unlock(&UnlockRequest {
                passphrase: SecretString::new("owner-passphrase-16+".to_owned()),
                profile_id: None,
                config_dir: Some(config_dir),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .expect_err("absent vault file must not unlock");
        assert!(
            matches!(error, CredentialError::ArtifactMissing),
            "absent vault file must be ArtifactMissing, got {error:?}"
        );
    }

    struct FailingClipboard;

    impl crate::modules::credential::clipboard::ClipboardPort for FailingClipboard {
        fn copy_text(
            &self,
            _text: &SecretString,
            _clear_after_seconds: Option<u64>,
        ) -> Result<(), CredentialError> {
            Err(CredentialError::Unsupported)
        }
    }

    fn unlocked_service(dir: &std::path::Path) -> CredentialService {
        let service = CredentialService::new(
            Arc::new(RustCryptoPrimitives::new()),
            Arc::new(LocalProtectedFileSystem::new()),
            Arc::new(LocalDatabaseStoreFactory::new()),
            Arc::new(crate::core::types::time::SystemClock),
            Arc::new(crate::infrastructure::locking::LocalLocking::new()),
        );
        service
            .unlock(&UnlockRequest {
                passphrase: SecretString::new("owner-passphrase-16+".to_string()),
                profile_id: None,
                config_dir: Some(dir.join("config").to_string_lossy().into_owned()),
                vault_id: None,
                database_url: None,
                allow_insecure_transport: false,
            })
            .expect("unlock extra service");
        service
    }

    fn list_usage_events(
        usage: &crate::modules::activity::UsageService,
    ) -> Vec<crate::modules::activity::UsageEventOutput> {
        usage
            .list_events(&crate::modules::activity::UsageListRequest {
                limit: 200,
                ..Default::default()
            })
            .expect("list usage events")
            .events
    }

    fn count_event_type(
        events: &[crate::modules::activity::UsageEventOutput],
        event_type: &str,
    ) -> usize {
        events
            .iter()
            .filter(|event| event.event_type == event_type)
            .count()
    }

    /// Credential disclosure seam: denied and failed-clipboard operations
    /// record nothing; successful reveal/copy record exactly one
    /// value-free event each.
    #[test]
    fn credential_disclosures_record_once_and_never_carry_values() {
        use crate::modules::activity::UsageService;
        use crate::modules::credential::service::CopyFieldRequest;

        let fixture = Fixture::new();
        let created = fixture
            .service
            .create_credential(login_create("disclosure-check", "synthetic-password"))
            .expect("create credential");
        let credential_id = created.credential_id;
        let reference = CredentialReference::Id(credential_id.clone());
        let usage = UsageService::new(fixture.service.clone());

        // Unconfirmed reveal is denied before recording.
        assert!(matches!(
            fixture.service.reveal_field(&RevealFieldRequest {
                vault_id: None,
                reference: reference.clone(),
                field_key: "password".into(),
                confirmed: false,
            }),
            Err(CredentialError::ConfirmationRequired)
        ));
        assert_eq!(
            count_event_type(&list_usage_events(&usage), "credential-reveal"),
            0
        );

        // Confirmed reveal records exactly one event keyed by field only.
        fixture
            .service
            .reveal_field(&RevealFieldRequest {
                vault_id: None,
                reference: reference.clone(),
                field_key: "password".into(),
                confirmed: true,
            })
            .expect("confirmed reveal");
        let events = list_usage_events(&usage);
        assert_eq!(count_event_type(&events, "credential-reveal"), 1);
        let reveal_event = events
            .iter()
            .find(|event| event.event_type == "credential-reveal")
            .expect("reveal event");
        assert_eq!(
            reveal_event.credential_id.as_deref(),
            Some(credential_id.as_str())
        );
        let metadata = reveal_event.metadata.clone().expect("field key metadata");
        assert_eq!(
            metadata.get("fieldKey").and_then(|v| v.as_str()),
            Some("password")
        );
        assert!(
            !serde_json::to_string(&events)
                .expect("serialize events")
                .contains("synthetic-password"),
            "usage events must never carry the revealed value"
        );

        // Failed clipboard write records nothing; a working clipboard
        // records exactly once.
        let mut copier = unlocked_service(&fixture.dir);
        copier.set_clipboard_port(Arc::new(FailingClipboard));
        let copy_request = |confirmed| CopyFieldRequest {
            vault_id: None,
            reference: reference.clone(),
            field_key: "password".into(),
            confirmed,
            auto_clear_seconds: None,
        };
        assert!(copier.copy_field(&copy_request(true)).is_err());
        assert_eq!(
            count_event_type(&list_usage_events(&usage), "credential-copy"),
            0
        );
        copier.set_clipboard_port(Arc::new(RecordingClipboard {
            copied: std::sync::Mutex::new(None),
        }));
        copier
            .copy_field(&copy_request(true))
            .expect("confirmed copy");
        assert_eq!(
            count_event_type(&list_usage_events(&usage), "credential-copy"),
            1
        );
    }

    /// Note disclosure seam: unconfirmed sensitive reveal records nothing;
    /// confirmed reveal and copy each record exactly one value-free event.
    #[test]
    fn note_disclosures_record_once_and_never_carry_values() {
        use crate::modules::activity::UsageService;
        use crate::modules::note::{
            CreateNoteRequest, NoteFormat, NoteReference, NoteSensitivity, NoteService,
        };

        let fixture = Fixture::new();
        let usage = UsageService::new(fixture.service.clone());
        let mut note_credentials = unlocked_service(&fixture.dir);
        note_credentials.set_clipboard_port(Arc::new(RecordingClipboard {
            copied: std::sync::Mutex::new(None),
        }));
        let notes = NoteService::new(Arc::new(note_credentials));
        notes
            .create(CreateNoteRequest {
                vault_id: None,
                title: "Disclosure note".into(),
                content: SecretString::new("note-canary-body".to_owned()),
                format: NoteFormat::Markdown,
                sensitivity: NoteSensitivity::Sensitive,
                credential: None,
                folder: None,
                tags: Vec::new(),
                pinned: false,
            })
            .expect("create note");
        let note_reference = NoteReference {
            reference: "Disclosure note".into(),
            credential: None,
        };
        assert!(matches!(
            notes.reveal_content(None, &note_reference, false),
            Err(CredentialError::ConfirmationRequired)
        ));
        assert_eq!(
            count_event_type(&list_usage_events(&usage), "note-reveal"),
            0
        );
        notes
            .reveal_content(None, &note_reference, true)
            .expect("confirmed note reveal");
        notes
            .copy_content(None, &note_reference, true, None)
            .expect("confirmed note copy");
        let events = list_usage_events(&usage);
        assert_eq!(count_event_type(&events, "note-reveal"), 1);
        assert_eq!(count_event_type(&events, "note-copy"), 1);
        assert!(
            !serde_json::to_string(&events)
                .expect("serialize events")
                .contains("note-canary-body"),
            "usage events must never carry note content"
        );
    }
}
