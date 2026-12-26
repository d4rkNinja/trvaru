//! Database feature module: legacy-compatible encrypted database formats,
//! cryptography orchestration, and the storage port boundary.

mod service;

pub(crate) mod anchor;
pub mod crypto;
pub mod documents;
pub mod factory;
pub mod keyfile;
pub(crate) mod migration;
pub mod remote;
pub mod store;

pub(crate) use migration::{
    DestinationState, MigrationErrorCategory, StorageMigrationError, StorageMigrationPreview,
    StorageMigrationRequest, StorageMigrationService,
};
pub(crate) use service::{DatabaseError, DatabaseErrorCategory, DatabaseService, DatabaseStatus};
