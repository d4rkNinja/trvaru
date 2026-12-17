//! Portable workspace storage, discovery, transfer, and recovery.
//!
//! A workspace is the authoritative, self-contained home for persistent
//! Trvaru data: the encrypted database container, datastore profile routing,
//! owner-key copies when the user keeps them together, recovery kits, audit
//! and backup directories. Machine-local application state (the active
//! workspace reference, appearance, window geometry) stays in the platform
//! configuration directory and is never authoritative.

mod archive;
mod discovery;
mod error;
mod layout;
mod local;
mod manifest;
mod migration;
mod paths;
mod service;

pub(crate) use archive::{
    ExportMode, ImportActivationFailure, ImportReceipt, ImportRequest, ImportStatus,
    WorkspaceExportRequest,
};
pub(crate) use error::{WorkspaceError, WorkspaceFailure};
pub(crate) use local::LocalWorkspaceRegistry;
pub(crate) use migration::MigrateWorkspaceRequest;
pub(crate) use service::{
    CreateWorkspaceRequest, KeyLocationReceipt, KeyLocationRequest, OpenWorkspaceRequest,
    RelocateWorkspaceRequest, WorkspaceInfo, WorkspaceRelocation, WorkspaceService,
    WorkspaceSummary, WorkspaceVerification,
};
