//! Shell-free child-process port for managed execution.
//!
//! A process invocation is always an executable plus an argument vector. There
//! is no shell interpolation path. Secret environment values remain owned by
//! `SecretBytes` until the runner boundary injects them.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;

use crate::security::secrets::SecretBytes;

/// Shell-free child invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInvocation {
    executable: String,
    args: Vec<String>,
    working_directory: Option<PathBuf>,
}

impl ProcessInvocation {
    /// Creates a shell-free invocation. Empty executables are rejected by the
    /// runner adapter even though this value type intentionally avoids
    /// filesystem lookup side effects.
    #[must_use]
    pub fn new(executable: impl Into<String>, args: impl Into<Vec<String>>) -> Self {
        Self {
            executable: executable.into(),
            args: args.into(),
            working_directory: None,
        }
    }

    /// Adds a working directory constraint.
    #[must_use]
    pub fn with_working_directory(mut self, path: PathBuf) -> Self {
        self.working_directory = Some(path);
        self
    }

    /// Executable path or name. Never a shell command string.
    #[must_use]
    pub fn executable(&self) -> &str {
        &self.executable
    }

    /// Argument vector.
    #[must_use]
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// Optional working directory.
    #[must_use]
    pub fn working_directory(&self) -> Option<&std::path::Path> {
        self.working_directory.as_deref()
    }
}

/// Upper bound for inherited non-PATH environment values. These are
/// incidental context, so a hostile or bloated parent value is dropped.
const BASE_ENVIRONMENT_VALUE_MAX_BYTES: usize = 4096;
/// PATH is functional rather than incidental: it is how a managed child and
/// executable resolution find programs at all. Developer machines routinely
/// exceed 4 KiB (Windows allows a 32,767-character environment block; Unix
/// `ARG_MAX` is far larger), and silently dropping PATH turns every managed
/// execution into "executable not found". PATH therefore gets the platform
/// capacity instead of the generic per-value bound.
const BASE_ENVIRONMENT_PATH_MAX_BYTES: usize = if cfg!(windows) {
    32_767
} else {
    // Linux caps one environment string at MAX_ARG_STRLEN (32 pages =
    // 131,072 bytes); keeping a PATH beyond that guarantees execve E2BIG.
    120 * 1024
};

/// Returns an inherited value when it fits its bound and contains no NUL.
fn bounded_inherited_value(key: &str, value: &str) -> Option<String> {
    let limit = if key == "PATH" {
        BASE_ENVIRONMENT_PATH_MAX_BYTES
    } else {
        BASE_ENVIRONMENT_VALUE_MAX_BYTES
    };
    if value.len() <= limit && !value.contains('\0') {
        Some(value.to_owned())
    } else {
        None
    }
}

/// The only parent environment a child may inherit. Shared by the runner
/// adapter and by executable resolution so both agree on `PATH`.
pub(crate) fn base_environment() -> BTreeMap<String, String> {
    let mut output = BTreeMap::new();
    for key in [
        "PATH",
        "HOME",
        "USER",
        "LOGNAME",
        "LANG",
        "TMPDIR",
        "TEMP",
        "TMP",
        "SystemRoot",
    ] {
        if let Ok(value) = std::env::var(key)
            && let Some(value) = bounded_inherited_value(key, &value)
        {
            output.insert(key.to_owned(), value);
        }
    }
    if !output.contains_key("PATH") {
        output.insert(
            "PATH".into(),
            if cfg!(windows) {
                String::new()
            } else {
                "/usr/bin:/bin".into()
            },
        );
    }
    output
}

/// Secret environment additions keyed by non-secret variable names.
#[derive(Debug, Default)]
pub struct SecretEnvironment {
    values: BTreeMap<String, SecretBytes>,
}

impl SecretEnvironment {
    /// Inserts one secret value for one destination variable.
    pub fn insert(&mut self, variable: impl Into<String>, value: SecretBytes) {
        self.values.insert(variable.into(), value);
    }

    /// Iterates names and protected values at the process-injection boundary.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &SecretBytes)> {
        self.values
            .iter()
            .map(|(name, value)| (name.as_str(), value))
    }
}

/// One spawn request: argv, secret environment, and whether output is piped.
#[derive(Debug)]
pub struct ProcessSpawn {
    invocation: ProcessInvocation,
    secret_environment: SecretEnvironment,
    capture_output: bool,
}

impl ProcessSpawn {
    /// Builds a spawn request.
    #[must_use]
    pub fn new(
        invocation: ProcessInvocation,
        secret_environment: SecretEnvironment,
        capture_output: bool,
    ) -> Self {
        Self {
            invocation,
            secret_environment,
            capture_output,
        }
    }

    /// The argv-only invocation.
    #[must_use]
    pub fn invocation(&self) -> &ProcessInvocation {
        &self.invocation
    }

    /// Secret environment to inject.
    #[must_use]
    pub fn secret_environment(&self) -> &SecretEnvironment {
        &self.secret_environment
    }

    /// Whether stdout/stderr are piped to the caller.
    #[must_use]
    pub fn capture_output(&self) -> bool {
        self.capture_output
    }
}

/// Classified spawn failure. Kept secret-free and small so callers can map it
/// to their own typed errors without parsing messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessSpawnFailure {
    /// The executable does not exist.
    NotFound,
    /// The child could not be started for any other reason.
    Failed,
}

/// Result of a finished child process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessExit {
    code: Option<i32>,
    signal: Option<i32>,
}

impl ProcessExit {
    /// Creates a process exit observation.
    #[must_use]
    pub fn new(code: Option<i32>, signal: Option<i32>) -> Self {
        Self { code, signal }
    }

    /// OS exit code when one exists.
    #[must_use]
    pub fn code(self) -> Option<i32> {
        self.code
    }

    /// Terminating signal on Unix, when the child was signalled.
    #[must_use]
    pub fn signal(self) -> Option<i32> {
        self.signal
    }
}

/// A child spawned and owned by the infrastructure adapter.
///
/// The handle keeps all platform details (process group, signals, descriptors)
/// inside the adapter while letting the caller supervise timeout and output.
pub trait RunningProcess: Send {
    /// Operating-system process id.
    fn id(&self) -> u32;
    /// Takes the piped stdout reader, when output is captured.
    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>>;
    /// Takes the piped stderr reader, when output is captured.
    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>>;
    /// Observes exit without blocking.
    ///
    /// # Errors
    /// Returns an I/O error when the child state cannot be observed.
    fn try_wait(&mut self) -> Result<Option<ProcessExit>, std::io::Error>;
    /// Terminates the child and its process group (Unix), then reaps it.
    fn terminate(&mut self);
    /// Blocks until the child exits.
    ///
    /// # Errors
    /// Returns an I/O error when the child cannot be reaped.
    fn wait(&mut self) -> Result<ProcessExit, std::io::Error>;
}

/// Shell-free process boundary. Implementations own argv-only spawning,
/// environment clearing, and platform process control.
pub trait ProcessRunner: Send + Sync {
    /// Spawns one child without invoking a shell.
    ///
    /// # Errors
    /// Returns a classified failure when the executable is missing or the
    /// child cannot be started.
    fn spawn(&self, request: &ProcessSpawn)
    -> Result<Box<dyn RunningProcess>, ProcessSpawnFailure>;
}

#[cfg(test)]
mod tests {
    use super::{
        BASE_ENVIRONMENT_PATH_MAX_BYTES, BASE_ENVIRONMENT_VALUE_MAX_BYTES, bounded_inherited_value,
    };

    #[test]
    fn path_is_not_dropped_at_the_generic_value_bound() {
        // Real Windows developer PATH values are commonly 8-16 KiB.
        let long_path = "C:\\tools\\entry;".repeat(1024);
        assert!(long_path.len() > BASE_ENVIRONMENT_VALUE_MAX_BYTES);
        assert!(long_path.len() <= BASE_ENVIRONMENT_PATH_MAX_BYTES);
        assert_eq!(bounded_inherited_value("PATH", &long_path), Some(long_path));
    }

    #[test]
    fn non_path_values_keep_the_generic_bound() {
        let oversized = "x".repeat(BASE_ENVIRONMENT_VALUE_MAX_BYTES + 1);
        assert_eq!(bounded_inherited_value("LANG", &oversized), None);
        assert_eq!(
            bounded_inherited_value("LANG", "en_US.UTF-8"),
            Some("en_US.UTF-8".into())
        );
    }

    #[test]
    fn path_beyond_platform_capacity_and_nul_are_rejected() {
        let oversized = "x".repeat(BASE_ENVIRONMENT_PATH_MAX_BYTES + 1);
        assert_eq!(bounded_inherited_value("PATH", &oversized), None);
        assert_eq!(bounded_inherited_value("PATH", "C:\\a\0C:\\b"), None);
    }
}
