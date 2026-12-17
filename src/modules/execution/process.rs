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

/// One environment entry as the OS sees it: `NAME=value` plus its NUL
/// terminator. Counts bytes of names and lengths only, never values, so a
/// budget verdict can be reported without disclosing any secret.
#[must_use]
pub(crate) fn environment_entry_bytes(name: &str, value_len: usize) -> usize {
    name.len()
        .saturating_add(1)
        .saturating_add(value_len)
        .saturating_add(1)
}

/// Total launch bytes of one spawn: every argv string (the resolved
/// executable plus each argument) and every environment entry, secret and
/// inherited alike, each NUL-terminated. This is the quantity the OS caps
/// (`ARG_MAX` on Unix, the 32,767-character environment block on Windows),
/// so preview and spawn agree on one number.
#[must_use]
pub fn launch_size_bytes(
    executable: &str,
    args: &[String],
    secret_environment: &SecretEnvironment,
) -> usize {
    let mut total = executable.len().saturating_add(1);
    for arg in args {
        total = total.saturating_add(arg.len()).saturating_add(1);
    }
    for (name, value) in base_environment() {
        total = total.saturating_add(environment_entry_bytes(&name, value.len()));
    }
    for (name, value) in secret_environment.iter() {
        total = total.saturating_add(environment_entry_bytes(name, value.expose_secret().len()));
    }
    total
}

/// Best-effort OS launch-size limit in bytes: the combined argv +
/// environment block the kernel or OS will accept. `None` means the limit
/// could not be probed safely, in which case callers skip the pre-launch
/// estimate and let a real spawn rejection classify the failure. On Unix
/// the returned value reserves a quarter of `ARG_MAX` for the caller's own
/// stack and auxiliary data, matching the kernel's `get_max_arg_pages`
/// accounting; on Windows it is the documented 32,767-character
/// environment-block ceiling.
#[must_use]
pub fn launch_size_limit_bytes() -> Option<usize> {
    #[cfg(windows)]
    {
        probe_launch_limit()
    }
    #[cfg(not(windows))]
    {
        probe_launch_limit()
    }
}

/// `CreateProcess` rejects an environment block beyond 32,767 characters
/// (`ERROR_ENVVAR_TOO_LARGE`); this is the combined argv + environment
/// ceiling the estimate checks against.
#[cfg(windows)]
// The `Option` is the shared platform-probe contract (the Unix arm can
// genuinely fail to probe); on Windows the ceiling is a fixed constant.
#[allow(clippy::unnecessary_wraps)]
fn probe_launch_limit() -> Option<usize> {
    const WINDOWS_LAUNCH_LIMIT_BYTES: usize = 32_767;
    Some(WINDOWS_LAUNCH_LIMIT_BYTES)
}

/// `sysconf(_SC_ARG_MAX)` through the linked libc (rustix 1.x does not
/// expose it), reserving a quarter for the caller's stack and auxiliary
/// data, mirroring the kernel's own `get_max_arg_pages` accounting.
#[cfg(all(unix, not(windows)))]
// The crate-wide `unsafe_code = "deny"` keeps safe Rust mandatory; this
// single libc query is the one exception because rustix has no safe
// ARG_MAX wrapper and POSIX gives no safe alternative. The call takes a
// compile-time constant, writes no memory, and its result is validated
// (positive, convertible, quarter reserved) before use.
#[allow(unsafe_code)]
fn probe_launch_limit() -> Option<usize> {
    let limit = unsafe { libc::sysconf(libc::_SC_ARG_MAX) };
    if limit <= 0 {
        return None;
    }
    let limit = usize::try_from(limit).ok()?;
    Some(limit - limit / 4)
}

#[cfg(not(any(windows, unix)))]
fn probe_launch_limit() -> Option<usize> {
    None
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
    /// The OS rejected the launch because argv plus environment exceeds its
    /// size limit (`E2BIG` on Unix, the environment-block ceiling on
    /// Windows). Distinct from `Failed` so the record and the operator's
    /// error can say the launch was too large instead of a generic spawn
    /// failure.
    TooLarge,
    /// The child could not be started for any other reason.
    Failed,
}

/// Result of a finished child process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessExit {
    code: Option<i32>,
    signal: Option<i32>,
    force_killed: bool,
}

impl ProcessExit {
    /// Creates a process exit observation.
    #[must_use]
    pub fn new(code: Option<i32>, signal: Option<i32>) -> Self {
        Self {
            code,
            signal,
            force_killed: false,
        }
    }

    /// Marks this observation as the result of a forced kill after the
    /// graceful termination request expired.
    #[must_use]
    pub fn with_force_killed(mut self, force_killed: bool) -> Self {
        self.force_killed = force_killed;
        self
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

    /// Whether the child had to be force-killed after the graceful
    /// termination request did not take effect within the bounded grace
    /// period. The supervision loop uses this to mark cleanup truthfully
    /// instead of claiming the child was merely terminated.
    #[must_use]
    pub fn force_killed(self) -> bool {
        self.force_killed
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
    /// Gracefully interrupts the child: requests termination (SIGTERM to the
    /// child's process group on Unix, tree termination on Windows) and
    /// waits a bounded grace period before force-killing. Returns the
    /// observed exit, marking it force-killed when the grace period expired.
    fn interrupt(&mut self) -> Option<ProcessExit> {
        self.terminate();
        self.wait().ok()
    }
    /// Blocks until the child exits.
    ///
    /// # Errors
    /// Returns an I/O error when the child cannot be reaped.
    fn wait(&mut self) -> Result<ProcessExit, std::io::Error>;
}

/// Shell-free process boundary. Implementations own argv-only spawning,
/// environment clearing, and platform process control.
pub trait ProcessRunner: Send + Sync {
    /// Whether a recorded process id still refers to a living process.
    /// Implementations must never deliver a signal. Used only to decide
    /// whether an incomplete execution record's runner is provably gone;
    /// when liveness cannot be proven either way, implementations return
    /// `true` (conservative) and the caller falls back to a staleness bound.
    fn process_is_alive(&self, pid: u32) -> bool {
        let _ = pid;
        true
    }
    /// OS launch-size limit in bytes, or `None` when it cannot be probed.
    /// Preview uses this to refuse an oversize launch before anything is
    /// recorded; runners that cannot probe return `None` and rely on the
    /// spawn-time `TooLarge` classification instead.
    fn launch_size_limit(&self) -> Option<usize> {
        launch_size_limit_bytes()
    }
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
        BASE_ENVIRONMENT_PATH_MAX_BYTES, BASE_ENVIRONMENT_VALUE_MAX_BYTES, SecretEnvironment,
        bounded_inherited_value, environment_entry_bytes, launch_size_bytes,
        launch_size_limit_bytes,
    };
    use crate::security::secrets::SecretBytes;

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

    #[test]
    fn launch_size_counts_every_string_once_with_its_nul() {
        // Each layer is individually valid (1,000 variables of up to 1 MiB),
        // so only the combined count catches an oversize launch. The
        // counter sees names and lengths only: three 200-variable layers of
        // ~4 KiB values land near 2.46 MB, past a 2 MiB ARG_MAX.
        assert_eq!(environment_entry_bytes("A", 4), 1 + 1 + 4 + 1);
        let mut secrets = SecretEnvironment::default();
        for layer in 0..3 {
            for index in 0..200 {
                let name = format!("LAYER{layer}_VAR_{index:03}");
                secrets.insert(name, SecretBytes::from_slice(&[b'x'; 4096]));
            }
        }
        let total = launch_size_bytes("/usr/bin/true", &[], &secrets);
        assert!(
            total > 2_000_000,
            "three 200-variable layers must cross a 2 MiB launch limit, got {total}"
        );
        assert!(
            total < 2_600_000,
            "the estimate must stay near the true block size, got {total}"
        );
        // One and two layers have headroom on the same host.
        let mut one = SecretEnvironment::default();
        one.insert("ONLY", SecretBytes::from_slice(&[b'x'; 4096]));
        assert!(
            launch_size_bytes("/usr/bin/true", &["a".to_owned()], &one) < 100_000,
            "a small launch must estimate small"
        );
    }

    #[test]
    fn launch_limit_is_probed_or_absent_never_zero() {
        if let Some(limit) = launch_size_limit_bytes() {
            assert!(limit > 0, "a probed limit must be usable");
        }
    }
}
