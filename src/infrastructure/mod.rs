//! Infrastructure ports and their platform adapters.
//!
//! Cryptography, local-file and MongoDB storage, IPC, protected filesystem
//! operations, and locking have concrete adapters here. The keychain and
//! child-process ports are still boundaries without a production adapter.
//! Ports keep platform details from leaking into feature services.

use thiserror::Error;

pub mod clipboard;
pub mod crypto;
pub mod filesystem;
pub mod ipc;
pub mod keychain;
pub mod locking;
pub mod platform;
pub mod process;
pub mod project_roots;
pub mod storage;
#[cfg(windows)]
pub(crate) mod windows_acl;

/// Non-Windows test shim: cross-platform integration tests call
/// `harden_test_dir_for_windows` unconditionally to tighten ACLs on
/// repository-controlled temp dirs. Off Windows there is no ACL to apply
/// (owner-only permissions are handled by the filesystem adapter), so this
/// is a deliberate no-op rather than a cfg maze at every call site.
#[cfg(not(windows))]
pub(crate) mod windows_acl {
    /// Test-only API (see module docs); unused in non-test builds off Windows.
    #[allow(dead_code)]
    pub(crate) fn harden_test_dir_for_windows(_path: &std::path::Path) {}

    /// Test-only counterpart of the Windows ACL hardening: off Windows the
    /// filesystem adapter owns permissions, so hardening a fixture file is
    /// a no-op success. Exists so cross-platform tests can call the same
    /// name as on Windows without a cfg maze at every call site.
    #[cfg(test)]
    #[allow(dead_code, clippy::unnecessary_wraps)]
    pub(crate) fn harden_owner_only(_path: &std::path::Path) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod credential_integration_test;
mod database_format_tests;
#[cfg(test)]
mod environment_integration_test;
#[cfg(test)]
mod key_lifecycle_test;
#[cfg(test)]
mod legacy_format_fixture_tests;
#[cfg(test)]
mod migration_integration_test;
#[cfg(test)]
mod onboarding_integration_test;
#[cfg(test)]
mod postgres_integration_test;
#[cfg(test)]
mod security_key_adversarial_test;
#[cfg(test)]
mod storage_bench_test;
#[cfg(test)]
mod storage_migration_test;
#[cfg(test)]
mod workspace_integration_test;

/// Fail-closed infrastructure error boundary.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct InfrastructureError {
    message: String,
}

impl InfrastructureError {
    /// Creates an operator-safe infrastructure error.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// Operator-safe error text. Implementations must not include secrets,
    /// decrypted bytes, key material, or full connection credentials.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}
