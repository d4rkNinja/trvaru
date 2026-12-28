//! Dotenv preview/import agreement over the concrete protected file store.
//! Test data is synthetic and all artifacts stay under `target/trvaru-test-tmp/`
//! and are removed at test end.

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use zeroize::Zeroizing;

    use crate::infrastructure::crypto::RustCryptoPrimitives;
    use crate::infrastructure::filesystem::LocalProtectedFileSystem;
    use crate::infrastructure::storage::LocalDatabaseStoreFactory;
    use crate::modules::credential::service::{CredentialService, UnlockRequest};
    use crate::modules::environment::{
        DotenvConflictStrategy, EnvironmentService, EnvironmentVariableInput,
        EnvironmentVariableSourceInput,
    };
    use crate::modules::onboarding::service::{
        InitializationRequest, NeverCancelled, OnboardingEngine, StorageSelection,
    };
    use crate::modules::project::ProjectService;
    use crate::security::secrets::SecretString;

    const MASTER: &str = "environment-master-passphrase-16+";
    const RECOVERY: &str = "environment-recovery-passphrase-16+";

    fn test_dir() -> PathBuf {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = format!(
            "env-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos()),
            NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(unique);
        std::fs::create_dir_all(&dir).expect("create test dir");
        crate::infrastructure::windows_acl::harden_test_dir_for_windows(&dir);
        dir
    }

    struct Fixture {
        dir: PathBuf,
        credential: Arc<CredentialService>,
        projects: Arc<ProjectService>,
        environments: EnvironmentService,
        project_id: String,
        environment_id: String,
        vault_revision: u64,
        environment_revision: u64,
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
            engine
                .onboarding_initialize(
                    &InitializationRequest {
                        profile_id: None,
                        storage: StorageSelection::File {
                            data_file: dir.join("trvaru.vault").to_string_lossy().into_owned(),
                        },
                        key_file: dir.join("trvaru.key").to_string_lossy().into_owned(),
                        recovery_file: dir.join("trvaru.recovery").to_string_lossy().into_owned(),
                        vault_name: "Personal".into(),
                        master_passphrase: SecretString::new(MASTER.to_owned()),
                        master_passphrase_confirmation: SecretString::new(MASTER.to_owned()),
                        recovery_passphrase: SecretString::new(RECOVERY.to_owned()),
                        recovery_passphrase_confirmation: SecretString::new(RECOVERY.to_owned()),
                        database_url: None,
                        config_dir: Some(dir.join("config").to_string_lossy().into_owned()),
                    },
                    &NeverCancelled,
                    None,
                )
                .expect("initialization must succeed");
            let credential = Arc::new(CredentialService::new(
                crypto,
                fs,
                stores,
                clock,
                Arc::new(crate::infrastructure::locking::LocalLocking::new()),
            ));
            credential
                .unlock(&UnlockRequest {
                    passphrase: SecretString::new(MASTER.to_owned()),
                    profile_id: None,
                    config_dir: Some(dir.join("config").to_string_lossy().into_owned()),
                    vault_id: None,
                    database_url: None,
                    allow_insecure_transport: false,
                })
                .expect("unlock must succeed");
            let projects = Arc::new(ProjectService::new(credential.clone()));
            let environments = EnvironmentService::new(projects.clone());
            let project = projects
                .create(None, "Demo", None, None, None)
                .expect("create project");
            let environment = environments
                .create(None, &project.project_id, "dev", None, None)
                .expect("create environment");
            let seeded = environments
                .add_variables(
                    None,
                    &project.project_id,
                    &environment.environment_id,
                    vec![EnvironmentVariableInput {
                        name: "EXISTING".into(),
                        source: EnvironmentVariableSourceInput::Direct {
                            value: Zeroizing::new("old".to_owned()),
                        },
                        sensitive: true,
                        description: None,
                        required: false,
                    }],
                )
                .expect("seed variable");
            Self {
                dir,
                credential,
                projects,
                environments,
                project_id: project.project_id,
                environment_id: environment.environment_id,
                vault_revision: seeded.vault_revision,
                environment_revision: seeded.environment_revision,
            }
        }

        /// Records one retained usage event that references the fixture
        /// environment, as a completed run would.
        fn record_usage_reference(&self) {
            let environment_id = self.environment_id.clone();
            let project_id = self.project_id.clone();
            self.credential
                .mutate(None, |payload, timestamp, _crypto| {
                    let vault_id = payload.vault_id.clone();
                    payload
                        .usage_events
                        .push(crate::modules::activity::model::UsageEventRecord {
                            id: "usage-test-0001".into(),
                            execution_id: None,
                            sequence: 1,
                            event_type: "execution".into(),
                            resource_type: "environment".into(),
                            resource_id: Some(environment_id.clone()),
                            project_id: Some(project_id.clone()),
                            environment_id: Some(environment_id.clone()),
                            credential_id: None,
                            vault_id,
                            profile_id: None,
                            agent_id: None,
                            status: "completed".into(),
                            timestamp: timestamp.to_owned(),
                            metadata: None,
                        });
                    Ok(())
                })
                .expect("record usage reference");
        }

        fn preview(
            &self,
            content: &str,
            strategy: DotenvConflictStrategy,
            selected: Option<Vec<String>>,
        ) -> (bool, Vec<String>, Vec<(String, String, bool)>) {
            let (valid, errors, rows, _) = self.preview_full(content, strategy, selected, false);
            (valid, errors, rows)
        }

        #[allow(clippy::type_complexity)] // Test-local summary tuple keeps assertions readable.
        fn preview_full(
            &self,
            content: &str,
            strategy: DotenvConflictStrategy,
            selected: Option<Vec<String>>,
            allow_missing: bool,
        ) -> (bool, Vec<String>, Vec<(String, String, bool)>, Vec<String>) {
            let preview = self
                .environments
                .preview_dotenv_import(
                    None,
                    &self.project_id,
                    &self.environment_id,
                    content.as_bytes(),
                    strategy,
                    selected,
                    allow_missing,
                )
                .expect("preview");
            (
                preview.valid,
                preview.errors,
                preview
                    .variables
                    .into_iter()
                    .map(|variable| (variable.name, variable.action, variable.conflict))
                    .collect(),
                preview.unmatched,
            )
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

    #[test]
    fn dotenv_preview_reflects_each_conflict_strategy() {
        let fixture = Fixture::new();
        let content = "NEW=one\nEXISTING=two\n";

        let (valid, errors, rows) = fixture.preview(content, DotenvConflictStrategy::Reject, None);
        assert!(!valid, "reject preview must be invalid on conflict");
        assert!(
            errors.iter().any(|line| line.contains("EXISTING")),
            "reject preview names the conflicting variable: {errors:?}"
        );
        assert_eq!(
            rows,
            vec![
                ("EXISTING".to_owned(), "reject".to_owned(), true),
                ("NEW".to_owned(), "add".to_owned(), false),
            ]
        );

        let (valid, errors, rows) = fixture.preview(content, DotenvConflictStrategy::Skip, None);
        assert!(valid);
        assert_eq!(errors, Vec::<String>::new());
        assert_eq!(
            rows,
            vec![
                ("EXISTING".to_owned(), "skip".to_owned(), true),
                ("NEW".to_owned(), "add".to_owned(), false),
            ]
        );

        let (valid, errors, rows) = fixture.preview(content, DotenvConflictStrategy::Replace, None);
        assert!(valid);
        assert_eq!(errors, Vec::<String>::new());
        assert_eq!(
            rows,
            vec![
                ("EXISTING".to_owned(), "replace".to_owned(), true),
                ("NEW".to_owned(), "add".to_owned(), false),
            ]
        );
    }

    #[test]
    fn dotenv_preview_selection_is_case_insensitive() {
        let fixture = Fixture::new();
        let (_, _, rows) = fixture.preview(
            "NEW=one\nEXISTING=two\n",
            DotenvConflictStrategy::Replace,
            Some(vec!["new".to_owned()]),
        );
        assert_eq!(rows, vec![("NEW".to_owned(), "add".to_owned(), false)]);
    }

    #[test]
    fn dotenv_selection_unmatched_names_are_reported_and_fail_closed() {
        let fixture = Fixture::new();
        let content = "A=alpha\n";

        // All-missing selection: invalid preview naming the typo, no rows.
        let (valid, errors, rows, unmatched) = fixture.preview_full(
            content,
            DotenvConflictStrategy::Reject,
            Some(vec!["WRONG".to_owned()]),
            false,
        );
        assert!(!valid, "all-missing selection preview must be invalid");
        assert_eq!(unmatched, vec!["WRONG".to_owned()]);
        assert_eq!(rows, Vec::<(String, String, bool)>::new());
        assert!(
            errors.iter().any(|line| line.contains("WRONG")),
            "preview error must name the unmatched selection: {errors:?}"
        );

        // Partial selection: the matched row is still planned, but the
        // preview is invalid and names only the missing name.
        let (valid, errors, rows, unmatched) = fixture.preview_full(
            content,
            DotenvConflictStrategy::Reject,
            Some(vec!["a".to_owned(), "WRONG".to_owned()]),
            false,
        );
        assert!(
            !valid,
            "partially missing selection preview must be invalid"
        );
        assert_eq!(unmatched, vec!["WRONG".to_owned()]);
        assert_eq!(rows, vec![("A".to_owned(), "add".to_owned(), false)]);
        assert!(
            errors.iter().any(|line| line.contains("WRONG")),
            "preview error must name the unmatched selection: {errors:?}"
        );

        // Explicit allow-missing: preview stays valid and still lists the
        // unmatched name for the caller to surface.
        let (valid, errors, rows, unmatched) = fixture.preview_full(
            content,
            DotenvConflictStrategy::Reject,
            Some(vec!["A".to_owned(), "WRONG".to_owned()]),
            true,
        );
        assert!(valid, "allow-missing preview must stay valid: {errors:?}");
        assert_eq!(unmatched, vec!["WRONG".to_owned()]);
        assert_eq!(rows, vec![("A".to_owned(), "add".to_owned(), false)]);

        // Apply without allow-missing rejects the whole import and
        // changes nothing (no partial import of the matched name).
        let error = fixture
            .environments
            .import_dotenv_selected(
                None,
                &fixture.project_id,
                &fixture.environment_id,
                content.as_bytes(),
                DotenvConflictStrategy::Reject,
                vec!["A".to_owned(), "WRONG".to_owned()],
                false,
            )
            .expect_err("partially missing selection must fail closed");
        assert!(
            matches!(
                error,
                crate::modules::credential::domain::CredentialError::Validation(ref message)
                    if message.contains("WRONG")
            ),
            "apply error must name the unmatched selection: {error:?}"
        );
        let details = fixture
            .environments
            .get(None, &fixture.project_id, &fixture.environment_id)
            .expect("environment retained");
        assert!(
            !details
                .variables
                .iter()
                .any(|variable| variable.name == "A"),
            "rejected selective import must not partially apply"
        );

        // Apply with allow-missing imports the matched name and reports
        // the unmatched one on the receipt.
        let receipt = fixture
            .environments
            .import_dotenv_selected(
                None,
                &fixture.project_id,
                &fixture.environment_id,
                content.as_bytes(),
                DotenvConflictStrategy::Reject,
                vec!["A".to_owned(), "WRONG".to_owned()],
                true,
            )
            .expect("allow-missing selective import");
        assert_eq!(receipt.unmatched, vec!["WRONG".to_owned()]);
        assert_eq!(receipt.added, 1);
        let details = fixture
            .environments
            .get(None, &fixture.project_id, &fixture.environment_id)
            .expect("environment after import");
        assert!(
            details
                .variables
                .iter()
                .any(|variable| variable.name == "A"),
            "allow-missing import must land the matched name"
        );
    }

    #[test]
    fn dotenv_oversize_subset_is_evaluated_against_the_destination_bound() {
        let fixture = Fixture::new();
        let content = (0..1001)
            .map(|index| format!("VAR_{index:04}=value-{index}"))
            .collect::<Vec<_>>()
            .join("\n");

        // Full import: preview is invalid with the numeric destination
        // limit (1 existing + 1001 new > 1000), and apply fails with the
        // same numbers — never a generic malformed refusal.
        let (valid, errors, rows, _) =
            fixture.preview_full(&content, DotenvConflictStrategy::Reject, None, false);
        assert!(!valid, "destination-overflow preview must be invalid");
        assert_eq!(rows.len(), 1001);
        assert!(
            errors.iter().any(|line| line.contains("1001")
                && line.contains("1000")
                && line.contains("destination")),
            "preview error must state the destination limit numerically: {errors:?}"
        );
        let error = fixture
            .environments
            .import_dotenv(
                None,
                &fixture.project_id,
                &fixture.environment_id,
                content.as_bytes(),
                DotenvConflictStrategy::Reject,
            )
            .expect_err("destination-overflow apply must fail");
        assert!(
            matches!(
                error,
                crate::modules::credential::domain::CredentialError::Validation(ref message)
                    if message.contains("1001") && message.contains("1000")
                        && !message.contains("malformed or unsafe")
            ),
            "apply error must state the destination limit numerically: {error:?}"
        );

        // A one-name selection from the same oversized file is evaluated
        // on its own subset: previews valid and imports exactly one row.
        let (valid, errors, rows, unmatched) = fixture.preview_full(
            &content,
            DotenvConflictStrategy::Reject,
            Some(vec!["VAR_0000".to_owned()]),
            false,
        );
        assert!(valid, "subset preview must be valid: {errors:?}");
        assert_eq!(rows, vec![("VAR_0000".to_owned(), "add".to_owned(), false)]);
        assert_eq!(unmatched, Vec::<String>::new());
        let receipt = fixture
            .environments
            .import_dotenv_selected(
                None,
                &fixture.project_id,
                &fixture.environment_id,
                content.as_bytes(),
                DotenvConflictStrategy::Reject,
                vec!["VAR_0000".to_owned()],
                false,
            )
            .expect("subset import from oversized file");
        assert_eq!(receipt.added, 1);
        let details = fixture
            .environments
            .get(None, &fixture.project_id, &fixture.environment_id)
            .expect("environment after subset import");
        assert_eq!(details.variables.len(), 2, "EXISTING seed + VAR_0000 only");
    }

    #[test]
    fn skipped_import_does_not_advance_revisions() {
        let fixture = Fixture::new();
        let receipt = fixture
            .environments
            .import_dotenv(
                None,
                &fixture.project_id,
                &fixture.environment_id,
                b"EXISTING=changed\n",
                DotenvConflictStrategy::Skip,
            )
            .expect("skipped import");
        assert_eq!(receipt.added, 0);
        assert_eq!(receipt.updated, 0);
        assert_eq!(receipt.skipped, 1);
        assert_eq!(receipt.mutation.vault_revision, fixture.vault_revision);
        assert_eq!(
            receipt.mutation.environment_revision,
            fixture.environment_revision
        );
    }

    #[test]
    fn replace_import_advances_revisions() {
        let fixture = Fixture::new();
        let receipt = fixture
            .environments
            .import_dotenv(
                None,
                &fixture.project_id,
                &fixture.environment_id,
                b"EXISTING=changed\n",
                DotenvConflictStrategy::Replace,
            )
            .expect("replace import");
        assert_eq!(receipt.added, 0);
        assert_eq!(receipt.updated, 1);
        assert_eq!(receipt.skipped, 0);
        assert_eq!(receipt.mutation.vault_revision, fixture.vault_revision + 1);
        assert_eq!(
            receipt.mutation.environment_revision,
            fixture.environment_revision + 1
        );
    }

    #[test]
    fn reject_import_returns_a_typed_error_and_changes_nothing() {
        let fixture = Fixture::new();
        let error = fixture
            .environments
            .import_dotenv(
                None,
                &fixture.project_id,
                &fixture.environment_id,
                b"EXISTING=changed\n",
                DotenvConflictStrategy::Reject,
            )
            .expect_err("reject import must fail");
        assert!(
            matches!(
                error,
                crate::modules::credential::domain::CredentialError::Validation(_)
            ),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn removing_an_environment_referenced_by_history_is_not_a_retryable_conflict() {
        let fixture = Fixture::new();
        fixture.record_usage_reference();
        let error = fixture
            .environments
            .remove(None, &fixture.project_id, &fixture.environment_id, "dev")
            .expect_err("history must block removal");
        assert!(
            matches!(
                error,
                crate::modules::credential::domain::CredentialError::ReferencedByHistory
            ),
            "unexpected error: {error:?}"
        );
        // The environment is retained unchanged; nothing was partially removed.
        let details = fixture
            .environments
            .get(None, &fixture.project_id, &fixture.environment_id)
            .expect("environment retained");
        assert_eq!(details.summary.name, "dev");
    }

    #[test]
    fn project_show_and_env_list_agree_on_the_default_environment() {
        let fixture = Fixture::new();
        let second = fixture
            .environments
            .create(None, &fixture.project_id, "prod", None, None)
            .expect("second environment");
        fixture
            .projects
            .set_default_environment(None, &fixture.project_id, Some(&second.environment_id))
            .expect("set default environment");

        let details = fixture
            .projects
            .get(None, &fixture.project_id)
            .expect("project details");
        assert_eq!(
            details.summary.default_environment_id.as_deref(),
            Some(second.environment_id.as_str())
        );
        let shown = details
            .environments
            .iter()
            .filter(|environment| environment.is_default)
            .map(|environment| environment.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(shown, vec!["prod"], "project show marks the default");
        let listed = fixture
            .environments
            .list(None, &fixture.project_id)
            .expect("environment list");
        let listed_defaults = listed
            .iter()
            .filter(|environment| environment.is_default)
            .map(|environment| environment.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            listed_defaults, shown,
            "both commands derive the marker from the same project setting"
        );

        // The run fallback resolves the same setting, including through a rename.
        assert_eq!(
            fixture
                .environments
                .default_environment_name(None, &fixture.project_id)
                .expect("default name")
                .as_deref(),
            Some("prod")
        );
        let current = fixture
            .environments
            .get(None, &fixture.project_id, "prod")
            .expect("environment details");
        fixture
            .environments
            .update_metadata(
                None,
                &fixture.project_id,
                "prod",
                current.summary.revision,
                Some("production"),
                None,
                None,
            )
            .expect("rename default environment");
        assert_eq!(
            fixture
                .environments
                .default_environment_name(None, &fixture.project_id)
                .expect("default name")
                .as_deref(),
            Some("production"),
            "a rename keeps the default selection resolvable"
        );
        let details = fixture
            .projects
            .get(None, &fixture.project_id)
            .expect("project details");
        assert_eq!(
            details
                .environments
                .iter()
                .filter(|environment| environment.is_default)
                .map(|environment| environment.name.as_str())
                .collect::<Vec<_>>(),
            vec!["production"]
        );
    }

    #[test]
    fn removing_a_project_referenced_by_history_is_not_a_retryable_conflict() {
        let fixture = Fixture::new();
        fixture.record_usage_reference();
        let error = fixture
            .projects
            .remove(None, &fixture.project_id, "Demo")
            .expect_err("history must block removal");
        assert!(
            matches!(
                error,
                crate::modules::credential::domain::CredentialError::ReferencedByHistory
            ),
            "unexpected error: {error:?}"
        );
        fixture
            .projects
            .get(None, &fixture.project_id)
            .expect("project retained unchanged");
    }

    #[test]
    fn merged_environment_duplicate_names_are_a_typed_conflict_and_last_wins_still_merges() {
        use crate::modules::credential::domain::CredentialError;
        use crate::modules::environment::ExecutionConflictStrategy;

        let fixture = Fixture::new();
        let staging = fixture
            .environments
            .create(None, &fixture.project_id, "staging", None, None)
            .expect("create staging environment");
        let add = |environment_id: &str, value: &str| {
            fixture
                .environments
                .add_variables(
                    None,
                    &fixture.project_id,
                    environment_id,
                    vec![EnvironmentVariableInput {
                        name: "DUPLICATE".into(),
                        source: EnvironmentVariableSourceInput::Direct {
                            value: Zeroizing::new(value.to_owned()),
                        },
                        sensitive: false,
                        description: None,
                        required: false,
                    }],
                )
                .expect("add duplicate variable");
        };
        add(&fixture.environment_id, "first-secret-value");
        add(&staging.environment_id, "second-secret-value");

        // The duplicate is rejected in either merge order, and the failure is
        // a configuration conflict rather than a retryable revision conflict.
        for order in [
            vec![
                fixture.environment_id.clone(),
                staging.environment_id.clone(),
            ],
            vec![
                staging.environment_id.clone(),
                fixture.environment_id.clone(),
            ],
        ] {
            let error = fixture
                .environments
                .resolve_authorized(
                    None,
                    &fixture.project_id,
                    &order,
                    false,
                    ExecutionConflictStrategy::Reject,
                )
                .expect_err("reject must fail closed");
            match error {
                CredentialError::EnvironmentVariableConflict(message) => {
                    assert!(message.contains("DUPLICATE"), "{message}");
                    assert!(
                        message.contains("dev") && message.contains("staging"),
                        "{message}"
                    );
                    assert!(
                        !message.contains("first-secret-value")
                            && !message.contains("second-secret-value"),
                        "conflict message must not reveal values: {message}"
                    );
                }
                other => panic!("expected an environment variable conflict, got {other:?}"),
            }
        }

        let (merged, resolution) = fixture
            .environments
            .resolve_authorized(
                None,
                &fixture.project_id,
                &[
                    fixture.environment_id.clone(),
                    staging.environment_id.clone(),
                ],
                false,
                ExecutionConflictStrategy::LastWins,
            )
            .expect("lastWins must merge");
        assert_eq!(resolution.overridden_count, 1);
        let duplicate = merged
            .iter()
            .find(|variable| variable.name == "DUPLICATE")
            .expect("merged duplicate");
        assert_eq!(duplicate.value.as_str(), "second-secret-value");
        let existing = merged
            .iter()
            .find(|variable| variable.name == "EXISTING")
            .expect("distinct variable merges cleanly");
        assert_eq!(existing.value.as_str(), "old");
    }
}
