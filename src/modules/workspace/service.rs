//! Shared portable-workspace application service.
//!
//! The service owns workspace layout, discovery, owner-key resolution,
//! machine-local reference updates, integrity verification, relocation, and
//! the bridge that materializes the existing profile registry for the
//! credential/key/vault services. Interfaces only map arguments and render
//! results.

#![allow(clippy::struct_excessive_bools)] // Independent verification facts are reported separately.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::core::types::time::Clock;
use crate::modules::credential::domain::CredentialError;
use crate::modules::credential::service::{CredentialService, UnlockRequest};
use crate::modules::database::documents::{
    FileContainer, REVISION_ANCHOR_MAX_BYTES, container_to_bytes,
};
use crate::modules::database::keyfile::KEYFILE_MAX_BYTES;
use crate::modules::database::store::DatabaseStoreFactoryPort;
use crate::modules::onboarding::application::OnboardingService;
use crate::modules::onboarding::service::{
    FailureCategory, InitializationRequest, NeverCancelled, StorageSelection,
};
use crate::modules::profile::registry::{
    ProfileEntry, ProfileRegistry, ProfileStorage, registry_from_bytes, registry_to_bytes,
};
use crate::security::crypto::CryptoPrimitives;
use crate::security::protection::{
    LockGuard, LockPort, PathOccupant, ProtectedFileSystemPort, ProtectionErrorKind,
};
use crate::security::secrets::SecretString;
use crate::shared::identifiers::{identifier_from_bytes, prefixed_uuid4_from_bytes};
use crate::shared::paths::ProtectedPathBuf;
use crate::shared::time::format_canonical_timestamp;

use super::archive::{
    self, EXPORT_MAX_ARCHIVE_BYTES, EXPORT_MAX_FILE_BYTES, ExportFileEntry, ExportIndex,
    ExportMode, ExportReceipt, ImportReceipt, ImportRequest, WorkspaceExportRequest,
};
use super::discovery::{self, KeyDiscovery};
use super::error::{
    WorkspaceError, WorkspaceFailure, corrupted, inaccessible, storage, unsafe_path, unsupported,
    validation,
};
use super::layout::{self, WorkspaceLayout};
use super::local::{ActiveWorkspace, LocalWorkspaceEntry, LocalWorkspaceRegistry};
use super::manifest::{OwnerKeyMode, WORKSPACE_FORMAT_VERSION, WorkspaceManifest};
use super::migration::{
    MIGRATION_STATE_FILE, MIGRATION_STATE_MAX_BYTES, MigrateWorkspaceRequest, MigrationReceipt,
    MigrationState,
};
use super::paths::{absolute, portable_relative, resolve_inside};

/// Bounded number of directory entries inventoried in one workspace walk.
const INVENTORY_MAX_ENTRIES: usize = 50_000;
/// Bounded recursion depth for a workspace walk.
const INVENTORY_MAX_DEPTH: usize = 32;

/// Request to create a brand-new workspace and its first vault identity.
pub(crate) struct CreateWorkspaceRequest {
    pub(crate) path: PathBuf,
    pub(crate) key_path: Option<PathBuf>,
    pub(crate) recovery_path: Option<PathBuf>,
    pub(crate) label: String,
    pub(crate) vault_name: String,
    pub(crate) profile_id: Option<String>,
    pub(crate) master_passphrase: SecretString,
    pub(crate) master_confirmation: SecretString,
    pub(crate) recovery_passphrase: SecretString,
    pub(crate) recovery_confirmation: SecretString,
}

/// Request to open (and optionally unlock) an existing workspace.
pub(crate) struct OpenWorkspaceRequest {
    pub(crate) path: PathBuf,
    pub(crate) key_path: Option<PathBuf>,
    pub(crate) passphrase: Option<SecretString>,
    pub(crate) vault_id: Option<String>,
    pub(crate) activate: bool,
}

/// Request to relocate a workspace with verified copy semantics.
pub(crate) struct RelocateWorkspaceRequest {
    pub(crate) source: Option<PathBuf>,
    pub(crate) destination: PathBuf,
    pub(crate) remove_source: bool,
    pub(crate) confirmed: bool,
}

/// Request to register an external owner-key location.
pub(crate) struct KeyLocationRequest {
    pub(crate) workspace: Option<PathBuf>,
    pub(crate) key_path: PathBuf,
}

/// Secret-free workspace summary shared by create/open/switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceSummary {
    pub(crate) path: String,
    pub(crate) workspace_id: String,
    pub(crate) label: String,
    pub(crate) format_version: u32,
    pub(crate) profile_id: Option<String>,
    pub(crate) database_id: Option<String>,
    pub(crate) owner_key_mode: &'static str,
    pub(crate) owner_key_path: Option<String>,
    pub(crate) owner_key_present: bool,
    pub(crate) unlocked: bool,
    pub(crate) active: bool,
}

/// One local workspace list row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceListEntry {
    pub(crate) workspace_id: String,
    pub(crate) label: String,
    pub(crate) path: String,
    pub(crate) active: bool,
    pub(crate) exists: bool,
    pub(crate) owner_key_present: Option<bool>,
    pub(crate) last_opened_at: String,
}

/// Structural workspace information that requires no passphrase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceInfo {
    pub(crate) path: String,
    pub(crate) workspace_id: String,
    pub(crate) label: String,
    pub(crate) format_version: u32,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
    pub(crate) active: bool,
    pub(crate) owner_key_mode: &'static str,
    pub(crate) owner_key_path: Option<String>,
    pub(crate) owner_key_present: bool,
    pub(crate) owner_key_status: &'static str,
    pub(crate) profile_id: Option<String>,
    pub(crate) database_id: Option<String>,
    pub(crate) database_revision: Option<u64>,
    pub(crate) vault_count: Option<usize>,
    pub(crate) storage_present: bool,
    pub(crate) anchor_present: bool,
    pub(crate) corrupted: bool,
    pub(crate) file_count: usize,
    pub(crate) total_bytes: u64,
}

/// One named verification check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceCheck {
    pub(crate) name: &'static str,
    pub(crate) status: &'static str,
    pub(crate) detail: String,
}

/// Aggregate structural (and optional authenticated) verification.
///
/// `mode` is `"authenticated"` when authentication was requested with a
/// passphrase and `"structural"` when only layout/integrity facts were
/// checked. `authenticated` is true only when an actual unlock succeeded;
/// requested authentication that could not run fails (`ok == false`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceVerification {
    pub(crate) ok: bool,
    pub(crate) workspace_id: Option<String>,
    pub(crate) owner_key: Option<String>,
    pub(crate) unlocked: bool,
    pub(crate) authenticated: bool,
    pub(crate) mode: &'static str,
    pub(crate) checks: Vec<WorkspaceCheck>,
}

/// Relocation receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceRelocation {
    pub(crate) workspace_id: String,
    pub(crate) source: String,
    pub(crate) destination: String,
    pub(crate) files: usize,
    pub(crate) bytes: u64,
    pub(crate) verified: bool,
    pub(crate) source_removed: bool,
}

/// External key registration receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyLocationReceipt {
    pub(crate) workspace_id: String,
    pub(crate) location: String,
    pub(crate) database_id: String,
    pub(crate) matches_workspace: bool,
}

struct ProfileMetadata {
    id: String,
    database_id: Option<String>,
}

struct InventoryFile {
    relative: String,
    path: PathBuf,
    bytes: u64,
}

struct Inventory {
    files: Vec<InventoryFile>,
    total_bytes: u64,
    links: Vec<String>,
    special: Vec<String>,
}

impl Inventory {
    fn relative_paths(&self) -> BTreeSet<&str> {
        self.files
            .iter()
            .map(|file| file.relative.as_str())
            .collect()
    }
}

/// Portable workspace coordinator.
pub(crate) struct WorkspaceService {
    fs: Arc<dyn ProtectedFileSystemPort>,
    locking: Arc<dyn LockPort>,
    crypto: Arc<dyn CryptoPrimitives>,
    stores: Arc<dyn DatabaseStoreFactoryPort>,
    clock: Arc<dyn Clock>,
    onboarding: Arc<OnboardingService>,
    credentials: Arc<CredentialService>,
    local: LocalWorkspaceRegistry,
}

impl WorkspaceService {
    #[allow(clippy::too_many_arguments)] // The composition root injects each port exactly once.
    pub(crate) fn new(
        fs: Arc<dyn ProtectedFileSystemPort>,
        locking: Arc<dyn LockPort>,
        crypto: Arc<dyn CryptoPrimitives>,
        stores: Arc<dyn DatabaseStoreFactoryPort>,
        clock: Arc<dyn Clock>,
        onboarding: Arc<OnboardingService>,
        credentials: Arc<CredentialService>,
        local: LocalWorkspaceRegistry,
    ) -> Self {
        Self {
            fs,
            locking,
            crypto,
            stores,
            clock,
            onboarding,
            credentials,
            local,
        }
    }

    /// Workspace currently referenced as active on this machine, if any.
    pub(crate) fn active_workspace(&self) -> Result<Option<ActiveWorkspace>, WorkspaceError> {
        self.local.active()
    }

    fn timestamp(&self) -> Result<String, WorkspaceError> {
        format_canonical_timestamp(self.clock.now())
            .ok_or_else(|| validation("system clock is outside the supported range"))
    }

    fn protected(path: &Path) -> Result<ProtectedPathBuf, WorkspaceError> {
        ProtectedPathBuf::new(path.to_path_buf())
            .map_err(|_| validation("workspace path is not a valid protected path"))
    }

    fn read_protected(&self, path: &Path, max: u64) -> Result<Vec<u8>, WorkspaceError> {
        let path = Self::protected(path)?;
        self.fs
            .read_owner_only_file(&path, max)
            .map_err(|error| match error.kind() {
                ProtectionErrorKind::NotFound => {
                    WorkspaceError::new(WorkspaceFailure::NotFound, "workspace file is missing")
                }
                ProtectionErrorKind::Unsafe => inaccessible("workspace file is unsafe to read"),
                _ => inaccessible("workspace file cannot be read"),
            })
    }

    fn write_create(&self, path: &Path, bytes: &[u8]) -> Result<(), WorkspaceError> {
        let path = Self::protected(path)?;
        self.fs
            .create_owner_only_file(&path, bytes)
            .map_err(|error| match error.kind() {
                ProtectionErrorKind::Exists => WorkspaceError::new(
                    WorkspaceFailure::Conflict,
                    "destination already contains Trvaru data",
                ),
                ProtectionErrorKind::Unsafe => unsafe_path("destination path is unsafe"),
                _ => storage("workspace file cannot be created"),
            })
    }

    fn write_replace(&self, path: &Path, bytes: &[u8]) -> Result<(), WorkspaceError> {
        let path = Self::protected(path)?;
        self.fs
            .replace_owner_only_file(&path, bytes)
            .map_err(|error| match error.kind() {
                ProtectionErrorKind::NotFound => {
                    WorkspaceError::new(WorkspaceFailure::NotFound, "workspace file is missing")
                }
                ProtectionErrorKind::Unsafe => unsafe_path("workspace file is unsafe to replace"),
                _ => storage("workspace file cannot be updated"),
            })
    }

    fn read_manifest(&self, layout: &WorkspaceLayout) -> Result<WorkspaceManifest, WorkspaceError> {
        let bytes = self.read_protected(
            &layout.manifest_path(),
            super::manifest::WORKSPACE_MANIFEST_MAX_BYTES,
        )?;
        WorkspaceManifest::from_bytes(&bytes)
    }

    fn read_registry(&self, layout: &WorkspaceLayout) -> Result<ProfileRegistry, WorkspaceError> {
        let path = Self::protected(&layout.profile_registry_path())?;
        super::super::profile::access::read_registry(self.fs.as_ref(), &path)
            .map_err(|_| corrupted("workspace profile registry is malformed or unsafe"))
    }

    fn single_profile(registry: &ProfileRegistry) -> Result<&ProfileEntry, WorkspaceError> {
        match registry.profiles.as_slice() {
            [profile] => Ok(profile),
            [] => Err(validation("workspace profile registry is empty")),
            _ => Err(unsupported(
                "workspace storage format v1 supports exactly one datastore profile",
            )),
        }
    }

    fn profile_metadata(registry: &ProfileRegistry) -> Result<ProfileMetadata, WorkspaceError> {
        let profile = Self::single_profile(registry)?;
        Ok(ProfileMetadata {
            id: profile.id.clone(),
            database_id: profile.database_id.clone(),
        })
    }

    fn resolve_workspace_root(&self, requested: Option<&Path>) -> Result<PathBuf, WorkspaceError> {
        if let Some(path) = requested {
            return absolute(path);
        }
        let active = self.local.active()?.ok_or_else(|| {
            WorkspaceError::new(
                WorkspaceFailure::NotFound,
                "no active workspace; pass a workspace path or open one first",
            )
        })?;
        Ok(PathBuf::from(active.path))
    }

    fn ensure_creatable_root(root: &Path) -> Result<(), WorkspaceError> {
        match std::fs::symlink_metadata(root) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    return Err(unsafe_path("workspace path is not a real directory"));
                }
                let mut entries = std::fs::read_dir(root)
                    .map_err(|_| inaccessible("workspace directory cannot be read"))?;
                if entries.next().is_some() {
                    return Err(WorkspaceError::new(
                        WorkspaceFailure::Conflict,
                        "workspace destination is not empty",
                    ));
                }
                Ok(())
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                layout::create_directory(root)
            }
            Err(_) => Err(inaccessible("workspace destination cannot be inspected")),
        }
    }

    fn classify_key_failure(discovery: &KeyDiscovery) -> WorkspaceError {
        if discovery.mismatched() > 0 {
            return WorkspaceError::new(
                WorkspaceFailure::IncorrectOwnerKey,
                "owner key belongs to a different workspace database",
            );
        }
        if discovery.unsafe_objects() > 0 {
            return inaccessible(
                "owner-key candidates exist but none can be read safely (links or broad permissions)",
            );
        }
        if discovery.malformed() > 0 {
            return WorkspaceError::new(
                WorkspaceFailure::IncorrectOwnerKey,
                "owner-key candidates are malformed or not Trvaru keys",
            );
        }
        WorkspaceError::new(
            WorkspaceFailure::MissingOwnerKey,
            "no owner key was found; restore it, pass its path, or register its location",
        )
    }

    fn classify_unlock_error(error: &CredentialError) -> WorkspaceError {
        match error {
            CredentialError::ArtifactMissing => WorkspaceError::new(
                WorkspaceFailure::MissingOwnerKey,
                "owner key or encrypted database file is missing",
            ),
            CredentialError::Locked => {
                WorkspaceError::new(WorkspaceFailure::LockedOwnerKey, "owner key is locked")
            }
            CredentialError::Authentication => WorkspaceError::new(
                WorkspaceFailure::IncorrectOwnerKey,
                "the passphrase did not authenticate this workspace's owner key",
            ),
            CredentialError::NotFound => WorkspaceError::new(
                WorkspaceFailure::NotFound,
                "workspace profile was not found",
            ),
            CredentialError::Malformed | CredentialError::Crypto => {
                corrupted("encrypted workspace records failed validation")
            }
            CredentialError::Conflict | CredentialError::StorageAmbiguous => {
                WorkspaceError::new(WorkspaceFailure::Conflict, "workspace storage is busy")
            }
            CredentialError::Storage => storage("workspace storage operation failed"),
            CredentialError::Ambiguous => WorkspaceError::new(
                WorkspaceFailure::Conflict,
                "workspace has multiple vaults; select one explicitly",
            ),
            _ => workspace_internal("workspace unlock failed"),
        }
    }

    fn map_onboarding(
        error: &crate::modules::onboarding::service::OnboardingError,
    ) -> WorkspaceError {
        match error.category {
            FailureCategory::ExistingInstallation => WorkspaceError::new(
                WorkspaceFailure::Conflict,
                "the selected workspace already contains a Trvaru installation",
            ),
            FailureCategory::UnsafeDestination => unsafe_path(error.message.clone()),
            FailureCategory::Authentication => WorkspaceError::new(
                WorkspaceFailure::Authentication,
                "workspace initialization authentication failed",
            ),
            FailureCategory::Conflict | FailureCategory::Ambiguous => WorkspaceError::new(
                WorkspaceFailure::Conflict,
                "workspace initialization conflicted with existing state",
            ),
            FailureCategory::Storage => storage("workspace initialization storage failed"),
            FailureCategory::UnsupportedStorage => {
                unsupported("requested workspace storage is not supported")
            }
            FailureCategory::Cancelled => WorkspaceError::new(
                WorkspaceFailure::Internal,
                "workspace initialization was cancelled",
            ),
            FailureCategory::Connection => storage("workspace storage connection failed"),
            _ => validation(format!(
                "workspace initialization failed: {}",
                error.message
            )),
        }
    }

    /// Creates a workspace plus its first identity and vault by reusing the
    /// existing onboarding engine, then rewrites the registry into portable
    /// relative form and publishes the manifest.
    #[allow(clippy::too_many_lines)] // Linear, ordered initialization and publication stages.
    pub(crate) fn create(
        &self,
        request: &CreateWorkspaceRequest,
    ) -> Result<WorkspaceSummary, WorkspaceError> {
        let root = absolute(&request.path)?;
        let layout = WorkspaceLayout::new(root.clone());
        Self::ensure_creatable_root(&root)?;
        layout.create_directories()?;

        let key_path = match &request.key_path {
            Some(path) => absolute(path)?,
            None => layout.default_owner_key_path(),
        };
        let key_inside = key_path.starts_with(&root);
        if key_inside {
            if let Some(parent) = key_path.parent() {
                layout::create_directory(parent)?;
            }
        } else if let Some(parent) = key_path.parent() {
            layout::create_directory(parent)?;
        }

        let recovery_path = match &request.recovery_path {
            Some(path) => absolute(path)?,
            None => layout.default_recovery_file(),
        };
        if !recovery_path.starts_with(&root) {
            return Err(validation(
                "the recovery kit must be stored inside the workspace",
            ));
        }

        let data_file = layout.default_data_file();
        let initialization = InitializationRequest {
            profile_id: request.profile_id.clone(),
            storage: StorageSelection::File {
                data_file: data_file.to_string_lossy().into_owned(),
            },
            key_file: key_path.to_string_lossy().into_owned(),
            recovery_file: recovery_path.to_string_lossy().into_owned(),
            vault_name: request.vault_name.clone(),
            master_passphrase: request.master_passphrase.clone_secret(),
            master_passphrase_confirmation: request.master_confirmation.clone_secret(),
            recovery_passphrase: request.recovery_passphrase.clone_secret(),
            recovery_passphrase_confirmation: request.recovery_confirmation.clone_secret(),
            mongo_uri: None,
            config_dir: Some(layout.config_directory().to_string_lossy().into_owned()),
        };
        self.onboarding
            .engine()
            .onboarding_initialize(&initialization, &NeverCancelled, None)
            .map_err(|error| Self::map_onboarding(&error))?;

        let registry = self.read_registry(&layout)?;
        let profile = Self::profile_metadata(&registry)?;
        self.rewrite_portable_registry(&layout, &root, &registry, &key_path)?;

        let timestamp = self.timestamp()?;
        let mut random = [0u8; 16];
        let bytes = self
            .crypto
            .random_bytes(16)
            .map_err(|_| workspace_internal("random source is unavailable"))?;
        random.copy_from_slice(&bytes.expose_secret()[..16]);
        let workspace_id = prefixed_uuid4_from_bytes("ws_", &random);
        let owner_mode = if key_inside {
            OwnerKeyMode::Workspace
        } else {
            OwnerKeyMode::External
        };
        let manifest = WorkspaceManifest::new(
            workspace_id.clone(),
            request.label.clone(),
            timestamp.clone(),
            timestamp.clone(),
            portable_relative(&root, &layout.profile_registry_path())?,
            portable_relative(&root, &data_file)?,
            owner_mode,
            key_inside
                .then(|| portable_relative(&root, &key_path))
                .transpose()?,
            key_inside
                .then(|| portable_relative(&root, &layout::key_anchor_path_for(&key_path)))
                .transpose()?,
            vec![portable_relative(&root, &recovery_path)?],
            super::layout::AUDIT_DIRECTORY.to_owned(),
            super::layout::BACKUPS_DIRECTORY.to_owned(),
            super::layout::EXPORTS_DIRECTORY.to_owned(),
        )?;
        self.write_create(&layout.manifest_path(), &manifest.to_bytes())?;

        let key_locations = if key_inside {
            vec![]
        } else {
            vec![key_path.to_string_lossy().into_owned()]
        };
        self.local.activate(LocalWorkspaceEntry {
            workspace_id: workspace_id.clone(),
            path: root.to_string_lossy().into_owned(),
            label: manifest.label().to_owned(),
            last_opened_at: timestamp.clone(),
            key_locations,
        })?;
        self.materialize_runtime_registry(&layout, &manifest, &registry, &key_path, &timestamp)?;

        Ok(WorkspaceSummary {
            path: root.to_string_lossy().into_owned(),
            workspace_id,
            label: manifest.label().to_owned(),
            format_version: WORKSPACE_FORMAT_VERSION,
            profile_id: Some(profile.id),
            database_id: profile.database_id,
            owner_key_mode: owner_mode.as_str(),
            owner_key_path: Some(key_path.to_string_lossy().into_owned()),
            owner_key_present: true,
            unlocked: false,
            active: true,
        })
    }

    /// Rewrites the onboarding-produced registry so every workspace-internal
    /// path is portable. External owner keys are represented as an empty
    /// `keyFile` in the portable copy; the manifest marks the mode and the
    /// machine-local state holds the real location.
    fn rewrite_portable_registry(
        &self,
        layout: &WorkspaceLayout,
        root: &Path,
        registry: &ProfileRegistry,
        key_path: &Path,
    ) -> Result<(), WorkspaceError> {
        let data_file = layout.default_data_file();
        let key_inside = key_path.starts_with(root);
        let mut portable = registry.clone();
        for entry in &mut portable.profiles {
            match &entry.storage {
                ProfileStorage::File { .. } => {
                    entry.storage = ProfileStorage::File {
                        data_file: portable_relative(root, &data_file)?,
                    };
                }
                ProfileStorage::MongoDb { .. } => {
                    return Err(unsupported(
                        "workspace storage format v1 supports local encrypted file storage only",
                    ));
                }
            }
            entry.key_file = if key_inside {
                portable_relative(root, key_path)?
            } else {
                String::new()
            };
        }
        self.write_replace(
            &layout.profile_registry_path(),
            &registry_to_bytes(&portable),
        )
    }

    /// Publishes the runtime registry with absolute paths for the existing
    /// credential/key/vault services.
    fn materialize_runtime_registry(
        &self,
        layout: &WorkspaceLayout,
        manifest: &WorkspaceManifest,
        registry: &ProfileRegistry,
        key_path: &Path,
        timestamp: &str,
    ) -> Result<(), WorkspaceError> {
        let data_file = layout.resolve(manifest.data_file())?;
        let mut runtime = registry.clone();
        for entry in &mut runtime.profiles {
            match &entry.storage {
                ProfileStorage::File { .. } => {
                    entry.storage = ProfileStorage::File {
                        data_file: data_file.to_string_lossy().into_owned(),
                    };
                }
                ProfileStorage::MongoDb { .. } => {
                    return Err(unsupported(
                        "workspace storage format v1 supports local encrypted file storage only",
                    ));
                }
            }
            entry.key_file = key_path.to_string_lossy().into_owned();
        }
        let profile = Self::single_profile(&runtime)?;
        runtime.current = Some(profile.id.clone());
        self.local
            .materialize_registry(&registry_to_bytes(&runtime), timestamp)
    }

    /// Opens an existing workspace: validates structure, resolves the owner
    /// key, updates machine-local references, and optionally authenticates.
    pub(crate) fn open(
        &self,
        request: &OpenWorkspaceRequest,
    ) -> Result<WorkspaceSummary, WorkspaceError> {
        let root = absolute(&request.path)?;
        let layout = WorkspaceLayout::new(root.clone());
        let manifest = self.read_manifest(&layout)?;
        let registry = self.read_registry(&layout)?;
        let profile = Self::profile_metadata(&registry)?;
        let data_path = layout.resolve(manifest.data_file())?;
        let container = discovery::read_container(self.fs.as_ref(), &data_path)?;
        if let Some(anchor) = manifest.owner_key_anchor() {
            match discovery::read_anchor(self.fs.as_ref(), &layout.resolve(anchor)?, &container) {
                Ok(_) => {}
                // The anchor lives beside the owner key. When both are absent
                // the key-discovery classification is the actionable one;
                // a present-but-invalid anchor still fails closed.
                Err(error) if error.kind() == WorkspaceFailure::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        if let Some(declared) = &profile.database_id
            && declared != &container.database.id
        {
            return Err(corrupted(
                "workspace profile registry does not match the encrypted database identity",
            ));
        }
        let local_entry = self.local.find(manifest.workspace_id())?;
        let key_discovery = discovery::discover_owner_key(
            self.fs.as_ref(),
            &layout,
            &manifest,
            local_entry.as_ref(),
            request.key_path.as_deref(),
            Some(&container.database.id),
        )?;
        let found = key_discovery
            .found
            .as_ref()
            .ok_or_else(|| Self::classify_key_failure(&key_discovery))?;
        self.seed_key_anchor_from_workspace(&layout, &manifest, &container, &found.path)?;
        let timestamp = self.timestamp()?;
        self.materialize_runtime_registry(&layout, &manifest, &registry, &found.path, &timestamp)?;

        let mut unlocked = false;
        if let Some(passphrase) = &request.passphrase {
            let vault_id = request
                .vault_id
                .clone()
                .or_else(|| container.vaults.first().map(|vault| vault.id.clone()));
            self.credentials
                .unlock(&UnlockRequest {
                    passphrase: passphrase.clone_secret(),
                    profile_id: Some(profile.id.clone()),
                    config_dir: Some(self.local.base_dir().to_string_lossy().into_owned()),
                    vault_id,
                    mongo_uri: None,
                    allow_insecure_transport: false,
                })
                .map_err(|error| Self::classify_unlock_error(&error))?;
            unlocked = true;
        }

        if request.activate {
            let mut key_locations = local_entry
                .as_ref()
                .map(|entry| entry.key_locations.clone())
                .unwrap_or_default();
            let key_text = found.path.to_string_lossy().into_owned();
            if found.source != discovery::KeySource::WorkspaceKeysDirectory
                && !key_locations.iter().any(|known| known == &key_text)
            {
                key_locations.push(key_text);
                key_locations.truncate(super::local::LOCAL_MAX_KEY_LOCATIONS);
            }
            self.local.activate(LocalWorkspaceEntry {
                workspace_id: manifest.workspace_id().to_owned(),
                path: root.to_string_lossy().into_owned(),
                label: manifest.label().to_owned(),
                last_opened_at: timestamp,
                key_locations,
            })?;
        }

        Ok(WorkspaceSummary {
            path: root.to_string_lossy().into_owned(),
            workspace_id: manifest.workspace_id().to_owned(),
            label: manifest.label().to_owned(),
            format_version: WORKSPACE_FORMAT_VERSION,
            profile_id: Some(profile.id),
            database_id: Some(container.database.id.clone()),
            owner_key_mode: manifest.owner_key_mode().as_str(),
            owner_key_path: Some(found.path.to_string_lossy().into_owned()),
            owner_key_present: true,
            unlocked,
            active: self
                .local
                .active()?
                .is_some_and(|active| active.workspace_id == manifest.workspace_id()),
        })
    }

    /// Known workspaces on this machine, with bounded existence/key checks.
    pub(crate) fn list(&self) -> Result<Vec<WorkspaceListEntry>, WorkspaceError> {
        let state = self.local.load()?;
        let mut output = Vec::with_capacity(state.workspaces.len());
        for entry in state.workspaces {
            let root = PathBuf::from(&entry.path);
            let layout = WorkspaceLayout::new(root.clone());
            let manifest = std::fs::symlink_metadata(layout.manifest_path())
                .is_ok()
                .then(|| self.read_manifest(&layout))
                .transpose()?;
            let owner_key_present = manifest.as_ref().map(|manifest| {
                discovery::discover_owner_key(
                    self.fs.as_ref(),
                    &layout,
                    manifest,
                    Some(&entry),
                    None,
                    None,
                )
                .is_ok_and(|discovery| discovery.found.is_some())
            });
            output.push(WorkspaceListEntry {
                workspace_id: entry.workspace_id.clone(),
                label: manifest.as_ref().map_or_else(
                    || entry.label.clone(),
                    |manifest| manifest.label().to_owned(),
                ),
                path: entry.path,
                active: state.active_workspace_id.as_deref() == Some(entry.workspace_id.as_str()),
                exists: manifest.is_some(),
                owner_key_present,
                last_opened_at: entry.last_opened_at,
            });
        }
        Ok(output)
    }

    /// Structural workspace details. Corruption is reported rather than
    /// hidden; only an unreadable manifest is a hard failure.
    pub(crate) fn info(&self, requested: Option<&Path>) -> Result<WorkspaceInfo, WorkspaceError> {
        let root = self.resolve_workspace_root(requested)?;
        let layout = WorkspaceLayout::new(root.clone());
        let manifest = self.read_manifest(&layout)?;
        let registry = self.read_registry(&layout).ok();
        let profile = registry
            .as_ref()
            .and_then(|registry| Self::profile_metadata(registry).ok());

        let data_path = layout.resolve(manifest.data_file())?;
        let storage_present = matches!(
            self.fs.inspect_path(&Self::protected(&data_path)?),
            Ok(PathOccupant::ProtectedFile { .. })
        );
        let container = storage_present
            .then(|| discovery::read_container(self.fs.as_ref(), &data_path))
            .transpose();
        let (container, corrupted) = match container {
            Ok(Some(container)) => (Some(container), false),
            Ok(None) => (None, false),
            Err(_) => (None, true),
        };
        let local_entry = self.local.find(manifest.workspace_id())?;
        let expected_id = container
            .as_ref()
            .map(|container| container.database.id.as_str())
            .or(profile
                .as_ref()
                .and_then(|profile| profile.database_id.as_deref()));
        let key_discovery = discovery::discover_owner_key(
            self.fs.as_ref(),
            &layout,
            &manifest,
            local_entry.as_ref(),
            None,
            expected_id,
        )?;
        let found = key_discovery.found.as_ref();
        let anchor_present = match manifest.owner_key_anchor() {
            Some(anchor) => matches!(
                self.fs
                    .inspect_path(&Self::protected(&layout.resolve(anchor)?)?),
                Ok(PathOccupant::ProtectedFile { .. })
            ),
            None => found.is_some_and(|found| {
                Self::protected(&layout::key_anchor_path_for(&found.path)).is_ok_and(|path| {
                    matches!(
                        self.fs.inspect_path(&path),
                        Ok(PathOccupant::ProtectedFile { .. })
                    )
                })
            }),
        };
        let owner_key_status = if found.is_some() {
            "match"
        } else if key_discovery.mismatched() > 0 {
            "mismatched"
        } else if key_discovery.unsafe_objects() > 0 {
            "unsafe"
        } else if key_discovery.malformed() > 0 {
            "malformed"
        } else {
            "missing"
        };
        let inventory = Self::inventory(&root)?;
        Ok(WorkspaceInfo {
            path: root.to_string_lossy().into_owned(),
            workspace_id: manifest.workspace_id().to_owned(),
            label: manifest.label().to_owned(),
            format_version: WORKSPACE_FORMAT_VERSION,
            created_at: manifest.created_at().to_owned(),
            updated_at: manifest.updated_at().to_owned(),
            active: self
                .local
                .active()?
                .is_some_and(|active| active.workspace_id == manifest.workspace_id()),
            owner_key_mode: manifest.owner_key_mode().as_str(),
            owner_key_path: found.map(|found| found.path.to_string_lossy().into_owned()),
            owner_key_present: found.is_some(),
            owner_key_status,
            profile_id: profile.as_ref().map(|profile| profile.id.clone()),
            database_id: container
                .as_ref()
                .map(|container| container.database.id.clone())
                .or_else(|| {
                    profile
                        .as_ref()
                        .and_then(|profile| profile.database_id.clone())
                }),
            database_revision: container
                .as_ref()
                .map(|container| container.database.revision),
            vault_count: container.as_ref().map(|container| container.vaults.len()),
            storage_present,
            anchor_present,
            corrupted,
            file_count: inventory.files.len(),
            total_bytes: inventory.total_bytes,
        })
    }

    /// Verifies one workspace without decrypting it, plus an authenticated
    /// unlock check when a passphrase is supplied. Supplying a passphrase
    /// explicitly requests authentication: if no matching owner key is
    /// available the `authentication` check fails rather than being
    /// silently skipped, so `ok` can never report unauthenticated success
    /// for an authenticated request.
    #[allow(clippy::too_many_lines)] // Each check is an independent, explicit integrity fact.
    pub(crate) fn verify(
        &self,
        requested: Option<&Path>,
        passphrase: Option<&SecretString>,
    ) -> Result<WorkspaceVerification, WorkspaceError> {
        let root = self.resolve_workspace_root(requested)?;
        let layout = WorkspaceLayout::new(root.clone());
        let mut checks = Vec::new();
        let mut owner_key = None;
        let mut unlocked = false;

        let manifest = match self.read_manifest(&layout) {
            Ok(manifest) => {
                checks.push(check(
                    "manifest",
                    "pass",
                    format!("format version {WORKSPACE_FORMAT_VERSION} is supported"),
                ));
                Some(manifest)
            }
            Err(error) => {
                checks.push(check("manifest", "fail", error.message().to_owned()));
                None
            }
        };
        let Some(manifest) = manifest else {
            return Ok(WorkspaceVerification {
                ok: false,
                workspace_id: None,
                owner_key: None,
                unlocked: false,
                authenticated: false,
                mode: if passphrase.is_some() {
                    "authenticated"
                } else {
                    "structural"
                },
                checks,
            });
        };

        let registry = match self.read_registry(&layout) {
            Ok(registry) => {
                let detail = match Self::profile_metadata(&registry) {
                    Ok(profile) => format!("profile {} is registered", profile.id),
                    Err(error) => error.message().to_owned(),
                };
                checks.push(check("profile-registry", "pass", detail));
                Some(registry)
            }
            Err(error) => {
                checks.push(check(
                    "profile-registry",
                    "fail",
                    error.message().to_owned(),
                ));
                None
            }
        };
        let profile = registry
            .as_ref()
            .and_then(|registry| Self::profile_metadata(registry).ok());

        let data_path = layout.resolve(manifest.data_file())?;
        let container = match discovery::read_container(self.fs.as_ref(), &data_path) {
            Ok(container) => {
                checks.push(check(
                    "data-file",
                    "pass",
                    format!(
                        "database {} revision {} with {} vault(s)",
                        container.database.id,
                        container.database.revision,
                        container.vaults.len()
                    ),
                ));
                Some(container)
            }
            Err(error) => {
                checks.push(check("data-file", "fail", error.message().to_owned()));
                None
            }
        };
        if let Some(container) = &container {
            if let Some(anchor) = manifest.owner_key_anchor() {
                match discovery::read_anchor(
                    self.fs.as_ref(),
                    &layout.resolve(anchor)?,
                    container,
                ) {
                    Ok(anchor) => checks.push(check(
                        "revision-anchor",
                        "pass",
                        format!(
                            "anchor matches revision {} and {} vault head(s); HMAC is verified during authenticated unlock",
                            anchor.database_revision, anchor.vault_heads
                        ),
                    )),
                    Err(error) => {
                        checks.push(check("revision-anchor", "fail", error.message().to_owned()));
                    }
                }
            } else {
                checks.push(check(
                    "revision-anchor",
                    "warn",
                    "external owner key: the anchor is machine-local and is verified during authenticated unlock"
                        .to_owned(),
                ));
            }
        }

        let local_entry = self.local.find(manifest.workspace_id())?;
        let expected_id = container
            .as_ref()
            .map(|container| container.database.id.as_str())
            .or(profile
                .as_ref()
                .and_then(|profile| profile.database_id.as_deref()));
        let key_discovery = discovery::discover_owner_key(
            self.fs.as_ref(),
            &layout,
            &manifest,
            local_entry.as_ref(),
            None,
            expected_id,
        )?;
        if let Some(found) = &key_discovery.found {
            owner_key = Some(found.path.to_string_lossy().into_owned());
            checks.push(check(
                "owner-key",
                "pass",
                format!(
                    "owner key at {} matches the workspace database binding",
                    found.path.to_string_lossy()
                ),
            ));
        } else {
            let category = Self::classify_key_failure(&key_discovery).kind();
            let status = match category {
                WorkspaceFailure::MissingOwnerKey => "warn",
                _ => "fail",
            };
            checks.push(check(
                "owner-key",
                status,
                format!(
                    "{} ({})",
                    Self::classify_key_failure(&key_discovery).message(),
                    category.as_str()
                ),
            ));
        }

        let inventory = Self::inventory(&root)?;
        if inventory.links.is_empty() && inventory.special.is_empty() {
            checks.push(check(
                "filesystem",
                "pass",
                format!(
                    "{} regular file(s), no links or special objects",
                    inventory.files.len()
                ),
            ));
        } else {
            checks.push(check(
                "filesystem",
                "fail",
                format!(
                    "{} link(s) and {} special object(s) are not allowed inside a workspace",
                    inventory.links.len(),
                    inventory.special.len()
                ),
            ));
        }

        for kit in manifest.recovery_kits() {
            match self
                .fs
                .inspect_path(&Self::protected(&layout.resolve(kit)?)?)
            {
                Ok(PathOccupant::ProtectedFile { .. }) => checks.push(check(
                    "recovery-kit",
                    "pass",
                    format!("recovery kit {kit} is present"),
                )),
                _ => checks.push(check(
                    "recovery-kit",
                    "warn",
                    format!("recovery kit {kit} is not present on this machine"),
                )),
            }
        }

        if let Some(passphrase) = passphrase {
            if let Some(found) = &key_discovery.found {
                let timestamp = self.timestamp()?;
                self.materialize_runtime_registry(
                    &layout,
                    &manifest,
                    &registry.ok_or_else(|| corrupted("workspace registry is unreadable"))?,
                    &found.path,
                    &timestamp,
                )?;
                let vault_id = container
                    .as_ref()
                    .and_then(|container| container.vaults.first().map(|vault| vault.id.clone()));
                match self.credentials.unlock(&UnlockRequest {
                    passphrase: passphrase.clone_secret(),
                    profile_id: profile.as_ref().map(|profile| profile.id.clone()),
                    config_dir: Some(self.local.base_dir().to_string_lossy().into_owned()),
                    vault_id,
                    mongo_uri: None,
                    allow_insecure_transport: false,
                }) {
                    Ok(_) => {
                        unlocked = true;
                        checks.push(check(
                            "authentication",
                            "pass",
                            "owner key, database, catalog, vault payload, and revision anchor authenticated".to_owned(),
                        ));
                    }
                    Err(error) => {
                        let mapped = Self::classify_unlock_error(&error);
                        checks.push(check("authentication", "fail", mapped.message().to_owned()));
                    }
                }
            } else {
                // Authentication was explicitly requested with a passphrase,
                // so a missing/unusable owner key is a failed verification,
                // never a silent downgrade to structural-only success. The
                // classified message carries the recovery instruction.
                let failure = Self::classify_key_failure(&key_discovery);
                checks.push(check(
                    "authentication",
                    "fail",
                    format!(
                        "no matching owner key is available to authenticate with: {} ({})",
                        failure.message(),
                        failure.kind().as_str()
                    ),
                ));
            }
        } else {
            checks.push(check(
                "authentication",
                "skipped",
                "structural verification only; pass a passphrase to authenticate the database, catalog, vault payload, and anchor".to_owned(),
            ));
        }

        Ok(WorkspaceVerification {
            ok: checks.iter().all(|check| check.status != "fail"),
            workspace_id: Some(manifest.workspace_id().to_owned()),
            owner_key,
            unlocked,
            authenticated: unlocked,
            mode: if passphrase.is_some() {
                "authenticated"
            } else {
                "structural"
            },
            checks,
        })
    }

    /// Activates a previously known workspace by identifier.
    pub(crate) fn switch(&self, workspace_id: &str) -> Result<WorkspaceSummary, WorkspaceError> {
        if workspace_id.is_empty() || workspace_id.chars().any(char::is_control) {
            return Err(validation("workspace identifier is invalid"));
        }
        let entry = self.local.find(workspace_id)?.ok_or_else(|| {
            WorkspaceError::new(
                WorkspaceFailure::NotFound,
                "workspace is not known on this machine",
            )
        })?;
        let root = PathBuf::from(&entry.path);
        let layout = WorkspaceLayout::new(root.clone());
        let manifest = self.read_manifest(&layout)?;
        if manifest.workspace_id() != workspace_id {
            return Err(WorkspaceError::new(
                WorkspaceFailure::Conflict,
                "the recorded path contains a different workspace identity",
            ));
        }
        let registry = self.read_registry(&layout)?;
        let profile = Self::profile_metadata(&registry)?;
        let timestamp = self.timestamp()?;
        let container =
            discovery::read_container(self.fs.as_ref(), &layout.resolve(manifest.data_file())?)?;
        let key_discovery = discovery::discover_owner_key(
            self.fs.as_ref(),
            &layout,
            &manifest,
            Some(&entry),
            None,
            Some(&container.database.id),
        )?;
        let found = key_discovery.found.as_ref();
        if let Some(found) = found {
            self.materialize_runtime_registry(
                &layout,
                &manifest,
                &registry,
                &found.path,
                &timestamp,
            )?;
        }
        self.local.activate(LocalWorkspaceEntry {
            workspace_id: workspace_id.to_owned(),
            path: entry.path.clone(),
            label: manifest.label().to_owned(),
            last_opened_at: timestamp,
            key_locations: entry.key_locations,
        })?;
        Ok(WorkspaceSummary {
            path: entry.path,
            workspace_id: workspace_id.to_owned(),
            label: manifest.label().to_owned(),
            format_version: WORKSPACE_FORMAT_VERSION,
            profile_id: Some(profile.id),
            database_id: Some(container.database.id),
            owner_key_mode: manifest.owner_key_mode().as_str(),
            owner_key_path: found.map(|found| found.path.to_string_lossy().into_owned()),
            owner_key_present: found.is_some(),
            unlocked: false,
            active: true,
        })
    }

    /// Seeds the machine-local revision anchor beside an externally
    /// registered owner key from the workspace's verified in-workspace
    /// anchor, when the sibling anchor is absent. Unlock requires the
    /// anchor at `<key>.database-anchor`; an imported workspace carries
    /// its anchor inside the archive, so without this copy the
    /// registered key authenticates structurally but every unlock fails
    /// anchor reconciliation. An existing sibling anchor is never
    /// overwritten: it is the local rollback guard and may legitimately
    /// trail or match the imported state only through the normal
    /// transition-verified advancement during unlock.
    fn seed_key_anchor_from_workspace(
        &self,
        layout: &WorkspaceLayout,
        manifest: &WorkspaceManifest,
        container: &crate::modules::database::documents::FileContainer,
        key_path: &Path,
    ) -> Result<(), WorkspaceError> {
        let Some(relative) = manifest.owner_key_anchor() else {
            return Ok(());
        };
        let source = layout.resolve(relative)?;
        // The in-workspace anchor must parse and match the container
        // before any byte is trusted as the new local anchor.
        discovery::read_anchor(self.fs.as_ref(), &source, container)?;
        let destination = layout::key_anchor_path_for(key_path);
        if destination == source {
            return Ok(());
        }
        let destination_protected = Self::protected(&destination)?;
        match self.fs.inspect_path(&destination_protected) {
            Ok(PathOccupant::Vacant) => {
                self.fs
                    .copy_owner_only_file(&source, &destination_protected)
                    .map_err(|_| {
                        inaccessible("owner-key revision anchor cannot be seeded beside the key")
                    })?;
                Ok(())
            }
            Ok(_) => Ok(()),
            Err(_) => Err(inaccessible(
                "owner-key revision anchor cannot be inspected beside the key",
            )),
        }
    }

    /// Registers an external owner-key location after structural verification
    /// against the workspace's database identity.
    pub(crate) fn locate_key(
        &self,
        request: &KeyLocationRequest,
    ) -> Result<KeyLocationReceipt, WorkspaceError> {
        let root = self.resolve_workspace_root(request.workspace.as_deref())?;
        let layout = WorkspaceLayout::new(root.clone());
        let manifest = self.read_manifest(&layout)?;
        let container =
            discovery::read_container(self.fs.as_ref(), &layout.resolve(manifest.data_file())?)?;
        let key_path = absolute(&request.key_path)?;
        let key = Self::protected(&key_path)?;
        let bytes = match self.fs.inspect_path(&key) {
            Ok(PathOccupant::ProtectedFile { size })
                if size <= crate::modules::database::keyfile::KEYFILE_MAX_BYTES =>
            {
                self.fs
                    .read_owner_only_file(
                        &key,
                        crate::modules::database::keyfile::KEYFILE_MAX_BYTES,
                    )
                    .map_err(|_| inaccessible("owner key cannot be read safely"))?
            }
            Ok(PathOccupant::ProtectedFile { .. }) => {
                return Err(validation("owner key exceeds the supported size"));
            }
            Ok(PathOccupant::ExposedFile { .. }) => {
                return Err(unsafe_path(
                    "owner key permissions are broader than owner-only",
                ));
            }
            Ok(PathOccupant::Link) => return Err(unsafe_path("owner key path is a link")),
            Ok(PathOccupant::Vacant) => {
                return Err(WorkspaceError::new(
                    WorkspaceFailure::NotFound,
                    "owner key file does not exist at the requested path",
                ));
            }
            _ => {
                return Err(unsafe_path(
                    "owner key path is not a protected regular file",
                ));
            }
        };
        let parsed = crate::modules::database::keyfile::parse_key_file(&bytes).map_err(|_| {
            WorkspaceError::new(
                WorkspaceFailure::IncorrectOwnerKey,
                "file is not a valid Trvaru owner key",
            )
        })?;
        let matches_workspace = parsed.database_id == container.database.id;
        if !matches_workspace {
            return Err(WorkspaceError::new(
                WorkspaceFailure::IncorrectOwnerKey,
                "owner key belongs to a different workspace database",
            ));
        }
        let location = key_path.to_string_lossy().into_owned();
        self.seed_key_anchor_from_workspace(&layout, &manifest, &container, &key_path)?;
        if self.local.find(manifest.workspace_id())?.is_none() {
            let timestamp = self.timestamp()?;
            self.local.activate(LocalWorkspaceEntry {
                workspace_id: manifest.workspace_id().to_owned(),
                path: root.to_string_lossy().into_owned(),
                label: manifest.label().to_owned(),
                last_opened_at: timestamp,
                key_locations: vec![location.clone()],
            })?;
        }
        self.local
            .register_key_location(manifest.workspace_id(), &location)?;
        Ok(KeyLocationReceipt {
            workspace_id: manifest.workspace_id().to_owned(),
            location,
            database_id: parsed.database_id,
            matches_workspace,
        })
    }

    /// Transactional relocation: verified copy, local-reference update, and
    /// only then optional source removal with explicit authorization.
    #[allow(clippy::too_many_lines)] // Ordered transactional stages stay auditable in sequence.
    pub(crate) fn relocate(
        &self,
        request: &RelocateWorkspaceRequest,
    ) -> Result<WorkspaceRelocation, WorkspaceError> {
        let source = self.resolve_workspace_root(request.source.as_deref())?;
        let destination = absolute(&request.destination)?;
        if source == destination {
            return Err(validation("source and destination are the same workspace"));
        }
        if destination.starts_with(&source) || source.starts_with(&destination) {
            return Err(unsafe_path(
                "workspace source and destination must not contain each other",
            ));
        }
        if std::fs::symlink_metadata(&destination).is_ok() {
            return Err(WorkspaceError::new(
                WorkspaceFailure::Conflict,
                "relocation destination already exists; nothing was overwritten",
            ));
        }
        if request.remove_source && !request.confirmed {
            return Err(WorkspaceError::new(
                WorkspaceFailure::Validation,
                "removing the original workspace requires explicit confirmation",
            ));
        }
        let layout = WorkspaceLayout::new(source.clone());
        let manifest = self.read_manifest(&layout)?;
        let inventory = Self::inventory(&source)?;
        if !inventory.links.is_empty() || !inventory.special.is_empty() {
            return Err(unsafe_path(
                "workspace contains links or special objects and cannot be relocated safely",
            ));
        }
        let parent = destination
            .parent()
            .ok_or_else(|| validation("destination has no parent directory"))?;
        layout::create_directory(parent)?;
        let random = self
            .crypto
            .random_bytes(8)
            .map_err(|_| workspace_internal("random source is unavailable"))?;
        let staging = parent.join(format!(
            ".trvaru-move-{}",
            identifier_from_bytes("", random.expose_secret())
        ));
        layout::create_directory(&staging)?;

        let result = (|| -> Result<(usize, u64), WorkspaceError> {
            let mut files = 0;
            let mut bytes = 0;
            for file in &inventory.files {
                let target = resolve_inside(&staging, &file.relative)?;
                if let Some(target_parent) = target.parent() {
                    layout::create_directory(target_parent)?;
                }
                let copied = self
                    .fs
                    .copy_owner_only_file(&file.path, &Self::protected(&target)?)
                    .map_err(|error| match error.kind() {
                        ProtectionErrorKind::Exists => WorkspaceError::new(
                            WorkspaceFailure::Conflict,
                            "relocation destination already contains a file",
                        ),
                        ProtectionErrorKind::Unsafe => {
                            unsafe_path("relocation destination path is unsafe")
                        }
                        _ => storage("relocation copy failed"),
                    })?;
                if copied != file.bytes {
                    return Err(corrupted("relocation copy size mismatch"));
                }
                files += 1;
                bytes += copied;
            }
            let copied_inventory = Self::inventory(&staging)?;
            let expected = inventory.relative_paths();
            let actual = copied_inventory.relative_paths();
            if expected != actual || copied_inventory.total_bytes != inventory.total_bytes {
                return Err(corrupted(
                    "relocation copy does not match the source workspace",
                ));
            }
            Ok((files, bytes))
        })();
        let (files, bytes) = match result {
            Ok(value) => value,
            Err(error) => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(error);
            }
        };
        if let Err(error) = std::fs::rename(&staging, &destination) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(inaccessible(format!(
                "workspace copy could not be activated atomically: {}",
                error.kind()
            )));
        }
        let destination_text = destination.to_string_lossy().into_owned();
        self.local
            .set_path(manifest.workspace_id(), &destination_text)?;
        let mut source_removed = false;
        if request.remove_source {
            std::fs::remove_dir_all(&source)
                .map_err(|_| inaccessible("source workspace could not be removed"))?;
            source_removed = true;
        }
        Ok(WorkspaceRelocation {
            workspace_id: manifest.workspace_id().to_owned(),
            source: source.to_string_lossy().into_owned(),
            destination: destination_text,
            files,
            bytes,
            verified: true,
            source_removed,
        })
    }

    /// Bounded recursive inventory that never follows links.
    fn inventory(root: &Path) -> Result<Inventory, WorkspaceError> {
        let metadata = std::fs::symlink_metadata(root)
            .map_err(|_| inaccessible("workspace directory cannot be inspected"))?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(unsafe_path("workspace root is not a real directory"));
        }
        let mut files = Vec::new();
        let mut links = Vec::new();
        let mut special = Vec::new();
        let mut total_bytes = 0u64;
        let mut stack = vec![(root.to_path_buf(), 0usize)];
        while let Some((directory, depth)) = stack.pop() {
            if depth > INVENTORY_MAX_DEPTH {
                return Err(corrupted("workspace directory tree is too deep"));
            }
            let entries = std::fs::read_dir(&directory)
                .map_err(|_| inaccessible("workspace directory cannot be read"))?;
            for entry in entries {
                if files.len() + links.len() + special.len() >= INVENTORY_MAX_ENTRIES {
                    return Err(corrupted("workspace contains too many filesystem entries"));
                }
                let entry = entry.map_err(|_| inaccessible("workspace entry cannot be read"))?;
                let path = entry.path();
                let metadata = std::fs::symlink_metadata(&path)
                    .map_err(|_| inaccessible("workspace entry cannot be inspected"))?;
                let relative = portable_relative(root, &path)?;
                if metadata.file_type().is_symlink() {
                    links.push(relative);
                } else if metadata.is_dir() {
                    stack.push((path, depth + 1));
                } else if metadata.is_file() {
                    total_bytes = total_bytes.saturating_add(metadata.len());
                    files.push(InventoryFile {
                        relative,
                        path,
                        bytes: metadata.len(),
                    });
                } else {
                    special.push(relative);
                }
            }
        }
        files.sort_by(|left, right| left.relative.cmp(&right.relative));
        links.sort();
        special.sort();
        Ok(Inventory {
            files,
            total_bytes,
            links,
            special,
        })
    }

    fn acquire_snapshot_lock(
        &self,
        lock_path: &Path,
    ) -> Result<Box<dyn LockGuard>, WorkspaceError> {
        let path = Self::protected(lock_path)?;
        let metadata = format!(
            "{{\"ownerPid\":{},\"purpose\":\"trvaru-workspace-snapshot\"}}",
            std::process::id()
        );
        self.locking
            .try_acquire(&path, metadata.as_bytes())
            .map_err(|error| match error.kind() {
                ProtectionErrorKind::Busy | ProtectionErrorKind::Exists => WorkspaceError::new(
                    WorkspaceFailure::Conflict,
                    "the workspace is in use by another Trvaru operation",
                ),
                ProtectionErrorKind::Unsafe => unsafe_path("workspace lock path is unsafe"),
                _ => inaccessible("workspace lock cannot be acquired"),
            })
    }

    fn export_excluded(relative: &str, manifest: &WorkspaceManifest, mode: ExportMode) -> bool {
        let lower = relative.to_ascii_lowercase();
        for directory in [manifest.backups_directory(), manifest.exports_directory()] {
            let directory = directory.to_ascii_lowercase();
            if lower == directory || lower.starts_with(&format!("{directory}/")) {
                return true;
            }
        }
        // Owner-key files are private material and never leave the
        // workspace, but their authenticated revision anchors are part of the
        // encrypted workspace state and must survive export/import.
        if lower.starts_with("keys/") && !lower.ends_with(".database-anchor") {
            return true;
        }
        if mode == ExportMode::Encrypted
            && manifest
                .recovery_kits()
                .iter()
                .any(|kit| lower.starts_with(&kit.to_ascii_lowercase()))
        {
            return true;
        }
        let name = lower.rsplit('/').next().unwrap_or(&lower);
        let extension = std::path::Path::new(&lower)
            .extension()
            .and_then(|extension| extension.to_str());
        matches!(extension, Some("zip" | "lock" | "tmp")) || name.starts_with(".trvaru-")
    }

    /// Creates a consistent, integrity-indexed ZIP export of the workspace.
    pub(crate) fn export(
        &self,
        request: &WorkspaceExportRequest,
    ) -> Result<ExportReceipt, WorkspaceError> {
        let root = self.resolve_workspace_root(request.workspace.as_deref())?;
        let layout = WorkspaceLayout::new(root.clone());
        let manifest = self.read_manifest(&layout)?;
        let output = absolute(&request.output)?;
        if let Some(parent) = output.parent() {
            layout::create_directory(parent)?;
        }
        let output_path = Self::protected(&output)?;
        match self.fs.inspect_path(&output_path) {
            Ok(PathOccupant::Vacant) => {}
            Ok(PathOccupant::ProtectedFile { .. }) if request.overwrite => {}
            Ok(_) => {
                return Err(WorkspaceError::new(
                    WorkspaceFailure::Conflict,
                    "export destination already exists; pass --overwrite to replace it",
                ));
            }
            Err(_) => return Err(inaccessible("export destination cannot be inspected")),
        }
        let timestamp = self.timestamp()?;
        let data_path = layout.resolve(manifest.data_file())?;
        // Serializes against the storage engine's own mutation lock, so the
        // container and its anchor are one consistent snapshot.
        let _snapshot_lock =
            self.acquire_snapshot_lock(&layout::store_lock_path_for(&data_path))?;
        let inventory = Self::inventory(&root)?;
        if !inventory.links.is_empty() || !inventory.special.is_empty() {
            return Err(unsafe_path(
                "workspace contains links or special objects and cannot be exported safely",
            ));
        }
        let mut entries = Vec::new();
        let mut payload = Vec::new();
        for file in &inventory.files {
            if Self::export_excluded(&file.relative, &manifest, request.mode) {
                continue;
            }
            let bytes = self.read_protected(&file.path, EXPORT_MAX_FILE_BYTES)?;
            if bytes.len() as u64 != file.bytes {
                return Err(corrupted(
                    "workspace file changed while the export snapshot was read",
                ));
            }
            entries.push(ExportFileEntry {
                path: file.relative.clone(),
                size: file.bytes,
                sha256: archive::digest_hex(&bytes),
            });
            payload.push((file.relative.clone(), bytes));
        }
        let index = ExportIndex::new(
            request.mode,
            manifest.workspace_id().to_owned(),
            timestamp,
            entries,
        )?;
        let archive_bytes = archive::encode_archive(&index, &payload)?;
        let archive_size = archive_bytes.len() as u64;
        let total = index.total_bytes();
        let file_count = index.files.len();
        match self.fs.inspect_path(&output_path) {
            Ok(PathOccupant::Vacant) => self
                .fs
                .create_owner_only_file(&output_path, &archive_bytes)
                .map_err(|_| storage("export archive cannot be created"))?,
            Ok(PathOccupant::ProtectedFile { .. }) => self
                .fs
                .replace_owner_only_file(&output_path, &archive_bytes)
                .map_err(|_| storage("export archive cannot be replaced"))?,
            _ => return Err(inaccessible("export destination cannot be written")),
        }
        Ok(ExportReceipt {
            path: output.to_string_lossy().into_owned(),
            workspace_id: manifest.workspace_id().to_owned(),
            mode: request.mode.as_str(),
            files: file_count,
            bytes: total,
            archive_bytes: archive_size,
        })
    }

    /// Imports a workspace archive into a vacant destination using a verified
    /// staging directory and one atomic rename.
    #[allow(clippy::too_many_lines)] // Staged extraction, validation, and activation stay auditable in order.
    pub(crate) fn import(&self, request: &ImportRequest) -> Result<ImportReceipt, WorkspaceError> {
        let archive_path = absolute(&request.archive)?;
        let destination = absolute(&request.destination)?;
        if std::fs::symlink_metadata(&destination).is_ok() {
            return Err(WorkspaceError::new(
                WorkspaceFailure::Conflict,
                "import destination already exists; nothing was overwritten",
            ));
        }
        let bytes = self.read_protected(&archive_path, EXPORT_MAX_ARCHIVE_BYTES)?;
        let (index, payload) = archive::decode_archive(&bytes)?;
        let parent = destination
            .parent()
            .ok_or_else(|| validation("import destination has no parent directory"))?;
        layout::create_directory(parent)?;
        let random = self
            .crypto
            .random_bytes(8)
            .map_err(|_| workspace_internal("random source is unavailable"))?;
        let staging = parent.join(format!(
            ".trvaru-import-{}",
            identifier_from_bytes("", random.expose_secret())
        ));
        layout::create_directory(&staging)?;
        let total = index.total_bytes();
        let file_count = index.files.len();
        let prepared = (|| -> Result<(), WorkspaceError> {
            for file in &index.files {
                let target = resolve_inside(&staging, &file.path)?;
                if let Some(target_parent) = target.parent() {
                    layout::create_directory(target_parent)?;
                }
                let content = payload
                    .get(&file.path)
                    .ok_or_else(|| corrupted("archive payload is incomplete"))?;
                self.write_create(&target, content)?;
            }
            let layout = WorkspaceLayout::new(staging.clone());
            let manifest = self.read_manifest(&layout)?;
            if manifest.workspace_id() != index.workspace_id {
                return Err(corrupted(
                    "archive index workspace identity does not match its manifest",
                ));
            }
            let _registry = self.read_registry(&layout)?;
            let mut required = vec![manifest.profile_registry(), manifest.data_file()];
            if let Some(anchor) = manifest.owner_key_anchor() {
                required.push(anchor);
            }
            for relative in required {
                let path = layout.resolve(relative)?;
                if !matches!(
                    self.fs.inspect_path(&Self::protected(&path)?),
                    Ok(PathOccupant::ProtectedFile { .. })
                ) {
                    return Err(corrupted(
                        "imported workspace is missing a required protected file",
                    ));
                }
            }
            let container = discovery::read_container(
                self.fs.as_ref(),
                &layout.resolve(manifest.data_file())?,
            )?;
            if let Some(anchor) = manifest.owner_key_anchor() {
                let _anchor =
                    discovery::read_anchor(self.fs.as_ref(), &layout.resolve(anchor)?, &container)?;
            }
            Ok(())
        })();
        if let Err(error) = prepared {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(error);
        }
        let manifest = self.read_manifest(&WorkspaceLayout::new(staging.clone()))?;
        std::fs::rename(&staging, &destination).map_err(|_| {
            let _ = std::fs::remove_dir_all(&staging);
            inaccessible("imported workspace could not be activated atomically")
        })?;

        let mut owner_key_present = false;
        let mut opened = false;
        let mut activation_failure = None;
        if request.open_after {
            match self.open(&OpenWorkspaceRequest {
                path: destination.clone(),
                key_path: request.key_path.clone(),
                passphrase: None,
                vault_id: None,
                activate: true,
            }) {
                Ok(summary) => {
                    opened = true;
                    owner_key_present = summary.owner_key_present;
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        WorkspaceFailure::MissingOwnerKey
                            | WorkspaceFailure::IncorrectOwnerKey
                            | WorkspaceFailure::LockedOwnerKey
                    ) =>
                {
                    // The verified files stay in place. Surface the typed
                    // reason instead of collapsing every requested-open
                    // outcome into a bare `opened: false`, which scripts
                    // (and operators) previously read as success.
                    activation_failure = Some(match error.kind() {
                        WorkspaceFailure::MissingOwnerKey => {
                            super::archive::ImportActivationFailure::Missing
                        }
                        WorkspaceFailure::IncorrectOwnerKey => {
                            super::archive::ImportActivationFailure::Incorrect
                        }
                        WorkspaceFailure::LockedOwnerKey => {
                            super::archive::ImportActivationFailure::Locked
                        }
                        _ => unreachable!("activation failures are narrowed above"),
                    });
                }
                Err(error) => return Err(error),
            }
        }
        let status = if opened {
            super::archive::ImportStatus::ImportedAndOpened
        } else if activation_failure.is_some() {
            super::archive::ImportStatus::ImportedNotOpened
        } else {
            super::archive::ImportStatus::Imported
        };
        Ok(ImportReceipt {
            path: destination.to_string_lossy().into_owned(),
            workspace_id: manifest.workspace_id().to_owned(),
            files: file_count,
            bytes: total,
            owner_key_present,
            key_supplied: request.key_path.is_some(),
            opened,
            activation_requested: request.open_after,
            activated: opened,
            status,
            activation_failure,
        })
    }
}

impl WorkspaceService {
    fn read_optional_protected(
        &self,
        path: &Path,
        max: u64,
    ) -> Result<Option<Vec<u8>>, WorkspaceError> {
        let protected = Self::protected(path)?;
        match self.fs.inspect_path(&protected) {
            Ok(PathOccupant::Vacant) => Ok(None),
            Ok(PathOccupant::ProtectedFile { .. }) => self
                .fs
                .read_owner_only_file(&protected, max)
                .map(Some)
                .map_err(|_| inaccessible("workspace artifact cannot be read safely")),
            Ok(_) => Err(unsafe_path(
                "workspace artifact path is occupied by an unsafe object",
            )),
            Err(_) => Err(inaccessible("workspace artifact path cannot be inspected")),
        }
    }

    /// Writes a migration artifact, or proves an existing one is byte-identical.
    /// This is what makes an interrupted migration resumable without ever
    /// overwriting a differing artifact.
    fn write_or_verify(&self, path: &Path, bytes: &[u8]) -> Result<bool, WorkspaceError> {
        let protected = Self::protected(path)?;
        match self.fs.inspect_path(&protected) {
            Ok(PathOccupant::Vacant) => {
                self.fs
                    .create_owner_only_file(&protected, bytes)
                    .map_err(|_| {
                        storage(format!(
                            "migration artifact cannot be created at {}",
                            path.display()
                        ))
                    })?;
                Ok(true)
            }
            Ok(PathOccupant::ProtectedFile { size }) => {
                if size != bytes.len() as u64 {
                    return Err(WorkspaceError::new(
                        WorkspaceFailure::Conflict,
                        "existing migration artifact differs from the source; refusing to overwrite",
                    ));
                }
                let existing = self
                    .fs
                    .read_owner_only_file(&protected, bytes.len().max(1) as u64)
                    .map_err(|_| inaccessible("existing migration artifact cannot be read"))?;
                if existing != bytes {
                    return Err(WorkspaceError::new(
                        WorkspaceFailure::Conflict,
                        "existing migration artifact differs from the source; refusing to overwrite",
                    ));
                }
                Ok(false)
            }
            _ => Err(unsafe_path(
                "migration artifact path is occupied by an unsafe object",
            )),
        }
    }

    /// Reads the legacy source encrypted database without decrypting it.
    /// File-backed profiles are read directly; MongoDB profiles are copied
    /// record-for-record through the zero-knowledge store when the caller
    /// supplies the deployment URI for this operation only.
    fn migration_source_container(
        &self,
        profile: &ProfileEntry,
        request: &MigrateWorkspaceRequest,
    ) -> Result<(FileContainer, String), WorkspaceError> {
        match &profile.storage {
            ProfileStorage::File { data_file } => {
                let path = absolute(Path::new(data_file))?;
                let container = discovery::read_container(self.fs.as_ref(), &path)?;
                Ok((container, path.to_string_lossy().into_owned()))
            }
            ProfileStorage::MongoDb {
                database,
                database_collection,
                vault_collection,
            } => {
                let uri = request.mongo_uri.as_ref().ok_or_else(|| {
                    validation(
                        "MongoDB migration requires the deployment URI through --database-url-stdin",
                    )
                })?;
                let mut store = self
                    .stores
                    .mongo_store(
                        uri.expose_secret(),
                        database,
                        database_collection,
                        vault_collection,
                        request.allow_insecure_transport,
                    )
                    .map_err(|_| storage("MongoDB connection for migration failed"))?;
                let database_id = if let Some(id) = &profile.database_id {
                    id.clone()
                } else {
                    let inspection = store
                        .inspect_contents()
                        .map_err(|_| storage("MongoDB contents cannot be inspected"))?;
                    if inspection.database_records.len() != 1 {
                        return Err(WorkspaceError::new(
                            WorkspaceFailure::Conflict,
                            "MongoDB holds no single unambiguous database to migrate",
                        ));
                    }
                    inspection.database_records[0].id.clone()
                };
                let (database, vaults) = store
                    .read_database_with_vaults(&database_id)
                    .map_err(|_| storage("MongoDB database cannot be read for migration"))?
                    .ok_or_else(|| {
                        WorkspaceError::new(
                            WorkspaceFailure::NotFound,
                            "MongoDB database identity is registered but absent",
                        )
                    })?;
                let database_label = database.id.clone();
                Ok((
                    FileContainer { database, vaults },
                    format!("mongodb:{database_label}.{database_collection}"),
                ))
            }
        }
    }

    /// Migrates an existing installation into a portable workspace without
    /// changing encryption, identity, revisions, or history.
    ///
    /// The original artifacts are never deleted. A verified pre-migration
    /// backup is retained inside the workspace, and work happens in a
    /// deterministic staging directory so an interrupted run resumes.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn migrate(
        &self,
        request: &MigrateWorkspaceRequest,
    ) -> Result<MigrationReceipt, WorkspaceError> {
        let timestamp = self.timestamp()?;
        let legacy_config = match &request.legacy_config_dir {
            Some(path) => absolute(path)?,
            None => crate::modules::profile::access::default_config_dir(),
        };
        let legacy_registry_path = legacy_config.join(super::layout::PROFILE_REGISTRY_FILE);
        let legacy_registry_bytes = self
            .read_protected(&legacy_registry_path, 256 * 1024)
            .map_err(|_| {
                WorkspaceError::new(
                    WorkspaceFailure::NotFound,
                    "no existing Trvaru installation was found in the legacy configuration directory",
                )
            })?;
        let legacy_registry = registry_from_bytes(&legacy_registry_bytes)
            .map_err(|_| corrupted("existing Trvaru profile registry is malformed"))?;
        if legacy_registry.profiles.is_empty() {
            return Err(WorkspaceError::new(
                WorkspaceFailure::NotFound,
                "existing Trvaru profile registry has no profiles",
            ));
        }
        let source_profile = crate::modules::profile::access::resolve_profile(
            &legacy_registry,
            request.profile_id.as_deref(),
        )
        .map_err(|_| validation("existing profile selection is missing or ambiguous"))?
        .clone();
        let (container, source_description) =
            self.migration_source_container(&source_profile, request)?;
        if let Some(declared) = &source_profile.database_id
            && declared != &container.database.id
        {
            return Err(corrupted(
                "existing profile registry does not match its encrypted database identity",
            ));
        }

        let destination = absolute(&request.workspace_path)?;
        let layout = WorkspaceLayout::new(destination.clone());
        let manifest_path = layout.manifest_path();
        let manifest_present = matches!(
            self.fs.inspect_path(&Self::protected(&manifest_path)?),
            Ok(PathOccupant::ProtectedFile { .. })
        );
        if manifest_present {
            let manifest = self.read_manifest(&layout)?;
            let existing = discovery::read_container(
                self.fs.as_ref(),
                &layout.resolve(manifest.data_file())?,
            )?;
            if existing.database.id != container.database.id {
                return Err(WorkspaceError::new(
                    WorkspaceFailure::Conflict,
                    "destination already contains a different Trvaru workspace",
                ));
            }
            let registry = self.read_registry(&layout)?;
            let local_entry = self.local.find(manifest.workspace_id())?;
            let key_discovery = discovery::discover_owner_key(
                self.fs.as_ref(),
                &layout,
                &manifest,
                local_entry.as_ref(),
                None,
                Some(&existing.database.id),
            )?;
            let found = key_discovery
                .found
                .as_ref()
                .ok_or_else(|| Self::classify_key_failure(&key_discovery))?;
            self.materialize_runtime_registry(
                &layout,
                &manifest,
                &registry,
                &found.path,
                &timestamp,
            )?;
            return Ok(MigrationReceipt {
                workspace_id: manifest.workspace_id().to_owned(),
                path: destination.to_string_lossy().into_owned(),
                profile_id: source_profile.id.clone(),
                database_id: existing.database.id.clone(),
                vaults: existing.vaults.len(),
                key_copied: true,
                anchor_copied: manifest.owner_key_anchor().is_some(),
                recovery_copied: !manifest.recovery_kits().is_empty(),
                backup_path: String::new(),
                migrated: false,
                already_migrated: true,
                source_preserved: true,
                opened: false,
            });
        }
        if std::fs::symlink_metadata(&destination).is_ok() {
            return Err(WorkspaceError::new(
                WorkspaceFailure::Conflict,
                "migration destination already exists and is not a Trvaru workspace",
            ));
        }

        let parent = destination
            .parent()
            .ok_or_else(|| validation("migration destination has no parent directory"))?;
        layout::create_directory(parent)?;
        let directory_name = destination.file_name().map_or_else(
            || "workspace".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let staging = parent.join(format!(".trvaru-migration-{directory_name}"));
        layout::create_directory(&staging)?;
        let staging_layout = WorkspaceLayout::new(staging.clone());
        staging_layout.create_directories()?;
        layout::create_directory(&staging_layout.keys_directory())?;
        let backup_directory = staging_layout
            .backups_directory()
            .join(format!("pre-migration-{}", timestamp.replace(':', "-")));
        layout::create_directory(&backup_directory)?;
        let state_path = backup_directory.join(MIGRATION_STATE_FILE);
        let state = if let Some(bytes) =
            self.read_optional_protected(&state_path, MIGRATION_STATE_MAX_BYTES)?
        {
            let state = MigrationState::from_bytes(&bytes)?;
            if state.source_database_id != container.database.id {
                return Err(WorkspaceError::new(
                    WorkspaceFailure::Conflict,
                    "staging directory belongs to a different migration source",
                ));
            }
            state
        } else {
            let random = self
                .crypto
                .random_bytes(16)
                .map_err(|_| workspace_internal("random source is unavailable"))?;
            let mut raw = [0u8; 16];
            raw.copy_from_slice(&random.expose_secret()[..16]);
            let state = MigrationState::new(
                prefixed_uuid4_from_bytes("ws_", &raw),
                container.database.id.clone(),
                source_profile.id.clone(),
                source_description.clone(),
                timestamp.clone(),
            )?;
            self.write_create(&state_path, &state.to_bytes())?;
            state
        };

        if source_profile.key_file.is_empty() {
            return Err(validation("existing profile has no owner key path"));
        }
        let source_key = absolute(Path::new(&source_profile.key_file))?;
        let key_bytes = self.read_protected(&source_key, KEYFILE_MAX_BYTES)?;
        let parsed_key = crate::modules::database::keyfile::parse_key_file(&key_bytes)
            .map_err(|_| corrupted("existing owner key file is malformed"))?;
        if parsed_key.database_id != container.database.id {
            return Err(WorkspaceError::new(
                WorkspaceFailure::IncorrectOwnerKey,
                "existing owner key does not belong to the registered database",
            ));
        }
        let source_anchor_path = layout::key_anchor_path_for(&source_key);
        let anchor_bytes =
            self.read_optional_protected(&source_anchor_path, REVISION_ANCHOR_MAX_BYTES)?;

        let recovery_source = match &request.recovery_path {
            Some(path) => Some(absolute(path)?),
            None => None,
        };
        let recovery_bytes = match &recovery_source {
            Some(path) => Some(
                self.read_protected(path, crate::modules::recovery::kit::RECOVERY_KIT_MAX_BYTES)?,
            ),
            None => None,
        };
        let recovery_anchor_bytes = match &recovery_source {
            Some(path) => self.read_optional_protected(
                &layout::key_anchor_path_for(path),
                REVISION_ANCHOR_MAX_BYTES,
            )?,
            None => None,
        };

        let container_bytes = container_to_bytes(&container);
        self.write_or_verify(
            &backup_directory.join("data.db"),
            container_bytes.as_bytes(),
        )?;
        self.write_or_verify(
            &backup_directory.join(super::layout::PROFILE_REGISTRY_FILE),
            &legacy_registry_bytes,
        )?;
        self.write_or_verify(&backup_directory.join("owner.key"), &key_bytes)?;
        if let Some(anchor) = &anchor_bytes {
            self.write_or_verify(&backup_directory.join("owner.key.database-anchor"), anchor)?;
        }

        let destination_key = staging_layout.default_owner_key_path();
        self.write_or_verify(&destination_key, &key_bytes)?;
        self.write_or_verify(
            &staging_layout.default_data_file(),
            container_bytes.as_bytes(),
        )?;
        if let Some(anchor) = &anchor_bytes {
            self.write_or_verify(&layout::key_anchor_path_for(&destination_key), anchor)?;
        }

        let mut recovery_kits = Vec::new();
        if let Some(bytes) = &recovery_bytes {
            let name = recovery_source
                .as_ref()
                .and_then(|path| path.file_name())
                .map_or_else(
                    || "recovery-kit.json".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                );
            let target = staging_layout.recovery_directory().join(name);
            self.write_or_verify(&target, bytes)?;
            if let Some(anchor) = &recovery_anchor_bytes {
                self.write_or_verify(&layout::key_anchor_path_for(&target), anchor)?;
            }
            recovery_kits.push(portable_relative(&staging, &target)?);
        }

        let portable = ProfileRegistry {
            current: Some(source_profile.id.clone()),
            profiles: vec![ProfileEntry {
                id: source_profile.id.clone(),
                key_file: "keys/owner.key".to_owned(),
                storage: ProfileStorage::File {
                    data_file: "storage/data.db".to_owned(),
                },
                database_id: Some(container.database.id.clone()),
                default_vault_id: source_profile.default_vault_id.clone(),
            }],
        };
        self.write_or_verify(
            &staging_layout.profile_registry_path(),
            &registry_to_bytes(&portable),
        )?;

        let label = destination.file_name().map_or_else(
            || "Migrated Workspace".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let manifest = WorkspaceManifest::new(
            state.workspace_id.clone(),
            label,
            state.started_at.clone(),
            timestamp.clone(),
            "config/profiles.json".to_owned(),
            "storage/data.db".to_owned(),
            OwnerKeyMode::Workspace,
            Some("keys/owner.key".to_owned()),
            anchor_bytes
                .as_ref()
                .map(|_| "keys/owner.key.database-anchor".to_owned()),
            recovery_kits,
            super::layout::AUDIT_DIRECTORY.to_owned(),
            super::layout::BACKUPS_DIRECTORY.to_owned(),
            super::layout::EXPORTS_DIRECTORY.to_owned(),
        )?;
        self.write_or_verify(&staging_layout.manifest_path(), &manifest.to_bytes())?;

        let verification = self.verify(Some(&staging), None)?;
        if !verification.ok {
            return Err(corrupted(
                "migrated workspace did not pass structural verification; staging was retained",
            ));
        }
        std::fs::rename(&staging, &destination)
            .map_err(|_| inaccessible("migrated workspace could not be activated atomically"))?;

        self.materialize_runtime_registry(
            &layout,
            &manifest,
            &portable,
            &destination_key,
            &timestamp,
        )?;
        self.local.activate(LocalWorkspaceEntry {
            workspace_id: state.workspace_id.clone(),
            path: destination.to_string_lossy().into_owned(),
            label: manifest.label().to_owned(),
            last_opened_at: timestamp.clone(),
            key_locations: Vec::new(),
        })?;
        let opened = if request.open_after {
            self.open(&OpenWorkspaceRequest {
                path: destination.clone(),
                key_path: None,
                passphrase: None,
                vault_id: None,
                activate: true,
            })?;
            true
        } else {
            false
        };
        let final_backup_path = backup_directory.strip_prefix(&staging).map_or_else(
            |_| backup_directory.clone(),
            |relative| destination.join(relative),
        );
        Ok(MigrationReceipt {
            workspace_id: state.workspace_id,
            path: destination.to_string_lossy().into_owned(),
            profile_id: source_profile.id,
            database_id: container.database.id,
            vaults: container.vaults.len(),
            key_copied: true,
            anchor_copied: anchor_bytes.is_some(),
            recovery_copied: recovery_bytes.is_some(),
            backup_path: final_backup_path.to_string_lossy().into_owned(),
            migrated: true,
            already_migrated: false,
            source_preserved: true,
            opened,
        })
    }
}

fn check(name: &'static str, status: &'static str, detail: String) -> WorkspaceCheck {
    WorkspaceCheck {
        name,
        status,
        detail,
    }
}

fn workspace_internal(message: &str) -> WorkspaceError {
    WorkspaceError::new(WorkspaceFailure::Internal, message)
}

#[cfg(test)]
mod tests {
    use super::WorkspaceService;
    use crate::modules::workspace::error::WorkspaceFailure;

    #[test]
    fn single_profile_enforcement_is_explicit() {
        let registry = crate::modules::profile::registry::ProfileRegistry {
            current: None,
            profiles: vec![],
        };
        let error = WorkspaceService::single_profile(&registry).expect_err("empty");
        assert_eq!(error.kind(), WorkspaceFailure::Validation);
    }
}
