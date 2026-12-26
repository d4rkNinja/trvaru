//! Storage-profile management surface for the TUI.
//!
//! This module is a thin interface adapter: every list/add/rename/use/remove/
//! probe/migrate action delegates to the same `ProfileService` and
//! `StorageMigrationService` operations the CLI `db profile *`, `db ping`,
//! and `db migrate` commands use. No business rule lives here. Collected
//! connection URLs and passphrases stay in zeroizing buffers and are
//! converted to `SecretString` only at the service boundary; they are never
//! rendered, logged, or placed in status text.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use zeroize::Zeroizing;

use crate::modules::database::migration::{DestinationState, StorageMigrationRequest};
use crate::modules::database::remote::{PostgresFlavor, RemoteTarget};
use crate::modules::onboarding::service::{
    InitializationRequest, NeverCancelled, StorageSelection,
};
use crate::modules::profile::registry::ProfileStorage;
use crate::modules::profile::{ProfileStorageInput, ProfileSummary, RegisterProfileRequest};
use crate::presentation::probe::probe_state_message;
use crate::presentation::terminal::sanitize_control_text;
use crate::security::secrets::SecretString;

use super::app::{OrgServices, open_confirm, open_text_dialog};
use super::state::{
    AppState, ConfirmAction, Dialog, ListPicker, MAX_KEY_PATH_CHARS, MAX_NAME_CHARS,
    MAX_VALUE_CHARS, Mode, PickerPurpose, TextAction, TuiAction, View,
};
use crate::modules::credential::service::CredentialService;

/// Remote/file provider choices offered by the add and move pickers. Row
/// order is fixed so muscle memory matches the CLI datastore vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StorageProvider {
    /// Local encrypted file container.
    File,
    /// MongoDB deployment.
    Mongodb,
    /// Self-hosted or managed PostgreSQL server.
    Postgresql,
    /// Neon serverless PostgreSQL.
    Neon,
}

impl StorageProvider {
    /// Operator-facing provider label, matching `RemoteTarget::provider_label`.
    const fn label(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Mongodb => "MongoDB",
            Self::Postgresql => "PostgreSQL",
            Self::Neon => "Neon",
        }
    }

    /// Whether this provider needs a per-operation connection URL.
    const fn is_remote(self) -> bool {
        !matches!(self, Self::File)
    }

    fn from_value(value: &str) -> Option<Self> {
        Some(match value {
            "file" => Self::File,
            "mongodb" => Self::Mongodb,
            "postgresql" => Self::Postgresql,
            "neon" => Self::Neon,
            _ => return None,
        })
    }
}

const PROVIDER_ROWS: &[(&str, &str)] = &[
    ("file", "Local file — encrypted container on this machine"),
    ("mongodb", "MongoDB — remote zero-knowledge document store"),
    ("postgresql", "PostgreSQL — self-hosted or managed server"),
    ("neon", "Neon — serverless PostgreSQL"),
];

/// One input step of a storage workflow. Secret steps are always masked;
/// their buffers are zeroizing and never rendered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StorageField {
    /// Id for a new profile being registered or initialized.
    ProfileId,
    /// Replacement id for the selected profile.
    NewProfileId,
    /// Local data-file path (file provider).
    DataFile,
    /// Owner key-file path.
    KeyFile,
    /// MongoDB database name.
    Database,
    /// MongoDB catalog collection.
    DatabaseCollection,
    /// MongoDB vault collection.
    VaultCollection,
    /// PostgreSQL-family schema name.
    Schema,
    /// Vault created during initialization.
    VaultName,
    /// Recovery-kit file path (initialization).
    RecoveryFile,
    /// Create-only migration backup path.
    BackupPath,
    /// Masked connection URL (add/test) or destination URL (migrate).
    Url,
    /// Masked connection URL for a remote migration source.
    SourceUrl,
    /// Masked key-file passphrase authenticating the source or key file.
    Passphrase,
    /// Masked master passphrase for a newly initialized database.
    MasterPassphrase,
    /// Masked master-passphrase confirmation.
    ConfirmMasterPassphrase,
    /// Masked recovery passphrase.
    RecoveryPassphrase,
    /// Masked recovery-passphrase confirmation.
    ConfirmRecoveryPassphrase,
}

impl StorageField {
    /// Whether the step's buffer must be masked and zeroized.
    const fn is_secret(self) -> bool {
        matches!(
            self,
            Self::Url
                | Self::SourceUrl
                | Self::Passphrase
                | Self::MasterPassphrase
                | Self::ConfirmMasterPassphrase
                | Self::RecoveryPassphrase
                | Self::ConfirmRecoveryPassphrase
        )
    }

    /// Dialog title and character bound for the step.
    fn prompt(self, flow: &StorageFlow) -> (String, usize) {
        let (title, bound) = match self {
            Self::ProfileId => ("Profile id".to_owned(), MAX_NAME_CHARS),
            Self::NewProfileId => (
                format!(
                    "New id for profile '{}'",
                    flow.target.as_ref().map_or("", |target| target.id.as_str())
                ),
                MAX_NAME_CHARS,
            ),
            Self::DataFile => ("Data file path".to_owned(), MAX_KEY_PATH_CHARS),
            Self::KeyFile => ("Key file path".to_owned(), MAX_KEY_PATH_CHARS),
            Self::Database => ("MongoDB database name".to_owned(), MAX_NAME_CHARS),
            Self::DatabaseCollection => ("MongoDB database collection".to_owned(), MAX_NAME_CHARS),
            Self::VaultCollection => ("MongoDB vault collection".to_owned(), MAX_NAME_CHARS),
            Self::Schema => (
                format!(
                    "{} schema",
                    flow.provider.map_or("PostgreSQL", StorageProvider::label)
                ),
                MAX_NAME_CHARS,
            ),
            Self::VaultName => ("Vault name".to_owned(), MAX_NAME_CHARS),
            Self::RecoveryFile => ("Recovery kit file path".to_owned(), MAX_KEY_PATH_CHARS),
            Self::BackupPath => (
                "Encrypted backup file path (must not exist)".to_owned(),
                MAX_KEY_PATH_CHARS,
            ),
            Self::Url => (
                format!(
                    "{} connection URL",
                    flow.provider.map_or("Remote", StorageProvider::label)
                ),
                MAX_VALUE_CHARS,
            ),
            Self::SourceUrl => (
                format!(
                    "Current {} connection URL",
                    flow.target.as_ref().map_or("source".to_owned(), |target| {
                        storage_label(&target.storage).to_owned()
                    })
                ),
                MAX_VALUE_CHARS,
            ),
            Self::Passphrase => ("Key-file passphrase".to_owned(), MAX_VALUE_CHARS),
            Self::MasterPassphrase => ("Master passphrase".to_owned(), MAX_VALUE_CHARS),
            Self::ConfirmMasterPassphrase => {
                ("Confirm master passphrase".to_owned(), MAX_VALUE_CHARS)
            }
            Self::RecoveryPassphrase => ("Recovery passphrase".to_owned(), MAX_VALUE_CHARS),
            Self::ConfirmRecoveryPassphrase => {
                ("Confirm recovery passphrase".to_owned(), MAX_VALUE_CHARS)
            }
        };
        (title, bound)
    }
}

/// Workflow kind; maps onto exactly one shared-service operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StorageFlowKind {
    /// Register an existing database or initialize a new one (`db profile add`).
    AddProfile,
    /// Rename the selected profile (`db profile rename`).
    RenameProfile,
    /// Probe the selected profile's storage (`db ping`).
    TestConnection,
    /// Move the selected profile's encrypted database (`db migrate`).
    MoveStorage,
}

/// Values collected across the steps of one flow. Non-secret routing fields
/// are plain strings; every secret stays zeroizing until the service call.
#[derive(Default)]
pub(crate) struct StorageFlowValues {
    profile_id: String,
    new_profile_id: String,
    data_file: String,
    key_file: String,
    database: String,
    database_collection: String,
    vault_collection: String,
    schema: String,
    vault_name: String,
    recovery_file: String,
    backup_path: String,
    url: Option<Zeroizing<String>>,
    source_url: Option<Zeroizing<String>>,
    passphrase: Option<Zeroizing<String>>,
    master_passphrase: Option<Zeroizing<String>>,
    master_confirmation: Option<Zeroizing<String>>,
    recovery_passphrase: Option<Zeroizing<String>>,
    recovery_confirmation: Option<Zeroizing<String>>,
}

impl std::fmt::Debug for StorageFlowValues {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StorageFlowValues")
            .field("profile_id", &self.profile_id)
            .field("secrets", &"<redacted>")
            .finish_non_exhaustive()
    }
}

/// In-progress storage workflow. Provider selection precedes the field
/// steps; a migration preview is held between the confirm dialog and `run`.
pub(crate) struct StorageFlow {
    /// Operation the flow resolves to.
    pub(crate) kind: StorageFlowKind,
    /// Selected profile the operation targets (rename/test/remove/migrate).
    pub(crate) target: Option<ProfileSummary>,
    /// Destination/new-storage provider chosen through the picker.
    pub(crate) provider: Option<StorageProvider>,
    /// Add-profile: `true` initializes a new database, `false` registers one.
    pub(crate) initialize: bool,
    /// Ordered input steps after provider/mode selection.
    pub(crate) steps: Vec<StorageField>,
    /// Index of the step currently collecting input.
    pub(crate) step_index: usize,
    /// Collected field values (secrets zeroized).
    pub(crate) values: StorageFlowValues,
    /// Migration preview awaiting explicit confirmation, then `run`.
    preview_pending: bool,
}

impl std::fmt::Debug for StorageFlow {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StorageFlow")
            .field("kind", &self.kind)
            .field("provider", &self.provider)
            .field("step_index", &self.step_index)
            .field("values", &"<redacted>")
            .finish_non_exhaustive()
    }
}

/// Storage-view presentation state: service projections only. Workflow
/// secrets live in `flow` and are dropped when the flow closes.
#[derive(Debug, Default)]
pub(crate) struct StorageUiState {
    /// Whether `list` has completed at least once (loading state otherwise).
    pub(crate) loaded: bool,
    /// Latest profile summaries, in registry order.
    pub(crate) profiles: Vec<ProfileSummary>,
    /// Last list/service error, already safe for the status surface.
    pub(crate) error: Option<String>,
    /// Selected row.
    pub(crate) selected: usize,
    /// Active multi-step workflow (provider pick, fields, preview, confirm).
    pub(crate) flow: Option<StorageFlow>,
    /// Profile this session writes through (`--profile` id or the registry
    /// current); used for the session-active marker and the migrate lock.
    pub(crate) session_profile_id: Option<String>,
    /// Set when a migration receipt must end the session: the migrated
    /// profile was this session's active one and its cached connection URL
    /// can no longer reach the data.
    pub(crate) lock_after_receipt: bool,
    /// Content view to restore when leaving storage.
    pub(crate) return_view: View,
}

impl StorageUiState {
    /// Currently selected profile row.
    pub(crate) fn selected_profile(&self) -> Option<&ProfileSummary> {
        self.profiles.get(self.selected)
    }
}

/// Non-secret provider label for a profile's stored routing.
pub(crate) fn storage_label(storage: &ProfileStorage) -> &'static str {
    match storage {
        ProfileStorage::File { .. } => "File",
        ProfileStorage::Remote(target) => target.provider_label(),
    }
}

/// Non-secret routing summary shown in the table: the file path for local
/// storage, or the remote schema/namespace (never the URL) for remote.
pub(crate) fn storage_routing_summary(storage: &ProfileStorage) -> String {
    match storage {
        ProfileStorage::File { data_file } => sanitize_control_text(data_file),
        ProfileStorage::Remote(target) => sanitize_control_text(&target.summary_location()),
    }
}

/// Reloads the profile list through the shared profile service. The
/// session-active profile id is refreshed with the list so the marker and
/// the migrate-lock decision cannot drift from the registry's current.
pub(crate) fn refresh(org: &OrgServices, state: &mut AppState) {
    match org.profiles.list(org.key_context.config_dir.as_deref()) {
        Ok(profiles) => {
            state.storage.loaded = true;
            state.storage.error = None;
            let last = profiles.len().saturating_sub(1);
            state.storage.selected = state.storage.selected.min(last);
            state.storage.session_profile_id = org.key_context.profile_id.clone().or_else(|| {
                profiles
                    .iter()
                    .find(|profile| profile.current)
                    .map(|profile| profile.id.clone())
            });
            state.storage.profiles = profiles;
        }
        Err(error) => {
            state.storage.loaded = true;
            state.storage.profiles.clear();
            state.storage.error = Some(error.to_string());
        }
    }
}

/// Storage-view key handling: row movement plus the same `TuiAction`
/// dispatch path as palette rows.
pub(crate) fn handle_key(
    service: &CredentialService,
    org: &OrgServices,
    state: &mut AppState,
    key: KeyEvent,
) {
    let count = state.storage.profiles.len();
    match key.code {
        KeyCode::Esc => super::app::dispatch(service, org, state, TuiAction::CloseStorageView),
        KeyCode::Char('j') | KeyCode::Down => {
            if state.storage.selected + 1 < count {
                state.storage.selected += 1;
            }
        }
        KeyCode::Char('k') | KeyCode::Up => {
            state.storage.selected = state.storage.selected.saturating_sub(1);
        }
        KeyCode::Char('g') => state.storage.selected = 0,
        KeyCode::Char('G') => {
            state.storage.selected = count.saturating_sub(1);
        }
        KeyCode::Char(':') => super::app::open_palette(state),
        _ => {
            if let Some(action) = super::keymap::storage_action(key.code) {
                super::app::dispatch(service, org, state, action);
            }
        }
    }
}

/// Begins a storage workflow on the selected profile. Actions with no flow
/// execute immediately; the rest open a picker or the first field dialog.
pub(crate) fn dispatch(org: &OrgServices, state: &mut AppState, action: TuiAction) {
    use TuiAction as A;
    match action {
        A::RefreshStorage => {
            refresh(org, state);
            state.set_status("Storage profiles refreshed.", false);
        }
        A::StorageAddProfile => {
            state.storage.flow = Some(StorageFlow {
                kind: StorageFlowKind::AddProfile,
                target: None,
                provider: None,
                initialize: false,
                steps: Vec::new(),
                step_index: 0,
                values: StorageFlowValues::default(),
                preview_pending: false,
            });
            open_provider_picker(state, PickerPurpose::StorageAddProvider);
        }
        A::StorageRenameProfile => {
            let Some(target) = state.storage.selected_profile().cloned() else {
                return;
            };
            begin_flow(
                state,
                StorageFlowKind::RenameProfile,
                Some(target),
                None,
                false,
            );
        }
        A::StorageUseProfile => {
            let Some(profile) = state.storage.selected_profile().cloned() else {
                return;
            };
            match org
                .profiles
                .select(org.key_context.config_dir.as_deref(), &profile.id)
            {
                Ok(_) => {
                    refresh(org, state);
                    state.set_status(
                        format!(
                            "Profile '{}' is now current.",
                            sanitize_control_text(&profile.id)
                        ),
                        false,
                    );
                }
                Err(error) => state.set_status(error.to_string(), true),
            }
        }
        A::StorageRemoveProfile => {
            let Some(profile) = state.storage.selected_profile().cloned() else {
                return;
            };
            let remote = matches!(profile.storage, ProfileStorage::Remote(_));
            open_confirm(
                state,
                "Remove profile",
                vec![
                    format!(
                        "Remove profile '{}' from this machine's registry?",
                        sanitize_control_text(&profile.id)
                    ),
                    if remote {
                        "The remote database is not touched; the profile can be re-registered later."
                            .to_owned()
                    } else {
                        "The data file and key file are preserved on disk.".to_owned()
                    },
                    if profile.current {
                        "This profile is current; another profile becomes current after removal."
                            .to_owned()
                    } else {
                        "The current profile is unchanged.".to_owned()
                    },
                ],
                ConfirmAction::RemoveProfile,
            );
        }
        A::StorageTestConnection => {
            let Some(profile) = state.storage.selected_profile().cloned() else {
                return;
            };
            if matches!(profile.storage, ProfileStorage::Remote(_)) {
                begin_flow(
                    state,
                    StorageFlowKind::TestConnection,
                    Some(profile),
                    None,
                    false,
                );
            } else {
                run_probe(org, state, &profile, None);
            }
        }
        A::StorageMoveStorage => {
            let Some(target) = state.storage.selected_profile().cloned() else {
                return;
            };
            state.storage.flow = Some(StorageFlow {
                kind: StorageFlowKind::MoveStorage,
                target: Some(target),
                provider: None,
                initialize: false,
                steps: Vec::new(),
                step_index: 0,
                values: StorageFlowValues::default(),
                preview_pending: false,
            });
            open_provider_picker(state, PickerPurpose::StorageMigrateProvider);
        }
        _ => {}
    }
}

fn open_provider_picker(state: &mut AppState, purpose: PickerPurpose) {
    let title = match purpose {
        PickerPurpose::StorageAddProvider => "Storage provider",
        PickerPurpose::StorageMigrateProvider => "Move storage to",
        _ => "Storage provider",
    };
    state.dialog = Some(Dialog::ListPicker(ListPicker {
        title: title.to_owned(),
        rows: PROVIDER_ROWS
            .iter()
            .map(|(value, label)| ((*value).to_owned(), (*label).to_owned()))
            .collect(),
        index: 0,
        purpose,
        return_mode: state.mode,
    }));
    state.mode = Mode::ConfirmDialog;
}

/// Stores the picked provider and continues the flow: add profiles then
/// choose register-vs-initialize; migrations go straight to field steps.
pub(crate) fn picker_submitted(state: &mut AppState, purpose: &PickerPurpose, value: &str) {
    match purpose {
        PickerPurpose::StorageAddProvider => {
            let Some(provider) = StorageProvider::from_value(value) else {
                state.storage.flow = None;
                return;
            };
            if let Some(flow) = state.storage.flow.as_mut() {
                flow.provider = Some(provider);
            }
            state.dialog = Some(Dialog::ListPicker(ListPicker {
                title: "Profile source".to_owned(),
                rows: vec![
                    (
                        "register".to_owned(),
                        "Register an existing initialized database".to_owned(),
                    ),
                    (
                        "initialize".to_owned(),
                        "Initialize a new empty database and register it".to_owned(),
                    ),
                ],
                index: 0,
                purpose: PickerPurpose::StorageAddMode,
                return_mode: state.mode,
            }));
            state.mode = Mode::ConfirmDialog;
        }
        PickerPurpose::StorageAddMode => {
            let initialize = value == "initialize";
            let Some(flow) = state.storage.flow.as_mut() else {
                return;
            };
            flow.initialize = initialize;
            let provider = flow.provider.unwrap_or(StorageProvider::File);
            let steps = add_steps(provider, initialize);
            if let Some(flow) = state.storage.flow.as_mut() {
                flow.steps = steps;
                flow.step_index = 0;
            }
            open_field_dialog(state);
        }
        PickerPurpose::StorageMigrateProvider => {
            let Some(provider) = StorageProvider::from_value(value) else {
                state.storage.flow = None;
                return;
            };
            let remote_source = state
                .storage
                .flow
                .as_ref()
                .and_then(|flow| flow.target.as_ref())
                .is_some_and(|target| matches!(target.storage, ProfileStorage::Remote(_)));
            let steps = migrate_steps(provider, remote_source);
            if let Some(flow) = state.storage.flow.as_mut() {
                flow.provider = Some(provider);
                flow.steps = steps;
                flow.step_index = 0;
            }
            open_field_dialog(state);
        }
        _ => {}
    }
}

/// Cancelling a picker drops the staged flow (and any collected secrets).
pub(crate) fn picker_cancelled(state: &mut AppState, purpose: &PickerPurpose) {
    if matches!(
        purpose,
        &PickerPurpose::StorageAddProvider
            | PickerPurpose::StorageAddMode
            | PickerPurpose::StorageMigrateProvider
    ) {
        state.storage.flow = None;
    }
}

/// Ordered input steps for add-profile once provider and mode are known.
fn add_steps(provider: StorageProvider, initialize: bool) -> Vec<StorageField> {
    let mut steps = vec![StorageField::ProfileId];
    push_routing_fields(provider, &mut steps);
    steps.push(StorageField::KeyFile);
    if initialize {
        if provider.is_remote() {
            steps.push(StorageField::Url);
        }
        steps.extend([
            StorageField::VaultName,
            StorageField::RecoveryFile,
            StorageField::MasterPassphrase,
            StorageField::ConfirmMasterPassphrase,
            StorageField::RecoveryPassphrase,
            StorageField::ConfirmRecoveryPassphrase,
        ]);
    } else {
        if provider.is_remote() {
            steps.push(StorageField::Url);
        }
        steps.push(StorageField::Passphrase);
    }
    steps
}

/// Ordered input steps for move-storage once the destination provider is
/// known. Secrets come last, in the CLI's frame order: passphrase, then the
/// remote source URL, then the remote destination URL.
fn migrate_steps(provider: StorageProvider, remote_source: bool) -> Vec<StorageField> {
    let mut steps = Vec::new();
    push_routing_fields(provider, &mut steps);
    steps.push(StorageField::BackupPath);
    steps.push(StorageField::Passphrase);
    if remote_source {
        steps.push(StorageField::SourceUrl);
    }
    if provider.is_remote() {
        steps.push(StorageField::Url);
    }
    steps
}

fn push_routing_fields(provider: StorageProvider, steps: &mut Vec<StorageField>) {
    match provider {
        StorageProvider::File => steps.push(StorageField::DataFile),
        StorageProvider::Mongodb => steps.extend([
            StorageField::Database,
            StorageField::DatabaseCollection,
            StorageField::VaultCollection,
        ]),
        StorageProvider::Postgresql | StorageProvider::Neon => steps.push(StorageField::Schema),
    }
}

/// Steps for flows that act on the selected profile without a provider pick.
fn simple_steps(kind: StorageFlowKind, target: &ProfileSummary) -> Vec<StorageField> {
    match kind {
        StorageFlowKind::RenameProfile => vec![StorageField::NewProfileId],
        StorageFlowKind::TestConnection => match &target.storage {
            ProfileStorage::Remote(_) => vec![StorageField::Url],
            ProfileStorage::File { .. } => Vec::new(),
        },
        StorageFlowKind::AddProfile | StorageFlowKind::MoveStorage => Vec::new(),
    }
}

fn begin_flow(
    state: &mut AppState,
    kind: StorageFlowKind,
    target: Option<ProfileSummary>,
    provider: Option<StorageProvider>,
    initialize: bool,
) {
    let steps = target
        .as_ref()
        .map_or_else(Vec::new, |target| simple_steps(kind, target));
    state.storage.flow = Some(StorageFlow {
        kind,
        target,
        provider,
        initialize,
        steps,
        step_index: 0,
        values: StorageFlowValues::default(),
        preview_pending: false,
    });
    open_field_dialog(state);
}

/// Opens the masked/unmasked dialog for the flow's current step. A flow
/// with no remaining steps executes immediately.
fn open_field_dialog(state: &mut AppState) {
    let Some(flow) = state.storage.flow.as_ref() else {
        return;
    };
    let Some(field) = flow.steps.get(flow.step_index).copied() else {
        return;
    };
    let (title, bound) = field.prompt(flow);
    open_text_dialog(
        state,
        title,
        field.is_secret(),
        bound,
        TextAction::StorageField,
    );
}

/// Stores the submitted buffer into the current step and advances; on the
/// last step the collected values execute the shared-service operation.
pub(crate) fn submit_field(org: &OrgServices, state: &mut AppState, buffer: Zeroizing<String>) {
    let Some(flow) = state.storage.flow.as_mut() else {
        return;
    };
    let Some(field) = flow.steps.get(flow.step_index).copied() else {
        state.storage.flow = None;
        return;
    };
    match field {
        StorageField::ProfileId => buffer.as_str().clone_into(&mut flow.values.profile_id),
        StorageField::NewProfileId => {
            buffer.as_str().clone_into(&mut flow.values.new_profile_id);
        }
        StorageField::DataFile => buffer.as_str().clone_into(&mut flow.values.data_file),
        StorageField::KeyFile => buffer.as_str().clone_into(&mut flow.values.key_file),
        StorageField::Database => buffer.as_str().clone_into(&mut flow.values.database),
        StorageField::DatabaseCollection => buffer
            .as_str()
            .clone_into(&mut flow.values.database_collection),
        StorageField::VaultCollection => buffer
            .as_str()
            .clone_into(&mut flow.values.vault_collection),
        StorageField::Schema => buffer.as_str().clone_into(&mut flow.values.schema),
        StorageField::VaultName => buffer.as_str().clone_into(&mut flow.values.vault_name),
        StorageField::RecoveryFile => {
            buffer.as_str().clone_into(&mut flow.values.recovery_file);
        }
        StorageField::BackupPath => buffer.as_str().clone_into(&mut flow.values.backup_path),
        StorageField::Url => flow.values.url = Some(buffer),
        StorageField::SourceUrl => flow.values.source_url = Some(buffer),
        StorageField::Passphrase => flow.values.passphrase = Some(buffer),
        StorageField::MasterPassphrase => flow.values.master_passphrase = Some(buffer),
        StorageField::ConfirmMasterPassphrase => {
            flow.values.master_confirmation = Some(buffer);
        }
        StorageField::RecoveryPassphrase => flow.values.recovery_passphrase = Some(buffer),
        StorageField::ConfirmRecoveryPassphrase => {
            flow.values.recovery_confirmation = Some(buffer);
        }
    }
    flow.step_index += 1;
    if state
        .storage
        .flow
        .as_ref()
        .is_some_and(|flow| flow.step_index < flow.steps.len())
    {
        open_field_dialog(state);
        return;
    }
    finish_flow(org, state);
}

/// Executes the collected flow through the shared services.
fn finish_flow(org: &OrgServices, state: &mut AppState) {
    let Some(flow) = state.storage.flow.take() else {
        return;
    };
    match flow.kind {
        StorageFlowKind::AddProfile => finish_add(org, state, flow),
        StorageFlowKind::RenameProfile => finish_rename(org, state, flow),
        StorageFlowKind::TestConnection => finish_test(org, state, flow),
        StorageFlowKind::MoveStorage => finish_migrate_preview(org, state, flow),
    }
}

/// Non-secret storage input assembled from the collected routing fields.
/// Insecure transport is only ever the session flag, and never for Neon:
/// the remote adapter enforces TLS for Neon endpoints itself, and the flag
/// is suppressed here so the picker cannot opt a Neon target out.
fn storage_input(flow: &StorageFlow, allow_insecure: bool) -> Option<ProfileStorageInput> {
    let provider = flow.provider?;
    Some(match provider {
        StorageProvider::File => ProfileStorageInput::File {
            data_file: flow.values.data_file.trim().to_owned(),
        },
        StorageProvider::Mongodb => ProfileStorageInput::Remote {
            target: RemoteTarget::MongoDb {
                database: flow.values.database.trim().to_owned(),
                database_collection: flow.values.database_collection.trim().to_owned(),
                vault_collection: flow.values.vault_collection.trim().to_owned(),
            },
            allow_insecure_transport: allow_insecure,
        },
        StorageProvider::Postgresql | StorageProvider::Neon => ProfileStorageInput::Remote {
            target: RemoteTarget::Postgres {
                flavor: if provider == StorageProvider::Neon {
                    PostgresFlavor::Neon
                } else {
                    PostgresFlavor::Standard
                },
                schema: flow.values.schema.trim().to_owned(),
            },
            allow_insecure_transport: allow_insecure && provider != StorageProvider::Neon,
        },
    })
}

fn storage_selection(flow: &StorageFlow, allow_insecure: bool) -> Option<StorageSelection> {
    let provider = flow.provider?;
    Some(match provider {
        StorageProvider::File => StorageSelection::File {
            data_file: flow.values.data_file.trim().to_owned(),
        },
        StorageProvider::Mongodb => StorageSelection::Remote {
            target: RemoteTarget::MongoDb {
                database: flow.values.database.trim().to_owned(),
                database_collection: flow.values.database_collection.trim().to_owned(),
                vault_collection: flow.values.vault_collection.trim().to_owned(),
            },
            allow_insecure_transport: allow_insecure,
        },
        StorageProvider::Postgresql | StorageProvider::Neon => StorageSelection::Remote {
            target: RemoteTarget::Postgres {
                flavor: if provider == StorageProvider::Neon {
                    PostgresFlavor::Neon
                } else {
                    PostgresFlavor::Standard
                },
                schema: flow.values.schema.trim().to_owned(),
            },
            allow_insecure_transport: allow_insecure && provider != StorageProvider::Neon,
        },
    })
}

fn take_secret(value: &mut Option<Zeroizing<String>>) -> SecretString {
    value.take().map_or_else(
        || SecretString::new(String::new()),
        |value| SecretString::new(value.as_str().to_owned()),
    )
}

fn take_secret_opt(value: &mut Option<Zeroizing<String>>) -> Option<SecretString> {
    value
        .take()
        .map(|value| SecretString::new(value.as_str().to_owned()))
}

fn finish_add(org: &OrgServices, state: &mut AppState, mut flow: StorageFlow) {
    let profile_id = flow.values.profile_id.trim().to_owned();
    if profile_id.is_empty() {
        state.set_status("Profile id is required.", true);
        return;
    }
    if flow.initialize {
        let Some(selection) = storage_selection(&flow, org.key_context.allow_insecure_transport)
        else {
            state.set_status("Choose a storage provider first.", true);
            return;
        };
        let receipt = org.profiles.create_initialized(InitializationRequest {
            profile_id: Some(profile_id.clone()),
            storage: selection,
            key_file: flow.values.key_file.trim().to_owned(),
            recovery_file: flow.values.recovery_file.trim().to_owned(),
            vault_name: flow.values.vault_name.trim().to_owned(),
            master_passphrase: take_secret(&mut flow.values.master_passphrase),
            master_passphrase_confirmation: take_secret(&mut flow.values.master_confirmation),
            recovery_passphrase: take_secret(&mut flow.values.recovery_passphrase),
            recovery_passphrase_confirmation: take_secret(&mut flow.values.recovery_confirmation),
            database_url: take_secret_opt(&mut flow.values.url),
            config_dir: org.key_context.config_dir.clone(),
        });
        match receipt {
            Ok(receipt) => {
                refresh(org, state);
                state.set_status(
                    format!(
                        "Initialized and registered profile '{}'; use 'u' to switch to it.",
                        sanitize_control_text(&receipt.profile_id)
                    ),
                    false,
                );
            }
            Err(error) => state.set_status(error.to_string(), true),
        }
        return;
    }
    let Some(storage) = storage_input(&flow, org.key_context.allow_insecure_transport) else {
        state.set_status("Choose a storage provider first.", true);
        return;
    };
    match org.profiles.register_existing(RegisterProfileRequest {
        profile_id: profile_id.clone(),
        storage,
        key_file: flow.values.key_file.trim().to_owned(),
        passphrase: take_secret(&mut flow.values.passphrase),
        database_url: take_secret_opt(&mut flow.values.url),
        config_dir: org.key_context.config_dir.clone(),
        select: false,
    }) {
        Ok(profile) => {
            refresh(org, state);
            state.set_status(
                format!(
                    "Registered profile '{}'; use 'u' to switch to it.",
                    sanitize_control_text(&profile.id)
                ),
                false,
            );
        }
        Err(error) => state.set_status(error.to_string(), true),
    }
}

fn finish_rename(org: &OrgServices, state: &mut AppState, flow: StorageFlow) {
    let Some(target) = flow.target.as_ref() else {
        return;
    };
    let new_id = flow.values.new_profile_id.trim().to_owned();
    if new_id.is_empty() {
        state.set_status("New profile id is required.", true);
        return;
    }
    match org
        .profiles
        .rename(org.key_context.config_dir.as_deref(), &target.id, &new_id)
    {
        Ok(_) => {
            refresh(org, state);
            state.set_status(
                format!("Profile renamed to '{}'.", sanitize_control_text(&new_id)),
                false,
            );
        }
        Err(error) => state.set_status(error.to_string(), true),
    }
}

fn finish_test(org: &OrgServices, state: &mut AppState, mut flow: StorageFlow) {
    let Some(target) = flow.target.as_ref() else {
        return;
    };
    let url = take_secret_opt(&mut flow.values.url);
    run_probe(org, state, target, url);
}

fn run_probe(
    org: &OrgServices,
    state: &mut AppState,
    profile: &ProfileSummary,
    url: Option<SecretString>,
) {
    match org.profiles.test_connection(
        org.key_context.config_dir.as_deref(),
        Some(&profile.id),
        url.as_ref(),
        org.key_context.allow_insecure_transport,
    ) {
        Ok(probe) => {
            let message = probe_state_message(storage_label(&profile.storage), &probe);
            state.set_status(
                message,
                probe.state != crate::modules::database::store::ProbeState::Available,
            );
        }
        Err(error) => state.set_status(error.to_string(), true),
    }
}

/// Destination-routing fields are collected; authenticate the source and
/// classify the destination through the shared preview, then ask for the
/// explicit confirmation `run` requires.
fn finish_migrate_preview(org: &OrgServices, state: &mut AppState, mut flow: StorageFlow) {
    if flow.target.is_none() {
        return;
    }
    let Some(destination) = storage_input(&flow, org.key_context.allow_insecure_transport) else {
        state.set_status("Choose a destination provider first.", true);
        return;
    };
    if flow
        .values
        .passphrase
        .as_ref()
        .is_none_or(|value| value.is_empty())
    {
        state.set_status("The key-file passphrase is required to move storage.", true);
        return;
    }
    let request = migration_request(&flow, org, destination, false);
    match org.migration.preview(&request) {
        Ok(preview) => {
            if preview.destination_state == DestinationState::Conflicting {
                state.set_status(
                    format!(
                        "Destination {} already holds different data; the migration was not run. Choose an empty destination.",
                        sanitize_control_text(&preview.destination_summary)
                    ),
                    true,
                );
                return;
            }
            let lines = vec![
                format!(
                    "Move storage for profile '{}' to {}.",
                    sanitize_control_text(&preview.profile_id),
                    sanitize_control_text(&preview.destination_summary),
                ),
                format!(
                    "Database {} at revision {}; {} vault(s), {} encrypted bytes.",
                    preview.database_id,
                    preview.database_revision,
                    preview.vault_count,
                    preview.encrypted_bytes,
                ),
                format!("Destination state: {}.", preview.destination_state.as_str(),),
                format!(
                    "Backup file: {}",
                    sanitize_control_text(&flow.values.backup_path)
                ),
                "The old copy is not deleted; other devices still reach it until re-pointed."
                    .to_owned(),
            ];
            flow.preview_pending = true;
            state.storage.flow = Some(flow);
            open_confirm(
                state,
                "Move storage — preview",
                lines,
                ConfirmAction::ConfirmStorageMigration,
            );
        }
        Err(error) => state.set_status(error.message.clone(), true),
    }
}

/// Runs the confirmed migration with visible stage progress collected into
/// the receipt, then opens the acknowledgement dialog. Migrating the
/// session-active profile locks and exits after acknowledgement so no
/// write can reach the old storage with the cached URL.
pub(crate) fn run_migration(org: &OrgServices, state: &mut AppState) {
    let Some(flow) = state.storage.flow.take() else {
        return;
    };
    if !flow.preview_pending {
        state.set_status("Storage move was not previewed; start again.", true);
        return;
    }
    let Some(destination) = storage_input(&flow, org.key_context.allow_insecure_transport) else {
        state.set_status("Migration destination is incomplete; start again.", true);
        return;
    };
    let request = migration_request(&flow, org, destination, true);
    let mut stages: Vec<&'static str> = Vec::new();
    let mut sink = |event: crate::modules::onboarding::service::ProgressEvent| {
        if stages.last().copied() != Some(event.stage) {
            stages.push(event.stage);
        }
    };
    let result = org
        .migration
        .run(&request, &NeverCancelled, Some(&mut sink));
    match result {
        Ok(receipt) => {
            refresh(org, state);
            let session_active =
                state.storage.session_profile_id.as_deref() == Some(receipt.profile_id.as_str());
            state.storage.lock_after_receipt = session_active;
            let mut lines = vec![
                format!(
                    "Storage moved for profile '{}'.",
                    sanitize_control_text(&receipt.profile_id)
                ),
                format!(
                    "{}; {} vault(s), {} encrypted bytes; database revision {}.",
                    if receipt.imported {
                        "Destination copy imported and verified"
                    } else {
                        "Destination already held the identical copy"
                    },
                    receipt.vault_count,
                    receipt.encrypted_bytes,
                    receipt.database_revision,
                ),
                format!(
                    "Encrypted backup written and read back: {} ({} bytes).",
                    sanitize_control_text(&receipt.backup_path),
                    receipt.backup_bytes,
                ),
                format!(
                    "Completed stages: {}.",
                    stages.join(", ")
                ),
                "The old location still holds a copy; re-point other devices or stop them before they write.".to_owned(),
            ];
            if session_active {
                lines.push(
                    "This is the session's active profile; the TUI locks and exits after this notice."
                        .to_owned(),
                );
            }
            open_confirm(
                state,
                "Move storage — receipt",
                lines,
                ConfirmAction::MigrationReceiptAck,
            );
        }
        Err(error) => {
            let stage = stages.last().copied().unwrap_or("no stage completed");
            state.set_status(
                format!("Migration failed after {stage}: {}", error.message),
                true,
            );
        }
    }
}

/// Applies the receipt acknowledgement: when the migrated profile is the
/// session's active one, lock and exit so its cached URL cannot write to
/// the old storage.
pub(crate) fn receipt_acknowledged(state: &mut AppState) {
    if state.storage.lock_after_receipt {
        state.storage.lock_after_receipt = false;
        state.lock_requested = true;
    }
}

/// Builds the migration request for preview and run. The flow keeps its
/// zeroizing copies (dropped — and zeroized — when the flow closes); the
/// request receives independently zeroized clones because preview and run
/// each authenticate the source separately.
fn migration_request(
    flow: &StorageFlow,
    org: &OrgServices,
    destination: ProfileStorageInput,
    confirmed: bool,
) -> StorageMigrationRequest {
    StorageMigrationRequest {
        profile_id: flow
            .target
            .as_ref()
            .map_or_else(String::new, |target| target.id.clone()),
        destination,
        passphrase: clone_secret(&flow.values.passphrase),
        source_database_url: clone_secret_opt(&flow.values.source_url),
        destination_database_url: clone_secret_opt(&flow.values.url),
        backup_path: flow.values.backup_path.trim().to_owned(),
        config_dir: org.key_context.config_dir.clone(),
        confirmed,
    }
}

fn clone_secret(value: &Option<Zeroizing<String>>) -> SecretString {
    value.as_ref().map_or_else(
        || SecretString::new(String::new()),
        |value| SecretString::new(value.as_str().to_owned()),
    )
}

fn clone_secret_opt(value: &Option<Zeroizing<String>>) -> Option<SecretString> {
    value
        .as_ref()
        .map(|value| SecretString::new(value.as_str().to_owned()))
}
