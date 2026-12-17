//! Native process runner: argv-only spawn, cleared environment, and Unix
//! process-group control.

use std::io::Read;
use std::process::{Child, Command, Stdio};

use crate::modules::execution::process::{
    ProcessExit, ProcessRunner, ProcessSpawn, ProcessSpawnFailure, RunningProcess,
    base_environment, launch_size_bytes, launch_size_limit_bytes,
};

/// Native process runner used by the composition root.
#[derive(Debug, Default)]
pub struct LocalProcessRunner;

impl LocalProcessRunner {
    /// Constructs the stateless runner.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

/// Maps a spawn `io::Error` onto the secret-free failure taxonomy. A size
/// rejection is distinct from a missing executable and from every other
/// failure: `E2BIG`/`ENOMEM` on Unix, `ERROR_ENVVAR_TOO_LARGE` (203) on
/// Windows. The raw OS code is checked first because it is unambiguous.
/// `NotFound` is only honest when the executable really is absent: macOS
/// `posix_spawn` collapses a size-rejected exec (single string past
/// `MAX_ARG_STRLEN`, or block past `ARG_MAX`) into `ENOENT`, so an existing
/// executable plus an oversize launch block classifies `TooLarge`, and an
/// existing executable with a fitting block classifies generic `Failed`.
/// The error itself carries no secret values.
fn classify_spawn_error(
    error: &std::io::Error,
    executable_exists: bool,
    launch_oversize: bool,
) -> ProcessSpawnFailure {
    if error.kind() == std::io::ErrorKind::ArgumentListTooLong {
        return ProcessSpawnFailure::TooLarge;
    }
    #[cfg(windows)]
    {
        // ERROR_ENVVAR_TOO_LARGE: the combined environment block exceeds
        // the 32,767-character ceiling CreateProcess enforces.
        if error.raw_os_error() == Some(203) {
            return ProcessSpawnFailure::TooLarge;
        }
    }
    #[cfg(unix)]
    {
        // E2BIG (argument list too long) is the ARG_MAX rejection; ENOMEM
        // alongside it is the kernel refusing the same oversize exec.
        if matches!(error.raw_os_error(), Some(code) if code == libc::E2BIG || code == libc::ENOMEM)
        {
            return ProcessSpawnFailure::TooLarge;
        }
    }
    if error.kind() == std::io::ErrorKind::NotFound {
        if !executable_exists {
            return ProcessSpawnFailure::NotFound;
        }
        if launch_oversize {
            return ProcessSpawnFailure::TooLarge;
        }
        return ProcessSpawnFailure::Failed;
    }
    ProcessSpawnFailure::Failed
}

/// Whether `executable` resolves on this host the way `Command` would
/// resolve it: a direct path check when it carries a directory component,
/// otherwise a `PATH` search. Used only to keep a collapsed `ENOENT` from
/// being reported as a missing executable that demonstrably exists.
fn executable_exists(executable: &str) -> bool {
    let path = std::path::Path::new(executable);
    let has_directory = path
        .parent()
        .is_some_and(|parent| !parent.as_os_str().is_empty());
    if has_directory {
        return path.exists();
    }
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(executable).exists()))
}

/// Whether the launch block exceeds what the OS will accept: the combined
/// total past the probed ceiling, or any single string past the smallest
/// supported single-string ceiling (64 KiB; macOS `MAX_ARG_STRLEN`). The
/// single-string arm matters where the total fits the probed share yet the
/// kernel still rejects one oversize entry. Lengths only; no values.
fn launch_block_oversize(request: &ProcessSpawn) -> bool {
    let invocation = request.invocation();
    let total = launch_size_bytes(
        invocation.executable(),
        invocation.args(),
        request.secret_environment(),
    );
    let total_oversize = launch_size_limit_bytes().is_some_and(|limit| total > limit);
    let single_oversize = {
        const SINGLE_STRING_CEILING: usize = 64 * 1024;
        invocation.executable().len() > SINGLE_STRING_CEILING
            || invocation
                .args()
                .iter()
                .any(|arg| arg.len() > SINGLE_STRING_CEILING)
            || request.secret_environment().iter().any(|(name, value)| {
                name.len().saturating_add(value.expose_secret().len()) > SINGLE_STRING_CEILING
            })
    };
    total_oversize || single_oversize
}

fn exit_from(status: std::process::ExitStatus) -> ProcessExit {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        ProcessExit::new(status.code(), status.signal())
    }
    #[cfg(not(unix))]
    {
        ProcessExit::new(status.code(), None)
    }
}

impl ProcessRunner for LocalProcessRunner {
    fn process_is_alive(&self, pid: u32) -> bool {
        #[cfg(unix)]
        {
            use rustix::process::Pid;
            // kill(pid, 0) probes existence without delivering a signal;
            // ESRCH proves the pid is gone, any other outcome (success or
            // EPERM for another user's process) proves it exists.
            let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
                return false;
            };
            !matches!(
                rustix::process::test_kill_process(pid),
                Err(rustix::io::Errno::SRCH)
            )
        }
        #[cfg(windows)]
        {
            // Same safe tasklist-based probe the lock adoption path uses;
            // unknown output fails closed to alive.
            crate::infrastructure::windows_acl::pid_is_alive(pid)
        }
        #[cfg(not(any(unix, windows)))]
        {
            // No safe liveness probe is available: report alive
            // conservatively, so reconciliation terminalizes leftover rows
            // only via the staleness bound in the execution service.
            let _ = pid;
            true
        }
    }

    fn spawn(
        &self,
        request: &ProcessSpawn,
    ) -> Result<Box<dyn RunningProcess>, ProcessSpawnFailure> {
        let invocation = request.invocation();
        if invocation.executable().is_empty() {
            return Err(ProcessSpawnFailure::Failed);
        }
        let mut command = Command::new(invocation.executable());
        command.args(invocation.args());
        if let Some(directory) = invocation.working_directory() {
            command.current_dir(directory);
        }
        command.stdin(Stdio::null());
        command.env_clear();
        for (key, value) in base_environment() {
            command.env(key, value);
        }
        for (name, value) in request.secret_environment().iter() {
            let value = std::str::from_utf8(value.expose_secret())
                .map_err(|_| ProcessSpawnFailure::Failed)?;
            command.env(name, value);
        }
        if request.capture_output() {
            command.stdout(Stdio::piped()).stderr(Stdio::piped());
        } else {
            command.stdout(Stdio::inherit()).stderr(Stdio::inherit());
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            // A dedicated process group lets termination reach grandchildren
            // without signalling the Trvaru process itself.
            command.process_group(0);
        }
        let exe_exists = executable_exists(invocation.executable());
        let oversize = launch_block_oversize(request);
        let child = command
            .spawn()
            .map_err(|error| classify_spawn_error(&error, exe_exists, oversize))?;
        Ok(Box::new(LocalRunningProcess { child }))
    }
}

struct LocalRunningProcess {
    child: Child,
}

impl RunningProcess for LocalRunningProcess {
    fn id(&self) -> u32 {
        self.child.id()
    }

    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        self.child
            .stdout
            .take()
            .map(|reader| Box::new(reader) as Box<dyn Read + Send>)
    }

    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
        self.child
            .stderr
            .take()
            .map(|reader| Box::new(reader) as Box<dyn Read + Send>)
    }

    fn try_wait(&mut self) -> Result<Option<ProcessExit>, std::io::Error> {
        self.child.try_wait().map(|status| status.map(exit_from))
    }

    fn terminate(&mut self) {
        let _ = self.interrupt();
    }

    fn interrupt(&mut self) -> Option<ProcessExit> {
        // Already reaped by an earlier wait: report that observation instead
        // of signalling a recycled pid.
        if let Ok(Some(status)) = self.child.try_wait() {
            return Some(exit_from(status));
        }
        #[cfg(unix)]
        {
            use rustix::process::Pid;
            let pid = Pid::from_child(&self.child);
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::TERM);
            // Bounded grace: 50 x 10ms = 500ms for the child to handle
            // SIGTERM and exit on its own before the group is force-killed.
            for _ in 0..50 {
                if let Ok(Some(status)) = self.child.try_wait() {
                    return Some(exit_from(status));
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            if matches!(self.child.try_wait(), Ok(None)) {
                let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
                return self
                    .child
                    .wait()
                    .ok()
                    .map(|status| exit_from(status).with_force_killed(true));
            }
        }
        #[cfg(windows)]
        {
            // TerminateProcess on the direct child only leaves grandchildren
            // (for example a shell's children) running with the secrets they
            // were handed. taskkill /T walks the tree; /F is the only
            // termination primitive Windows offers a parent for a child that
            // does not own a console, so there is no graceful phase here.
            let pid = self.child.id();
            let killed = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success());
            if !killed {
                let _ = self.child.kill();
            }
            self.child
                .wait()
                .ok()
                .map(|status| exit_from(status).with_force_killed(true))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = self.child.kill();
            self.child
                .wait()
                .ok()
                .map(|status| exit_from(status).with_force_killed(true))
        }
        #[cfg(unix)]
        {
            self.child.wait().ok().map(exit_from)
        }
    }

    fn wait(&mut self) -> Result<ProcessExit, std::io::Error> {
        self.child.wait().map(exit_from)
    }
}

#[cfg(test)]
mod tests {
    use super::{LocalProcessRunner, classify_spawn_error};
    use crate::modules::execution::process::{
        ProcessInvocation, ProcessRunner as _, ProcessSpawn, ProcessSpawnFailure, SecretEnvironment,
    };
    use crate::security::secrets::SecretBytes;

    #[test]
    fn spawn_errors_classify_size_rejections_separately() {
        #[cfg(windows)]
        let too_large = std::io::Error::from_raw_os_error(203);
        #[cfg(unix)]
        let too_large = std::io::Error::from_raw_os_error(libc::E2BIG);
        #[cfg(not(any(windows, unix)))]
        let too_large = std::io::Error::new(std::io::ErrorKind::InvalidInput, "oversize");
        assert_eq!(
            classify_spawn_error(&too_large, false, false),
            ProcessSpawnFailure::TooLarge,
            "an OS size rejection must not collapse into the generic failure"
        );
        let missing = std::io::Error::new(std::io::ErrorKind::NotFound, "no such executable");
        assert_eq!(
            classify_spawn_error(&missing, false, false),
            ProcessSpawnFailure::NotFound
        );
        // macOS posix_spawn collapse: ENOENT for an executable that exists.
        assert_eq!(
            classify_spawn_error(&missing, true, true),
            ProcessSpawnFailure::TooLarge,
            "existing executable plus oversize block must not claim missing"
        );
        assert_eq!(
            classify_spawn_error(&missing, true, false),
            ProcessSpawnFailure::Failed,
            "existing executable with a fitting block is a generic failure, not missing"
        );
        let other = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        assert_eq!(
            classify_spawn_error(&other, true, false),
            ProcessSpawnFailure::Failed
        );
    }

    #[test]
    fn an_oversize_environment_block_never_misclassifies_or_fakes_success() {
        // End-to-end at the runner boundary. A single value past the
        // documented platform ceiling cannot be forced to reject on every
        // host (this Windows host accepts a 200,000-char block), so the
        // honest contract asserted here is: either the OS launches it, or
        // the rejection classifies as TooLarge — never NotFound, and never
        // a generic failure that hides the cause. The TooLarge mapping
        // itself is pinned by the synthetic-error test above, and E2BIG is
        // guaranteed on Unix past MAX_ARG_STRLEN.
        let runner = LocalProcessRunner::new();
        let mut secrets = SecretEnvironment::default();
        let oversize = vec![b'x'; 200_000];
        secrets.insert("TRVARU_OVERSIZE", SecretBytes::from_slice(&oversize));
        // /usr/bin/true exists on both macOS and Linux; /bin/true does not
        // exist on macOS, where the honest NotFound mapping would fire before
        // the oversize rejection was ever exercised.
        let exe = if cfg!(windows) {
            "C:\\Windows\\System32\\cmd.exe"
        } else {
            "/usr/bin/true"
        };
        let spawn = ProcessSpawn::new(ProcessInvocation::new(exe, Vec::new()), secrets, false);
        match runner.spawn(&spawn) {
            Ok(mut child) => {
                let _ = child.wait();
            }
            Err(ProcessSpawnFailure::TooLarge) => {}
            Err(other) => {
                panic!("oversize rejection must classify TooLarge, got {other:?}")
            }
        }
    }
}
