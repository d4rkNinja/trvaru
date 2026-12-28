//! Thin Tauri adapters for the shared portable-workspace service.
//!
//! No workspace business rule lives here: requests are shape-validated,
//! mapped onto engine calls, and results are rendered as secret-free DTOs.

#![allow(clippy::needless_pass_by_value)] // Tauri commands receive owned State and request values.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::modules::workspace::{
    CreateWorkspaceRequest, ExportMode, ImportRequest, KeyLocationRequest, MigrateWorkspaceRequest,
    OpenWorkspaceRequest, RelocateWorkspaceRequest, WorkspaceExportRequest, WorkspaceService,
};
use crate::security::secrets::SecretString;

use super::tauri::{IpcError, ipc_error_named};

/// Desktop state holding the shared workspace service.
pub struct DesktopWorkspaceState {
    service: Arc<WorkspaceService>,
}

impl DesktopWorkspaceState {
    #[must_use]
    pub(crate) fn new(service: Arc<WorkspaceService>) -> Self {
        Self { service }
    }
}

fn workspace_error(error: crate::modules::workspace::WorkspaceError) -> IpcError {
    ipc_error_named(error.kind().as_str(), error.message())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CreateWorkspaceIpcRequest {
    path: String,
    key_path: Option<String>,
    recovery_path: Option<String>,
    label: String,
    vault_name: String,
    profile_id: Option<String>,
    master_passphrase: String,
    recovery_passphrase: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct OpenWorkspaceIpcRequest {
    path: String,
    key_path: Option<String>,
    passphrase: Option<String>,
    vault_id: Option<String>,
    activate: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct VerifyWorkspaceIpcRequest {
    path: Option<String>,
    passphrase: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TaskWorkspaceIpcRequest {
    path: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SwitchWorkspaceIpcRequest {
    workspace_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ExportWorkspaceIpcRequest {
    workspace: Option<String>,
    output: String,
    mode: String,
    overwrite: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ImportWorkspaceIpcRequest {
    archive: String,
    destination: String,
    open_after: Option<bool>,
    key_path: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MoveWorkspaceIpcRequest {
    source: Option<String>,
    destination: String,
    remove_source: Option<bool>,
    confirmed: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LocateKeyIpcRequest {
    workspace: Option<String>,
    key_path: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MigrateWorkspaceIpcRequest {
    legacy_config_dir: Option<String>,
    workspace_path: String,
    profile_id: Option<String>,
    database_url: Option<String>,
    allow_insecure_transport: Option<bool>,
    recovery_path: Option<String>,
    open_after: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceSummaryDto {
    path: String,
    workspace_id: String,
    label: String,
    format_version: u32,
    profile_id: Option<String>,
    database_id: Option<String>,
    owner_key_mode: String,
    owner_key_path: Option<String>,
    owner_key_present: bool,
    unlocked: bool,
    active: bool,
}

impl From<crate::modules::workspace::WorkspaceSummary> for WorkspaceSummaryDto {
    fn from(summary: crate::modules::workspace::WorkspaceSummary) -> Self {
        Self {
            path: summary.path,
            workspace_id: summary.workspace_id,
            label: summary.label,
            format_version: summary.format_version,
            profile_id: summary.profile_id,
            database_id: summary.database_id,
            owner_key_mode: summary.owner_key_mode.to_owned(),
            owner_key_path: summary.owner_key_path,
            owner_key_present: summary.owner_key_present,
            unlocked: summary.unlocked,
            active: summary.active,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceListDto {
    workspace_id: String,
    label: String,
    path: String,
    active: bool,
    exists: bool,
    owner_key_present: Option<bool>,
    last_opened_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveWorkspaceDto {
    workspace_id: String,
    path: String,
    label: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // DTO mirrors independent engine facts.
pub(crate) struct WorkspaceInfoDto {
    path: String,
    workspace_id: String,
    label: String,
    format_version: u32,
    created_at: String,
    updated_at: String,
    active: bool,
    owner_key_mode: String,
    owner_key_path: Option<String>,
    owner_key_present: bool,
    owner_key_status: String,
    profile_id: Option<String>,
    database_id: Option<String>,
    database_revision: Option<u64>,
    vault_count: Option<usize>,
    storage_present: bool,
    anchor_present: bool,
    corrupted: bool,
    file_count: usize,
    total_bytes: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceCheckDto {
    name: String,
    status: String,
    detail: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceVerificationDto {
    ok: bool,
    workspace_id: Option<String>,
    owner_key: Option<String>,
    unlocked: bool,
    authenticated: bool,
    mode: &'static str,
    checks: Vec<WorkspaceCheckDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceExportDto {
    path: String,
    workspace_id: String,
    mode: String,
    files: usize,
    bytes: u64,
    archive_bytes: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // DTO mirrors independent migration facts.
pub(crate) struct WorkspaceImportDto {
    path: String,
    workspace_id: String,
    files: usize,
    bytes: u64,
    owner_key_present: bool,
    key_supplied: bool,
    key_note: Option<String>,
    opened: bool,
    activation_requested: bool,
    activated: bool,
    status: String,
    activation_failure: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceRelocationDto {
    workspace_id: String,
    source: String,
    destination: String,
    files: usize,
    bytes: u64,
    verified: bool,
    source_removed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KeyLocationDto {
    workspace_id: String,
    location: String,
    database_id: String,
    matches_workspace: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // DTO mirrors independent migration facts.
pub(crate) struct MigrationDto {
    workspace_id: String,
    path: String,
    profile_id: String,
    database_id: String,
    vaults: usize,
    key_copied: bool,
    anchor_copied: bool,
    recovery_copied: bool,
    backup_path: String,
    migrated: bool,
    already_migrated: bool,
    source_preserved: bool,
    opened: bool,
}

#[tauri::command]
pub(crate) fn workspace_list(
    state: State<'_, DesktopWorkspaceState>,
) -> Result<Vec<WorkspaceListDto>, IpcError> {
    state
        .service
        .list()
        .map_err(workspace_error)
        .map(|entries| {
            entries
                .into_iter()
                .map(|entry| WorkspaceListDto {
                    workspace_id: entry.workspace_id,
                    label: entry.label,
                    path: entry.path,
                    active: entry.active,
                    exists: entry.exists,
                    owner_key_present: entry.owner_key_present,
                    last_opened_at: entry.last_opened_at,
                })
                .collect()
        })
}

#[tauri::command]
pub(crate) fn workspace_active(
    state: State<'_, DesktopWorkspaceState>,
) -> Result<Option<ActiveWorkspaceDto>, IpcError> {
    state
        .service
        .active_workspace()
        .map_err(workspace_error)
        .map(|active| {
            active.map(|active| ActiveWorkspaceDto {
                workspace_id: active.workspace_id,
                path: active.path,
                label: active.label,
            })
        })
}

#[tauri::command]
pub(crate) fn workspace_info(
    state: State<'_, DesktopWorkspaceState>,
    request: TaskWorkspaceIpcRequest,
) -> Result<WorkspaceInfoDto, IpcError> {
    let info = state
        .service
        .info(request.path.as_deref().map(std::path::Path::new))
        .map_err(workspace_error)?;
    Ok(WorkspaceInfoDto {
        path: info.path,
        workspace_id: info.workspace_id,
        label: info.label,
        format_version: info.format_version,
        created_at: info.created_at,
        updated_at: info.updated_at,
        active: info.active,
        owner_key_mode: info.owner_key_mode.to_owned(),
        owner_key_path: info.owner_key_path,
        owner_key_present: info.owner_key_present,
        owner_key_status: info.owner_key_status.to_owned(),
        profile_id: info.profile_id,
        database_id: info.database_id,
        database_revision: info.database_revision,
        vault_count: info.vault_count,
        storage_present: info.storage_present,
        anchor_present: info.anchor_present,
        corrupted: info.corrupted,
        file_count: info.file_count,
        total_bytes: info.total_bytes,
    })
}

#[tauri::command]
pub(crate) fn workspace_create(
    state: State<'_, DesktopWorkspaceState>,
    request: CreateWorkspaceIpcRequest,
) -> Result<WorkspaceSummaryDto, IpcError> {
    state
        .service
        .create(&CreateWorkspaceRequest {
            path: request.path.into(),
            key_path: request.key_path.map(Into::into),
            recovery_path: request.recovery_path.map(Into::into),
            label: request.label,
            vault_name: request.vault_name,
            profile_id: request.profile_id,
            master_passphrase: SecretString::new(request.master_passphrase.clone()),
            master_confirmation: SecretString::new(request.master_passphrase),
            recovery_passphrase: SecretString::new(request.recovery_passphrase.clone()),
            recovery_confirmation: SecretString::new(request.recovery_passphrase),
        })
        .map(WorkspaceSummaryDto::from)
        .map_err(workspace_error)
}

#[tauri::command]
pub(crate) fn workspace_open(
    state: State<'_, DesktopWorkspaceState>,
    request: OpenWorkspaceIpcRequest,
) -> Result<WorkspaceSummaryDto, IpcError> {
    state
        .service
        .open(&OpenWorkspaceRequest {
            path: request.path.into(),
            key_path: request.key_path.map(Into::into),
            passphrase: request.passphrase.map(SecretString::new),
            vault_id: request.vault_id,
            activate: request.activate.unwrap_or(true),
        })
        .map(WorkspaceSummaryDto::from)
        .map_err(workspace_error)
}

#[tauri::command]
pub(crate) fn workspace_verify(
    state: State<'_, DesktopWorkspaceState>,
    request: VerifyWorkspaceIpcRequest,
) -> Result<WorkspaceVerificationDto, IpcError> {
    let passphrase = request.passphrase.map(SecretString::new);
    let report = state
        .service
        .verify(
            request.path.as_deref().map(std::path::Path::new),
            passphrase.as_ref(),
        )
        .map_err(workspace_error)?;
    Ok(WorkspaceVerificationDto {
        ok: report.ok,
        workspace_id: report.workspace_id,
        owner_key: report.owner_key,
        unlocked: report.unlocked,
        authenticated: report.authenticated,
        mode: report.mode,
        checks: report
            .checks
            .into_iter()
            .map(|check| WorkspaceCheckDto {
                name: check.name.to_owned(),
                status: check.status.to_owned(),
                detail: check.detail,
            })
            .collect(),
    })
}

#[tauri::command]
pub(crate) fn workspace_switch(
    state: State<'_, DesktopWorkspaceState>,
    request: SwitchWorkspaceIpcRequest,
) -> Result<WorkspaceSummaryDto, IpcError> {
    state
        .service
        .switch(&request.workspace_id)
        .map(WorkspaceSummaryDto::from)
        .map_err(workspace_error)
}

#[tauri::command]
pub(crate) fn workspace_export(
    state: State<'_, DesktopWorkspaceState>,
    request: ExportWorkspaceIpcRequest,
) -> Result<WorkspaceExportDto, IpcError> {
    let mode = ExportMode::parse(&request.mode).ok_or_else(|| {
        ipc_error_named("validation", "export mode must be encrypted or recovery")
    })?;
    state
        .service
        .export(&WorkspaceExportRequest {
            workspace: request.workspace.map(Into::into),
            output: request.output.into(),
            mode,
            overwrite: request.overwrite.unwrap_or(false),
        })
        .map(|receipt| WorkspaceExportDto {
            path: receipt.path,
            workspace_id: receipt.workspace_id,
            mode: receipt.mode.to_owned(),
            files: receipt.files,
            bytes: receipt.bytes,
            archive_bytes: receipt.archive_bytes,
        })
        .map_err(workspace_error)
}

#[tauri::command]
pub(crate) fn workspace_import(
    state: State<'_, DesktopWorkspaceState>,
    request: ImportWorkspaceIpcRequest,
) -> Result<WorkspaceImportDto, IpcError> {
    state
        .service
        .import(&ImportRequest {
            archive: request.archive.into(),
            destination: request.destination.into(),
            open_after: request.open_after.unwrap_or(false),
            key_path: request.key_path.map(Into::into),
        })
        .map(|receipt| {
            let key_note = if receipt.key_supplied && !receipt.activation_requested {
                Some(format!(
                    "supplied keyPath was not registered or selected (import-only; no openAfter): register it with workspace_locate_key for destination {}",
                    receipt.path
                ))
            } else {
                None
            };
            WorkspaceImportDto {
            path: receipt.path,
            workspace_id: receipt.workspace_id,
            files: receipt.files,
            bytes: receipt.bytes,
            owner_key_present: receipt.owner_key_present,
            key_supplied: receipt.key_supplied,
            key_note,
            opened: receipt.opened,
            activation_requested: receipt.activation_requested,
            activated: receipt.activated,
            status: receipt.status.as_str().to_owned(),
            activation_failure: receipt
                .activation_failure
                .map(|failure| failure.as_str().to_owned()),
            }
        })
        .map_err(workspace_error)
}

#[tauri::command]
pub(crate) fn workspace_move(
    state: State<'_, DesktopWorkspaceState>,
    request: MoveWorkspaceIpcRequest,
) -> Result<WorkspaceRelocationDto, IpcError> {
    state
        .service
        .relocate(&RelocateWorkspaceRequest {
            source: request.source.map(Into::into),
            destination: request.destination.into(),
            remove_source: request.remove_source.unwrap_or(false),
            confirmed: request.confirmed.unwrap_or(false),
        })
        .map(|receipt| WorkspaceRelocationDto {
            workspace_id: receipt.workspace_id,
            source: receipt.source,
            destination: receipt.destination,
            files: receipt.files,
            bytes: receipt.bytes,
            verified: receipt.verified,
            source_removed: receipt.source_removed,
        })
        .map_err(workspace_error)
}

#[tauri::command]
pub(crate) fn workspace_locate_key(
    state: State<'_, DesktopWorkspaceState>,
    request: LocateKeyIpcRequest,
) -> Result<KeyLocationDto, IpcError> {
    state
        .service
        .locate_key(&KeyLocationRequest {
            workspace: request.workspace.map(Into::into),
            key_path: request.key_path.into(),
        })
        .map(|receipt| KeyLocationDto {
            workspace_id: receipt.workspace_id,
            location: receipt.location,
            database_id: receipt.database_id,
            matches_workspace: receipt.matches_workspace,
        })
        .map_err(workspace_error)
}

#[tauri::command]
pub(crate) fn workspace_migrate(
    state: State<'_, DesktopWorkspaceState>,
    request: MigrateWorkspaceIpcRequest,
) -> Result<MigrationDto, IpcError> {
    state
        .service
        .migrate(&MigrateWorkspaceRequest {
            legacy_config_dir: request.legacy_config_dir.map(Into::into),
            workspace_path: request.workspace_path.into(),
            profile_id: request.profile_id,
            database_url: request.database_url.map(SecretString::new),
            allow_insecure_transport: request.allow_insecure_transport.unwrap_or(false),
            recovery_path: request.recovery_path.map(Into::into),
            open_after: request.open_after.unwrap_or(false),
        })
        .map(|receipt| MigrationDto {
            workspace_id: receipt.workspace_id,
            path: receipt.path,
            profile_id: receipt.profile_id,
            database_id: receipt.database_id,
            vaults: receipt.vaults,
            key_copied: receipt.key_copied,
            anchor_copied: receipt.anchor_copied,
            recovery_copied: receipt.recovery_copied,
            backup_path: receipt.backup_path,
            migrated: receipt.migrated,
            already_migrated: receipt.already_migrated,
            source_preserved: receipt.source_preserved,
            opened: receipt.opened,
        })
        .map_err(workspace_error)
}
