//! Storage-view tests driving real file-backed services through the same
//! dispatch/dialog entry points the terminal's event loop calls. No mocks:
//! `OrgServices` is composed exactly like `bootstrap`, so add/rename/use/
//! remove/migrate exercise the shared `ProfileService` and
//! `StorageMigrationService` against a real profile registry. The tests
//! live under `bootstrap` because composing concrete infrastructure into
//! the presentation-facing `OrgServices` is only permitted at the
//! composition root (module-boundary rule: presentation must not reference
//! infrastructure). Remote directions are gated on
//! `TRVARU_TEST_POSTGRES_URL` and skip honestly when unset. Test secrets
//! are synthetic; all artifacts live under `target/trvaru-test-tmp/` and
//! are removed at test end.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use zeroize::Zeroizing;

    use crate::infrastructure::crypto::RustCryptoPrimitives;
    use crate::infrastructure::filesystem::LocalProtectedFileSystem;
    use crate::infrastructure::locking::LocalLocking;
    use crate::infrastructure::process::LocalProcessRunner;
    use crate::infrastructure::project_roots::FsProjectRootResolver;
    use crate::infrastructure::storage::LocalDatabaseStoreFactory;
    use crate::modules::activity::UsageService;
    use crate::modules::credential::CredentialService;
    use crate::modules::credential::folders::FolderService;
    use crate::modules::credential::tags::TagService;
    use crate::modules::database::migration::StorageMigrationService;
    use crate::modules::environment::EnvironmentService;
    use crate::modules::execution::ExecutionService;
    use crate::modules::key::KeyService;
    use crate::modules::note::NoteService;
    use crate::modules::onboarding::application::OnboardingService;
    use crate::modules::profile::ProfileService;
    use crate::modules::profile::registry::ProfileStorage;
    use crate::modules::project::{ProjectService, RunConfigurationService};
    use crate::modules::security::SecurityService;
    use crate::modules::workspace::{LocalWorkspaceRegistry, WorkspaceService};
    use crate::presentation::tui::app::{KeyContext, OrgServices, handle_dialog_key};
    use crate::presentation::tui::screens;
    use crate::presentation::tui::state::{
        AppState, Dialog, PickerPurpose, TuiAction, View,
    };
    use crate::presentation::tui::storage::{
        dispatch, picker_submitted, refresh, submit_field,
    };
    use crate::presentation::tui::theme::{Theme, ThemeId};

    const MASTER: &str = "owner-passphrase-16+";
    const RECOVERY: &str = "recovery-passphrase-16+";
    const SECRET_CANARY: &str = "canary-storage-secret-never-render";
    const POSTGRES_URL_ENV: &str = "TRVARU_TEST_POSTGRES_URL";

    fn test_dir(tag: &str) -> std::path::PathBuf {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = format!(
            "tuistorage-{}-{}-{}",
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

    /// Composes the TUI service bundle exactly like `bootstrap`: the same
    /// concrete ports feed the same shared services `OrgServices` carries.
    /// `config_dir` is the isolated test profile registry root.
    fn services(config_dir: &std::path::Path) -> (Arc<CredentialService>, OrgServices) {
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
            onboarding.clone(),
            clock.clone(),
        ));
        let migration = Arc::new(StorageMigrationService::new(
            crypto.clone(),
            fs.clone(),
            locking.clone(),
            stores.clone(),
            profiles.clone(),
            clock.clone(),
        ));
        let credential = Arc::new(CredentialService::new(
            crypto.clone(),
            fs.clone(),
            stores.clone(),
            clock.clone(),
            locking.clone(),
        ));
        let key = Arc::new(KeyService::new(
            crypto.clone(),
            fs.clone(),
            stores.clone(),
            clock.clone(),
            locking.clone(),
        ));
        let projects = Arc::new(ProjectService::new(credential.clone()));
        let environments = Arc::new(EnvironmentService::new(projects.clone()));
        let run_configurations = Arc::new(RunConfigurationService::new(credential.clone()));
        let usage = Arc::new(UsageService::new(credential.clone()));
        let roots = Arc::new(FsProjectRootResolver::new(
            fs.clone(),
            locking.clone(),
            None,
        ));
        let execution = Arc::new(ExecutionService::new(
            projects.clone(),
            environments.clone(),
            run_configurations,
            usage.clone(),
            Arc::new(LocalProcessRunner::new()),
            roots,
        ));
        let workspace = Arc::new(WorkspaceService::new(
            fs.clone(),
            locking.clone(),
            crypto,
            stores,
            clock,
            onboarding,
            credential.clone(),
            LocalWorkspaceRegistry::new(fs, locking, config_dir.to_path_buf()),
        ));
        let org = OrgServices {
            folders: FolderService::new(credential.clone()),
            tags: TagService::new(credential.clone()),
            notes: NoteService::new(credential.clone()),
            keys: key.clone(),
            security: Arc::new(SecurityService::new(key)),
            workspace,
            projects,
            environments,
            usage,
            execution,
            profiles,
            migration,
            key_context: KeyContext {
                profile_id: None,
                config_dir: Some(config_dir.to_string_lossy().into_owned()),
                key_file_override: None,
                database_url: None,
                allow_insecure_transport: false,
            },
        };
        (credential, org)
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn theme() -> Theme {
        Theme::resolve(ThemeId::Gold, true, false)
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    fn data_file(dir: &std::path::Path, id: &str) -> String {
        dir.join(format!("{id}.data")).to_string_lossy().into_owned()
    }

    fn key_file(dir: &std::path::Path, id: &str) -> String {
        dir.join(format!("{id}.key")).to_string_lossy().into_owned()
    }

    fn recovery_file(dir: &std::path::Path, id: &str) -> String {
        dir.join(format!("{id}.recovery"))
            .to_string_lossy()
            .into_owned()
    }

    /// Initializes one file-backed profile through the real add-profile
    /// flow (provider pick → initialize → field steps → shared service) and
    /// leaves the storage view loaded with it selected.
    fn add_initialized_file_profile(
        org: &OrgServices,
        state: &mut AppState,
        dir: &std::path::Path,
        id: &str,
    ) {
        state.org.view = View::Storage;
        refresh(org, state);
        dispatch(org, state, TuiAction::StorageAddProfile);
        assert!(matches!(state.dialog, Some(Dialog::ListPicker(_))));
        picker_submitted(state, &PickerPurpose::StorageAddProvider, "file");
        picker_submitted(state, &PickerPurpose::StorageAddMode, "initialize");
        let values = [
            id.to_owned(),
            data_file(dir, id),
            key_file(dir, id),
            "Personal".to_owned(),
            recovery_file(dir, id),
            MASTER.to_owned(),
            MASTER.to_owned(),
            RECOVERY.to_owned(),
            RECOVERY.to_owned(),
        ];
        for value in values {
            assert!(
                matches!(state.dialog, Some(Dialog::Text(_))),
                "expected a field dialog during add-profile"
            );
            submit_field(org, state, Zeroizing::new(value));
        }
        assert!(state.storage.flow.is_none(), "add flow must close");
        assert_eq!(
            state.storage.profiles.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec![id],
            "profile must be registered through the shared service"
        );
        assert!(
            !state.status_is_error,
            "add failed: {}",
            state.status
        );
    }

    #[test]
    fn add_list_rename_use_remove_round_trip() {
        let dir = test_dir("profiles");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let (credential, org) = services(&config_dir);
        let mut state = AppState::new(None);

        add_initialized_file_profile(&org, &mut state, &dir, "alpha");
        let data = dir.join("alpha.data");
        let key_path = dir.join("alpha.key");

        // Rename through the real dialog path.
        dispatch(&org, &mut state, TuiAction::StorageRenameProfile);
        assert!(matches!(state.dialog, Some(Dialog::Text(_))));
        submit_field(&org, &mut state, Zeroizing::new("alpha-renamed".to_owned()));
        assert_eq!(state.storage.profiles[0].id, "alpha-renamed");

        // Set current; the session marker follows the registry current.
        dispatch(&org, &mut state, TuiAction::StorageUseProfile);
        assert!(state.storage.profiles[0].current);
        assert_eq!(
            state.storage.session_profile_id.as_deref(),
            Some("alpha-renamed")
        );

        // Remove requires the explicit confirm; data files are preserved.
        dispatch(&org, &mut state, TuiAction::StorageRemoveProfile);
        assert!(matches!(state.dialog, Some(Dialog::Confirm(_))));
        handle_dialog_key(&credential, &org, &mut state, key(KeyCode::Char('y')));
        assert!(state.storage.profiles.is_empty());
        assert!(data.exists(), "data file must be preserved");
        assert!(key_path.exists(), "key file must be preserved");

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn migrate_preview_then_cancel_writes_nothing() {
        let dir = test_dir("cancel");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let (credential, org) = services(&config_dir);
        let mut state = AppState::new(None);
        add_initialized_file_profile(&org, &mut state, &dir, "alpha");
        let source_data = data_file(&dir, "alpha");
        let destination = dir.join("moved.data");
        let backup = dir.join("alpha.backup");

        dispatch(&org, &mut state, TuiAction::StorageMoveStorage);
        picker_submitted(&mut state, &PickerPurpose::StorageMigrateProvider, "file");
        submit_field(
            &org,
            &mut state,
            Zeroizing::new(destination.to_string_lossy().into_owned()),
        );
        submit_field(
            &org,
            &mut state,
            Zeroizing::new(backup.to_string_lossy().into_owned()),
        );
        submit_field(&org, &mut state, Zeroizing::new(MASTER.to_owned()));

        // Preview holds the flow until the explicit confirm; Esc abandons it.
        assert!(
            matches!(state.dialog, Some(Dialog::Confirm(_))),
            "preview must end in an explicit confirm dialog"
        );
        handle_dialog_key(&credential, &org, &mut state, key(KeyCode::Esc));
        assert!(state.storage.flow.is_none(), "cancel drops the flow");
        assert!(!destination.exists(), "preview must not write the copy");
        assert!(!backup.exists(), "preview must not write the backup");

        // Routing is untouched: the profile still points at the source file.
        refresh(&org, &mut state);
        let storage = &state.storage.profiles[0].storage;
        assert!(
            matches!(storage, ProfileStorage::File { data_file } if data_file == &source_data),
            "routing must stay on the source after a cancelled migration"
        );

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn confirmed_file_to_file_migration_switches_routing_and_locks_session() {
        let dir = test_dir("migrate");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let (credential, org) = services(&config_dir);
        let mut state = AppState::new(None);
        add_initialized_file_profile(&org, &mut state, &dir, "alpha");

        // The session-active profile is the migrated one: the receipt must
        // lock the session so the cached routing cannot write to the old copy.
        dispatch(&org, &mut state, TuiAction::StorageUseProfile);
        assert_eq!(state.storage.session_profile_id.as_deref(), Some("alpha"));

        let destination = dir.join("moved.data");
        let backup = dir.join("alpha.backup");
        dispatch(&org, &mut state, TuiAction::StorageMoveStorage);
        picker_submitted(&mut state, &PickerPurpose::StorageMigrateProvider, "file");
        submit_field(
            &org,
            &mut state,
            Zeroizing::new(destination.to_string_lossy().into_owned()),
        );
        submit_field(
            &org,
            &mut state,
            Zeroizing::new(backup.to_string_lossy().into_owned()),
        );
        submit_field(&org, &mut state, Zeroizing::new(MASTER.to_owned()));
        assert!(
            matches!(state.dialog, Some(Dialog::Confirm(_))),
            "preview must end in an explicit confirm dialog"
        );

        // Explicit confirmation runs the migration; the receipt then waits
        // for acknowledgement before the session locks.
        handle_dialog_key(&credential, &org, &mut state, key(KeyCode::Char('y')));
        assert!(
            matches!(state.dialog, Some(Dialog::Confirm(_))),
            "a completed migration shows the receipt dialog"
        );
        assert!(!state.lock_requested, "lock waits for the receipt ack");
        handle_dialog_key(&credential, &org, &mut state, key(KeyCode::Char('y')));
        assert!(
            state.lock_requested,
            "session-active profile migration must lock and exit"
        );

        let storage = &state.storage.profiles[0].storage;
        assert!(
            matches!(storage, ProfileStorage::File { data_file } if *data_file == destination.to_string_lossy()),
            "routing must switch to the destination file"
        );
        assert!(destination.exists(), "destination copy imported");
        assert!(backup.exists(), "encrypted backup written");

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn masked_secret_never_reaches_the_frame() {
        let dir = test_dir("masked");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let (credential, org) = services(&config_dir);
        let mut state = AppState::new(None);
        state.org.view = View::Storage;
        refresh(&org, &mut state);

        // Register-existing add flow: the last step is the masked
        // key-file passphrase.
        dispatch(&org, &mut state, TuiAction::StorageAddProfile);
        picker_submitted(&mut state, &PickerPurpose::StorageAddProvider, "file");
        picker_submitted(&mut state, &PickerPurpose::StorageAddMode, "register");
        submit_field(&org, &mut state, Zeroizing::new("reg".to_owned()));
        submit_field(
            &org,
            &mut state,
            Zeroizing::new(data_file(&dir, "reg")),
        );
        submit_field(
            &org,
            &mut state,
            Zeroizing::new(key_file(&dir, "reg")),
        );

        let Some(Dialog::Text(text)) = &state.dialog else {
            panic!("passphrase step must open a text dialog");
        };
        assert!(text.masked, "passphrase step must be masked");

        // Type the canary through the real dialog key path, then render.
        for character in SECRET_CANARY.chars() {
            handle_dialog_key(
                &credential,
                &org,
                &mut state,
                key(KeyCode::Char(character)),
            );
        }
        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| screens::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            !text.contains(SECRET_CANARY),
            "masked buffer reached the rendered frame"
        );
        let flow_debug = format!("{:?}", state.storage.flow);
        assert!(
            !flow_debug.contains(SECRET_CANARY),
            "flow Debug leaks the secret"
        );

        // Cancelling drops the staged flow (and its zeroizing buffers).
        handle_dialog_key(&credential, &org, &mut state, key(KeyCode::Esc));
        assert!(state.storage.flow.is_none());

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn storage_view_renders_without_panic_at_small_sizes() {
        let dir = test_dir("small");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let (_credential, org) = services(&config_dir);
        let mut state = AppState::new(None);
        add_initialized_file_profile(&org, &mut state, &dir, "alpha");

        for (width, height) in [(1_u16, 1_u16), (20, 5), (30, 8), (40, 12)] {
            let backend = TestBackend::new(width, height);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal
                .draw(|frame| screens::render(frame, &state, theme()))
                .unwrap();
        }

        // With a modal open, small sizes still render safely.
        dispatch(&org, &mut state, TuiAction::StorageRemoveProfile);
        for (width, height) in [(20_u16, 5_u16), (30, 8)] {
            let backend = TestBackend::new(width, height);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal
                .draw(|frame| screens::render(frame, &state, theme()))
                .unwrap();
        }
        handle_dialog_key(
            &_credential,
            &org,
            &mut state,
            key(KeyCode::Esc),
        );

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// file → PostgreSQL through the TUI flow against the live test server
    /// (`scripts/postgres-test-server.sh start`).
    #[test]
    #[ignore = "requires TRVARU_TEST_POSTGRES_URL against a live server"]
    fn file_to_postgres_migration_against_live_server() {
        let Some(url) = env_url(POSTGRES_URL_ENV) else {
            return;
        };
        let schema = unique_token("tui_smig");
        let dir = test_dir("pgmigrate");
        let config_dir = dir.join("config");
        std::fs::create_dir_all(&config_dir).expect("config dir");
        let (credential, org) = services(&config_dir);
        let mut state = AppState::new(None);
        add_initialized_file_profile(&org, &mut state, &dir, "alpha");
        dispatch(&org, &mut state, TuiAction::StorageUseProfile);

        let backup = dir.join("alpha.backup");
        dispatch(&org, &mut state, TuiAction::StorageMoveStorage);
        picker_submitted(&mut state, &PickerPurpose::StorageMigrateProvider, "postgresql");
        for value in [
            schema.clone(),
            backup.to_string_lossy().into_owned(),
            MASTER.to_owned(),
            url.clone(),
        ] {
            assert!(matches!(state.dialog, Some(Dialog::Text(_))));
            submit_field(&org, &mut state, Zeroizing::new(value));
        }
        assert!(
            matches!(state.dialog, Some(Dialog::Confirm(_))),
            "preview must end in an explicit confirm dialog: {}",
            state.status
        );
        handle_dialog_key(&credential, &org, &mut state, key(KeyCode::Char('y')));
        assert!(
            matches!(state.dialog, Some(Dialog::Confirm(_))),
            "run must end in the receipt dialog: {}",
            state.status
        );
        handle_dialog_key(&credential, &org, &mut state, key(KeyCode::Char('y')));
        assert!(
            state.lock_requested,
            "session-active profile migration must lock and exit"
        );
        let storage = &state.storage.profiles[0].storage;
        assert!(
            matches!(storage, ProfileStorage::Remote(target) if target.provider_label() == "PostgreSQL"),
            "routing must switch to PostgreSQL"
        );

        drop_postgres_schema(&url, &schema);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    fn drop_postgres_schema(url: &str, schema: &str) {
        if let Ok(mut client) = postgres::Client::connect(url, postgres::NoTls) {
            let _ = client.execute(&format!("DROP SCHEMA \"{schema}\" CASCADE"), &[]);
        } else {
            eprintln!("cannot drop {schema}: admin connect failed");
        }
    }
}
