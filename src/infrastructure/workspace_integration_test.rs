//! End-to-end portable workspace lifecycle tests under repository-controlled
//! temporary directories. This integration test lives in infrastructure
//! because it intentionally exercises concrete cryptographic, filesystem,
//! locking, and storage adapters, exactly like the onboarding integration test.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use crate::core::types::time::SystemClock;
    use crate::infrastructure::crypto::RustCryptoPrimitives;
    use crate::infrastructure::filesystem::LocalProtectedFileSystem;
    use crate::infrastructure::locking::LocalLocking;
    use crate::infrastructure::storage::LocalDatabaseStoreFactory;
    use crate::modules::credential::service::CredentialService;
    use crate::modules::onboarding::application::OnboardingService;
    use crate::modules::workspace::{
        CreateWorkspaceRequest, ExportMode, ImportActivationFailure, ImportRequest, ImportStatus,
        LocalWorkspaceRegistry, OpenWorkspaceRequest, RelocateWorkspaceRequest,
        WorkspaceExportRequest, WorkspaceFailure, WorkspaceService,
    };
    use crate::security::protection::{LockPort, ProtectedFileSystemPort};
    use crate::security::secrets::SecretString;
    use crate::shared::paths::ProtectedPathBuf;
    use crate::shared::serialization::canonical_json;

    const MASTER: &str = "owner-passphrase-16+";
    const RECOVERY: &str = "recovery-passphrase-16+";

    fn test_dir(prefix: &str) -> PathBuf {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = format!(
            "{prefix}-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
            NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(unique);
        std::fs::create_dir_all(&dir).expect("create test dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
                .expect("chmod test dir");
        }
        dir
    }

    struct Fixture {
        dir: PathBuf,
        service: WorkspaceService,
        locking: Arc<LocalLocking>,
        fs: Arc<LocalProtectedFileSystem>,
        credential: Arc<CredentialService>,
        vault: crate::modules::vault::VaultService,
    }

    fn fixture(prefix: &str) -> Fixture {
        let dir = test_dir(prefix);
        let crypto = Arc::new(RustCryptoPrimitives::new());
        let fs = Arc::new(LocalProtectedFileSystem::new());
        let locking = Arc::new(LocalLocking::new());
        let stores = Arc::new(LocalDatabaseStoreFactory::new());
        let clock = Arc::new(SystemClock);
        let onboarding = Arc::new(OnboardingService::new(
            crypto.clone(),
            fs.clone(),
            locking.clone(),
            stores.clone(),
            clock.clone(),
        ));
        let credential = Arc::new(CredentialService::new(
            crypto.clone(),
            fs.clone(),
            stores.clone(),
            clock.clone(),
            locking.clone(),
        ));
        let local_base = dir.join("local-config");
        std::fs::create_dir_all(&local_base).expect("local config");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&local_base);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&local_base, std::fs::Permissions::from_mode(0o700))
                .expect("chmod local config");
        }
        let service = WorkspaceService::new(
            fs.clone(),
            locking.clone(),
            crypto,
            stores.clone(),
            clock,
            onboarding,
            credential.clone(),
            LocalWorkspaceRegistry::new(fs.clone(), locking.clone(), local_base),
        );
        let vault = crate::modules::vault::VaultService::new(credential.clone());
        Fixture {
            dir,
            service,
            locking,
            fs,
            credential,
            vault,
        }
    }

    fn create_request(path: &Path) -> CreateWorkspaceRequest {
        CreateWorkspaceRequest {
            path: path.to_path_buf(),
            key_path: None,
            recovery_path: None,
            label: "Lifecycle".into(),
            vault_name: "Personal".into(),
            profile_id: None,
            master_passphrase: SecretString::new(MASTER),
            master_confirmation: SecretString::new(MASTER),
            recovery_passphrase: SecretString::new(RECOVERY),
            recovery_confirmation: SecretString::new(RECOVERY),
        }
    }

    fn owner_key(path: &Path) -> PathBuf {
        path.join("keys").join("owner.key")
    }

    fn archive_names(path: &Path) -> Vec<String> {
        let file = std::fs::File::open(path).expect("archive");
        let mut archive = zip::ZipArchive::new(file).expect("zip");
        let mut names = Vec::new();
        for position in 0..archive.len() {
            let entry = archive.by_index(position).expect("entry");
            names.push(entry.name().expect("name").into_owned());
        }
        names.sort();
        names
    }

    #[test]
    #[allow(clippy::too_many_lines)] // End-to-end scenario kept in one narrative.
    fn workspace_lifecycle_create_open_verify_export_import_move() {
        let fixture = fixture("workspace-lifecycle");
        // Unicode root proves no ASCII-only assumption in layout or manifest.
        let workspace_path = fixture.dir.join("Vältträum Workspace");
        let created = fixture
            .service
            .create(&create_request(&workspace_path))
            .expect("create workspace");
        assert!(created.workspace_id.starts_with("ws_"));
        assert!(created.active);
        assert!(created.owner_key_present);
        for relative in [
            "manifest.json",
            "config/profiles.json",
            "storage/data.db",
            "keys/owner.key.database-anchor",
            "keys/owner.key",
            "recovery/recovery-kit.json",
        ] {
            assert!(workspace_path.join(relative).exists(), "missing {relative}");
        }

        let passphrase = SecretString::new(MASTER);
        let opened = fixture
            .service
            .open(&OpenWorkspaceRequest {
                path: workspace_path.clone(),
                key_path: None,
                passphrase: Some(SecretString::new(MASTER)),
                vault_id: None,
                activate: true,
            })
            .expect("open workspace");
        assert!(opened.unlocked);
        assert_eq!(opened.workspace_id, created.workspace_id);

        let info = fixture.service.info(Some(&workspace_path)).expect("info");
        assert_eq!(info.workspace_id, created.workspace_id);
        assert!(info.storage_present);
        assert!(info.anchor_present);
        assert!(!info.corrupted);
        assert_eq!(info.owner_key_status, "match");
        assert_eq!(info.vault_count, Some(1));

        let verification = fixture
            .service
            .verify(Some(&workspace_path), Some(&passphrase))
            .expect("verify");
        assert!(
            verification.ok,
            "verification failed: {:?}",
            verification.checks
        );
        assert!(verification.unlocked);
        assert!(verification.authenticated);
        assert_eq!(verification.mode, "authenticated");
        assert!(
            verification
                .checks
                .iter()
                .any(|check| check.name == "authentication" && check.status == "pass")
        );

        // Structural-only verification (no passphrase) succeeds without
        // authentication but is explicitly labeled as such.
        let structural = fixture
            .service
            .verify(Some(&workspace_path), None)
            .expect("structural verify");
        assert!(
            structural.ok,
            "structural verify failed: {:?}",
            structural.checks
        );
        assert!(!structural.unlocked);
        assert!(!structural.authenticated);
        assert_eq!(structural.mode, "structural");
        assert!(
            structural
                .checks
                .iter()
                .any(|check| check.name == "authentication" && check.status == "skipped")
        );

        let listed = fixture.service.list().expect("list");
        assert!(
            listed
                .iter()
                .any(|entry| entry.workspace_id == created.workspace_id && entry.active)
        );

        // Snapshot lock conflicts with the storage engine's own mutation lock.
        let lock_path = workspace_path.join("storage").join("data.db.lock");
        let guard = fixture
            .locking
            .try_acquire(
                &ProtectedPathBuf::new(lock_path).expect("lock path"),
                b"{\"ownerPid\":1,\"purpose\":\"test\"}",
            )
            .expect("hold store lock");
        let blocked = fixture
            .service
            .export(&WorkspaceExportRequest {
                workspace: Some(workspace_path.clone()),
                output: fixture.dir.join("blocked.zip"),
                mode: ExportMode::Encrypted,
                overwrite: false,
            })
            .expect_err("export must conflict while the store is locked");
        assert_eq!(blocked.kind(), WorkspaceFailure::Conflict);
        drop(guard);

        let encrypted_archive = fixture.dir.join("workspace-encrypted.zip");
        let exported = fixture
            .service
            .export(&WorkspaceExportRequest {
                workspace: Some(workspace_path.clone()),
                output: encrypted_archive.clone(),
                mode: ExportMode::Encrypted,
                overwrite: false,
            })
            .expect("export");
        assert!(exported.files > 0);
        let names = archive_names(&encrypted_archive);
        assert!(names.iter().any(|name| name == "manifest.json"));
        assert!(names.iter().any(|name| name == "trvaru-export.json"));
        assert!(names.iter().any(|name| name.starts_with("storage/data.db")));
        assert!(!names.iter().any(|name| name == "keys/owner.key"));
        assert!(
            names
                .iter()
                .any(|name| name == "keys/owner.key.database-anchor")
        );
        assert!(!names.iter().any(|name| name.starts_with("recovery/")));

        let recovery_archive = fixture.dir.join("workspace-recovery.zip");
        fixture
            .service
            .export(&WorkspaceExportRequest {
                workspace: Some(workspace_path.clone()),
                output: recovery_archive.clone(),
                mode: ExportMode::Recovery,
                overwrite: false,
            })
            .expect("recovery export");
        let recovery_names = archive_names(&recovery_archive);
        assert!(
            recovery_names
                .iter()
                .any(|name| name == "recovery/recovery-kit.json")
        );
        assert!(!recovery_names.iter().any(|name| name == "keys/owner.key"));

        let restored = fixture.dir.join("Restored");
        let imported = fixture
            .service
            .import(&ImportRequest {
                archive: encrypted_archive.clone(),
                destination: restored.clone(),
                open_after: false,
                key_path: None,
            })
            .expect("import");
        assert_eq!(imported.workspace_id, created.workspace_id);
        assert!(restored.join("manifest.json").exists());
        assert_eq!(imported.status, ImportStatus::Imported);
        assert!(!imported.activation_requested);
        assert!(!imported.activated);
        assert!(!imported.opened);
        assert_eq!(imported.activation_failure, None);

        // Reopening the imported copy uses the original external owner key.
        // (Parked below for the separate-machine scenarios; reopened_moved
        // uses the parked path.)
        let reopened = fixture
            .service
            .open(&OpenWorkspaceRequest {
                path: restored.clone(),
                key_path: Some(owner_key(&workspace_path)),
                passphrase: Some(SecretString::new(MASTER)),
                vault_id: None,
                activate: true,
            })
            .expect("open imported workspace");
        assert!(reopened.unlocked);
        assert_eq!(reopened.workspace_id, created.workspace_id);

        // Requested activation without the separately stored owner key:
        // the verified files are preserved, but the receipt must say
        // plainly that activation did not happen, with a typed reason.
        // Park the source key first: this fixture's local registry knows
        // its registered location, so leaving it in place would let key
        // discovery find it — exactly what cannot happen when the archive
        // is transferred to a machine that never had the key.
        let parked_owner_key = fixture.dir.join("parked-owner.key");
        std::fs::rename(owner_key(&workspace_path), &parked_owner_key)
            .expect("park source owner key");
        let keyless = fixture.dir.join("KeylessRequestedOpen");
        let keyless_receipt = fixture
            .service
            .import(&ImportRequest {
                archive: encrypted_archive.clone(),
                destination: keyless.clone(),
                open_after: true,
                key_path: None,
            })
            .expect("keyless requested-open import preserves files");
        assert!(keyless.join("manifest.json").exists());
        assert!(keyless.join("storage").join("data.db").exists());
        assert_eq!(keyless_receipt.status, ImportStatus::ImportedNotOpened);
        assert_eq!(keyless_receipt.status.as_str(), "imported-not-opened");
        assert!(keyless_receipt.activation_requested);
        assert!(!keyless_receipt.activated);
        assert!(!keyless_receipt.opened);
        assert!(!keyless_receipt.owner_key_present);
        assert_eq!(
            keyless_receipt.activation_failure,
            Some(ImportActivationFailure::Missing)
        );

        // A wrong owner key is a different failure than a missing one, and
        // must be reported distinctly instead of a generic not-opened.
        let original_key = std::fs::read_to_string(&parked_owner_key)
            .expect("read owner key for wrong-key fixture");
        let database_line = original_key
            .lines()
            .find(|line| line.starts_with("Database-ID: "))
            .expect("database id line");
        let database_id = database_line.trim_start_matches("Database-ID: ");
        let mut changed_id = database_id.to_owned();
        let replacement = if changed_id.ends_with('0') { '1' } else { '0' };
        changed_id.pop();
        changed_id.push(replacement);
        let wrong_key_path = fixture.dir.join("wrong-import.key");
        fixture
            .fs
            .create_owner_only_file(
                &ProtectedPathBuf::new(wrong_key_path.clone()).expect("wrong key path"),
                original_key.replace(database_id, &changed_id).as_bytes(),
            )
            .expect("write wrong owner key");
        let wrong_key_dest = fixture.dir.join("WrongKeyRequestedOpen");
        let wrong_receipt = fixture
            .service
            .import(&ImportRequest {
                archive: encrypted_archive.clone(),
                destination: wrong_key_dest.clone(),
                open_after: true,
                key_path: Some(wrong_key_path),
            })
            .expect("wrong-key requested-open import preserves files");
        assert!(wrong_key_dest.join("manifest.json").exists());
        assert_eq!(wrong_receipt.status, ImportStatus::ImportedNotOpened);
        assert!(wrong_receipt.activation_requested);
        assert!(!wrong_receipt.activated);
        assert_eq!(
            wrong_receipt.activation_failure,
            Some(ImportActivationFailure::Incorrect)
        );

        // Supplying the correct separately stored owner key completes the
        // requested activation.
        let keyed = fixture.dir.join("KeyedRequestedOpen");
        let keyed_receipt = fixture
            .service
            .import(&ImportRequest {
                archive: encrypted_archive.clone(),
                destination: keyed.clone(),
                open_after: true,
                key_path: Some(parked_owner_key.clone()),
            })
            .expect("keyed requested-open import");
        assert!(keyed.join("manifest.json").exists());
        assert_eq!(keyed_receipt.status, ImportStatus::ImportedAndOpened);
        assert_eq!(keyed_receipt.status.as_str(), "imported-and-opened");
        assert!(keyed_receipt.activation_requested);
        assert!(keyed_receipt.activated);
        assert!(keyed_receipt.opened);
        assert!(keyed_receipt.owner_key_present);
        assert_eq!(keyed_receipt.activation_failure, None);

        // Restore the source key for the remaining relocation scenario:
        // the requested-open imports above materialized runtime registry
        // state against the parked path, so the original location is the
        // valid reopen path again from here.
        std::fs::rename(&parked_owner_key, owner_key(&workspace_path))
            .expect("restore source owner key");

        let moved = fixture.dir.join("Moved");
        let relocation = fixture
            .service
            .relocate(&RelocateWorkspaceRequest {
                source: Some(restored.clone()),
                destination: moved.clone(),
                remove_source: true,
                confirmed: true,
            })
            .expect("relocate");
        assert!(relocation.verified);
        assert!(relocation.source_removed);
        assert!(!restored.exists());
        let reopened_moved = fixture
            .service
            .open(&OpenWorkspaceRequest {
                path: moved.clone(),
                key_path: Some(owner_key(&workspace_path)),
                passphrase: Some(SecretString::new(MASTER)),
                vault_id: None,
                activate: true,
            })
            .expect("open moved workspace");
        assert!(reopened_moved.active);

        // A tampered archive is rejected and leaves no destination behind.
        let mut bytes = std::fs::read(&encrypted_archive).expect("archive bytes");
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        let tampered = fixture.dir.join("tampered.zip");
        fixture
            .fs
            .create_owner_only_file(
                &ProtectedPathBuf::new(tampered.clone()).expect("tampered path"),
                &bytes,
            )
            .expect("write tampered");
        let tampered_destination = fixture.dir.join("Tampered");
        let error = fixture
            .service
            .import(&ImportRequest {
                archive: tampered,
                destination: tampered_destination.clone(),
                open_after: false,
                key_path: None,
            })
            .expect_err("tampered archive must fail");
        assert!(!tampered_destination.exists());
        assert!(matches!(
            error.kind(),
            WorkspaceFailure::Corrupted | WorkspaceFailure::Unsafe
        ));
    }

    #[test]
    #[allow(clippy::too_many_lines)] // End-to-end scenario kept in one narrative.
    fn workspace_key_classification_and_manifest_versioning() {
        let fixture = fixture("workspace-key-errors");
        let workspace_path = fixture.dir.join("Keys");
        let created = fixture
            .service
            .create(&create_request(&workspace_path))
            .expect("create workspace");

        // A structurally valid key for a different database identity.
        let original = std::fs::read_to_string(owner_key(&workspace_path)).expect("owner key");
        let line = original
            .lines()
            .find(|line| line.starts_with("Database-ID: "))
            .expect("database id line");
        let database_id = line.trim_start_matches("Database-ID: ");
        let mut changed = database_id.to_owned();
        let replacement = if changed.ends_with('0') { '1' } else { '0' };
        changed.pop();
        changed.push(replacement);
        let wrong = original.replace(database_id, &changed);
        let wrong_path = fixture.dir.join("wrong.key");
        fixture
            .fs
            .create_owner_only_file(
                &ProtectedPathBuf::new(wrong_path.clone()).expect("wrong key path"),
                wrong.as_bytes(),
            )
            .expect("wrong key");

        let mismatch = fixture
            .service
            .open(&OpenWorkspaceRequest {
                path: workspace_path.clone(),
                key_path: Some(wrong_path),
                passphrase: None,
                vault_id: None,
                activate: false,
            })
            .expect_err("wrong key must be classified");
        assert_eq!(mismatch.kind(), WorkspaceFailure::IncorrectOwnerKey);

        // Move the key directory away entirely.
        let keys_dir = workspace_path.join("keys");
        let parked = fixture.dir.join("parked-keys");
        if keys_dir.exists() {
            std::fs::rename(&keys_dir, &parked).expect("park keys");
        }
        let missing = fixture
            .service
            .open(&OpenWorkspaceRequest {
                path: workspace_path.clone(),
                key_path: None,
                passphrase: None,
                vault_id: None,
                activate: false,
            })
            .expect_err("missing key must be classified");
        assert_eq!(missing.kind(), WorkspaceFailure::MissingOwnerKey);

        // Restore the key and prove an unsupported manifest version is its own
        // category rather than a generic corruption.
        std::fs::rename(&parked, &keys_dir).expect("restore keys");
        let manifest_path = workspace_path.join("manifest.json");
        let original_manifest = std::fs::read(&manifest_path).expect("manifest");
        let mut value: serde_json::Value =
            serde_json::from_slice(&original_manifest).expect("manifest json");
        value["version"] = serde_json::json!(99);
        let mut bytes = canonical_json(&value).expect("canonical").into_bytes();
        bytes.push(b'\n');
        std::fs::write(&manifest_path, &bytes).expect("write manifest");
        let unsupported = fixture
            .service
            .open(&OpenWorkspaceRequest {
                path: workspace_path.clone(),
                key_path: None,
                passphrase: None,
                vault_id: None,
                activate: false,
            })
            .expect_err("unsupported version");
        assert_eq!(unsupported.kind(), WorkspaceFailure::UnsupportedVersion);
        std::fs::write(&manifest_path, &original_manifest).expect("restore manifest");

        // Corrupted encrypted storage is distinct from a key problem.
        let data_file = workspace_path.join("storage").join("data.db");
        let mut data = std::fs::read(&data_file).expect("data");
        let last = data.len() - 1;
        data[last] ^= 0xff;
        std::fs::write(&data_file, &data).expect("corrupt data");
        let corrupted = fixture
            .service
            .info(Some(&workspace_path))
            .expect("info reports corruption");
        assert!(corrupted.corrupted);
        assert_eq!(corrupted.workspace_id, created.workspace_id);
    }

    #[test]
    fn workspace_verify_requires_key_when_authentication_is_requested() {
        let fixture = fixture("workspace-verify-auth");
        let workspace_path = fixture.dir.join("VerifyAuth");
        fixture
            .service
            .create(&create_request(&workspace_path))
            .expect("create workspace");

        // Simulate a transferred workspace whose separate owner key did not
        // travel with it: park only the key file (the revision anchor stays,
        // exactly like an encrypted export that excludes the key itself).
        let key_file = workspace_path.join("keys").join("owner.key");
        let parked = fixture.dir.join("parked-owner.key");
        std::fs::rename(&key_file, &parked).expect("park owner key");

        // Requested authentication without a key must fail, not silently
        // degrade to structural success, and must name the recovery path.
        let requested = fixture
            .service
            .verify(Some(&workspace_path), Some(&SecretString::new(MASTER)))
            .expect("verify returns a report");
        assert!(
            !requested.ok,
            "missing-key authenticated verify must fail: {:?}",
            requested.checks
        );
        assert!(!requested.unlocked);
        assert!(!requested.authenticated);
        assert_eq!(requested.mode, "authenticated");
        let authentication = requested
            .checks
            .iter()
            .find(|check| check.name == "authentication")
            .expect("authentication check");
        assert_eq!(authentication.status, "fail");
        assert!(
            authentication.detail.contains(
                "no owner key was found; restore it, pass its path, or register its location"
            ),
            "detail must carry owner-key instructions: {}",
            authentication.detail
        );

        // Structural-only verification stays available and succeeds, clearly
        // labeled as structural with authentication skipped.
        let structural = fixture
            .service
            .verify(Some(&workspace_path), None)
            .expect("structural verify");
        assert!(
            structural.ok,
            "structural verify without key must pass: {:?}",
            structural.checks
        );
        assert!(!structural.authenticated);
        assert_eq!(structural.mode, "structural");
        assert!(
            structural
                .checks
                .iter()
                .any(|check| check.name == "authentication" && check.status == "skipped")
        );

        // Restoring the key makes authenticated verification pass again, and
        // a wrong passphrase still fails authentication.
        std::fs::rename(&parked, &key_file).expect("restore owner key");
        let wrong = fixture
            .service
            .verify(
                Some(&workspace_path),
                Some(&SecretString::new("wrong-passphrase-16+")),
            )
            .expect("verify with wrong passphrase");
        assert!(!wrong.ok);
        assert!(!wrong.authenticated);
        assert!(
            wrong
                .checks
                .iter()
                .any(|check| check.name == "authentication" && check.status == "fail")
        );

        let right = fixture
            .service
            .verify(Some(&workspace_path), Some(&SecretString::new(MASTER)))
            .expect("verify with correct passphrase");
        assert!(right.ok, "verify failed: {:?}", right.checks);
        assert!(right.authenticated);
        assert_eq!(right.mode, "authenticated");
    }

    #[test]
    #[allow(clippy::too_many_lines)] // End-to-end scenario kept in one narrative.
    fn legacy_installation_migrates_into_workspace_idempotently() {
        use crate::modules::database::documents::container_from_bytes;
        use crate::modules::profile::registry::{
            ProfileEntry, ProfileRegistry, ProfileStorage, registry_to_bytes,
        };
        use crate::modules::workspace::MigrateWorkspaceRequest;

        let fixture = fixture("workspace-migration");
        let source = fixture.dir.join("Source Workspace");
        fixture
            .service
            .create(&create_request(&source))
            .expect("source workspace");

        // Build a legacy-layout installation from the same encrypted identity.
        let legacy = fixture.dir.join("legacy-config");
        std::fs::create_dir_all(&legacy).expect("legacy dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&legacy);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&legacy, std::fs::Permissions::from_mode(0o700))
                .expect("chmod legacy");
        }
        let source_key = owner_key(&source);
        let source_data = source.join("storage").join("data.db");
        let source_anchor =
            PathBuf::from(format!("{}.database-anchor", source_key.to_string_lossy()));
        let legacy_key = legacy.join("owner.key");
        let legacy_data = legacy.join("data.db");
        let legacy_anchor = legacy.join("owner.key.database-anchor");
        let key_bytes = std::fs::read(&source_key).expect("key");
        let data_bytes = std::fs::read(&source_data).expect("data");
        let anchor_bytes = std::fs::read(&source_anchor).expect("anchor");
        for (path, bytes) in [
            (&legacy_key, key_bytes.as_slice()),
            (&legacy_data, data_bytes.as_slice()),
            (&legacy_anchor, anchor_bytes.as_slice()),
        ] {
            fixture
                .fs
                .create_owner_only_file(
                    &ProtectedPathBuf::new(path.clone()).expect("legacy path"),
                    bytes,
                )
                .expect("legacy artifact");
        }
        let container = container_from_bytes(&data_bytes).expect("container");
        let registry = ProfileRegistry {
            current: Some("legacy".into()),
            profiles: vec![ProfileEntry {
                id: "legacy".into(),
                key_file: legacy_key.to_string_lossy().into_owned(),
                storage: ProfileStorage::File {
                    data_file: legacy_data.to_string_lossy().into_owned(),
                },
                database_id: Some(container.database.id.clone()),
                default_vault_id: None,
            }],
        };
        fixture
            .fs
            .create_owner_only_file(
                &ProtectedPathBuf::new(legacy.join("profiles.json")).expect("registry path"),
                &registry_to_bytes(&registry),
            )
            .expect("legacy registry");

        let migrated_path = fixture.dir.join("Migrated Workspace");
        let receipt = fixture
            .service
            .migrate(&MigrateWorkspaceRequest {
                legacy_config_dir: Some(legacy.clone()),
                workspace_path: migrated_path.clone(),
                profile_id: None,
                database_url: None,
                allow_insecure_transport: false,
                recovery_path: Some(source.join("recovery").join("recovery-kit.json")),
                open_after: true,
            })
            .expect("migrate");
        assert!(receipt.migrated);
        assert!(!receipt.already_migrated);
        assert!(receipt.source_preserved);
        assert!(receipt.key_copied);
        assert!(receipt.anchor_copied);
        assert!(receipt.recovery_copied);
        assert!(receipt.opened);
        assert_eq!(receipt.database_id, container.database.id);
        assert!(migrated_path.join("manifest.json").exists());
        assert!(migrated_path.join("keys").join("owner.key").exists());
        assert!(migrated_path.join("storage").join("data.db").exists());
        assert!(
            migrated_path
                .join("recovery")
                .join("recovery-kit.json")
                .exists()
        );
        assert!(std::path::Path::new(&receipt.backup_path).exists());

        // The migrated workspace still authenticates with the original key.
        let opened = fixture
            .service
            .open(&OpenWorkspaceRequest {
                path: migrated_path.clone(),
                key_path: None,
                passphrase: Some(SecretString::new(MASTER)),
                vault_id: None,
                activate: true,
            })
            .expect("open migrated workspace");
        assert!(opened.unlocked);

        // Originals are preserved.
        assert!(legacy_key.exists());
        assert!(legacy_data.exists());
        assert!(legacy.join("profiles.json").exists());

        // Re-running is idempotent and refreshes local references.
        let again = fixture
            .service
            .migrate(&MigrateWorkspaceRequest {
                legacy_config_dir: Some(legacy),
                workspace_path: migrated_path,
                profile_id: None,
                database_url: None,
                allow_insecure_transport: false,
                recovery_path: None,
                open_after: false,
            })
            .expect("second migration");
        assert!(again.already_migrated);
        assert!(!again.migrated);
    }

    #[test]
    #[allow(clippy::too_many_lines)] // End-to-end scenario kept in one narrative.
    fn vault_transfer_round_trips_real_secrets_across_workspaces() {
        use crate::modules::credential::domain::{
            CredentialFieldType, FieldValueInput, ValidationConstraints,
        };
        use crate::modules::credential::service::{CreateCredentialRequest, CustomFieldInput};

        let source = fixture("vault-transfer-source");
        let source_workspace = source.dir.join("Source");
        source
            .service
            .create(&create_request(&source_workspace))
            .expect("source workspace");
        source
            .service
            .open(&OpenWorkspaceRequest {
                path: source_workspace,
                key_path: None,
                passphrase: Some(SecretString::new(MASTER)),
                vault_id: None,
                activate: true,
            })
            .expect("open source");
        source
            .credential
            .create_credential(CreateCredentialRequest {
                vault_id: None,
                name: "transfer-probe".into(),
                description: None,
                folder: None,
                tags: vec![],
                expires_at: None,
                rotation_interval_days: None,
                custom_fields: vec![CustomFieldInput {
                    key: "value".into(),
                    label: "Value".into(),
                    description: None,
                    field_type: CredentialFieldType::Secret,
                    required: true,
                    repeatable: false,
                    sensitive: Some(true),
                    validation: ValidationConstraints::default(),
                    value: Some(FieldValueInput::Secret(SecretString::new(
                        "transfer-secret-value".to_owned(),
                    ))),
                }],
            })
            .expect("create credential");
        let source_vault = source
            .credential
            .status()
            .expect("status")
            .vault_id
            .expect("vault id");
        let transfer = SecretString::new("transfer-passphrase-16+");
        let archive = source.dir.join("vault-transfer.json");
        let exported = source
            .vault
            .export_transfer(&source_vault, &transfer, &archive, false)
            .expect("export");
        assert_eq!(exported.items, 1);
        assert!(archive.exists());

        let verified = source
            .vault
            .verify_transfer(&archive, &transfer)
            .expect("verify");
        assert_eq!(verified.items, 1);
        let wrong = SecretString::new("wrong-transfer-passphrase");
        assert!(matches!(
            source.vault.verify_transfer(&archive, &wrong),
            Err(crate::modules::credential::domain::CredentialError::Authentication)
        ));

        // Import into a different workspace owned by a different identity.
        let target = fixture("vault-transfer-target");
        let target_workspace = target.dir.join("Target");
        target
            .service
            .create(&create_request(&target_workspace))
            .expect("target workspace");
        target
            .service
            .open(&OpenWorkspaceRequest {
                path: target_workspace,
                key_path: None,
                passphrase: Some(SecretString::new(MASTER)),
                vault_id: None,
                activate: true,
            })
            .expect("open target");
        let imported = target
            .vault
            .import_transfer(&archive, &transfer, Some("Imported"), true)
            .expect("import");
        assert_eq!(imported.vault_id, source_vault);
        let vaults = target.vault.list().expect("list target vaults");
        assert_eq!(vaults.len(), 2);
        let imported_metadata = vaults
            .iter()
            .find(|vault| vault.id == imported.vault_id)
            .expect("imported vault");
        assert_eq!(imported_metadata.name, "Imported");
        assert_eq!(imported_metadata.credential_count, 1);
        assert!(matches!(
            target
                .vault
                .import_transfer(&archive, &transfer, Some("Imported"), false),
            Err(crate::modules::credential::domain::CredentialError::Conflict)
        ));
    }
}
