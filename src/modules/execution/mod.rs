//! Execution feature module.

pub(crate) mod process;
mod service;

pub(crate) use service::{
    CancellationFlag, ExecutionService, ManagedRunPreview, ManagedRunRequest, ManagedRunResult,
    ProjectRootResolver, WorkingDirectoryStatus, interruption_exit_code_for,
};
