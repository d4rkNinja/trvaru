//! Vault feature module.

mod service;
mod transfer;

pub mod payload;

pub(crate) use service::{
    DestroyConfirmationRequest, DestroyDatabasePlan, DestroyDatabaseReceipt, VaultMetadata,
    VaultService,
};
