//! Native process runner: argv-only spawn, cleared environment, and Unix
//! process-group control.

use std::io::Read;
use std::process::{Child, Command, Stdio};

use crate::modules::execution::process::{
    ProcessExit, ProcessRunner, ProcessSpawn, ProcessSpawnFailure, RunningProcess, base_environment,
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
/// Windows. Rust's `io::ErrorKind` has no arm for these, so the raw OS
/// code is the only honest signal; the error itself carries no values.
fn classify_spawn_error(error: &std::io::Error) -> ProcessSpawnFailure {
    if error.kind() == std::io::ErrorKind::NotFound {
        return ProcessSpawnFailure::NotFound;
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
    ProcessSpawnFailure::Failed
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
            let Some(pid) = i32::try_from(pid)
                .ok()
                .and_then(|raw| Pid::from_raw(raw).ok())
            else {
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
        let child = command
            .spawn()
            .map_err(|error| classify_spawn_error(&error))?;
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
            classify_spawn_error(&too_large),
            ProcessSpawnFailure::TooLarge,
            "an OS size rejection must not collapse into the generic failure"
        );
        let missing = std::io::Error::new(std::io::ErrorKind::NotFound, "no such executable");
        assert_eq!(
            classify_spawn_error(&missing),
            ProcessSpawnFailure::NotFound
        );
        let other = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        assert_eq!(classify_spawn_error(&other), ProcessSpawnFailure::Failed);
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
        let exe = if cfg!(windows) {
            "C:\\Windows\\System32\\cmd.exe"
        } else {
            "/bin/true"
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
