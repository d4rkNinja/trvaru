//! Black-box CLI initialization, interruption, concurrency, and plaintext-canary boundary evidence.

use base64::Engine as _;
use std::cell::RefCell;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);
static NEXT_BLACKBOX_HOME: AtomicU64 = AtomicU64::new(0);
static BLACKBOX_SERIAL: Mutex<()> = Mutex::new(());

struct BlackboxHome {
    path: PathBuf,
}

impl Drop for BlackboxHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

thread_local! {
    static BLACKBOX_HOME: RefCell<Option<BlackboxHome>> = const { RefCell::new(None) };
}

fn blackbox_serial() -> MutexGuard<'static, ()> {
    BLACKBOX_SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new() -> Self {
        let sequence = NEXT_TEST_DIR.fetch_add(1, Ordering::SeqCst);
        let unique = format!(
            "cli-blackbox-{}-{}-{sequence}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        );
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(unique);
        std::fs::create_dir_all(&path).expect("create black-box test directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _result = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn credential_import_help_is_honest_and_invocation_points_to_env_import() {
    let help = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["import", "--help"])
        .output()
        .expect("run import help");
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert!(
        !help_text.contains("Import a strict .env file as credentials"),
        "help must not promise credential import: {help_text}"
    );
    assert!(
        help_text.contains("trvaru env import"),
        "help must point at the supported environment import: {help_text}"
    );

    let env_help = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["env", "import", "--help"])
        .output()
        .expect("run env import help");
    assert!(env_help.status.success());
    let env_text = String::from_utf8_lossy(&env_help.stdout);
    for expected in ["<project>", "<environment>", "<file>"] {
        assert!(
            env_text.contains(expected),
            "env import help must advertise {expected}: {env_text}"
        );
    }

    let dir = TestDir::new();
    let dotenv = dir.path().join("sample.env");
    std::fs::write(
        &dotenv,
        "DATABASE_URL=postgres://localhost/example
",
    )
    .expect("dotenv");
    let invocation = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["import", "env", "--file", dotenv.to_str().expect("utf8")])
        .output()
        .expect("run import env");
    assert_eq!(invocation.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&invocation.stderr);
    assert!(stderr.contains("unavailable"), "{stderr}");
    assert!(stderr.contains("trvaru env import"), "{stderr}");
    assert!(stderr.contains("not credentials"), "{stderr}");

    let archive = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "import",
            "archive",
            "--file",
            dotenv.to_str().expect("utf8"),
        ])
        .output()
        .expect("run import archive");
    assert_eq!(archive.status.code(), Some(2));
    let archive_stderr = String::from_utf8_lossy(&archive.stderr);
    assert!(
        archive_stderr.contains("workspace import"),
        "{archive_stderr}"
    );
}

#[test]
fn audit_help_is_honest_hidden_and_invocation_points_to_usage_list() {
    // Root help must not advertise the unimplemented legacy route.
    let root_help = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .arg("--help")
        .output()
        .expect("run root help");
    assert!(root_help.status.success());
    let root_text = String::from_utf8_lossy(&root_help.stdout);
    assert!(
        !root_text.contains("audit"),
        "root help must not advertise audit: {root_text}"
    );

    // Direct help is honest about availability and names the supported path.
    let help = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["audit", "--help"])
        .output()
        .expect("run audit help");
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert!(
        help_text.contains("Unavailable"),
        "audit help must say it is unavailable: {help_text}"
    );
    assert!(
        help_text.contains("trvaru usage list"),
        "audit help must point at the supported workflow: {help_text}"
    );

    // Invocation fails closed with guidance; it must never imply an empty
    // audit by succeeding with no rows, and must not claim UNIMPLEMENTED
    // machinery output as data.
    let invocation = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .arg("audit")
        .output()
        .expect("run audit");
    assert_eq!(invocation.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&invocation.stderr);
    assert!(stderr.contains("unavailable"), "{stderr}");
    assert!(stderr.contains("trvaru usage list"), "{stderr}");
    assert!(
        !stderr.contains("UNIMPLEMENTED"),
        "guidance must replace the deferred stub message: {stderr}"
    );
    let stdout = String::from_utf8_lossy(&invocation.stdout);
    assert!(
        stdout.trim().is_empty(),
        "audit must not emit fabricated rows on stdout: {stdout}"
    );
}

#[test]
fn workspace_help_lists_only_supported_routable_subcommands() {
    let help = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["workspace", "--help"])
        .output()
        .expect("run workspace help");
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout);

    // The second reported defect: help previously listed only `help` while
    // every leaf was callable. The displayed set must now be exactly the
    // supported leaves plus clap's built-in `help`.
    let expected = [
        "create",
        "open",
        "list",
        "info",
        "verify",
        "switch",
        "move",
        "export",
        "import",
        "locate-key",
        "migrate",
        "help",
    ];
    for name in expected {
        assert!(
            help_text.contains(name),
            "workspace help must list {name}: {help_text}"
        );
    }

    // Every displayed workspace command is routable: its own --help succeeds
    // instead of erroring as unknown, and never falls through to a deferred
    // UNIMPLEMENTED stub.
    for name in expected.iter().filter(|name| **name != "help") {
        let leaf = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args(["workspace", name, "--help"])
            .output()
            .expect("run workspace leaf help");
        assert!(
            leaf.status.success(),
            "workspace {name} --help must succeed: {}",
            String::from_utf8_lossy(&leaf.stderr)
        );
        let leaf_text = String::from_utf8_lossy(&leaf.stdout);
        assert!(
            !leaf_text.contains("UNIMPLEMENTED"),
            "workspace {name} must not present a deferred stub: {leaf_text}"
        );
        if *name == "import" {
            assert!(
                leaf_text.contains("does not register or select this key"),
                "import help must state --key is not registered without --open: {leaf_text}"
            );
        }
    }
}

struct InitChild {
    child: Option<Child>,
}

impl InitChild {
    fn spawn(
        artifact_dir: &Path,
        config_dir: &Path,
        profile_id: &str,
        protected_frames: &[u8],
    ) -> Self {
        let data_file = artifact_dir.join("trvaru.vault");
        let key_file = artifact_dir.join("trvaru.key");
        let recovery_file = artifact_dir.join("trvaru.recovery");
        let mut child = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args([
                "init",
                "--json",
                "--non-interactive",
                "--datastore",
                "file",
                "--data-file",
                data_file.to_str().expect("utf8 data path"),
                "--key-file",
                key_file.to_str().expect("utf8 key path"),
                "--recovery-file",
                recovery_file.to_str().expect("utf8 recovery path"),
                "--config-dir",
                config_dir.to_str().expect("utf8 config path"),
                "--vault-name",
                "Personal",
                "--profile",
                profile_id,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn trvaru");

        let write_result = child
            .stdin
            .as_mut()
            .expect("piped child stdin")
            .write_all(protected_frames);
        drop(child.stdin.take());
        if let Err(error) = write_result {
            let _kill_result = child.kill();
            let _wait_result = child.wait();
            panic!("failed to write protected stdin frames: {error}");
        }
        Self { child: Some(child) }
    }

    #[cfg(unix)]
    fn id(&self) -> u32 {
        self.child.as_ref().expect("child present").id()
    }

    fn wait_with_output(mut self) -> Output {
        self.child
            .take()
            .expect("child present")
            .wait_with_output()
            .expect("wait for trvaru")
    }
}

impl Drop for InitChild {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _kill_result = child.kill();
            let _wait_result = child.wait();
        }
    }
}

fn scan_files(dir: &Path, canaries: &[&str], output: &mut Vec<String>) {
    if !dir.exists() {
        return;
    }
    for entry in std::fs::read_dir(dir).expect("read test directory") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            scan_files(&path, canaries, output);
        } else if path.is_file()
            && let Ok(bytes) = std::fs::read(&path)
        {
            for canary in canaries {
                if bytes
                    .windows(canary.len())
                    .any(|window| window == canary.as_bytes())
                {
                    output.push(format!("{} contains {canary}", path.display()));
                }
            }
        }
    }
}

fn assert_output_has_no_canaries(output: &Output, canaries: &[&str]) {
    for canary in canaries {
        assert!(
            !output
                .stdout
                .windows(canary.len())
                .any(|window| window == canary.as_bytes()),
            "stdout echoed secret canary"
        );
        assert!(
            !output
                .stderr
                .windows(canary.len())
                .any(|window| window == canary.as_bytes()),
            "stderr echoed secret canary"
        );
    }
}

fn assert_stderr_empty(output: &Output) {
    assert_eq!(output.stderr, Vec::<u8>::new());
}

/// Whether one long option is advertised in clap's rendered help. Matching the
/// option token boundary keeps `--database` from matching
/// `--database-url-stdin`, and still recognizes short-prefixed lines such as
/// `-v, --vault <id>`. Descriptive prose that mentions another option is not
/// an advertisement.
fn help_advertises(help: &str, option: &str) -> bool {
    let with_value = format!("{option} ");
    let with_comma = format!("{option},");
    help.lines().any(|line| {
        let line = line.trim_start();
        if line.starts_with(&with_value) || line.starts_with(&with_comma) {
            return true;
        }
        line.starts_with('-')
            && line.find(',').is_some_and(|comma| {
                let after_short = line[comma + 1..].trim_start();
                after_short.starts_with(&with_value) || after_short.starts_with(&with_comma)
            })
    })
}

fn assert_help_options(help: &str, visible: &[&str], hidden: &[&str]) {
    for option in visible {
        assert!(
            help_advertises(help, option),
            "help must advertise {option}:\n{help}"
        );
    }
    for option in hidden {
        assert!(
            !help_advertises(help, option),
            "help must not advertise unsupported {option}:\n{help}"
        );
    }
}

fn error_envelope(output: &Output) -> serde_json::Value {
    let stdout = String::from_utf8(output.stdout.clone()).expect("stdout utf8");
    assert_eq!(
        stdout.lines().count(),
        1,
        "machine errors use one JSON line"
    );
    serde_json::from_str(&stdout).expect("machine error JSON")
}

fn framed_input(master: &str, recovery: &str) -> String {
    format!("{master}\n{master}\n{recovery}\n{recovery}\n")
}

/// Runs the CLI with a hard wall-clock bound so a stalled generator fails the
/// suite instead of hanging it, in both debug and release profiles.
fn run_cli_bounded(args: &[&str], stdin: Option<&str>, limit: std::time::Duration) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_trvaru"));
    command
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("spawn bounded trvaru");
    if let Some(input) = stdin {
        child
            .stdin
            .as_ref()
            .expect("bounded stdin")
            .write_all(input.as_bytes())
            .expect("write bounded stdin");
        drop(child.stdin.take());
    }
    let deadline = std::time::Instant::now() + limit;
    loop {
        match child.try_wait().expect("poll bounded trvaru") {
            Some(_) => return child.wait_with_output().expect("collect bounded output"),
            None if std::time::Instant::now() >= deadline => {
                let _kill_result = child.kill();
                let output = child.wait_with_output().expect("collect timed-out output");
                panic!(
                    "trvaru {args:?} exceeded {limit:?}; stdout:\n{}\nstderr:\n{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            None => std::thread::sleep(std::time::Duration::from_millis(10)),
        }
    }
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered help and compatibility evidence for both entry points.
fn credential_help_hides_always_rejected_routing_flags_but_keeps_diagnostics() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let synthetic_data = dir.path().join("synthetic.vault");
    let synthetic_key = dir.path().join("synthetic.key");

    let help = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args(args)
            .arg("--help")
            .stdin(Stdio::null())
            .output()
            .expect("run trvaru help");
        assert!(
            output.status.success(),
            "help failed for {args:?}\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_stderr_empty(&output);
        String::from_utf8(output.stdout).expect("help stdout utf8")
    };

    let get_help = help(&["get"]);
    assert_help_options(
        &get_help,
        &[
            "--profile",
            "--config-dir",
            "--profile-config-dir",
            "--vault",
            "--passphrase-stdin",
            "--database-url-stdin",
            "--allow-insecure-transport",
            "--datastore",
        ],
        &[
            "--session",
            "--data-file",
            "--key-file",
            "--database",
            "--collection",
        ],
    );
    assert!(
        get_help.contains("remote routing comes from the selected profile"),
        "--datastore help must explain the supported profile flow:\n{get_help}"
    );

    let project_help = help(&["project", "list"]);
    assert_help_options(
        &project_help,
        &[
            "--profile",
            "--config-dir",
            "--profile-config-dir",
            "--vault",
            "--passphrase-stdin",
            "--database-url-stdin",
            "--allow-insecure-transport",
            "--datastore",
        ],
        &["--data-file", "--key-file", "--database", "--collection"],
    );

    // The same shared templates serve other credential-engine routes.
    let run_help = help(&["run"]);
    assert_help_options(
        &run_help,
        &["--profile", "--config-dir", "--vault"],
        &["--data-file", "--key-file", "--database", "--collection"],
    );
    let generate_help = help(&["generate"]);
    assert_help_options(
        &generate_help,
        &["--profile", "--config-dir", "--vault"],
        &[
            "--session",
            "--data-file",
            "--key-file",
            "--database",
            "--collection",
        ],
    );

    // Direct-path workflows that still consume these options must keep them.
    let init_help = help(&["init"]);
    assert_help_options(
        &init_help,
        &["--data-file", "--key-file", "--datastore"],
        &[],
    );
    let profile_add_help = help(&["db", "profile", "add"]);
    assert_help_options(
        &profile_add_help,
        &[
            "--data-file",
            "--key-file",
            "--database",
            "--vault-collection",
        ],
        &["--collection"],
    );
    let vault_list_help = help(&["vault", "list"]);
    assert_help_options(
        &vault_list_help,
        &["--profile", "--config-dir", "--datastore"],
        &["--data-file", "--database", "--collection"],
    );
    let db_vault_help = help(&["db", "vault", "list"]);
    assert_help_options(
        &db_vault_help,
        &[
            "--profile",
            "--config-dir",
            "--datastore",
            "--database-url-stdin",
            "--passphrase-stdin",
        ],
        &[
            "--data-file",
            "--database",
            "--database-collection",
            "--vault-collection",
            "--key-file",
            "--secrets-stdin",
        ],
    );
    let db_key_help = help(&["db", "key", "status"]);
    assert_help_options(
        &db_key_help,
        &["--profile", "--config-dir", "--key-file", "--datastore"],
        &[],
    );

    let text = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["get", "example", "--session"])
        .stdin(Stdio::null())
        .output()
        .expect("run get with legacy session flag");
    assert_eq!(text.status.code(), Some(2));
    assert_eq!(text.stdout, Vec::<u8>::new());
    let text_error = String::from_utf8_lossy(&text.stderr);
    assert!(
        text_error.contains(
            "--session is not supported by the credential engine; routing comes from the datastore profile"
        ),
        "legacy text diagnostic changed: {text_error}"
    );

    let get_cases: &[(&[&str], &str)] = &[
        (&["--session"], "--session"),
        (
            &[
                "--data-file",
                synthetic_data.to_str().expect("utf8 data path"),
            ],
            "--data-file",
        ),
        (
            &["--key-file", synthetic_key.to_str().expect("utf8 key path")],
            "--key-file",
        ),
        (&["--database", "synthetic"], "--database"),
        (&["--collection", "synthetic"], "--collection"),
        (&["--datastore", "mongodb"], "--datastore"),
    ];
    for (extra, flag) in get_cases {
        let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args(["get", "example", "--json"])
            .args(*extra)
            .stdin(Stdio::null())
            .output()
            .expect("run get with legacy routing flag");
        assert_eq!(
            output.status.code(),
            Some(2),
            "{flag} must still fail closed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_stderr_empty(&output);
        let envelope = error_envelope(&output);
        assert_eq!(envelope["error"]["code"], "USAGE_ERROR");
        assert_eq!(envelope["error"]["exitCode"], 2);
        let message = envelope["error"]["message"]
            .as_str()
            .expect("usage message string");
        assert!(
            message.contains(flag) && message.contains("routing comes from the datastore profile"),
            "{flag} diagnostic must name the profile flow: {message}"
        );
    }

    let legacy_secrets = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["db", "vault", "list", "--secrets-stdin", "--json"])
        .stdin(Stdio::null())
        .output()
        .expect("run db vault list with key-service stdin alias");
    assert_eq!(legacy_secrets.status.code(), Some(2));
    assert_stderr_empty(&legacy_secrets);
    let envelope = error_envelope(&legacy_secrets);
    assert_eq!(envelope["error"]["code"], "USAGE_ERROR");
    assert_eq!(envelope["error"]["exitCode"], 2);
    let message = envelope["error"]["message"]
        .as_str()
        .expect("usage message string");
    assert!(
        message.contains("--secrets-stdin") && message.contains("--passphrase-stdin"),
        "legacy stdin alias must name its supported replacement: {message}"
    );

    // Supplying the supported alias must not make the legacy alias silently
    // ignored either; the unsupported key-service frame contract always
    // rejects before either frame is consumed.
    let both_stdin_flags = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "db",
            "vault",
            "list",
            "--secrets-stdin",
            "--passphrase-stdin",
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run db vault list with both stdin spellings");
    assert_eq!(both_stdin_flags.status.code(), Some(2));
    assert_stderr_empty(&both_stdin_flags);
    let envelope = error_envelope(&both_stdin_flags);
    assert_eq!(envelope["error"]["code"], "USAGE_ERROR");
    assert_eq!(envelope["error"]["exitCode"], 2);
    let message = envelope["error"]["message"]
        .as_str()
        .expect("usage message string");
    assert!(
        message.contains("--secrets-stdin") && message.contains("--passphrase-stdin"),
        "supplying the supported alias must not hide the legacy rejection: {message}"
    );

    for (flag, value) in [
        (
            "--data-file",
            synthetic_data.to_str().expect("utf8 data path"),
        ),
        ("--key-file", synthetic_key.to_str().expect("utf8 key path")),
        ("--database", "synthetic"),
        ("--database-collection", "synthetic"),
        ("--vault-collection", "synthetic"),
        ("--datastore", "mongodb"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args(["db", "vault", "list", "--json", flag, value])
            .stdin(Stdio::null())
            .output()
            .expect("run db vault list with legacy routing flag");
        assert_eq!(
            output.status.code(),
            Some(2),
            "db vault list {flag} must still fail closed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_stderr_empty(&output);
        let envelope = error_envelope(&output);
        assert_eq!(envelope["error"]["code"], "USAGE_ERROR");
        assert_eq!(envelope["error"]["exitCode"], 2);
        let message = envelope["error"]["message"]
            .as_str()
            .expect("usage message string");
        assert!(
            message.contains(flag) && message.contains("routing comes from the datastore profile"),
            "db vault list {flag} diagnostic must name the profile flow: {message}"
        );
    }

    for (flag, value) in [
        (
            "--data-file",
            synthetic_data.to_str().expect("utf8 data path"),
        ),
        ("--key-file", synthetic_key.to_str().expect("utf8 key path")),
        ("--database", "synthetic"),
        ("--collection", "synthetic"),
        ("--datastore", "mongodb"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args(["project", "list", "--json", flag, value])
            .stdin(Stdio::null())
            .output()
            .expect("run project list with legacy routing flag");
        assert_eq!(
            output.status.code(),
            Some(2),
            "{flag} must still fail closed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_stderr_empty(&output);
        let envelope = error_envelope(&output);
        assert_eq!(envelope["error"]["code"], "USAGE_ERROR");
        assert_eq!(envelope["error"]["exitCode"], 2);
        let message = envelope["error"]["message"]
            .as_str()
            .expect("usage message string");
        assert!(
            message.contains(flag) && message.contains("routing comes from the datastore profile"),
            "{flag} diagnostic must name the profile flow: {message}"
        );
    }
}

#[test]
fn hidden_frames_init_documents_modern_mandatory_recovery_contract() {
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["frames", "init"])
        .output()
        .expect("run trvaru frames init");
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_stderr_empty(&output);
    let stdout = String::from_utf8(output.stdout).expect("frames stdout utf8");
    assert!(stdout.contains("trvaru init"));
    assert!(stdout.contains(
        "passphrase, passphrase-confirm, recovery-passphrase, recovery-passphrase-confirm"
    ));
    assert!(stdout.contains("modern database-container init"));
    assert!(stdout.contains("--database-url-stdin"));
    assert!(!stdout.contains("when --recovery-file"));
    assert!(!stdout.contains("init --legacy"));
}

#[test]
fn hidden_database_doctor_health_fails_closed_with_guidance() {
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["db", "doctor", "health", "--json"])
        .output()
        .expect("run trvaru db doctor health");
    assert_eq!(
        output.status.code(),
        Some(2),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_stderr_empty(&output);
    let envelope = error_envelope(&output);
    assert_eq!(envelope["error"]["code"], "USAGE_ERROR");
    assert_eq!(envelope["error"]["exitCode"], 2);
    let message = envelope["error"]["message"]
        .as_str()
        .expect("message is a string");
    assert!(message.contains("db doctor health"), "message: {message}");
    assert!(message.contains("unavailable"), "message: {message}");
    assert!(
        message.contains("workspace verify"),
        "message must point at the supported check: {message}"
    );
    assert!(
        !message.contains("not implemented in the Phase 1 foundation"),
        "Phase 1 stub wording leaked: {message}"
    );
}

#[test]
fn unavailable_stub_routes_fail_closed_with_guidance_and_never_succeed() {
    // Every route below backed a Phase 1 deferred service. Each must stay
    // hidden from help, fail closed with exit 2, name the supported
    // equivalent where one exists, and never report a silent success.
    let cases: &[(&[&str], &str)] = &[
        (&["policy", "list"], "trvaru env list"),
        (&["policy", "mode"], "project environments"),
        (&["grant", "list"], "Grants are not available"),
        (&["session", "status"], "--passphrase-stdin"),
        (&["context", "list"], "folder list"),
        (&["service", "list", "--context", "ctx"], "tag list"),
        (&["agent", "exec", "tok"], "trvaru run"),
        (&["update", "--check"], "self-update"),
        (&["status"], "security status"),
        (&["doctor"], "security verify"),
        (&["stats"], "usage stats"),
        (&["db", "init"], "workspace create"),
        (
            &[
                "db",
                "migrate",
                "--source-profile",
                "a",
                "--destination-profile",
                "b",
                "--source-vault",
                "c",
            ],
            "workspace export",
        ),
        (&["db", "recovery", "status"], "workspace verify"),
    ];
    for (args, guidance) in cases {
        let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args(*args)
            .stdin(Stdio::null())
            .output()
            .expect("run stub route");
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?} must fail closed with exit 2; stdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("unavailable in this build"),
            "{args:?} must say it is unavailable: {stderr}"
        );
        assert!(
            stderr.contains(guidance),
            "{args:?} must point at '{guidance}': {stderr}"
        );
        assert!(
            !stderr.contains("Phase 1 foundation"),
            "{args:?} leaked Phase 1 stub wording: {stderr}"
        );
        assert!(
            output.stdout.is_empty(),
            "{args:?} must not produce success output: {}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)] // Reveal, validation, store, overwrite, and masking evidence stays in one ordered flow.
fn generate_reveal_and_store_round_trip_without_value_disclosure() {
    let _serial = blackbox_serial();

    // Reveal mode needs no vault: exact length, each enabled class present.
    let reveal = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["generate", "--reveal", "--length", "24"])
        .output()
        .expect("run generate reveal");
    assert!(
        reveal.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&reveal.stdout),
        String::from_utf8_lossy(&reveal.stderr)
    );
    let revealed = String::from_utf8_lossy(&reveal.stdout);
    let revealed = revealed.trim();
    assert_eq!(revealed.len(), 24, "revealed: {revealed}");
    assert!(revealed.bytes().any(|b| b.is_ascii_lowercase()));
    assert!(revealed.bytes().any(|b| b.is_ascii_uppercase()));
    assert!(revealed.bytes().any(|b| b.is_ascii_digit()));
    assert!(
        revealed
            .bytes()
            .any(|b| !b.is_ascii_alphanumeric() && b.is_ascii_graphic())
    );

    // Name + reveal is a usage error; out-of-range length and unknown
    // format fail closed before anything is stored or printed.
    for args in [
        &["generate", "some-name", "--reveal"][..],
        &["generate", "--reveal", "--length", "7"][..],
        &["generate", "--reveal", "--length", "5000"][..],
        &["generate", "--reveal", "--format", "rot13"][..],
        &[
            "generate",
            "--reveal",
            "--no-lowercase",
            "--no-uppercase",
            "--no-digits",
            "--no-symbols",
        ][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args(args.iter().copied())
            .stdin(Stdio::null())
            .output()
            .expect("run invalid generate");
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}; stdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stdout.is_empty(), "{args:?} printed a value");
    }

    // Store path: initializes a vault, generates into it, and proves the
    // value never appears in any output while the credential exists masked.
    let dir = TestDir::new();
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let master = "blackbox-generate-master-passphrase";
    let recovery = "blackbox-generate-recovery-passphrase";
    let init = InitChild::spawn(
        &artifact_dir,
        &config_dir,
        "default",
        framed_input(master, recovery).as_bytes(),
    );
    let init_output = init.wait_with_output();
    assert!(init_output.status.success(), "init failed");

    let route = [
        "--config-dir",
        config_dir.to_str().expect("utf8 config path"),
        "--profile",
        "default",
        "--passphrase-stdin",
    ];
    let mut store_args = vec!["generate", "generated-secret"];
    store_args.extend_from_slice(&route);
    let mut store = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(&store_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn generate store");
    store
        .stdin
        .as_ref()
        .expect("store stdin")
        .write_all(format!("{master}\n").as_bytes())
        .expect("write store frame");
    drop(store.stdin.take());
    let store_output = store.wait_with_output().expect("wait generate store");
    assert!(
        store_output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&store_output.stdout),
        String::from_utf8_lossy(&store_output.stderr)
    );
    assert_output_has_no_canaries(&store_output, &[master, recovery]);

    // Duplicate without --overwrite fails; with --overwrite it replaces.
    let run_named = |extra: &[&str]| {
        let mut args = vec!["generate", "generated-secret"];
        args.extend_from_slice(extra);
        args.extend_from_slice(&route);
        let mut child = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn generate variant");
        child
            .stdin
            .as_ref()
            .expect("variant stdin")
            .write_all(format!("{master}\n").as_bytes())
            .expect("write variant frame");
        drop(child.stdin.take());
        child.wait_with_output().expect("wait generate variant")
    };
    let duplicate = run_named(&[]);
    assert_eq!(duplicate.status.code(), Some(2));
    assert_output_has_no_canaries(&duplicate, &[master, recovery]);

    let overwritten = run_named(&["--overwrite"]);
    assert!(
        overwritten.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&overwritten.stdout),
        String::from_utf8_lossy(&overwritten.stderr)
    );
    assert_output_has_no_canaries(&overwritten, &[master, recovery]);

    // The stored credential exists and stays masked in `show` output. The
    // generated value itself is never printed by the store path, so the
    // canary check covers the passphrases; length is proven by reveal mode.
    let mut show_args = vec!["credential", "show", "generated-secret"];
    show_args.extend_from_slice(&route);
    let mut show = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(&show_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn credential show");
    show.stdin
        .as_ref()
        .expect("show stdin")
        .write_all(format!("{master}\n").as_bytes())
        .expect("write show frame");
    drop(show.stdin.take());
    let show_output = show.wait_with_output().expect("wait credential show");
    assert!(show_output.status.success());
    assert_output_has_no_canaries(&show_output, &[master, recovery]);
    let show_text = String::from_utf8_lossy(&show_output.stdout);
    assert!(
        show_text.contains("[REDACTED]") || show_text.contains("redacted"),
        "stored generated value must stay masked: {show_text}"
    );
}

#[test]
fn generate_completes_for_every_advertised_length_and_format_within_a_bound() {
    let _serial = blackbox_serial();
    let limit = std::time::Duration::from_secs(30);
    let base64url = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    for format in ["password", "hex", "base64url"] {
        for length in [8usize, 256, 257, 1024] {
            let length_text = length.to_string();
            let output = run_cli_bounded(
                &[
                    "generate",
                    "--reveal",
                    "--format",
                    format,
                    "--length",
                    &length_text,
                ],
                None,
                limit,
            );
            assert!(
                output.status.success(),
                "{format} at {length}; stdout:\n{}\nstderr:\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                output.stderr.is_empty(),
                "{format} at {length} wrote stderr: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let revealed = String::from_utf8(output.stdout).expect("reveal utf8");
            let revealed = revealed.trim();
            assert_eq!(revealed.len(), length, "{format} at {length}");
            match format {
                "hex" => assert!(
                    revealed.bytes().all(|b| b"0123456789abcdef".contains(&b)),
                    "hex at {length} left its alphabet"
                ),
                "base64url" => assert!(
                    revealed.bytes().all(|b| base64url.as_bytes().contains(&b)),
                    "base64url at {length} left its alphabet"
                ),
                _ => {
                    assert!(
                        revealed.bytes().any(|b| b.is_ascii_lowercase()),
                        "password at {length} lost the lowercase class"
                    );
                    assert!(
                        revealed.bytes().any(|b| b.is_ascii_uppercase()),
                        "password at {length} lost the uppercase class"
                    );
                    assert!(
                        revealed.bytes().any(|b| b.is_ascii_digit()),
                        "password at {length} lost the digit class"
                    );
                    assert!(
                        revealed
                            .bytes()
                            .any(|b| !b.is_ascii_alphanumeric() && b.is_ascii_graphic()),
                        "password at {length} lost the symbol class"
                    );
                }
            }
        }
        for length in ["7", "1025"] {
            let output = run_cli_bounded(
                &[
                    "generate", "--reveal", "--format", format, "--length", length,
                ],
                None,
                limit,
            );
            assert_eq!(
                output.status.code(),
                Some(2),
                "{format} at {length} must fail as a usage error; stdout:\n{}\nstderr:\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                output.stdout.is_empty(),
                "{format} at {length} printed a value"
            );
        }
    }
}

#[test]
fn generate_named_storage_at_boundary_length_completes_within_a_bound() {
    let _serial = blackbox_serial();
    let limit = std::time::Duration::from_secs(60);
    let dir = TestDir::new();
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let master = "blackbox-generate-boundary-master-passphrase";
    let recovery = "blackbox-generate-boundary-recovery-passphrase";
    let init = InitChild::spawn(
        &artifact_dir,
        &config_dir,
        "default",
        framed_input(master, recovery).as_bytes(),
    );
    let init_output = init.wait_with_output();
    assert!(init_output.status.success(), "init failed");

    let route = [
        "--config-dir",
        config_dir.to_str().expect("utf8 config path"),
        "--profile",
        "default",
        "--passphrase-stdin",
    ];
    let passphrase = format!("{master}\n");
    let mut store_args = vec!["generate", "boundary-secret", "--length", "257"];
    store_args.extend_from_slice(&route);
    let stored = run_cli_bounded(&store_args, Some(&passphrase), limit);
    assert!(
        stored.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&stored.stdout),
        String::from_utf8_lossy(&stored.stderr)
    );
    assert_output_has_no_canaries(&stored, &[master, recovery]);

    let mut show_args = vec!["credential", "show", "boundary-secret"];
    show_args.extend_from_slice(&route);
    let shown = run_cli_bounded(&show_args, Some(&passphrase), limit);
    assert!(
        shown.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&shown.stdout),
        String::from_utf8_lossy(&shown.stderr)
    );
    assert_output_has_no_canaries(&shown, &[master, recovery]);
    let shown_text = String::from_utf8_lossy(&shown.stdout);
    assert!(
        shown_text.contains("[REDACTED]") || shown_text.contains("redacted"),
        "stored generated value must stay masked: {shown_text}"
    );
}

#[test]
fn clap_parse_error_with_json_intent_uses_machine_envelope() {
    let _serial = blackbox_serial();
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["init", "--json", "--definitely-bad"])
        .output()
        .expect("run trvaru with invalid argument");
    assert_eq!(output.status.code(), Some(2));
    assert_stderr_empty(&output);
    let envelope = error_envelope(&output);
    assert_eq!(
        envelope
            .pointer("/error/code")
            .and_then(serde_json::Value::as_str),
        Some("USAGE_ERROR")
    );
    assert_eq!(
        envelope
            .pointer("/error/exitCode")
            .and_then(serde_json::Value::as_u64),
        Some(2)
    );
}

#[test]
fn noninteractive_cli_initialization_never_persists_or_echoes_secret_canaries() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let master = "blackbox-master-passphrase-canary-001";
    let recovery = "blackbox-recovery-passphrase-canary-001";
    let input = framed_input(master, recovery);

    let child = InitChild::spawn(&artifact_dir, &config_dir, "default", input.as_bytes());
    let output = child.wait_with_output();
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout.clone()).expect("stdout utf8");
    assert_eq!(stdout.lines().count(), 1);
    assert!(stdout.contains("\"status\":\"completed\""));
    assert_stderr_empty(&output);
    assert_output_has_no_canaries(&output, &[master, recovery]);

    let mut leaks = Vec::new();
    scan_files(dir.path(), &[master, recovery], &mut leaks);
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");
    assert!(artifact_dir.join("trvaru.vault").is_file());
    assert!(artifact_dir.join("trvaru.key").is_file());
    assert!(artifact_dir.join("trvaru.recovery").is_file());
    assert!(config_dir.join("profiles.json").is_file());
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered end-to-end recovery evidence keeps setup, reset, verification, and canary scans explicit.
fn public_auth_verify_and_recovery_reset_round_trip_without_secret_echo() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let master = "blackbox-master-passphrase-canary-002";
    let recovery = "blackbox-recovery-passphrase-canary-002";
    let replacement = "new-master-passphrase-canary-002";
    let init = InitChild::spawn(
        &artifact_dir,
        &config_dir,
        "default",
        framed_input(master, recovery).as_bytes(),
    );
    let init_output = init.wait_with_output();
    assert!(
        init_output.status.success(),
        "init stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&init_output.stdout),
        String::from_utf8_lossy(&init_output.stderr)
    );

    let mut verify = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "auth",
            "verify",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            config_dir.to_str().expect("utf8 config path"),
            "--profile",
            "default",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn auth verify");
    verify
        .stdin
        .as_ref()
        .expect("verify stdin")
        .write_all(format!("{master}\n").as_bytes())
        .expect("write verify frame");
    drop(verify.stdin.take());
    let verify_output = verify.wait_with_output().expect("wait for auth verify");
    assert!(
        verify_output.status.success(),
        "verify stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&verify_output.stdout),
        String::from_utf8_lossy(&verify_output.stderr)
    );
    assert_output_has_no_canaries(&verify_output, &[master, recovery]);

    let recovery_file = artifact_dir.join("trvaru.recovery");
    let mut reset = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "auth",
            "recover",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            config_dir.to_str().expect("utf8 config path"),
            "--profile",
            "default",
            "--recovery-file",
            recovery_file.to_str().expect("utf8 recovery path"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn auth recover");
    reset
        .stdin
        .as_ref()
        .expect("recover stdin")
        .write_all(format!("{recovery}\n{replacement}\n{replacement}\n").as_bytes())
        .expect("write recovery frames");
    drop(reset.stdin.take());
    let reset_output = reset.wait_with_output().expect("wait for auth recover");
    assert!(
        reset_output.status.success(),
        "recover stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&reset_output.stdout),
        String::from_utf8_lossy(&reset_output.stderr)
    );
    let reset_stdout = String::from_utf8(reset_output.stdout.clone()).expect("recover stdout utf8");
    assert!(reset_stdout.contains("recovery-owner-key-rotation-not-database-root-rotation"));
    assert_output_has_no_canaries(&reset_output, &[master, recovery, replacement]);

    let mut verify_new = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "auth",
            "verify",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            config_dir.to_str().expect("utf8 config path"),
            "--profile",
            "default",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn post-reset auth verify");
    verify_new
        .stdin
        .as_ref()
        .expect("post-reset stdin")
        .write_all(format!("{replacement}\n").as_bytes())
        .expect("write post-reset frame");
    drop(verify_new.stdin.take());
    let verify_new_output = verify_new
        .wait_with_output()
        .expect("wait for post-reset verify");
    assert!(
        verify_new_output.status.success(),
        "post-reset verify stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&verify_new_output.stdout),
        String::from_utf8_lossy(&verify_new_output.stderr)
    );
    assert_output_has_no_canaries(&verify_new_output, &[master, recovery, replacement]);

    let mut leaks = Vec::new();
    scan_files(dir.path(), &[master, recovery, replacement], &mut leaks);
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");
}

#[test]
fn hidden_frames_destroy_documents_exact_database_confirmations() {
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["frames", "destroy"])
        .output()
        .expect("run trvaru frames destroy");
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("frames stdout utf8");
    assert!(stdout.contains("DESTROY <databaseId>"));
    assert!(stdout.contains("DELETE REVISION <revision>"));
    assert!(!stdout.contains("<vaultId>"));
}

#[test]
fn malformed_secret_frames_are_machine_errors_without_echoing_input() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let invalid_utf8 = vec![0xff, b'\n', b'\n', b'\n', b'\n'];
    let cases = [
        (
            "wrong-count",
            b"wrong-count-canary\n".to_vec(),
            b"wrong-count-canary".to_vec(),
        ),
        ("invalid-utf8", invalid_utf8, vec![0xff]),
        (
            "embedded-cr",
            b"embedded-cr-canary\rtext\n\n\n\n".to_vec(),
            b"embedded-cr-canary".to_vec(),
        ),
    ];

    for (name, input, canary) in cases {
        let artifact_dir = dir.path().join(name).join("artifacts");
        let config_dir = dir.path().join(name).join("config");
        std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
        let child = InitChild::spawn(&artifact_dir, &config_dir, "default", &input);
        let output = child.wait_with_output();
        assert_eq!(
            output.status.code(),
            Some(2),
            "{name} must be a usage error"
        );
        assert_stderr_empty(&output);
        let envelope = error_envelope(&output);
        assert_eq!(
            envelope
                .pointer("/error/code")
                .and_then(serde_json::Value::as_str),
            Some("USAGE_ERROR")
        );
        assert_eq!(
            envelope
                .pointer("/error/exitCode")
                .and_then(serde_json::Value::as_u64),
            Some(2)
        );
        assert!(
            !output
                .stdout
                .windows(canary.len())
                .any(|window| window == canary.as_slice()),
            "{name} stdout echoed malformed frame content"
        );
        assert!(
            !output
                .stderr
                .windows(canary.len())
                .any(|window| window == canary.as_slice()),
            "{name} stderr echoed malformed frame content"
        );
        assert!(!artifact_dir.join("trvaru.vault").exists());
        assert!(!artifact_dir.join("trvaru.key").exists());
        assert!(!artifact_dir.join("trvaru.recovery").exists());
        assert!(!config_dir.join("profiles.json").exists());
    }
}

#[test]
fn initialization_validation_error_is_machine_safe_and_does_not_echo_secrets() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let master = "blackbox-master-passphrase-16-plus";
    let mismatch = "blackbox-master-mismatch-16-plus";
    let recovery = "blackbox-recovery-passphrase-16-plus";
    let input = format!("{master}\n{mismatch}\n{recovery}\n{recovery}\n");

    let child = InitChild::spawn(&artifact_dir, &config_dir, "default", input.as_bytes());
    let output = child.wait_with_output();
    assert_eq!(output.status.code(), Some(2));
    assert_stderr_empty(&output);
    let envelope = error_envelope(&output);
    assert_eq!(
        envelope
            .pointer("/error/code")
            .and_then(serde_json::Value::as_str),
        Some("USAGE_ERROR")
    );
    assert!(
        envelope
            .pointer("/error/message")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|message| message.contains("confirmation")),
        "validation message should identify the non-secret failure class"
    );
    assert_output_has_no_canaries(&output, &[master, mismatch, recovery]);
    assert!(!artifact_dir.join("trvaru.vault").exists());
    assert!(!artifact_dir.join("trvaru.key").exists());
    assert!(!artifact_dir.join("trvaru.recovery").exists());
    assert!(!config_dir.join("profiles.json").exists());
}

#[test]
fn equal_master_and_recovery_passphrases_fail_before_artifact_creation_without_echo() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let shared = "blackbox-shared-passphrase-canary-16-plus";
    let input = framed_input(shared, shared);

    let child = InitChild::spawn(&artifact_dir, &config_dir, "default", input.as_bytes());
    let output = child.wait_with_output();
    assert_eq!(output.status.code(), Some(2));
    assert_stderr_empty(&output);
    let envelope = error_envelope(&output);
    assert_eq!(
        envelope
            .pointer("/error/code")
            .and_then(serde_json::Value::as_str),
        Some("USAGE_ERROR")
    );
    assert!(
        envelope
            .pointer("/error/message")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|message| message.contains("must differ")),
        "validation message should identify independent-passphrase failure"
    );
    assert_output_has_no_canaries(&output, &[shared]);
    assert!(!artifact_dir.join("trvaru.vault").exists());
    assert!(!artifact_dir.join("trvaru.key").exists());
    assert!(!artifact_dir.join("trvaru.recovery").exists());
    assert!(!config_dir.join("profiles.json").exists());
}

#[test]
fn concurrent_cli_initializations_allow_exactly_one_completion_and_duplicate_fails_closed() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let shared_config = dir.path().join("shared-config");
    let first_artifacts = dir.path().join("first-artifacts");
    let second_artifacts = dir.path().join("second-artifacts");
    std::fs::create_dir_all(&first_artifacts).expect("create first artifact directory");
    std::fs::create_dir_all(&second_artifacts).expect("create second artifact directory");
    let first_master = "blackbox-first-master-passphrase-16";
    let first_recovery = "blackbox-first-recovery-passphrase-16";
    let second_master = "blackbox-second-master-passphrase-16";
    let second_recovery = "blackbox-second-recovery-passphrase-16";
    let first_input = framed_input(first_master, first_recovery);
    let second_input = framed_input(second_master, second_recovery);

    let first = InitChild::spawn(
        &first_artifacts,
        &shared_config,
        "first",
        first_input.as_bytes(),
    );
    let second = InitChild::spawn(
        &second_artifacts,
        &shared_config,
        "second",
        second_input.as_bytes(),
    );
    let first_output = first.wait_with_output();
    let second_output = second.wait_with_output();
    let first_success = first_output.status.success();
    let second_success = second_output.status.success();
    assert!(
        first_success ^ second_success,
        "exactly one initialization must complete\nfirst stdout:\n{}\nfirst stderr:\n{}\nsecond stdout:\n{}\nsecond stderr:\n{}",
        String::from_utf8_lossy(&first_output.stdout),
        String::from_utf8_lossy(&first_output.stderr),
        String::from_utf8_lossy(&second_output.stdout),
        String::from_utf8_lossy(&second_output.stderr)
    );
    let failure = if first_success {
        &second_output
    } else {
        &first_output
    };
    assert_eq!(failure.status.code(), Some(14));
    assert_stderr_empty(failure);
    let envelope = error_envelope(failure);
    assert_eq!(
        envelope
            .pointer("/error/code")
            .and_then(serde_json::Value::as_str),
        Some("INVALID_CONFIGURATION")
    );

    let canaries = [first_master, first_recovery, second_master, second_recovery];
    assert_output_has_no_canaries(&first_output, &canaries);
    assert_output_has_no_canaries(&second_output, &canaries);
    let mut leaks = Vec::new();
    scan_files(dir.path(), &canaries, &mut leaks);
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");

    let completed_datafiles = [&first_artifacts, &second_artifacts]
        .iter()
        .filter(|artifact_dir| artifact_dir.join("trvaru.vault").is_file())
        .count();
    assert_eq!(completed_datafiles, 1);
    assert!(shared_config.join("profiles.json").is_file());

    // A later duplicate invocation reaches the existing-installation gate
    // before frame parsing; therefore even empty stdin produces the typed
    // configuration failure rather than a frame-count usage error.
    let duplicate_artifacts = dir.path().join("duplicate-artifacts");
    let duplicate = InitChild::spawn(&duplicate_artifacts, &shared_config, "duplicate", b"");
    let duplicate_output = duplicate.wait_with_output();
    assert_eq!(duplicate_output.status.code(), Some(14));
    assert_stderr_empty(&duplicate_output);
    let duplicate_envelope = error_envelope(&duplicate_output);
    assert_eq!(
        duplicate_envelope
            .pointer("/error/code")
            .and_then(serde_json::Value::as_str),
        Some("INVALID_CONFIGURATION")
    );
    assert!(
        duplicate_envelope
            .pointer("/error/message")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|message| message.contains("already initialized"))
    );
}

#[cfg(unix)]
fn wait_for_path(path: &Path, timeout: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        if path.exists() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    path.exists()
}

#[cfg(unix)]
#[test]
fn sigint_during_noninteractive_initialization_uses_graceful_cancellation_checkpoint() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let master = "blackbox-cancel-master-passphrase-16";
    let recovery = "blackbox-cancel-recovery-passphrase-16";
    let input = framed_input(master, recovery);
    let child = InitChild::spawn(&artifact_dir, &config_dir, "default", input.as_bytes());

    let initialization_started = wait_for_path(&config_dir, std::time::Duration::from_secs(3));
    if !initialization_started {
        let output = child.wait_with_output();
        panic!(
            "initialization did not reach protected-storage preparation\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let raw_pid = i32::try_from(child.id()).expect("child pid fits in pid_t");
    let pid = rustix::process::Pid::from_raw(raw_pid).expect("child pid is positive");
    let signal_result = rustix::process::kill_process(pid, rustix::process::Signal::INT);
    let output = child.wait_with_output();
    assert!(signal_result.is_ok(), "failed to signal child process");

    assert_eq!(
        output.status.code(),
        Some(17),
        "SIGINT must produce a graceful typed cancellation rather than signal death\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_stderr_empty(&output);
    let envelope = error_envelope(&output);
    assert_eq!(
        envelope
            .pointer("/error/code")
            .and_then(serde_json::Value::as_str),
        Some("CONFIRMATION_REQUIRED")
    );
    assert!(
        envelope
            .pointer("/error/message")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|message| message.contains("cancelled"))
    );
    assert_output_has_no_canaries(&output, &[master, recovery]);

    assert!(!artifact_dir.join("trvaru.vault").exists());
    assert!(!artifact_dir.join("trvaru.vault.lock").exists());
    assert!(!artifact_dir.join("trvaru.key").exists());
    assert!(!artifact_dir.join("trvaru.recovery").exists());
    assert!(!config_dir.join("profiles.json").exists());
    assert!(
        !config_dir
            .join("profiles.json.initialization.lock")
            .exists()
    );

    let mut leaks = Vec::new();
    scan_files(dir.path(), &[master, recovery], &mut leaks);
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");
}

#[cfg(unix)]
#[test]
fn sigkill_leaves_stale_initialization_lock_and_retry_reconciles_dead_owner() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let first_master = "blackbox-kill-master-passphrase-16";
    let first_recovery = "blackbox-kill-recovery-passphrase-16";
    let input = framed_input(first_master, first_recovery);
    let child = InitChild::spawn(&artifact_dir, &config_dir, "default", input.as_bytes());
    let initialization_lock = config_dir.join("profiles.json.initialization.lock");

    let lock_created = wait_for_path(&initialization_lock, std::time::Duration::from_secs(3));
    if !lock_created {
        let output = child.wait_with_output();
        panic!(
            "initialization did not acquire the cross-process lock\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let raw_pid = i32::try_from(child.id()).expect("child pid fits in pid_t");
    let pid = rustix::process::Pid::from_raw(raw_pid).expect("child pid is positive");
    rustix::process::kill_process(pid, rustix::process::Signal::KILL)
        .expect("SIGKILL child process");
    let output = child.wait_with_output();
    assert_eq!(
        output.status.code(),
        None,
        "SIGKILL must terminate by signal"
    );
    assert!(
        initialization_lock.is_file(),
        "SIGKILL must leave the stale lock"
    );

    assert!(!artifact_dir.join("trvaru.vault").exists());
    assert!(!artifact_dir.join("trvaru.key").exists());
    assert!(!artifact_dir.join("trvaru.recovery").exists());
    assert!(!config_dir.join("profiles.json").exists());

    let second_master = "blackbox-retry-master-passphrase-16";
    let second_recovery = "blackbox-retry-recovery-passphrase-16";
    let retry_input = framed_input(second_master, second_recovery);
    let retry = InitChild::spawn(
        &artifact_dir,
        &config_dir,
        "default",
        retry_input.as_bytes(),
    );
    let retry_output = retry.wait_with_output();
    assert!(
        retry_output.status.success(),
        "dead-owner stale lock must be reconciled and initialization must complete\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&retry_output.stdout),
        String::from_utf8_lossy(&retry_output.stderr)
    );
    assert_stderr_empty(&retry_output);
    assert!(!initialization_lock.exists());
    assert!(artifact_dir.join("trvaru.vault").is_file());
    assert!(artifact_dir.join("trvaru.key").is_file());
    assert!(artifact_dir.join("trvaru.recovery").is_file());
    assert!(config_dir.join("profiles.json").is_file());

    let canaries = [first_master, first_recovery, second_master, second_recovery];
    assert_output_has_no_canaries(&output, &canaries);
    assert_output_has_no_canaries(&retry_output, &canaries);
    let mut leaks = Vec::new();
    scan_files(dir.path(), &canaries, &mut leaks);
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");
}

/// Interrupting a running managed child (`Ctrl+C`/SIGTERM to the isolated
/// terminal process group) must forward the interruption to the child,
/// persist a terminal `cancelled` record with a completion timestamp, and
/// remove the execution from `usage list --active` while preserving its
/// history. Before the fix the child ran to completion and the record stayed
/// `running` forever.
///
/// Unix-only signal evidence: the child script signals its start, sleeps
/// well past the interruption, and signals its finish; the finish marker
/// must never appear because Trvaru interrupted the child group.
#[cfg(unix)]
#[test]
fn sigint_and_sigterm_stop_the_managed_child_and_persist_cancelled() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let master = "blackbox-cancel-run-master-passphrase-16";
    let recovery = "blackbox-cancel-run-recovery-passphrase-16";
    let init = InitChild::spawn(
        &artifact_dir,
        &config_dir,
        "default",
        framed_input(master, recovery).as_bytes(),
    );
    let init_output = init.wait_with_output();
    assert!(init_output.status.success());

    // Confirmed executions require an explicit working directory.
    let work_dir = dir.path().join("work");
    std::fs::create_dir_all(&work_dir).expect("create child working directory");
    let working = work_dir
        .to_str()
        .expect("utf8 working directory")
        .to_owned();
    let project = run_protected(&config_dir, master, &[], &["project", "create", "Demo"]);
    assert!(project.status.success());
    let environment = run_protected(&config_dir, master, &[], &["env", "create", "Demo", "dev"]);
    assert!(environment.status.success());

    let started_file = work_dir.join("child-started");
    let finished_file = work_dir.join("child-finished");
    let script = format!(
        ": > '{}'; sleep 6; : > '{}'",
        started_file.display(),
        finished_file.display()
    );

    // Run 1: SIGINT to Trvaru's own pid (its process group excludes the
    // child, which lives in a dedicated group — exactly the reported bug).
    cancel_run(
        &config_dir,
        &working,
        &script,
        &started_file,
        master,
        rustix::process::Signal::INT,
        "SIGINT",
        130,
    );
    // Run 2: SIGTERM parity on the same child programme.
    let _ = std::fs::remove_file(&started_file);
    cancel_run(
        &config_dir,
        &working,
        &script,
        &started_file,
        master,
        rustix::process::Signal::TERM,
        "SIGTERM",
        143,
    );

    // Give a wrongly-surviving child its full sleep to reach the finish
    // marker (started at ~1s, sleep 6s): after cancellation returns, waiting
    // past the remaining sleep proves the child was actually stopped.
    std::thread::sleep(std::time::Duration::from_secs(7));
    assert!(
        !finished_file.exists(),
        "managed child reached its finish marker after operator interruption"
    );

    // History is preserved and terminal: both executions are listed, neither
    // is Active, and both carry a completion timestamp.
    let executions = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions"],
    ));
    assert_eq!(executions["total"].as_u64(), Some(2));
    let items = executions["items"].as_array().expect("execution items");
    for item in items {
        assert_eq!(item["status"].as_str(), Some("cancelled"));
        assert!(
            item["completedAt"]
                .as_str()
                .is_some_and(|value| !value.is_empty()),
            "cancelled record must carry a completion timestamp: {item}"
        );
        assert_eq!(
            item["failureClassification"].as_str(),
            Some("operator-interrupted")
        );
    }
    let active = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--active"],
    ));
    assert_eq!(active["total"].as_u64(), Some(0));

    let mut leaks = Vec::new();
    scan_files(dir.path(), &[master, recovery], &mut leaks);
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");
}

/// Starts one confirmed run of the marker child programme, waits for its
/// start marker, delivers `signal` to the Trvaru pid, and asserts the
/// interrupted CLI exits `expected_exit` (130 for SIGINT, 143 for SIGTERM)
/// with a `cancelled` result recording the received signal.
#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
fn cancel_run(
    config_dir: &Path,
    working: &str,
    script: &str,
    started_file: &Path,
    master: &str,
    signal: rustix::process::Signal,
    label: &str,
    expected_exit: i32,
) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "run",
            "--project",
            "Demo",
            "--environment",
            "dev",
            "--confirm",
            "--working-directory",
            working,
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            config_dir.to_str().expect("utf8 config path"),
            "--",
            "/bin/sh",
            "-c",
            script,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn cancellable run");
    child
        .stdin
        .as_mut()
        .expect("run stdin")
        .write_all(format!("{master}\n").as_bytes())
        .expect("write passphrase frame");
    // The frame reader consumes stdin to end of input before the run can
    // proceed, so the write side must be closed or the CLI blocks forever
    // in unlock and the child is never started.
    drop(child.stdin.take());
    // Generous start budget: the signal is only sent after the start
    // marker is observed, so a longer wait cannot weaken the test; it
    // only tolerates vault-unlock KDF work starved by CI load.
    if !wait_for_path(started_file, std::time::Duration::from_secs(60)) {
        let _ = child.kill();
        let output = child.wait_with_output().expect("wait for run");
        panic!(
            "{label}: managed child never signalled its start\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let raw_pid = i32::try_from(child.id()).expect("child pid fits in pid_t");
    let pid = rustix::process::Pid::from_raw(raw_pid).expect("child pid is positive");
    rustix::process::kill_process(pid, signal).expect("signal trvaru run");
    let output = child.wait_with_output().expect("wait for cancelled run");
    assert_eq!(
        output.status.code(),
        Some(expected_exit),
        "{label}: interrupted CLI must exit {expected_exit}, not die by signal or run through\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let json = json_value(&output);
    assert_eq!(
        json["cancelled"].as_bool(),
        Some(true),
        "{label}: result must report cancelled: {json}"
    );
    assert_eq!(
        json["interruptingSignal"].as_i64(),
        Some(i64::from(signal.as_raw())),
        "{label}: result must record the received signal: {json}"
    );
    assert_eq!(
        json["status"].as_str(),
        Some("cancelled"),
        "{label}: result status must be cancelled: {json}"
    );
}

/// Returns the isolated per-user config root for this black-box test thread.
fn blackbox_home_root() -> PathBuf {
    BLACKBOX_HOME.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let sequence = NEXT_BLACKBOX_HOME.fetch_add(1, Ordering::SeqCst);
            // Nextest executes each test in a separate process, where the
            // in-process serial mutex cannot serialize machine-local workspace
            // state. Give every test thread/process its own per-user config
            // root instead of sharing the developer or runner home directory.
            // Commands in one test body stay on the same thread and therefore
            // still share one registry as intended. Process identifiers can be
            // reused across separate local/CI runs, so first use removes only
            // this exact stale artifact directory; the thread-local guard then
            // removes the fresh tree when the test thread exits.
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join("trvaru-test-tmp")
                .join(format!(
                    "cli-blackbox-home-{}-{sequence}",
                    std::process::id()
                ));
            if root.exists() {
                std::fs::remove_dir_all(&root).expect("remove stale black-box home");
            }
            *slot = Some(BlackboxHome { path: root });
        }
        slot.as_ref().expect("black-box home assigned").path.clone()
    })
}

/// Runs one trvaru invocation with the given protected stdin frames and
/// captures output. Frames are newline-delimited; the passphrase frame always
/// comes first for credential-engine commands.
fn run_with_frames(args: &[&str], frames: &[u8]) -> Output {
    let home_root = blackbox_home_root();
    let xdg_config = home_root.join("xdg-config");
    let home = home_root.join("home");
    let appdata = home_root.join("appdata");
    for directory in [&xdg_config, &home, &appdata] {
        std::fs::create_dir_all(directory).expect("create isolated black-box home");
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_trvaru"));
    command
        .args(args)
        .env("XDG_CONFIG_HOME", &xdg_config)
        .env("HOME", &home)
        .env("APPDATA", &appdata)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("spawn trvaru");
    child
        .stdin
        .as_mut()
        .expect("piped child stdin")
        .write_all(frames)
        .expect("write protected stdin frames");
    drop(child.stdin.take());
    child.wait_with_output().expect("wait for trvaru")
}

const ADAPTER_MASTER: &str = "blackbox-adapter-master-passphrase-16";
const ADAPTER_RECOVERY: &str = "blackbox-adapter-recovery-passphrase-16";

/// Initializes a synthetic vault and returns the config directory path used
/// for profile routing in subsequent commands.
fn init_adapter_vault(dir: &TestDir) -> PathBuf {
    let artifact_dir = dir.path().join("artifacts");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact dir");
    let config_dir = dir.path().join("config");
    let input = framed_input(ADAPTER_MASTER, ADAPTER_RECOVERY);
    let output = InitChild::spawn(&artifact_dir, &config_dir, "default", input.as_bytes())
        .wait_with_output();
    assert!(
        output.status.success(),
        "vault initialization must succeed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    config_dir
}

fn config_arg(config_dir: &Path) -> String {
    config_dir.to_str().expect("utf8 config path").to_owned()
}

fn run_with_owned_frames(args: &[String], frames: &[u8]) -> Output {
    let borrowed = args.iter().map(String::as_str).collect::<Vec<_>>();
    run_with_frames(&borrowed, frames)
}

fn frames_for(passphrase: &str, command_frames: &[&str]) -> Vec<u8> {
    let mut frames = format!("{passphrase}\n");
    for frame in command_frames {
        frames.push_str(frame);
        frames.push('\n');
    }
    frames.into_bytes()
}

#[test]
#[allow(clippy::too_many_lines)] // Destruction evidence requires ordered setup, refusal, execution, and artifact assertions.
fn hidden_destroy_removes_file_backed_database_and_only_validated_artifacts() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let config_dir = init_adapter_vault(&dir);
    let artifact_dir = dir.path().join("artifacts");
    let original_recovery = artifact_dir.join("trvaru.recovery");
    let custom_recovery = artifact_dir.join("custom-recovery-copy");
    std::fs::rename(&original_recovery, &custom_recovery).expect("rename recovery artifact");
    std::fs::rename(
        artifact_dir.join("trvaru.recovery.database-anchor"),
        artifact_dir.join("custom-recovery-copy.database-anchor"),
    )
    .expect("rename recovery anchor artifact");

    let config = config_arg(&config_dir);
    let verify = run_with_frames(
        &[
            "auth",
            "verify",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--profile",
            "default",
        ],
        format!("{ADAPTER_MASTER}\n").as_bytes(),
    );
    assert!(
        verify.status.success(),
        "verify stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&verify.stdout),
        String::from_utf8_lossy(&verify.stderr)
    );
    let verify_json: serde_json::Value =
        serde_json::from_slice(&verify.stdout).expect("verify JSON output");
    let database_id = verify_json["databaseId"]
        .as_str()
        .expect("database id in verify output")
        .to_owned();
    let revision = verify_json["databaseRevision"]
        .as_u64()
        .expect("database revision in verify output");
    let database_confirmation = format!("DESTROY {database_id}");
    let revision_confirmation = format!("DELETE REVISION {revision}");

    let destroy_args = |extra_artifact: Option<&str>| {
        let mut args = vec![
            "destroy".to_owned(),
            "--json".to_owned(),
            "--passphrase-stdin".to_owned(),
            "--confirmation-stdin".to_owned(),
            "--config-dir".to_owned(),
            config.clone(),
            "--profile".to_owned(),
            "default".to_owned(),
        ];
        if let Some(artifact) = extra_artifact {
            args.push("--artifact".to_owned());
            args.push(artifact.to_owned());
        }
        args
    };
    let correct_frames = frames_for(
        ADAPTER_MASTER,
        &[&database_confirmation, &revision_confirmation],
    );

    // A custom recovery kit in an undiscoverable location is a hard precondition:
    // the command must not delete the database while complete artifact scope is unknown.
    let missing_artifact = run_with_owned_frames(&destroy_args(None), &correct_frames);
    assert!(
        !missing_artifact.status.success(),
        "destruction without the custom recovery artifact must fail"
    );
    assert!(artifact_dir.join("trvaru.vault").is_file());
    assert!(artifact_dir.join("trvaru.key").is_file());
    assert!(custom_recovery.is_file());

    let custom_recovery_text = custom_recovery
        .to_str()
        .expect("utf8 recovery path")
        .to_owned();
    let arbitrary = artifact_dir.join("not-a-trvaru-artifact");
    std::fs::write(&arbitrary, b"synthetic user content that must survive\n")
        .expect("write arbitrary protected file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&arbitrary, std::fs::Permissions::from_mode(0o600))
            .expect("chmod arbitrary artifact");
    }
    let arbitrary_text = arbitrary.to_str().expect("utf8 arbitrary path").to_owned();
    let mut foreign_scope_args = destroy_args(Some(&custom_recovery_text));
    foreign_scope_args.push("--artifact".to_owned());
    foreign_scope_args.push(arbitrary_text);
    let foreign_scope = run_with_owned_frames(&foreign_scope_args, &correct_frames);
    assert!(
        !foreign_scope.status.success(),
        "an arbitrary artifact must reject the entire destruction scope"
    );
    assert!(arbitrary.is_file());
    assert!(artifact_dir.join("trvaru.vault").is_file());
    assert!(custom_recovery.is_file());

    let wrong_confirmation = frames_for(
        ADAPTER_MASTER,
        &["DESTROY wrong-database", &revision_confirmation],
    );
    let refused = run_with_owned_frames(
        &destroy_args(Some(&custom_recovery_text)),
        &wrong_confirmation,
    );
    assert!(
        !refused.status.success(),
        "wrong exact destruction confirmation must fail"
    );
    assert!(artifact_dir.join("trvaru.vault").is_file());
    assert!(artifact_dir.join("trvaru.key").is_file());
    assert!(custom_recovery.is_file());

    let destroyed =
        run_with_owned_frames(&destroy_args(Some(&custom_recovery_text)), &correct_frames);
    assert!(
        destroyed.status.success(),
        "destroy stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&destroyed.stdout),
        String::from_utf8_lossy(&destroyed.stderr)
    );
    let receipt: serde_json::Value =
        serde_json::from_slice(&destroyed.stdout).expect("destroy JSON receipt");
    assert_eq!(receipt["complete"].as_bool(), Some(true));
    assert_eq!(receipt["databaseId"].as_str(), Some(database_id.as_str()));
    assert_eq!(receipt["databaseRevision"].as_u64(), Some(revision));
    assert_eq!(receipt["profileRemoved"].as_bool(), Some(true));
    assert_eq!(receipt["registryRemoved"].as_bool(), Some(true));

    for path in [
        artifact_dir.join("trvaru.vault"),
        artifact_dir.join("trvaru.key"),
        artifact_dir.join("trvaru.key.database-anchor"),
        custom_recovery.clone(),
        artifact_dir.join("custom-recovery-copy.database-anchor"),
        config_dir.join("profiles.json"),
    ] {
        assert!(!path.exists(), "{} must be destroyed", path.display());
    }
    assert!(!config_dir.exists());
    assert_output_has_no_canaries(&destroyed, &[ADAPTER_MASTER, ADAPTER_RECOVERY]);
    let mut leaks = Vec::new();
    scan_files(dir.path(), &[ADAPTER_MASTER, ADAPTER_RECOVERY], &mut leaks);
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");
}

#[test]
fn hidden_destroy_discovers_default_recovery_artifact() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let config_dir = init_adapter_vault(&dir);
    let artifact_dir = dir.path().join("artifacts");
    let config = config_arg(&config_dir);
    let verify = run_with_frames(
        &[
            "auth",
            "verify",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--profile",
            "default",
        ],
        format!("{ADAPTER_MASTER}\n").as_bytes(),
    );
    assert!(verify.status.success());
    let verify_json: serde_json::Value =
        serde_json::from_slice(&verify.stdout).expect("verify JSON output");
    let database_id = verify_json["databaseId"].as_str().expect("database id");
    let revision = verify_json["databaseRevision"]
        .as_u64()
        .expect("database revision");
    let database_confirmation = format!("DESTROY {database_id}");
    let revision_confirmation = format!("DELETE REVISION {revision}");
    let output = run_with_frames(
        &[
            "destroy",
            "--json",
            "--passphrase-stdin",
            "--confirmation-stdin",
            "--config-dir",
            &config,
            "--profile",
            "default",
        ],
        &frames_for(
            ADAPTER_MASTER,
            &[&database_confirmation, &revision_confirmation],
        ),
    );
    assert!(
        output.status.success(),
        "destroy stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let receipt: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("destroy JSON receipt");
    assert_eq!(receipt["complete"].as_bool(), Some(true));
    assert!(!artifact_dir.join("trvaru.vault").exists());
    assert!(!artifact_dir.join("trvaru.key").exists());
    assert!(!artifact_dir.join("trvaru.recovery").exists());
    assert!(
        !artifact_dir
            .join("trvaru.recovery.database-anchor")
            .exists()
    );
    assert!(!config_dir.join("profiles.json").exists());
}

#[test]
#[allow(clippy::too_many_lines)] // End-to-end black-box regression requires ordered setup, invocation, and secret-scan assertions.
fn credential_adapters_map_inputs_without_clap_panics() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let config_dir = init_adapter_vault(&dir);
    let config = config_arg(&config_dir);
    let pass = ADAPTER_MASTER;

    // Legacy flat `add` route: the unlock adapter must not panic when
    // value-shaped routing overrides exist in the clap definition.
    let add = run_with_frames(
        &[
            "add",
            "flatcred",
            "--passphrase-stdin",
            "--value-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &["synthetic-secret-value"]),
    );
    assert!(
        add.status.success(),
        "legacy add must succeed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&add.stdout),
        String::from_utf8_lossy(&add.stderr)
    );
    let add_stderr = String::from_utf8_lossy(&add.stderr);
    assert!(
        !add_stderr.contains("panicked"),
        "legacy add must not panic: {add_stderr}"
    );
    // Legacy flat `ls` route lists the credential.
    let list = run_with_frames(
        &["ls", "--passphrase-stdin", "--config-dir", &config],
        &frames_for(pass, &[]),
    );
    assert!(
        list.status.success(),
        "legacy ls must succeed\nstderr:\n{}",
        String::from_utf8_lossy(&list.stderr)
    );
    assert!(String::from_utf8_lossy(&list.stdout).contains("flatcred"));

    // `credential field edit --values-stdin` regression: the boolean flag
    // must not be read as a string value (clap downcast panic).
    let edit = run_with_frames(
        &[
            "credential",
            "field",
            "edit",
            "flatcred",
            "value",
            "--values-stdin",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &["{\"value\":\"updated-synthetic-value\"}"]),
    );
    assert!(
        edit.status.success(),
        "field edit with --values-stdin must succeed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&edit.stdout),
        String::from_utf8_lossy(&edit.stderr)
    );
    assert!(!String::from_utf8_lossy(&edit.stderr).contains("panicked"));

    // Mixed secret-input/clear actions fail closed with a usage error before
    // any frame is consumed.
    let mixed = run_with_frames(
        &[
            "credential",
            "field",
            "edit",
            "flatcred",
            "value",
            "--values-stdin",
            "--clear",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        &frames_for(pass, &[]),
    );
    assert_eq!(
        mixed.status.code(),
        Some(2),
        "mixed input actions must be a usage error\nstderr:\n{}",
        String::from_utf8_lossy(&mixed.stderr)
    );
    let mixed_create = run_with_frames(
        &[
            "add",
            "mixedcred",
            "--value-stdin",
            "--values-stdin",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        &frames_for(pass, &[]),
    );
    assert_eq!(
        mixed_create.status.code(),
        Some(2),
        "mixed create input channels must be a usage error\nstderr:\n{}",
        String::from_utf8_lossy(&mixed_create.stderr)
    );

    let canaries = [pass, ADAPTER_RECOVERY, "synthetic-secret-value"];
    for output in [&add, &list, &edit] {
        assert_output_has_no_canaries(output, &canaries);
    }
}

#[test]
#[allow(clippy::too_many_lines)] // End-to-end black-box regression requires ordered setup, invocation, and secret-scan assertions.
fn credential_adapter_flags_are_wired_to_the_service() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let config_dir = init_adapter_vault(&dir);
    let config = config_arg(&config_dir);
    let pass = ADAPTER_MASTER;

    let add = run_with_frames(
        &[
            "add",
            "flatcred",
            "--passphrase-stdin",
            "--value-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &["synthetic-secret-value"]),
    );
    assert!(
        add.status.success(),
        "legacy add must succeed\nstderr:\n{}",
        String::from_utf8_lossy(&add.stderr)
    );
    let add_json: serde_json::Value =
        serde_json::from_slice(&add.stdout).expect("add emits json receipt");
    let item_id = add_json["id"].as_str().expect("receipt id").to_owned();

    // `credential create --tag` is repeatable.
    let tagged = run_with_frames(
        &[
            "credential",
            "create",
            "--name",
            "taggedcred",
            "--tag",
            "one",
            "--tag",
            "two",
            "--passphrase-stdin",
            "--value-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &["synthetic-tagged-value"]),
    );
    assert!(
        tagged.status.success(),
        "repeatable --tag must be accepted\nstderr:\n{}",
        String::from_utf8_lossy(&tagged.stderr)
    );

    // `credential show --id` must not require the positional name.
    let show = run_with_frames(
        &[
            "credential",
            "show",
            "--id",
            &item_id,
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        &frames_for(pass, &[]),
    );
    assert!(
        show.status.success(),
        "show --id without a positional name must succeed\nstderr:\n{}",
        String::from_utf8_lossy(&show.stderr)
    );
    assert!(String::from_utf8_lossy(&show.stdout).contains("flatcred"));

    // `credential list --sort created` wires ordering through to the service.
    let filtered = run_with_frames(
        &[
            "credential",
            "list",
            "--sort",
            "created",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &[]),
    );
    assert!(
        filtered.status.success(),
        "sorted list must succeed\nstderr:\n{}",
        String::from_utf8_lossy(&filtered.stderr)
    );
    let filtered_json: serde_json::Value =
        serde_json::from_slice(&filtered.stdout).expect("list emits json");
    assert!(
        filtered_json["total"]
            .as_u64()
            .is_some_and(|total| total >= 1),
        "sorted list must include the created credential"
    );

    // `credential list --sort template` is part of the documented sort
    // contract (docs/contracts/credentials.md) and must reach the service.
    let by_template = run_with_frames(
        &[
            "credential",
            "list",
            "--sort",
            "template",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &[]),
    );
    assert!(
        by_template.status.success(),
        "template-sorted list must succeed\nstderr:\n{}",
        String::from_utf8_lossy(&by_template.stderr)
    );

    // `--clear-description` is declared and wired through the edit adapter.
    let cleared = run_with_frames(
        &[
            "edit",
            "flatcred",
            "--clear-description",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &[]),
    );
    assert!(
        cleared.status.success(),
        "edit --clear-description must succeed\nstderr:\n{}",
        String::from_utf8_lossy(&cleared.stderr)
    );

    // Mutually exclusive description set/clear is a usage error.
    let conflicting = run_with_frames(
        &[
            "edit",
            "flatcred",
            "--description",
            "x",
            "--clear-description",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        &frames_for(pass, &[]),
    );
    assert_eq!(conflicting.status.code(), Some(2));

    let canaries = [pass, ADAPTER_RECOVERY, "synthetic-secret-value"];
    for output in [&add, &tagged, &show] {
        assert_output_has_no_canaries(output, &canaries);
    }
}

#[test]
#[allow(clippy::too_many_lines)] // End-to-end black-box regression requires ordered setup, invocation, and secret-scan assertions.
fn destructive_commands_enforce_explicit_confirmation() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let config_dir = init_adapter_vault(&dir);
    let config = config_arg(&config_dir);
    let pass = ADAPTER_MASTER;

    let create = run_with_frames(
        &[
            "credential",
            "create",
            "--name",
            "doomed",
            "--passphrase-stdin",
            "--value-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &["synthetic-doomed-value"]),
    );
    assert!(
        create.status.success(),
        "create must succeed\nstderr:\n{}",
        String::from_utf8_lossy(&create.stderr)
    );

    // Legacy `item remove` without a confirmation flag fails closed with the
    // confirmation-required exit code before any unlock or resolution.
    let unconfirmed = run_with_frames(
        &[
            "item",
            "remove",
            "doomed",
            "--context",
            "ctx",
            "--service",
            "generic-secret",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        &frames_for(pass, &[]),
    );
    assert_eq!(
        unconfirmed.status.code(),
        Some(17),
        "non-interactive removal without confirmation must exit 17\nstderr:\n{}",
        String::from_utf8_lossy(&unconfirmed.stderr)
    );

    // The legacy `item remove` adapter now accepts the explicit confirmation
    // flag instead of rejecting it at the clap layer.
    let confirmed = run_with_frames(
        &[
            "item",
            "remove",
            "doomed",
            "--context",
            "ctx",
            "--service",
            "generic-secret",
            "--passphrase-stdin",
            "--yes",
            "--config-dir",
            &config,
        ],
        &frames_for(pass, &[]),
    );
    assert!(
        !String::from_utf8_lossy(&confirmed.stderr).contains("unexpected argument"),
        "--yes must be accepted by the item remove adapter\nstderr:\n{}",
        String::from_utf8_lossy(&confirmed.stderr)
    );
    assert_ne!(
        confirmed.status.code(),
        Some(17),
        "explicit --yes must pass the confirmation gate"
    );

    // Legacy `field remove` behaves the same way.
    let field_unconfirmed = run_with_frames(
        &[
            "field",
            "remove",
            "value",
            "--context",
            "ctx",
            "--service",
            "generic-secret",
            "--item",
            "doomed",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        &frames_for(pass, &[]),
    );
    assert_eq!(
        field_unconfirmed.status.code(),
        Some(17),
        "field removal without confirmation must exit 17\nstderr:\n{}",
        String::from_utf8_lossy(&field_unconfirmed.stderr)
    );
    let field_confirmed = run_with_frames(
        &[
            "field",
            "remove",
            "value",
            "--context",
            "ctx",
            "--service",
            "generic-secret",
            "--item",
            "doomed",
            "--passphrase-stdin",
            "--yes",
            "--config-dir",
            &config,
        ],
        &frames_for(pass, &[]),
    );
    assert!(
        !String::from_utf8_lossy(&field_confirmed.stderr).contains("unexpected argument"),
        "--yes must be accepted by the field remove adapter\nstderr:\n{}",
        String::from_utf8_lossy(&field_confirmed.stderr)
    );

    // Full success path through the shared removal logic: the credential
    // remove adapter confirms non-interactively with --yes and removes the
    // credential.
    let removed = run_with_frames(
        &[
            "credential",
            "remove",
            "doomed",
            "--yes",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &[]),
    );
    assert!(
        removed.status.success(),
        "confirmed credential removal must succeed\nstderr:\n{}",
        String::from_utf8_lossy(&removed.stderr)
    );
    let after = run_with_frames(
        &["ls", "--passphrase-stdin", "--config-dir", &config],
        &frames_for(pass, &[]),
    );
    assert!(
        !String::from_utf8_lossy(&after.stdout).contains("doomed"),
        "removed credential must no longer be listed"
    );
}

#[test]
fn frames_output_documents_passphrase_first_for_engine_routes() {
    for route in [
        "add",
        "credential create",
        "credential field edit",
        "field set",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args(["frames", route])
            .output()
            .expect("run trvaru frames");
        assert!(
            output.status.success(),
            "frames {route} must succeed\nstderr:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8_lossy(&output.stdout);
        let line = text
            .lines()
            .find(|line| line.contains("passphrase"))
            .unwrap_or_else(|| panic!("frames {route} must mention the passphrase frame"));
        let passphrase_at = line.find("passphrase").expect("passphrase present");
        if let Some(mongo_at) = line.find("mongodb") {
            assert!(
                passphrase_at < mongo_at,
                "passphrase frame must precede the mongodb frame for `{route}`: {line}"
            );
        }
    }
}

#[test]
#[allow(clippy::too_many_lines)] // End-to-end black-box regression requires ordered setup, invocation, and secret-scan assertions.
fn credential_field_edit_label_relabels_custom_fields_and_fails_closed() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let config_dir = init_adapter_vault(&dir);
    let config = config_arg(&config_dir);
    let pass = ADAPTER_MASTER;
    let value_canary = "synthetic-field-value-canary-001";
    let login_password_canary = "synthetic-login-password-canary-001";

    // An inline-field credential with username and password fields.
    let create = run_with_frames(
        &[
            "credential",
            "create",
            "--name",
            "logincred",
            "--values-stdin",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(
            pass,
            &[&format!(
                r#"{{"username":"synthetic-user","password":"{login_password_canary}"}}"#
            )],
        ),
    );
    assert!(
        create.status.success(),
        "inline-field credential create must succeed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&create.stdout),
        String::from_utf8_lossy(&create.stderr)
    );

    // An inline custom field carrying a secret-bearing value.
    let add_field = run_with_frames(
        &[
            "credential",
            "field",
            "add",
            "logincred",
            "--key",
            "notes",
            "--label",
            "Notes",
            "--type",
            "text",
            "--value-stdin",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &[value_canary]),
    );
    assert!(
        add_field.status.success(),
        "custom field add must succeed\nstderr:\n{}",
        String::from_utf8_lossy(&add_field.stderr)
    );

    // `--label` alone performs the relabel; no command value frame is required.
    let relabel = run_with_frames(
        &[
            "credential",
            "field",
            "edit",
            "logincred",
            "notes",
            "--label",
            "Renamed notes",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &[]),
    );
    assert!(
        relabel.status.success(),
        "custom field relabel must succeed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&relabel.stdout),
        String::from_utf8_lossy(&relabel.stderr)
    );

    // The stable key and stored value survive the relabel; only the label changed.
    let get = run_with_frames(
        &[
            "credential",
            "field",
            "get",
            "logincred",
            "notes",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &[]),
    );
    assert!(
        get.status.success(),
        "field get must succeed\nstderr:\n{}",
        String::from_utf8_lossy(&get.stderr)
    );
    let get_json: serde_json::Value =
        serde_json::from_slice(&get.stdout).expect("field get emits json");
    assert_eq!(get_json["key"].as_str(), Some("notes"));
    assert_eq!(get_json["label"].as_str(), Some("Renamed notes"));
    assert_eq!(get_json["value"]["state"].as_str(), Some("present"));

    // Inline fields are relabelable too: username relabels successfully and
    // keeps its stable key.
    let username_relabel = run_with_frames(
        &[
            "credential",
            "field",
            "edit",
            "logincred",
            "username",
            "--label",
            "Login name",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &[]),
    );
    assert!(
        username_relabel.status.success(),
        "inline field relabel must succeed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&username_relabel.stdout),
        String::from_utf8_lossy(&username_relabel.stderr)
    );

    // `--label` mixed with a value-update flag is a usage failure (exit 2)
    // raised before any protected command frame is consumed; the supplied
    // secret frame is never echoed.
    let mixed = run_with_frames(
        &[
            "credential",
            "field",
            "edit",
            "logincred",
            "notes",
            "--label",
            "Conflicting label",
            "--value-stdin",
            "--passphrase-stdin",
            "--config-dir",
            &config,
            "--json",
        ],
        &frames_for(pass, &[value_canary]),
    );
    assert_eq!(
        mixed.status.code(),
        Some(2),
        "mixed label+value input must be a usage error\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&mixed.stdout),
        String::from_utf8_lossy(&mixed.stderr)
    );
    let mixed_envelope = error_envelope(&mixed);
    assert_eq!(
        mixed_envelope
            .pointer("/error/code")
            .and_then(serde_json::Value::as_str),
        Some("USAGE_ERROR")
    );

    // The legacy `field set` alias shares the same handler and enforces the
    // same mutual exclusion before frame consumption.
    let legacy_mixed = run_with_frames(
        &[
            "field",
            "set",
            "notes",
            "--context",
            "ctx",
            "--service",
            "generic-secret",
            "--item",
            "logincred",
            "--type",
            "text",
            "--label",
            "Conflicting label",
            "--clear",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        &frames_for(pass, &[]),
    );
    assert_eq!(
        legacy_mixed.status.code(),
        Some(2),
        "legacy field set must reject mixed label+clear usage\nstderr:\n{}",
        String::from_utf8_lossy(&legacy_mixed.stderr)
    );

    let canaries = [pass, ADAPTER_RECOVERY, value_canary, login_password_canary];
    for output in [
        &create,
        &add_field,
        &relabel,
        &get,
        &username_relabel,
        &mixed,
        &legacy_mixed,
    ] {
        assert_output_has_no_canaries(output, &canaries);
    }
}

fn run_protected(config_dir: &Path, master: &str, extra_frames: &[&str], args: &[&str]) -> Output {
    run_protected_with_env(config_dir, master, extra_frames, args, &[])
}

fn run_protected_no_json(
    config_dir: &Path,
    master: &str,
    extra_frames: &[&str],
    args: &[&str],
) -> Output {
    run_protected_output(config_dir, master, extra_frames, args, &[], false)
}

fn run_protected_with_env(
    config_dir: &Path,
    master: &str,
    extra_frames: &[&str],
    args: &[&str],
    environment: &[(&str, &str)],
) -> Output {
    run_protected_output(config_dir, master, extra_frames, args, environment, true)
}

fn run_protected_output(
    config_dir: &Path,
    master: &str,
    extra_frames: &[&str],
    args: &[&str],
    environment: &[(&str, &str)],
    json: bool,
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_trvaru"));
    let separator = args
        .iter()
        .position(|argument| *argument == "--")
        .unwrap_or(args.len());
    command
        .args(&args[..separator])
        .arg("--passphrase-stdin")
        .arg("--config-dir")
        .arg(config_dir);
    if json {
        command.arg("--json");
    }
    command
        .args(&args[separator..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in environment {
        command.env(key, value);
    }
    let mut child = command.spawn().expect("spawn protected trvaru command");
    let mut input = format!("{master}\n");
    for frame in extra_frames {
        input.push_str(frame);
        input.push('\n');
    }
    child
        .stdin
        .as_mut()
        .expect("protected command stdin")
        .write_all(input.as_bytes())
        .expect("write protected frames");
    drop(child.stdin.take());
    child
        .wait_with_output()
        .expect("wait for protected command")
}

fn json_value(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "expected JSON on stdout, got:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn json_success(output: &Output) -> serde_json::Value {
    assert!(
        output.status.success(),
        "command failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    json_value(output)
}

fn json_error(output: &Output) -> serde_json::Value {
    assert!(
        !output.status.success(),
        "command unexpectedly succeeded: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let value = json_value(output);
    assert!(
        value.get("error").is_some(),
        "expected a stable error envelope, got {value}"
    );
    value
}

fn init_blackbox_vault(dir: &TestDir, master: &str, recovery: &str) -> PathBuf {
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let output = InitChild::spawn(
        &artifact_dir,
        &config_dir,
        "default",
        framed_input(master, recovery).as_bytes(),
    )
    .wait_with_output();
    assert!(
        output.status.success(),
        "vault initialization failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    config_dir
}

#[test]
#[cfg(unix)] // Drives /bin/sh -c; Windows has no /bin/sh and Trvaru never spawns a shell.
#[allow(clippy::too_many_lines)] // One end-to-end scenario; splitting would duplicate vault setup.
fn project_environment_execution_and_usage_round_trip_redacts_and_persists() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let artifact_dir = dir.path().join("artifacts");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
    let master = "blackbox-project-master-passphrase";
    let recovery = "blackbox-project-recovery-passphrase";
    let init = InitChild::spawn(
        &artifact_dir,
        &config_dir,
        "default",
        framed_input(master, recovery).as_bytes(),
    );
    let init_output = init.wait_with_output();
    assert!(init_output.status.success());

    // Confirmed executions require an explicit working directory: Trvaru
    // never substitutes its own process directory.
    let work_dir = dir.path().join("work");
    std::fs::create_dir_all(&work_dir).expect("create child working directory");
    let working = work_dir
        .to_str()
        .expect("utf8 working directory")
        .to_owned();

    let secret = "project-reference-secret-canary";
    let credential = run_protected(
        &config_dir,
        master,
        &[secret],
        &["add", "Reference API", "--value-stdin"],
    );
    assert!(
        credential.status.success(),
        "credential stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&credential.stdout),
        String::from_utf8_lossy(&credential.stderr)
    );
    let credential_json: serde_json::Value =
        serde_json::from_slice(&credential.stdout).expect("credential receipt JSON");
    let credential_id = credential_json["id"]
        .as_str()
        .expect("credential id")
        .to_owned();

    let project = run_protected(&config_dir, master, &[], &["project", "create", "Demo"]);
    assert!(
        project.status.success(),
        "project create: {}",
        String::from_utf8_lossy(&project.stdout)
    );
    let project_json: serde_json::Value =
        serde_json::from_slice(&project.stdout).expect("project receipt JSON");
    let project_id = project_json["projectId"]
        .as_str()
        .expect("project id")
        .to_owned();

    let environment = run_protected(&config_dir, master, &[], &["env", "create", "Demo", "dev"]);
    assert!(
        environment.status.success(),
        "env create: {}",
        String::from_utf8_lossy(&environment.stdout)
    );
    let variable = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "API_TOKEN",
            "--credential-id",
            &credential_id,
            "--field-key",
            "value",
            "--required",
        ],
    );
    assert!(
        variable.status.success(),
        "variable add: {}",
        String::from_utf8_lossy(&variable.stdout)
    );

    let denied = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "--project",
            "Demo",
            "--environment",
            "dev",
            "--",
            "/bin/sh",
            "-c",
            "printf \"$API_TOKEN\"",
        ],
    );
    assert!(
        !denied.status.success(),
        "confirm-policy reference must fail closed without --confirm"
    );
    assert!(String::from_utf8_lossy(&denied.stdout).contains("Explicit confirmation"));

    let run = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "--project",
            "Demo",
            "--environment",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "/bin/sh",
            "-c",
            "printf \"$API_TOKEN\"",
        ],
    );
    assert!(
        run.status.success(),
        "run stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let run_json: serde_json::Value = serde_json::from_slice(&run.stdout).expect("run JSON");
    assert_eq!(run_json["status"].as_str(), Some("completed"));
    assert_eq!(run_json["exitCode"].as_i64(), Some(0));
    assert_eq!(run_json["stdout"].as_str(), Some("[REDACTED]"));
    let execution_id = run_json["executionId"]
        .as_str()
        .expect("execution id")
        .to_owned();

    let usage = run_protected(&config_dir, master, &[], &["usage", "list", "--executions"]);
    assert!(usage.status.success());
    let usage_json: serde_json::Value = serde_json::from_slice(&usage.stdout).expect("usage JSON");
    let execution = usage_json["items"]
        .as_array()
        .expect("execution rows")
        .iter()
        .find(|row| row["id"].as_str() == Some(execution_id.as_str()))
        .expect("new execution row");
    assert_eq!(execution["status"].as_str(), Some("completed"));
    assert_eq!(execution["exitCode"].as_i64(), Some(0));

    let show = run_protected(&config_dir, master, &[], &["usage", "show", &execution_id]);
    assert!(show.status.success());
    let show_json: serde_json::Value =
        serde_json::from_slice(&show.stdout).expect("usage detail JSON");
    assert!(show_json["timeline"].as_array().expect("timeline").len() >= 3);
    assert_eq!(
        show_json["execution"]["deliveredVariableCount"].as_u64(),
        Some(1)
    );

    let remove_project = run_protected(
        &config_dir,
        master,
        &[],
        &["project", "remove", "Demo", "--confirm-name", "Demo"],
    );
    assert!(
        !remove_project.status.success(),
        "used project history must not be silently destroyed"
    );
    let list = run_protected(&config_dir, master, &[], &["project", "list"]);
    assert!(list.status.success());
    assert!(String::from_utf8_lossy(&list.stdout).contains(&project_id));

    let stdout_text = String::from_utf8_lossy(&run.stdout);
    assert!(
        !stdout_text.contains(secret),
        "run output leaked the referenced secret"
    );
    let mut leaks = Vec::new();
    scan_files(dir.path(), &[secret], &mut leaks);
    assert!(
        leaks.is_empty(),
        "plaintext referenced secret leaked to storage: {leaks:?}"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn project_environment_lifecycle_dotenv_history_and_canaries() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-env-master-passphrase";
    let recovery = "blackbox-env-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);

    let alpha = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "project",
            "create",
            "Alpha",
            "--description",
            "first project",
        ],
    ));
    let alpha_id = alpha["projectId"].as_str().expect("alpha id").to_owned();
    let beta = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "create", "Beta"],
    ));
    let beta_id = beta["projectId"].as_str().expect("beta id").to_owned();

    let list = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "list"],
    ));
    assert_eq!(list["total"].as_u64(), Some(2));
    let show = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "show", "Alpha"],
    ));
    assert_eq!(show["project"]["id"].as_str(), Some(alpha_id.as_str()));

    let renamed = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "rename", "Alpha", "Gamma"],
    ));
    assert_eq!(renamed["projectId"].as_str(), Some(alpha_id.as_str()));
    let removed = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "remove", "Beta", "--confirm-name", "Beta"],
    ));
    assert_eq!(removed["projectId"].as_str(), Some(beta_id.as_str()));

    let duplicate_project = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "create", "Gamma"],
    ));
    assert_eq!(
        duplicate_project["error"]["code"].as_str(),
        Some("USAGE_ERROR")
    );

    // Dynamic environment names are arbitrary user text, not a fixed list.
    let created = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Gamma", "customer-demo"],
    ));
    let environment_id = created["environmentId"]
        .as_str()
        .expect("environment id")
        .to_owned();
    let duplicate_environment = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Gamma", "Customer-Demo"],
    ));
    assert_eq!(
        duplicate_environment["error"]["code"].as_str(),
        Some("USAGE_ERROR")
    );

    // Direct, multiline, and explicitly empty values are stored but never echoed.
    let multiline = "line-one\nline-two";
    let direct_canary = "environment-direct-value-canary";
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Gamma",
            "customer-demo",
            "MULTILINE",
            "--value",
            multiline,
            "--non-sensitive",
        ],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[""],
        &[
            "env",
            "variable",
            "add",
            "Gamma",
            "customer-demo",
            "EMPTY",
            "--value-stdin",
        ],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[direct_canary],
        &[
            "env",
            "variable",
            "add",
            "Gamma",
            "customer-demo",
            "PLAIN",
            "--value-stdin",
        ],
    ));

    let shown_output = run_protected(
        &config_dir,
        master,
        &[],
        &["env", "show", "Gamma", "customer-demo"],
    );
    let shown = json_success(&shown_output);
    let variables = shown["variables"].as_array().expect("variables");
    assert_eq!(variables.len(), 3);
    assert_eq!(
        variables
            .iter()
            .find(|variable| variable["name"] == "MULTILINE")
            .expect("multiline row")["sourceKind"]
            .as_str(),
        Some("direct")
    );
    assert!(
        variables
            .iter()
            .find(|variable| variable["name"] == "EMPTY")
            .expect("empty row")["empty"]
            .as_bool()
            .expect("empty flag")
    );
    assert_output_has_no_canaries(&shown_output, &[direct_canary, multiline]);

    let variable_list = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "show", "Gamma", "customer-demo", "--variables"],
    ));
    assert_eq!(variable_list["total"].as_u64(), Some(3));
    let history = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "show", "Gamma", "customer-demo", "--history"],
    ));
    let history_entries = history["revisionHistory"]
        .as_array()
        .expect("revision history");
    assert!(history_entries.len() >= 4);
    assert!(
        history_entries
            .iter()
            .any(|entry| entry.as_str().is_some_and(|text| text.contains("created")))
    );

    // Credential references resolve stable identities and reject broken ones.
    let credential_canary = "environment-credential-canary";
    let credential = json_success(&run_protected(
        &config_dir,
        master,
        &[credential_canary],
        &["add", "Reference API", "--value-stdin"],
    ));
    let credential_id = credential["id"].as_str().expect("credential id").to_owned();
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Gamma",
            "customer-demo",
            "API_TOKEN",
            "--credential-id",
            &credential_id,
            "--field-key",
            "value",
            "--required",
        ],
    ));
    let broken_reference = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Gamma",
            "customer-demo",
            "BROKEN",
            "--credential-id",
            &credential_id,
            "--field-key",
            "missing-field",
        ],
    ));
    assert_eq!(
        broken_reference["error"]["code"].as_str(),
        Some("CREDENTIAL_MISSING")
    );

    let validation = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "validate", "Gamma", "customer-demo", "--strict"],
    ));
    assert_eq!(validation["valid"].as_bool(), Some(true));

    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "clone", "Gamma", "customer-demo", "staging"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Gamma",
            "staging",
            "STAGING_ONLY",
            "--value",
            "staging-direct-value",
            "--non-sensitive",
        ],
    ));
    let comparison = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "compare", "Gamma", "customer-demo", "staging"],
    ));
    assert!(comparison["differences"].as_u64().unwrap_or(0) >= 1);
    assert!(
        comparison["entries"]
            .as_array()
            .expect("comparison entries")
            .iter()
            .any(|entry| entry["variableName"] == "STAGING_ONLY")
    );

    // Strict dotenv import with preview, conflict strategies, and interpolation rejection.
    let dotenv_path = dir.path().join("reviewed.env");
    std::fs::write(
        &dotenv_path,
        b"# reviewed non-secret fixture\nFROM_FILE=file-value\nMULTILINE_FILE=\"first\\nsecond\"\nEMPTY_FILE=\n",
    )
    .expect("write dotenv fixture");
    let dotenv_text = dotenv_path.to_str().expect("utf8 dotenv path").to_owned();
    let preview = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "import",
            "Gamma",
            "customer-demo",
            &dotenv_text,
            "--dry-run",
        ],
    ));
    assert_eq!(preview["valid"].as_bool(), Some(true));
    assert!(
        preview["variables"]
            .as_array()
            .expect("preview variables")
            .iter()
            .any(|variable| variable["name"] == "FROM_FILE" && variable["action"] == "add")
    );

    let imported = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "import", "Gamma", "customer-demo", &dotenv_text],
    ));
    assert_eq!(imported["added"].as_u64(), Some(3));
    let rejected = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "import", "Gamma", "customer-demo", &dotenv_text],
    ));
    assert_eq!(rejected["error"]["code"].as_str(), Some("USAGE_ERROR"));
    assert!(
        rejected["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("existing variable")),
        "reject-strategy conflict must name its cause: {rejected}"
    );
    let skipped = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "import",
            "Gamma",
            "customer-demo",
            &dotenv_text,
            "--on-conflict",
            "skip",
        ],
    ));
    assert_eq!(skipped["skipped"].as_u64(), Some(3));
    let replaced = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "import",
            "Gamma",
            "customer-demo",
            &dotenv_text,
            "--on-conflict",
            "replace",
        ],
    ));
    assert_eq!(replaced["updated"].as_u64(), Some(3));

    let interpolation_path = dir.path().join("interpolation.env");
    std::fs::write(&interpolation_path, b"EXPANDED=${FROM_FILE}\n")
        .expect("write interpolation fixture");
    let interpolation_text = interpolation_path
        .to_str()
        .expect("utf8 interpolation path")
        .to_owned();
    // An invalid preview renders its JSON report on stdout but exits 2,
    // so scripts detect preflight failure from the exit status alone.
    let rejected_preview_output = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "import",
            "Gamma",
            "customer-demo",
            &interpolation_text,
            "--dry-run",
        ],
    );
    assert_eq!(rejected_preview_output.status.code(), Some(2));
    let rejected_preview = json_value(&rejected_preview_output);
    assert_eq!(rejected_preview["valid"].as_bool(), Some(false));
    let rejected_apply = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "import",
            "Gamma",
            "customer-demo",
            &interpolation_text,
        ],
    ));
    assert_eq!(
        rejected_apply["error"]["code"].as_str(),
        Some("USAGE_ERROR")
    );

    // Existing rename/remove routes keep working.
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "rename", "Gamma", "staging", "--name", "archive"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "remove",
            "Gamma",
            "archive",
            "--confirm-name",
            "archive",
        ],
    ));
    let environments = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "list", "Gamma"],
    ));
    assert_eq!(environments["total"].as_u64(), Some(1));
    assert_eq!(
        environments["items"][0]["id"].as_str(),
        Some(environment_id.as_str())
    );

    let canaries = [
        master,
        recovery,
        direct_canary,
        credential_canary,
        multiline,
    ];
    let mut leaks = Vec::new();
    scan_files(dir.path(), &canaries, &mut leaks);
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");
}

#[test]
#[cfg(unix)] // Drives /bin/sh -c; Windows has no /bin/sh and Trvaru never spawns a shell.
#[allow(clippy::too_many_lines)]
fn managed_execution_injects_environments_and_propagates_outcomes() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-run-master-passphrase";
    let recovery = "blackbox-run-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    // Confirmed executions require an explicit working directory: Trvaru
    // never substitutes its own process directory (see the Windows sibling
    // test, which follows the same pattern).
    let work_dir = dir.path().join("work");
    std::fs::create_dir_all(&work_dir).expect("create child working directory");
    let working = work_dir
        .to_str()
        .expect("utf8 working directory")
        .to_owned();

    let direct_canary = "execution-direct-value-canary";
    let reference_canary = "execution-reference-value-canary";

    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "create", "Demo"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Demo", "dev"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Demo", "staging"],
    ));
    let credential = json_success(&run_protected(
        &config_dir,
        master,
        &[reference_canary],
        &["add", "Execution Reference", "--value-stdin"],
    ));
    let credential_id = credential["id"].as_str().expect("credential id").to_owned();
    json_success(&run_protected(
        &config_dir,
        master,
        &[direct_canary],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "DIRECT_VALUE",
            "--value-stdin",
        ],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "REFERENCE",
            "--credential-id",
            &credential_id,
            "--field-key",
            "value",
        ],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "DUPLICATE",
            "--value",
            "one",
            "--non-sensitive",
        ],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "staging",
            "DUPLICATE",
            "--value",
            "two",
            "--non-sensitive",
        ],
    ));

    // Dry run shares the resolver: it enforces confirmation policy and prints
    // counts and source kinds only.
    let denied_preview = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--dry-run",
            "--",
            "/bin/sh",
            "-c",
            "true",
        ],
    ));
    assert_eq!(
        denied_preview["error"]["code"].as_str(),
        Some("CONFIRMATION_REQUIRED")
    );

    let dry_output = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--dry-run",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "/bin/sh",
            "-c",
            "true",
        ],
    );
    let dry = json_success(&dry_output);
    assert_eq!(dry["dryRun"].as_bool(), Some(true));
    assert_eq!(dry["authorizedVariableCount"].as_u64(), Some(3));
    assert_eq!(dry["deliveredVariableCount"].as_u64(), Some(0));
    assert_eq!(dry["sourceKinds"]["direct"].as_u64(), Some(2));
    assert_eq!(dry["sourceKinds"]["credentialReference"].as_u64(), Some(1));
    assert_eq!(dry["credentialReferenceCount"].as_u64(), Some(1));
    // The resolver canonicalizes (symlink resolution is part of the contract),
    // so compare against the canonical /bin/sh (a symlink to dash on Ubuntu).
    let canonical_sh = std::fs::canonicalize("/bin/sh")
        .expect("canonical /bin/sh")
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        dry["resolvedExecutable"].as_str(),
        Some(canonical_sh.as_str())
    );
    assert_output_has_no_canaries(&dry_output, &[direct_canary, reference_canary]);

    // The human dry-run projection covers the `-v`, `--env` alias, and text path.
    let config_text = config_dir.to_str().expect("utf8 config path").to_owned();
    let vault_id = dry["vaultId"].as_str().expect("vault id").to_owned();
    let dry_text = run_with_frames(
        &[
            "run",
            "--passphrase-stdin",
            "--config-dir",
            &config_text,
            "-v",
            &vault_id,
            "-p",
            "Demo",
            "--env",
            "dev",
            "--dry-run",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "/bin/sh",
            "-c",
            "true",
        ],
        format!("{master}\n").as_bytes(),
    );
    assert!(
        dry_text.status.success(),
        "text dry run failed: {}",
        String::from_utf8_lossy(&dry_text.stderr)
    );
    let dry_text_stdout = String::from_utf8_lossy(&dry_text.stdout);
    assert!(dry_text_stdout.contains("Dry run"));
    assert!(dry_text_stdout.contains("source kinds: credentialReference=1, direct=2"));
    assert!(!dry_text_stdout.contains(direct_canary));

    // A dry run never writes usage records.
    let usage_before = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions"],
    ));
    assert_eq!(usage_before["total"].as_u64(), Some(0));

    // Duplicate effective names across layered environments fail closed.
    let duplicate_layers = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "-e",
            "staging",
            "--confirm",
            "--",
            "/bin/sh",
            "-c",
            "true",
        ],
    ));
    // A duplicate variable name is a configuration conflict, not a
    // retryable revision conflict; the message names the variable and both
    // environments but never a value.
    assert_eq!(
        duplicate_layers["error"]["code"].as_str(),
        Some("USAGE_ERROR")
    );
    let duplicate_message = duplicate_layers["error"]["message"]
        .as_str()
        .expect("duplicate conflict message");
    assert!(
        duplicate_message.contains("DUPLICATE"),
        "{duplicate_message}"
    );
    assert!(
        duplicate_message.contains("dev") && duplicate_message.contains("staging"),
        "{duplicate_message}"
    );
    assert!(
        !duplicate_message.contains("one") && !duplicate_message.contains("two"),
        "conflict message must not reveal values: {duplicate_message}"
    );
    let reversed_layers = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "staging",
            "-e",
            "dev",
            "--confirm",
            "--",
            "/bin/sh",
            "-c",
            "true",
        ],
    ));
    assert_eq!(
        reversed_layers["error"]["code"].as_str(),
        Some("USAGE_ERROR"),
        "merge order must not change the conflict class"
    );
    // lastWins keeps working and reports the overridden definition.
    let last_wins = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "-e",
            "staging",
            "--on-conflict",
            "lastWins",
            "--dry-run",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "/bin/sh",
            "-c",
            "true",
        ],
    ));
    assert_eq!(last_wins["overriddenVariableCount"].as_u64(), Some(1));

    // Agent authorization is not implemented and must not be faked.
    let agent = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--agent",
            "agent-demo",
            "--",
            "/bin/sh",
            "-c",
            "true",
        ],
    ));
    assert_eq!(agent["error"]["code"].as_str(), Some("USAGE_ERROR"));
    assert!(
        agent["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("agent"))
    );

    // A confirmation-policy reference is denied without explicit confirmation,
    // and the refusal itself is persisted as a terminal denied execution.
    let denied = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--",
            "/bin/sh",
            "-c",
            "printf %s \"$REFERENCE\"",
        ],
    ));
    assert_eq!(
        denied["error"]["code"].as_str(),
        Some("CONFIRMATION_REQUIRED")
    );
    let usage_after_denial = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions"],
    ));
    assert_eq!(usage_after_denial["total"].as_u64(), Some(1));
    assert_eq!(
        usage_after_denial["items"][0]["status"].as_str(),
        Some("denied")
    );
    assert_eq!(
        usage_after_denial["items"][0]["failureClassification"].as_str(),
        Some("confirmation-required")
    );
    assert_eq!(
        usage_after_denial["items"][0]["deliveredVariableCount"].as_u64(),
        Some(0)
    );
    assert_eq!(
        usage_after_denial["items"][0]["credentialReferenceCount"].as_u64(),
        Some(1)
    );

    // The child receives the resolved variables, a minimal base environment,
    // and nothing from the invoking process environment.
    let injected = run_protected_with_env(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "/bin/sh",
            "-c",
            "printf '%s|%s|%s' \"$DIRECT_VALUE\" \"$REFERENCE\" \"${TRVARU_PARENT_MARKER-unset}\"",
        ],
        &[("TRVARU_PARENT_MARKER", "parent-only")],
    );
    let injected_json = json_success(&injected);
    assert_eq!(injected_json["status"].as_str(), Some("completed"));
    assert_eq!(injected_json["exitCode"].as_i64(), Some(0));
    assert_eq!(
        injected_json["stdout"].as_str(),
        Some("[REDACTED]|[REDACTED]|unset")
    );
    let execution_id = injected_json["executionId"]
        .as_str()
        .expect("execution id")
        .to_owned();
    assert_output_has_no_canaries(&injected, &[direct_canary, reference_canary]);

    // Child exit codes propagate to the trvaru process and the JSON result.
    let failed = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "/bin/sh",
            "-c",
            "exit 7",
        ],
    );
    assert_eq!(failed.status.code(), Some(7));
    let failed_json = json_value(&failed);
    assert_eq!(failed_json["exitCode"].as_i64(), Some(7));

    // Timeout termination is classified and uses the documented 124 exit.
    let timed = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--timeout-ms",
            "100",
            "--",
            "/bin/sh",
            "-c",
            "sleep 5",
        ],
    );
    assert_eq!(timed.status.code(), Some(124));
    let timed_json = json_value(&timed);
    assert_eq!(timed_json["timedOut"].as_bool(), Some(true));
    assert_eq!(timed_json["status"].as_str(), Some("timed-out"));

    // Signal termination is recorded truthfully and mirrored as 128+signal.
    let killed = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "/bin/sh",
            "-c",
            "kill -TERM $$",
        ],
    );
    assert_eq!(killed.status.code(), Some(143));
    let killed_json = json_value(&killed);
    assert!(
        killed_json["signal"].as_i64() == Some(15) || killed_json["exitCode"].as_i64() == Some(143),
        "signal termination must be reported truthfully: {killed_json}"
    );

    // Usage persistence, filters, detail timeline, and sanitized export.
    let executions_output =
        run_protected(&config_dir, master, &[], &["usage", "list", "--executions"]);
    let executions = json_success(&executions_output);
    assert_eq!(executions["total"].as_u64(), Some(5));
    let active = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--active"],
    ));
    assert_eq!(active["total"].as_u64(), Some(0));
    let completed = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions", "--status", "completed"],
    ));
    // Only the injected run exited 0: status "completed" means exit 0 by
    // product definition (exit 7 -> "failed", timeout -> "timed-out",
    // signal -> "failed", unconfirmed -> "denied").
    assert_eq!(completed["total"].as_u64(), Some(1));
    let invalid_status = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions", "--status", "not-a-status"],
    ));
    assert_eq!(
        invalid_status["error"]["code"].as_str(),
        Some("USAGE_ERROR")
    );
    let detail_output = run_protected(&config_dir, master, &[], &["usage", "show", &execution_id]);
    let detail = json_success(&detail_output);
    assert!(detail["timeline"].as_array().expect("timeline").len() >= 3);
    assert_eq!(
        detail["execution"]["deliveredVariableCount"].as_u64(),
        Some(3)
    );
    let stats = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "stats"],
    ));
    assert_eq!(stats["totalExecutions"].as_u64(), Some(5));

    let export_path = dir.path().join("usage-export.json");
    let export_text = export_path.to_str().expect("utf8 export path").to_owned();
    let export = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions", "--export", &export_text],
    ));
    assert_eq!(export["exported"].as_bool(), Some(true));
    assert!(export_path.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&export_path)
            .expect("export metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "export must be owner-only");
    }
    let exported: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&export_path).expect("read export"))
            .expect("export JSON");
    assert_eq!(exported["mode"].as_str(), Some("executions"));
    assert_eq!(exported["schemaVersion"].as_u64(), Some(1));
    // Exports never overwrite an existing path.
    let existing_export = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions", "--export", &export_text],
    ));
    assert_eq!(
        existing_export["error"]["code"].as_str(),
        Some("USAGE_ERROR")
    );
    let stdout_export = run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--export", "-"],
    );
    assert!(stdout_export.status.success());
    serde_json::from_slice::<serde_json::Value>(&stdout_export.stdout)
        .expect("stdout export is JSON");

    for output in [
        &executions_output,
        &detail_output,
        &stdout_export,
        &injected,
    ] {
        assert_output_has_no_canaries(output, &[direct_canary, reference_canary]);
    }
    let export_bytes = std::fs::read(&export_path).expect("read export for canaries");
    for canary in [direct_canary, reference_canary] {
        assert!(
            !export_bytes
                .windows(canary.len())
                .any(|window| window == canary.as_bytes()),
            "usage export leaked a secret canary"
        );
    }
    let mut leaks = Vec::new();
    scan_files(dir.path(), &[direct_canary, reference_canary], &mut leaks);
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");

    // The runner injects variables directly and never materializes a plaintext
    // dotenv file for the child.
    assert!(
        !std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".env")
            .exists(),
        "managed execution must not write a plaintext .env file"
    );
    assert!(!dir.path().join(".env").exists());
}

#[test]
#[cfg(windows)]
#[allow(clippy::too_many_lines)]
fn windows_managed_execution_injects_isolates_redacts_and_persists_usage() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-windows-run-master-passphrase";
    let recovery = "blackbox-windows-run-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    let work_dir = dir.path().join("work");
    std::fs::create_dir_all(&work_dir).expect("create child working directory");
    let working = work_dir
        .to_str()
        .expect("utf8 working directory")
        .to_owned();
    let direct = "windows-direct-canary";
    let reference = "windows-reference-canary";
    let unicode = "ümlaut--✓-canary";
    let multiline = "line-one\nline-two";
    let large = "A".repeat(1024);

    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "create", "Demo"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Demo", "dev"],
    ));
    let credential = json_success(&run_protected(
        &config_dir,
        master,
        &[reference],
        &["add", "Windows Reference", "--value-stdin"],
    ));
    let credential_id = credential["id"].as_str().expect("credential id").to_owned();
    json_success(&run_protected(
        &config_dir,
        master,
        &[direct],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "DIRECT_VALUE",
            "--value-stdin",
        ],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[unicode],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "UNICODE",
            "--value-stdin",
        ],
    ));
    let multiline_base64 = base64::engine::general_purpose::STANDARD.encode(multiline);
    json_success(&run_protected(
        &config_dir,
        master,
        &[&multiline_base64],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "MULTILINE",
            "--value-stdin-base64",
        ],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[large.as_str()],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "LARGE",
            "--value-stdin",
        ],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "API_TOKEN",
            "--credential-id",
            &credential_id,
            "--field-key",
            "value",
        ],
    ));

    let denied = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--working-directory",
            &working,
            "--",
            "powershell",
            "-NoProfile",
            "-Command",
            "exit 0",
        ],
    ));
    assert_eq!(
        denied["error"]["code"].as_str(),
        Some("CONFIRMATION_REQUIRED")
    );
    let after_denial = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions"],
    ));
    assert_eq!(after_denial["total"].as_u64(), Some(1));
    assert_eq!(after_denial["items"][0]["status"].as_str(), Some("denied"));
    assert_eq!(
        after_denial["items"][0]["failureClassification"].as_str(),
        Some("confirmation-required")
    );
    assert_eq!(
        after_denial["items"][0]["credentialReferenceCount"].as_u64(),
        Some(1)
    );
    assert_eq!(
        after_denial["items"][0]["deliveredVariableCount"].as_u64(),
        Some(0)
    );
    let denied_execution_id = after_denial["items"][0]["id"]
        .as_str()
        .expect("denied execution id")
        .to_owned();
    let denied_detail = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "show", &denied_execution_id],
    ));
    assert_eq!(
        denied_detail["execution"]["credentialReferences"]
            .as_array()
            .expect("denied credential references")
            .len(),
        1
    );
    let denied_timeline = denied_detail["timeline"]
        .as_array()
        .expect("denied timeline");
    assert_eq!(denied_timeline.len(), 1);
    assert_eq!(
        denied_timeline[0]["eventType"].as_str(),
        Some("execution-denied")
    );
    let denial_stats = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "stats"],
    ));
    assert_eq!(denial_stats["totalExecutions"].as_u64(), Some(1));
    assert_eq!(denial_stats["byEnvironment"][0][1].as_u64(), Some(1));
    assert_eq!(denial_stats["byCredential"][0][1].as_u64(), Some(1));
    assert_eq!(denial_stats["byStatus"][0][1].as_u64(), Some(1));

    let dry_output = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--dry-run",
            "--",
            "powershell",
            "-NoProfile",
            "-Command",
            "exit 0",
        ],
    );
    let dry = json_success(&dry_output);
    assert_eq!(dry["authorizedVariableCount"].as_u64(), Some(5));
    assert_eq!(dry["deliveredVariableCount"].as_u64(), Some(0));
    assert!(
        dry["resolvedExecutable"]
            .as_str()
            .is_some_and(|path| path.to_ascii_lowercase().ends_with("powershell.exe")),
        "PowerShell should resolve through PATH: {dry}"
    );
    assert_output_has_no_canaries(&dry_output, &[direct, reference]);
    let after_dry = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions"],
    ));
    assert_eq!(after_dry["total"].as_u64(), Some(1));

    let output_command = r#"[Console]::Out.Write($env:DIRECT_VALUE + "|" + $env:API_TOKEN + "|" + $(if ($env:TRVARU_PARENT_MARKER) { $env:TRVARU_PARENT_MARKER } else { "unset" }))"#;
    let injected = run_protected_with_env(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "powershell",
            "-NoProfile",
            "-Command",
            output_command,
        ],
        &[
            ("TRVARU_PARENT_MARKER", "parent-only"),
            ("DIRECT_VALUE", "parent-value-that-must-not-win"),
        ],
    );
    let injected_json = json_success(&injected);
    assert_eq!(injected_json["status"].as_str(), Some("completed"));
    assert_eq!(injected_json["exitCode"].as_i64(), Some(0));
    assert_eq!(
        injected_json["stdout"].as_str(),
        Some("[REDACTED]|[REDACTED]|unset")
    );
    let execution_id = injected_json["executionId"]
        .as_str()
        .expect("execution id")
        .to_owned();
    assert_output_has_no_canaries(&injected, &[direct, reference]);

    let measure_command = r#"[Console]::Out.Write($env:UNICODE.Length.ToString() + "|" + $env:MULTILINE.Length.ToString() + "|" + $env:LARGE.Length.ToString())"#;
    let measured = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "powershell",
            "-NoProfile",
            "-Command",
            measure_command,
        ],
    );
    let measured_json = json_success(&measured);
    let expected = format!(
        "{}|{}|{}",
        unicode.chars().count(),
        multiline.chars().count(),
        large.len()
    );
    assert_eq!(measured_json["stdout"].as_str(), Some(expected.as_str()));

    // Windows text-mode children can transform LF to CRLF while printing an
    // injected multiline value. Redaction must cover that transformed byte
    // sequence as strictly as the exact in-memory value.
    let crlf_echo_command = r#"[Console]::Out.Write(($env:MULTILINE -replace "`n", "`r`n"))"#;
    let crlf_echo = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "powershell",
            "-NoProfile",
            "-Command",
            crlf_echo_command,
        ],
    );
    let crlf_echo_json = json_success(&crlf_echo);
    assert_eq!(crlf_echo_json["stdout"].as_str(), Some("[REDACTED]"));
    assert!(
        !String::from_utf8_lossy(&crlf_echo.stdout).contains("line-one"),
        "CRLF-transformed multiline secret leaked: {}",
        String::from_utf8_lossy(&crlf_echo.stdout)
    );

    let failed = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "powershell",
            "-NoProfile",
            "-Command",
            "exit 7",
        ],
    );
    assert_eq!(failed.status.code(), Some(7));
    assert_eq!(json_value(&failed)["exitCode"].as_i64(), Some(7));
    assert_eq!(json_value(&failed)["status"].as_str(), Some("failed"));

    let timed = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--timeout-ms",
            "150",
            "--working-directory",
            &working,
            "--",
            "powershell",
            "-NoProfile",
            "-Command",
            "Start-Sleep -Seconds 5",
        ],
    );
    assert_eq!(timed.status.code(), Some(124));
    let timed_json = json_value(&timed);
    assert_eq!(timed_json["timedOut"].as_bool(), Some(true));
    assert_eq!(timed_json["status"].as_str(), Some("timed-out"));

    let exit300 = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "powershell",
            "-NoProfile",
            "-Command",
            "exit 300",
        ],
    );
    assert_eq!(exit300.status.code(), Some(300));
    assert_eq!(json_value(&exit300)["exitCode"].as_i64(), Some(300));
    assert_eq!(json_value(&exit300)["status"].as_str(), Some("failed"));

    let flood_command = "$bytes = [System.Text.Encoding]::ASCII.GetBytes('A' * 70000); [Console]::OpenStandardOutput().Write($bytes, 0, $bytes.Length); Start-Sleep -Seconds 5";
    let flood = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "powershell",
            "-NoProfile",
            "-Command",
            flood_command,
        ],
    );
    assert_eq!(flood.status.code(), Some(143));
    let flood_json = json_value(&flood);
    assert_eq!(flood_json["outputLimit"].as_bool(), Some(true));
    assert_eq!(
        flood_json["terminationReason"].as_str(),
        Some("output-limit")
    );
    assert_eq!(
        flood_json["failureClassification"].as_str(),
        Some("output-limit")
    );
    assert!(
        flood_json["stdout"]
            .as_str()
            .is_some_and(|stdout| stdout.len() <= 65_536),
        "captured stdout must remain bounded: {flood_json}"
    );

    let script = json_error(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            "fixture.bat",
        ],
    ));
    assert_eq!(script["error"]["code"].as_str(), Some("USAGE_ERROR"));

    // Concurrent managed runs contend for the same encrypted vault. Their
    // lifecycle writes must be retried/committed without losing terminal state.
    let concurrent_outputs = std::thread::scope(|scope| {
        let handles = (0..3)
            .map(|_| {
                scope.spawn(|| {
                    run_protected(
                        &config_dir,
                        master,
                        &[],
                        &[
                            "run",
                            "-p",
                            "Demo",
                            "-e",
                            "dev",
                            "--confirm",
                            "--working-directory",
                            &working,
                            "--",
                            "powershell",
                            "-NoProfile",
                            "-Command",
                            "exit 0",
                        ],
                    )
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("join concurrent managed run"))
            .collect::<Vec<_>>()
    });
    for output in &concurrent_outputs {
        assert!(
            output.status.success(),
            "concurrent run failed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(json_value(output)["status"].as_str(), Some("completed"));
    }

    let executions_output =
        run_protected(&config_dir, master, &[], &["usage", "list", "--executions"]);
    let executions = json_success(&executions_output);
    assert_eq!(executions["total"].as_u64(), Some(11));
    assert!(
        executions["items"]
            .as_array()
            .expect("execution items")
            .iter()
            .all(|item| {
                matches!(
                    item["status"].as_str(),
                    Some(
                        "completed"
                            | "failed"
                            | "denied"
                            | "timed-out"
                            | "cancelled"
                            | "terminated"
                            | "interrupted"
                    )
                )
            }),
        "every concurrent execution must reach terminal recorded state: {executions}"
    );
    let active = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--active"],
    ));
    assert_eq!(active["total"].as_u64(), Some(0));
    let detail_output = run_protected(&config_dir, master, &[], &["usage", "show", &execution_id]);
    let detail = json_success(&detail_output);
    assert!(detail["timeline"].as_array().expect("timeline").len() >= 3);
    assert_eq!(
        detail["execution"]["deliveredVariableCount"].as_u64(),
        Some(5)
    );
    let stats = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "stats"],
    ));
    assert_eq!(stats["totalExecutions"].as_u64(), Some(11));
    assert_eq!(stats["totalEvents"].as_u64(), Some(31));

    let export_path = dir.path().join("usage-export.json");
    let export_text = export_path.to_str().expect("utf8 export path").to_owned();
    let export = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions", "--export", &export_text],
    ));
    assert_eq!(export["exported"].as_bool(), Some(true));
    let export_bytes = std::fs::read(&export_path).expect("read export for canaries");
    for canary in [direct, reference, unicode, multiline] {
        assert!(
            !export_bytes
                .windows(canary.len())
                .any(|window| window == canary.as_bytes()),
            "usage export leaked secret canary {canary}"
        );
    }
    for output in [&injected, &measured, &executions_output, &detail_output] {
        assert_output_has_no_canaries(output, &[direct, reference]);
    }
    let mut leaks = Vec::new();
    scan_files(
        dir.path(),
        &[direct, reference, unicode, multiline],
        &mut leaks,
    );
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");
    assert!(!dir.path().join(".env").exists());
}

fn assert_compact_stdout_json(output: &Output) -> serde_json::Value {
    assert_stderr_empty(output);
    let stdout = String::from_utf8(output.stdout.clone()).expect("stdout utf8");
    assert_eq!(
        stdout.lines().count(),
        1,
        "JSON output must be one compact line"
    );
    assert!(
        !stdout.contains("{\n") && !stdout.contains("\n  \""),
        "JSON output must be compact: {stdout}"
    );
    serde_json::from_str(&stdout).expect("compact stdout JSON")
}

fn assert_usage_failure(output: &Output, expected_message: &str) {
    assert_eq!(
        output.status.code(),
        Some(2),
        "expected usage failure\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let envelope = assert_compact_stdout_json(output);
    assert_eq!(envelope["error"]["code"].as_str(), Some("USAGE_ERROR"));
    assert_eq!(envelope["error"]["exitCode"].as_u64(), Some(2));
    assert!(
        envelope["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains(expected_message)),
        "usage message should contain {expected_message:?}: {envelope}"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn legacy_nonpty_output_definition_frames_and_control_rendering_are_machine_safe() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-output-master-passphrase";
    let recovery = "blackbox-output-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    let auth = run_protected(&config_dir, master, &[], &["auth", "verify"]);
    assert!(auth.status.success());
    assert_eq!(
        assert_compact_stdout_json(&auth)["passphraseAuthenticated"].as_bool(),
        Some(true)
    );
    let secret = "output-primary-secret-canary";

    let create = run_protected_no_json(
        &config_dir,
        master,
        &[secret],
        &["add", "baseline", "--value-stdin"],
    );
    assert!(
        create.status.success(),
        "add failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&create.stdout),
        String::from_utf8_lossy(&create.stderr)
    );
    let create_json = assert_compact_stdout_json(&create);
    assert_eq!(create_json["saved"].as_bool(), Some(true));
    assert_eq!(create_json["name"].as_str(), Some("baseline"));
    assert_eq!(create_json["revision"].as_u64(), Some(0));
    assert_output_has_no_canaries(&create, &[secret]);

    let list = run_protected_no_json(&config_dir, master, &[], &["ls"]);
    assert!(list.status.success());
    let list_json = assert_compact_stdout_json(&list);
    assert!(
        list_json["revision"].as_u64().is_some(),
        "legacy ls must expose the authenticated vault revision: {list_json}"
    );
    assert_eq!(
        list_json["names"]
            .as_array()
            .expect("legacy names array")
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect::<Vec<_>>(),
        vec!["baseline"]
    );

    let get = run_protected_no_json(&config_dir, master, &[], &["get", "baseline"]);
    assert!(get.status.success());
    let get_json = assert_compact_stdout_json(&get);
    assert_eq!(get_json["name"].as_str(), Some("baseline"));
    assert_eq!(get_json["value"].as_str(), Some("[REDACTED]"));
    assert_eq!(get_json["revision"].as_u64(), Some(0));
    assert_output_has_no_canaries(&get, &[secret]);

    let definition_secret = "definition-frame-secret-canary";
    let definition = format!(
        "{{\"description\":\"defined\",\"tags\":[\"one\"],\"values\":{{\"value\":\"{definition_secret}\"}}}}"
    );
    let defined = run_protected_no_json(
        &config_dir,
        master,
        &[definition.as_str()],
        &["add", "defined", "--definition-stdin"],
    );
    assert!(
        defined.status.success(),
        "definition add failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&defined.stdout),
        String::from_utf8_lossy(&defined.stderr)
    );
    let defined_json = assert_compact_stdout_json(&defined);
    assert_eq!(defined_json["saved"].as_bool(), Some(true));
    assert_eq!(defined_json["name"].as_str(), Some("defined"));
    assert_output_has_no_canaries(&defined, &[definition_secret]);

    let control_description =
        "first-line\nFORGED-LINE\u{1b}]8;;https://evil.example\u{7}link\u{1b}]8;;\u{7}-end";
    let controlled = run_protected(
        &config_dir,
        master,
        &["control-secret"],
        &[
            "credential",
            "create",
            "--name",
            "control-description",
            "--description",
            control_description,
            "--value-stdin",
        ],
    );
    assert!(
        controlled.status.success(),
        "control-description create failed: {}",
        String::from_utf8_lossy(&controlled.stdout)
    );
    let shown = run_protected_no_json(
        &config_dir,
        master,
        &[],
        &["credential", "show", "control-description"],
    );
    assert!(shown.status.success());
    let shown_text = String::from_utf8(shown.stdout.clone()).expect("human show utf8");
    assert!(
        !shown_text.contains('\u{1b}'),
        "ANSI/C1 control bytes must never reach terminal output: {shown_text:?}"
    );
    assert!(
        !shown_text.contains("\nFORGED-LINE"),
        "stored description must not forge a human output line: {shown_text:?}"
    );
    assert!(shown_text.contains("first-line\\u000aFORGED-LINE"));
    assert!(shown_text.contains("\\u001b]8;;"));

    for args in [
        vec!["frames", "add"],
        vec!["frames", "env", "variable", "add"],
    ] {
        let frames = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args(&args)
            .output()
            .expect("run frames catalog");
        assert!(frames.status.success());
        let text = String::from_utf8(frames.stdout).expect("frames utf8");
        if args[1] == "add" {
            assert!(text.contains("definition-json (--definition-stdin)"));
        } else {
            assert!(text.contains("base64-value (--value-stdin-base64)"));
        }
    }

    let mut leaks = Vec::new();
    scan_files(
        dir.path(),
        &[
            master,
            recovery,
            secret,
            definition_secret,
            "control-secret",
        ],
        &mut leaks,
    );
    assert!(leaks.is_empty(), "plaintext canary leaks: {leaks:?}");
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered black-box setup and multi-route output-contract assertions.
fn json_reveal_combinations_fail_before_plaintext_output() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-json-reveal-master-passphrase";
    let recovery = "blackbox-json-reveal-recovery-passphrase";
    let secret = "json-reveal-primary-secret-canary";
    let config_dir = init_blackbox_vault(&dir, master, recovery);

    let create = run_protected_no_json(
        &config_dir,
        master,
        &[secret],
        &["add", "baseline", "--value-stdin"],
    );
    assert!(
        create.status.success(),
        "add failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&create.stdout),
        String::from_utf8_lossy(&create.stderr)
    );

    // Masked JSON is the default machine contract and must not carry the
    // stored value. Explicit plain-text reveal keeps its historical raw form.
    let masked = run_protected(&config_dir, master, &[], &["get", "baseline"]);
    let masked_json = json_success(&masked);
    assert_eq!(masked_json["name"].as_str(), Some("baseline"));
    assert_eq!(masked_json["value"].as_str(), Some("[REDACTED]"));
    assert_output_has_no_canaries(&masked, &[secret]);

    let revealed =
        run_protected_no_json(&config_dir, master, &[], &["get", "baseline", "--reveal"]);
    assert!(
        revealed.status.success(),
        "plain reveal failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&revealed.stdout),
        String::from_utf8_lossy(&revealed.stderr)
    );
    assert_eq!(
        String::from_utf8(revealed.stdout).expect("reveal utf8"),
        format!("{secret}\n")
    );

    // Accepted `--json` must never silently switch to raw text. Every reveal
    // route sharing the redacted-only contract fails with one JSON envelope,
    // exits 2, and emits no plaintext.
    for (args, accepted) in [
        (&["get", "baseline", "--reveal"][..], "--reveal"),
        (
            &["credential", "show", "baseline", "--reveal"][..],
            "--reveal",
        ),
        (
            &[
                "credential",
                "field",
                "get",
                "baseline",
                "value",
                "--reveal",
            ][..],
            "--reveal",
        ),
        (
            &[
                "field",
                "get",
                "value",
                "--context",
                "ctx",
                "--service",
                "generic-secret",
                "--item",
                "baseline",
                "--reveal",
            ][..],
            "--reveal/--reveal-base64",
        ),
        (
            &[
                "field",
                "get",
                "value",
                "--context",
                "ctx",
                "--service",
                "generic-secret",
                "--item",
                "baseline",
                "--reveal-base64",
            ][..],
            "--reveal/--reveal-base64",
        ),
    ] {
        let rejected = run_protected(&config_dir, master, &[], args);
        assert_eq!(
            rejected.status.code(),
            Some(2),
            "{args:?} must be a usage error"
        );
        assert!(
            rejected.stderr.is_empty(),
            "JSON error belongs on stdout: {}",
            String::from_utf8_lossy(&rejected.stderr)
        );
        let error = json_error(&rejected);
        assert_eq!(error["error"]["code"].as_str(), Some("USAGE_ERROR"));
        assert_eq!(error["error"]["exitCode"].as_u64(), Some(2));
        assert!(
            error["error"]["message"].as_str().is_some_and(|message| {
                message.starts_with(&format!("--json cannot be combined with {accepted};"))
                    && message.contains("omit the reveal flag")
            }),
            "{error}"
        );
        assert_output_has_no_canaries(&rejected, &[secret]);
    }

    // Clipboard copy is a separate operation, not a plaintext-output mode.
    // With --json it must return a parseable redacted success envelope.
    let copied = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "credential",
            "field",
            "get",
            "baseline",
            "value",
            "--copy",
            "--yes",
        ],
    );
    assert!(
        copied.stderr.is_empty(),
        "JSON copy result belongs on stdout: {}",
        String::from_utf8_lossy(&copied.stderr)
    );
    let copied_json = json_value(&copied);
    if copied.status.success() {
        assert_eq!(copied_json, serde_json::json!({"copied": true}));
    } else {
        // Headless Linux has no OS clipboard; the contract is still a
        // machine-readable typed failure, never raw text.
        assert_eq!(
            copied_json["error"]["code"].as_str(),
            Some("UNCLASSIFIED_FAILURE")
        );
        assert_eq!(copied_json["error"]["exitCode"].as_u64(), Some(1));
    }
    assert_output_has_no_canaries(&copied, &[secret]);
}

#[test]
#[allow(clippy::too_many_lines)]
fn strict_cli_validation_and_dotenv_conflict_regressions_fail_closed() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-validation-master-passphrase";
    let recovery = "blackbox-validation-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);

    json_success(&run_protected(
        &config_dir,
        master,
        &["validation-secret"],
        &["add", "baseline", "--value-stdin"],
    ));

    for (args, expected) in [
        (vec!["credential", "list", "--limit", "banana"], "--limit"),
        (vec!["credential", "list", "--limit", "0"], "--limit"),
        (
            vec!["credential", "edit", "baseline", "--rotate-days", "banana"],
            "--rotate-days",
        ),
        (
            vec![
                "credential",
                "move",
                "baseline",
                "--folder",
                "missing",
                "--expected-revision",
                "banana",
            ],
            "--expected-revision",
        ),
        (vec!["note", "list", "--limit", "banana"], "--limit"),
        (vec!["note", "list", "--limit", "0"], "--limit"),
        (
            vec![
                "folder",
                "create",
                "ValidationFolder",
                "--sort-order",
                "banana",
            ],
            "sort-order",
        ),
        (vec!["usage", "list", "--since", "not-a-time"], "since"),
        (vec!["usage", "list", "--until", "not-a-time"], "until"),
        (
            vec![
                "usage",
                "list",
                "--since",
                "2026-01-02T00:00:00Z",
                "--until",
                "2026-01-01T00:00:00Z",
            ],
            "since",
        ),
    ] {
        let output = run_protected(&config_dir, master, &[], &args);
        assert_usage_failure(&output, expected);
    }

    let definition_101 = format!(
        "{{\"customFields\":[{}]}}",
        (1..=101)
            .map(|index| format!(
                "{{\"key\":\"f{index:03}\",\"label\":\"Field {index:03}\",\"type\":\"text\",\"value\":\"v{index:03}\"}}"
            ))
            .collect::<Vec<_>>()
            .join(",")
    );
    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &[definition_101.as_str()],
            &[
                "credential",
                "create",
                "--name",
                "definition-101",
                "--definition-stdin",
            ],
        ),
        "100",
    );
    let bad_tag_definition =
        "{\"tags\":[\"visible-tag\",42],\"values\":{\"value\":\"tag-secret\"}}";
    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &[bad_tag_definition],
            &[
                "credential",
                "create",
                "--name",
                "definition-bad-tag",
                "--definition-stdin",
            ],
        ),
        "tags",
    );

    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "create", "Demo"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Demo", "dev"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Demo", "empty"],
    ));

    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &[],
            &[
                "env",
                "variable",
                "add",
                "Demo",
                "dev",
                "ARGV_SECRET",
                "--value",
                "secret-in-argv",
            ],
        ),
        "--value may be used only",
    );
    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &["stdin-value"],
            &[
                "env",
                "variable",
                "add",
                "Demo",
                "dev",
                "CONFLICTING",
                "--value",
                "plain",
                "--value-stdin",
                "--non-sensitive",
            ],
        ),
        "mutually exclusive",
    );
    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &["stdin-value"],
            &[
                "env",
                "variable",
                "add",
                "Demo",
                "dev",
                "MIXED_REFERENCE",
                "--credential-id",
                "baseline",
                "--field-key",
                "value",
                "--value-stdin",
            ],
        ),
        "mutually exclusive",
    );
    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &[],
            &[
                "env",
                "variable",
                "add",
                "Demo",
                "dev",
                "ORPHAN_FIELD",
                "--field-key",
                "value",
                "--value",
                "plain",
                "--non-sensitive",
            ],
        ),
        "--field-key requires --credential-id",
    );
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "PLAIN",
            "--value",
            "plain",
            "--non-sensitive",
        ],
    ));
    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &[],
            &[
                "env",
                "variable",
                "update",
                "Demo",
                "dev",
                "PLAIN",
                "--sensitive",
                "--non-sensitive",
            ],
        ),
        "mutually exclusive",
    );
    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &[],
            &[
                "env",
                "variable",
                "update",
                "Demo",
                "dev",
                "PLAIN",
                "--required",
                "--optional",
            ],
        ),
        "mutually exclusive",
    );

    let multiline_base64 = base64::engine::general_purpose::STANDARD.encode("line-one\nline-two");
    json_success(&run_protected(
        &config_dir,
        master,
        &[multiline_base64.as_str()],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "dev",
            "MULTILINE",
            "--value-stdin-base64",
        ],
    ));
    let shown_output = run_protected(
        &config_dir,
        master,
        &[],
        &["env", "show", "Demo", "dev", "--variables"],
    );
    let shown = json_success(&shown_output);
    let multiline = shown["items"]
        .as_array()
        .expect("variable items")
        .iter()
        .find(|item| item["name"].as_str() == Some("MULTILINE"))
        .expect("multiline variable");
    assert_eq!(multiline["sensitive"].as_bool(), Some(true));
    assert_output_has_no_canaries(&shown_output, &["line-one\nline-two"]);

    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &[],
            &[
                "run",
                "-p",
                "Demo",
                "-e",
                "empty",
                "--timeout-ms",
                "0",
                "--",
                "definitely-unused-child",
            ],
        ),
        "timeout",
    );

    let missing = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "empty",
            "--working-directory",
            dir.path().to_str().expect("utf8 working directory"),
            "--",
            "definitely-missing-trvaru-executable",
        ],
    );
    assert_eq!(missing.status.code(), Some(18));
    let missing_json = assert_compact_stdout_json(&missing);
    assert_eq!(
        missing_json["error"]["code"].as_str(),
        Some("EXECUTION_FAILED")
    );
    assert_eq!(missing_json["error"]["exitCode"].as_u64(), Some(18));

    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Demo", "imported"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "variable",
            "add",
            "Demo",
            "imported",
            "FROM_FILE",
            "--value",
            "old",
            "--non-sensitive",
        ],
    ));
    let atomic = dir.path().join("atomic.env");
    std::fs::write(&atomic, "ATOMIC_NEW=value\nFROM_FILE=conflicting-value\n")
        .expect("write dotenv fixture");
    let rejected = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "import",
            "Demo",
            "imported",
            atomic.to_str().expect("utf8 dotenv path"),
        ],
    );
    assert_usage_failure(&rejected, "conflicts with an existing variable");
    let rejection_text = String::from_utf8_lossy(&rejected.stdout);
    assert!(
        !rejection_text.contains("changed concurrently"),
        "pre-existing import conflicts must not be misreported as revision conflicts: {rejection_text}"
    );
    let after = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "show", "Demo", "imported", "--variables"],
    ));
    let names = after["items"]
        .as_array()
        .expect("variable items")
        .iter()
        .filter_map(|item| item["name"].as_str())
        .collect::<Vec<_>>();
    assert_eq!(names, vec!["FROM_FILE"], "reject import must be atomic");

    let invalid_mode = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "env",
            "import",
            "Demo",
            "imported",
            atomic.to_str().expect("utf8 dotenv path"),
            "--on-conflict",
            "bogus",
        ],
    );
    assert_usage_failure(&invalid_mode, "--on-conflict");
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered end-to-end save/list/preview/run/conflict evidence is clearer as one scenario.
fn saved_run_configuration_is_executable_without_child_and_rejects_conflicting_input() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-runconfig-master-passphrase";
    let recovery = "blackbox-runconfig-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "create", "Demo"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Demo", "dev"],
    ));

    #[cfg(windows)]
    let (shell, shell_args): (&str, Vec<&str>) = (
        "powershell",
        vec!["-NoProfile", "-Command", "Write-Output 'SAVED-RUN-CONFIG'"],
    );
    #[cfg(unix)]
    let (shell, shell_args): (&str, Vec<&str>) =
        ("/bin/sh", vec!["-c", "printf 'SAVED-RUN-CONFIG'"]);

    let mut create = vec![
        "run-config".to_owned(),
        "create".to_owned(),
        "Demo".to_owned(),
        "Saved".to_owned(),
        "--executable".to_owned(),
        shell.to_owned(),
    ];
    for argument in &shell_args {
        create.push(format!("--arg={argument}"));
    }
    create.push("--environment".to_owned());
    create.push("dev".to_owned());
    let create_refs = create.iter().map(String::as_str).collect::<Vec<_>>();
    json_success(&run_protected(&config_dir, master, &[], &create_refs));

    let working = dir
        .path()
        .to_str()
        .expect("utf8 working directory")
        .to_owned();
    let run = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "--run-config",
            "Saved",
            "--working-directory",
            &working,
            "--confirm",
        ],
    );
    assert!(
        run.status.success(),
        "saved run configuration failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let run_json = assert_compact_stdout_json(&run);
    assert_eq!(run_json["status"].as_str(), Some("completed"));
    assert!(
        run_json["stdout"]
            .as_str()
            .is_some_and(|stdout| stdout.contains("SAVED-RUN-CONFIG")),
        "saved configuration argv did not execute: {run_json}"
    );

    let mut trailing = vec![
        "run",
        "-p",
        "Demo",
        "--run-config",
        "Saved",
        "--working-directory",
        &working,
        "--confirm",
        "--",
        shell,
    ];
    trailing.extend(shell_args.iter().copied());
    assert_usage_failure(
        &run_protected(&config_dir, master, &[], &trailing),
        "authoritative",
    );
    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &[],
            &[
                "run",
                "-p",
                "Demo",
                "--run-config",
                "Saved",
                "--environment",
                "dev",
                "--working-directory",
                &working,
                "--confirm",
            ],
        ),
        "authoritative",
    );
    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &[],
            &[
                "run",
                "-p",
                "Demo",
                "--run-config",
                "Saved",
                "--timeout-ms",
                "1000",
                "--working-directory",
                &working,
                "--confirm",
            ],
        ),
        "authoritative",
    );
    assert_usage_failure(
        &run_protected(
            &config_dir,
            master,
            &[],
            &[
                "run",
                "-p",
                "Demo",
                "--run-config",
                "Saved",
                "--on-conflict",
                "lastWins",
                "--working-directory",
                &working,
                "--confirm",
            ],
        ),
        "authoritative",
    );
}

#[test]
fn run_configuration_rejects_contradictory_set_and_clear_flags_without_mutation() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-runconfig-flags-master-passphrase";
    let recovery = "blackbox-runconfig-flags-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "create", "Demo"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Demo", "dev"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run-config",
            "create",
            "Demo",
            "Saved",
            "--executable",
            "example-binary",
            "--environment",
            "dev",
        ],
    ));
    let before = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["run-config", "list", "Demo"],
    ));

    let contradictory: [&[&str]; 5] = [
        &["--arg", "alpha", "--clear-args"],
        &["--working-directory", "sub", "--clear-working-directory"],
        &["--timeout-ms", "1000", "--clear-timeout"],
        &["--on-conflict", "lastWins", "--clear-on-conflict"],
        &["--default", "--no-default"],
    ];
    for flags in contradictory {
        let mut args = vec!["run-config", "edit", "Demo", "Saved"];
        args.extend_from_slice(flags);
        let output = run_protected(&config_dir, master, &[], &args);
        assert_usage_failure(&output, flags[0]);
        let after = json_success(&run_protected(
            &config_dir,
            master,
            &[],
            &["run-config", "list", "Demo"],
        ));
        assert_eq!(
            after, before,
            "contradictory flags must not mutate: {flags:?}"
        );
    }

    // Each single alternative remains valid on its own.
    let valid: [&[&str]; 10] = [
        &["--arg", "alpha"],
        &["--clear-args"],
        &["--working-directory", "sub"],
        &["--clear-working-directory"],
        &["--timeout-ms", "1000"],
        &["--clear-timeout"],
        &["--on-conflict", "lastWins"],
        &["--clear-on-conflict"],
        &["--default"],
        &["--no-default"],
    ];
    for flags in valid {
        let mut args = vec!["run-config", "edit", "Demo", "Saved"];
        args.extend_from_slice(flags);
        json_success(&run_protected(&config_dir, master, &[], &args));
    }

    // `--default` is the only set/clear-capable create flag and stays valid alone.
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run-config",
            "create",
            "Demo",
            "Defaulted",
            "--executable",
            "example-binary",
            "--environment",
            "dev",
            "--default",
        ],
    ));
}

#[test]
#[allow(clippy::too_many_lines)] // Boundary evidence deliberately repeats dry-run and real execution assertions.
fn path_length_boundaries_have_consistent_dry_run_and_real_resolution() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-path-master-passphrase";
    let recovery = "blackbox-path-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "create", "Demo"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Demo", "dev"],
    ));

    #[cfg(windows)]
    let (base, executable, child_args): (String, &str, Vec<&str>) = {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        (
            format!(r"{root}\System32\WindowsPowerShell\v1.0"),
            "powershell",
            vec!["-NoProfile", "-Command", "exit 0"],
        )
    };
    #[cfg(unix)]
    let (base, executable, child_args): (String, &str, Vec<&str>) =
        ("/bin".to_owned(), "sh", vec!["-c", "exit 0"]);
    #[cfg(windows)]
    let separator = ';';
    #[cfg(unix)]
    let separator = ':';
    let path_at = |target: usize| {
        let filler_len = target
            .checked_sub(base.len() + 1)
            .expect("base executable directory fits boundary");
        format!("{base}{separator}{}", "x".repeat(filler_len))
    };
    let working = dir
        .path()
        .to_str()
        .expect("utf8 working directory")
        .to_owned();

    // PATH is functional, not incidental: values above the generic 4096-byte
    // inherited-variable bound must still resolve and execute. The platform
    // upper bound itself is unit-tested in modules::execution::process.
    for target in [4096usize, 4097usize, 16_384usize] {
        let path = path_at(target);
        assert_eq!(path.len(), target);
        let mut dry_args = vec![
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--working-directory",
            &working,
            "--confirm",
            "--dry-run",
            "--",
            executable,
        ];
        dry_args.extend(child_args.iter().copied());
        let dry = run_protected_with_env(
            &config_dir,
            master,
            &[],
            &dry_args,
            &[("PATH", path.as_str())],
        );
        assert!(dry.status.success());
        let dry_json = assert_compact_stdout_json(&dry);
        assert!(
            dry_json["resolvedExecutable"].as_str().is_some(),
            "{target}-byte PATH must remain resolvable: {dry_json}"
        );

        let mut real_args = vec![
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--working-directory",
            &working,
            "--confirm",
            "--",
            executable,
        ];
        real_args.extend(child_args.iter().copied());
        let real = run_protected_with_env(
            &config_dir,
            master,
            &[],
            &real_args,
            &[("PATH", path.as_str())],
        );
        assert!(
            real.status.success(),
            "{target}-byte PATH real execution failed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&real.stdout),
            String::from_utf8_lossy(&real.stderr)
        );
    }
}

#[test]
fn concurrent_project_root_writes_are_serialized_without_mapping_loss() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-roots-master-passphrase";
    let recovery = "blackbox-roots-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    let mut projects = Vec::new();
    for index in 0..6 {
        let name = format!("Root{index}");
        json_success(&run_protected(
            &config_dir,
            master,
            &[],
            &["project", "create", name.as_str()],
        ));
        let root = dir.path().join(format!("root-{index}"));
        std::fs::create_dir(&root).expect("create project root fixture");
        projects.push((name, root));
    }

    let mut failures = Vec::new();
    let config_ref = config_dir.as_path();
    std::thread::scope(|scope| {
        let handles = projects
            .iter()
            .map(|(name, root)| {
                scope.spawn(move || {
                    run_protected(
                        config_ref,
                        master,
                        &[],
                        &[
                            "project",
                            "root",
                            "set",
                            name.as_str(),
                            root.to_str().expect("utf8 root"),
                        ],
                    )
                })
            })
            .collect::<Vec<_>>();
        for (index, handle) in handles.into_iter().enumerate() {
            let output = handle.join().expect("project-root writer thread");
            if !output.status.success() {
                failures.push(format!(
                    "writer {index}: status {:?}, stdout {}, stderr {}",
                    output.status.code(),
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
        }
    });
    assert!(
        failures.is_empty(),
        "concurrent root writes failed: {failures:?}"
    );

    for (name, root) in &projects {
        let shown = json_success(&run_protected(
            &config_dir,
            master,
            &[],
            &["project", "root", "show", name.as_str()],
        ));
        let expected = std::fs::canonicalize(root)
            .expect("canonical root")
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            shown["path"].as_str(),
            Some(expected.as_str()),
            "mapping for {name} was lost or corrupted"
        );
    }
}

#[test]
fn concurrent_readers_and_writers_never_report_authentication_failure() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-concurrent-master-passphrase";
    let recovery = "blackbox-concurrent-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);

    let mut successful_writes = 0u64;
    for round in 0..4 {
        let outcomes = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for index in 0..3 {
                let config_ref = config_dir.as_path();
                handles.push(scope.spawn(move || {
                    let name = format!("concurrent-{round}-{index}");
                    (
                        "write",
                        run_protected(
                            config_ref,
                            master,
                            &["concurrent-value"],
                            &["add", name.as_str(), "--value-stdin"],
                        ),
                    )
                }));
            }
            for _ in 0..4 {
                let config_ref = config_dir.as_path();
                handles
                    .push(scope.spawn(move || {
                        ("read", run_protected(config_ref, master, &[], &["list"]))
                    }));
            }
            handles
                .into_iter()
                .map(|handle| handle.join().expect("concurrent CLI worker"))
                .collect::<Vec<_>>()
        });
        for (kind, output) in outcomes {
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                !stdout.contains("AUTHENTICATION_FAILED"),
                "{kind} reported a spurious authentication failure: {stdout}"
            );
            if kind == "read" {
                assert!(output.status.success(), "concurrent read failed: {stdout}");
            } else if output.status.success() {
                successful_writes += 1;
            } else {
                assert!(
                    stdout.contains("REVISION_CONFLICT"),
                    "unexpected concurrent writer failure: {stdout}"
                );
            }
        }
    }

    let listed = json_success(&run_protected(&config_dir, master, &[], &["list"]));
    assert_eq!(
        listed["total"].as_u64(),
        Some(successful_writes),
        "a concurrent write was lost or duplicated"
    );
}

/// Cross-process mixed workload over one vault: managed runs whose child
/// succeeds, managed runs whose child fails, usage reads, and credential
/// writes all contend for the same encrypted revision. A process may complete
/// or return a structured contention error, but it must never panic (exit
/// 101). Afterwards every execution must be terminal, with no stale active
/// rows and no duplicated event identity or sequence.
#[allow(clippy::too_many_lines)] // One ordered stress scenario per worker count.
fn mixed_workload_leaves_coherent_history(workers: usize) {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-mixed-master-passphrase";
    let recovery = "blackbox-mixed-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    let working = dir.path().join("work");
    std::fs::create_dir_all(&working).expect("create working directory");
    let working = working.to_str().expect("utf8 working directory").to_owned();
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["project", "create", "Mixed"],
    ));
    json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["env", "create", "Mixed", "dev"],
    ));

    let outcomes = std::thread::scope(|scope| {
        let handles = (0..workers)
            .map(|worker| {
                let config_dir = config_dir.as_path();
                let working = working.as_str();
                scope.spawn(move || {
                    let child = env!("CARGO_BIN_EXE_trvaru");
                    let mut results = Vec::new();
                    results.push((
                        "run-ok",
                        run_protected(
                            config_dir,
                            master,
                            &[],
                            &[
                                "run",
                                "-p",
                                "Mixed",
                                "-e",
                                "dev",
                                "--confirm",
                                "--working-directory",
                                working,
                                "--",
                                child,
                                "--version",
                            ],
                        ),
                    ));
                    results.push((
                        "run-fail",
                        run_protected(
                            config_dir,
                            master,
                            &[],
                            &[
                                "run",
                                "-p",
                                "Mixed",
                                "-e",
                                "dev",
                                "--confirm",
                                "--working-directory",
                                working,
                                "--",
                                child,
                                "--definitely-invalid",
                            ],
                        ),
                    ));
                    results.push((
                        "read",
                        run_protected(config_dir, master, &[], &["usage", "list", "--executions"]),
                    ));
                    let name = format!("mixed-{worker}");
                    results.push((
                        "write",
                        run_protected(
                            config_dir,
                            master,
                            &["mixed-value"],
                            &["add", name.as_str(), "--value-stdin"],
                        ),
                    ));
                    results
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("mixed workload worker"))
            .collect::<Vec<_>>()
    });

    let mut successful_run_ids = Vec::new();
    for (kind, output) in &outcomes {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_ne!(
            output.status.code(),
            Some(101),
            "{kind} panicked\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(
            !stderr.contains("panicked"),
            "{kind} panicked\nstderr:\n{stderr}"
        );
        match *kind {
            "run-ok" => {
                assert!(
                    output.status.success(),
                    "successful child run failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
                );
                let value = json_value(output);
                assert_eq!(value["status"].as_str(), Some("completed"));
                successful_run_ids.push(
                    value["executionId"]
                        .as_str()
                        .expect("successful run execution id")
                        .to_owned(),
                );
            }
            "run-fail" => {
                assert_eq!(
                    output.status.code(),
                    Some(2),
                    "failing child must surface its code\nstdout:\n{stdout}\nstderr:\n{stderr}"
                );
                assert_eq!(json_value(output)["status"].as_str(), Some("failed"));
            }
            "read" => {
                assert!(
                    output.status.success(),
                    "usage read failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
                );
                let _ = json_value(output);
            }
            "write" => {
                if !output.status.success() {
                    let value = json_value(output);
                    assert!(
                        value.pointer("/error/code").is_some(),
                        "write failure must be a structured contention result: {value}"
                    );
                }
            }
            other => panic!("unknown workload kind {other}"),
        }
    }

    let executions = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions", "--limit", "200"],
    ));
    let items = executions["items"].as_array().expect("execution items");
    for execution_id in &successful_run_ids {
        let item = items
            .iter()
            .find(|item| item["id"].as_str() == Some(execution_id.as_str()))
            .unwrap_or_else(|| panic!("successful run {execution_id} must have a record"));
        assert!(
            item["completedAt"].as_str().is_some(),
            "successful run {execution_id} must have a terminal record: {item}"
        );
    }
    assert!(
        items.iter().all(|item| {
            matches!(
                item["status"].as_str(),
                Some(
                    "completed"
                        | "failed"
                        | "denied"
                        | "timed-out"
                        | "cancelled"
                        | "terminated"
                        | "interrupted"
                )
            )
        }),
        "every execution must be terminal: {executions}"
    );

    let active = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--active"],
    ));
    assert_eq!(
        active["total"].as_u64(),
        Some(0),
        "stale active rows: {active}"
    );

    // Walk every event page: identity and per-execution sequence must be
    // unique, so retries never committed an event twice.
    let mut event_ids = std::collections::HashSet::new();
    let mut sequences = std::collections::HashSet::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut args = vec!["usage", "list", "--limit", "200"];
        if let Some(cursor) = cursor.as_deref() {
            args.push("--cursor");
            args.push(cursor);
        }
        let page = json_success(&run_protected(&config_dir, master, &[], &args));
        for event in page["items"].as_array().expect("event items") {
            let id = event["id"].as_str().expect("event id").to_owned();
            assert!(event_ids.insert(id.clone()), "duplicate event {id}");
            if let Some(execution_id) = event["executionId"].as_str() {
                let sequence = event["sequence"].as_u64().expect("event sequence");
                assert!(
                    sequences.insert((execution_id.to_owned(), sequence)),
                    "duplicate sequence {sequence} for {execution_id}"
                );
            }
        }
        cursor = page["nextCursor"].as_str().map(str::to_owned);
        if cursor.is_none() {
            break;
        }
    }
}

#[test]
fn mixed_workload_at_four_workers_leaves_coherent_history() {
    mixed_workload_leaves_coherent_history(4);
}

#[test]
fn mixed_workload_at_twelve_workers_leaves_coherent_history() {
    mixed_workload_leaves_coherent_history(12);
}

#[test]
fn windows_configuration_falls_back_to_appdata_when_home_is_absent() {
    #[cfg(not(windows))]
    {
        // Environment-variable fallback is Windows-specific.
    }
    #[cfg(windows)]
    {
        let _serial = blackbox_serial();
        let dir = TestDir::new();
        let artifact_dir = dir.path().join("artifacts");
        let appdata = dir.path().join("appdata");
        std::fs::create_dir_all(&artifact_dir).expect("create artifact directory");
        // %APPDATA% always exists on Windows; the Trvaru subdirectory does not.
        std::fs::create_dir_all(&appdata).expect("create appdata directory");
        let data_file = artifact_dir.join("trvaru.vault");
        let key_file = artifact_dir.join("trvaru.key");
        let recovery_file = artifact_dir.join("trvaru.recovery");
        let master = "blackbox-appdata-master-passphrase";
        let recovery = "blackbox-appdata-recovery-passphrase";

        let mut child = Command::new(env!("CARGO_BIN_EXE_trvaru"))
            .args([
                "init",
                "--json",
                "--non-interactive",
                "--datastore",
                "file",
                "--data-file",
                data_file.to_str().expect("utf8 data path"),
                "--key-file",
                key_file.to_str().expect("utf8 key path"),
                "--recovery-file",
                recovery_file.to_str().expect("utf8 recovery path"),
                "--vault-name",
                "Personal",
                "--profile",
                "default",
            ])
            // No explicit --config-dir: the production default must not be a
            // path relative to the process working directory.
            .env_remove("HOME")
            .env_remove("XDG_CONFIG_HOME")
            .env("APPDATA", &appdata)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn trvaru");
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(framed_input(master, recovery).as_bytes())
            .expect("write frames");
        drop(child.stdin.take());
        let output = child.wait_with_output().expect("wait for trvaru");
        assert!(
            output.status.success(),
            "stdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let registry = appdata.join("Trvaru").join("profiles.json");
        assert!(
            registry.is_file(),
            "profile registry must live beside the default artifacts, not in a cwd-relative directory: {}",
            registry.display()
        );
        let registry_json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&registry).expect("read registry"))
                .expect("registry JSON");
        assert_eq!(registry_json["current"].as_str(), Some("default"));
    }
}

fn run_init_with_paths(
    data_file: &Path,
    key_file: &Path,
    recovery_file: &Path,
    config_dir: &Path,
    master: &str,
    recovery: &str,
) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "init",
            "--json",
            "--non-interactive",
            "--datastore",
            "file",
            "--data-file",
            data_file.to_str().expect("utf8 data path"),
            "--key-file",
            key_file.to_str().expect("utf8 key path"),
            "--recovery-file",
            recovery_file.to_str().expect("utf8 recovery path"),
            "--config-dir",
            config_dir.to_str().expect("utf8 config path"),
            "--vault-name",
            "Personal",
            "--profile",
            "default",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn init command");
    child
        .stdin
        .as_mut()
        .expect("init stdin")
        .write_all(framed_input(master, recovery).as_bytes())
        .expect("write init frames");
    drop(child.stdin.take());
    child.wait_with_output().expect("wait for init")
}

#[test]
fn initialization_rejects_overlong_final_components_before_creating_artifacts() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let case = dir.path().join("overlong-case");
    std::fs::create_dir(&case).expect("create case directory");
    let long_name = "x".repeat(256);
    let output = run_init_with_paths(
        &case.join(&long_name),
        &case.join("trvaru.key"),
        &case.join("trvaru.recovery"),
        &dir.path().join("config-overlong"),
        "blackbox-overlong-master",
        "blackbox-overlong-recovery",
    );
    assert_usage_failure(&output, "too long");
    assert_eq!(
        std::fs::read_dir(&case)
            .expect("read case directory")
            .count(),
        0,
        "invalid initialization created artifact files"
    );
}

#[cfg(windows)]
#[test]
fn windows_initialization_rejects_hostile_final_components_before_creating_artifacts() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    for (index, name) in [
        "NUL",
        "CON",
        "trvaru.",
        "trvaru ",
        "trvaru:stream",
        "bad\u{1}name",
    ]
    .iter()
    .enumerate()
    {
        let case = dir.path().join(format!("invalid-{index}"));
        std::fs::create_dir(&case).expect("create case directory");
        let output = run_init_with_paths(
            &case.join(name),
            &case.join("trvaru.key"),
            &case.join("trvaru.recovery"),
            &dir.path().join(format!("config-{index}")),
            "blackbox-invalid-master",
            "blackbox-invalid-recovery",
        );
        assert_usage_failure(&output, "path");
        assert_eq!(
            std::fs::read_dir(&case)
                .expect("read case directory")
                .count(),
            0,
            "invalid initialization created artifact files for {name:?}"
        );
    }
}

#[test]
fn initialization_creates_exactly_one_missing_artifact_directory_owner_only() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let parent = dir.path().join("fresh-parent");
    std::fs::create_dir(&parent).expect("create real parent");
    let artifact_dir = parent.join("new-artifact-directory");
    assert!(!artifact_dir.exists());
    let output = run_init_with_paths(
        &artifact_dir.join("trvaru.vault"),
        &artifact_dir.join("trvaru.key"),
        &artifact_dir.join("trvaru.recovery"),
        &dir.path().join("fresh-config"),
        "blackbox-fresh-master",
        "blackbox-fresh-recovery",
    );
    assert!(
        output.status.success(),
        "fresh-directory initialization failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_compact_stdout_json(&output);
    for name in [
        "trvaru.vault",
        "trvaru.key",
        "trvaru.recovery",
        "trvaru.key.database-anchor",
        "trvaru.recovery.database-anchor",
    ] {
        assert!(
            artifact_dir.join(name).is_file(),
            "missing initialized artifact {name}"
        );
    }
}

#[cfg(windows)]
#[test]
fn windows_initialization_supports_verbatim_hardlink_validation_at_long_path_boundary() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-longpath-master";
    let recovery = "blackbox-longpath-recovery";
    let long_root = dir.path().join("long-root");
    std::fs::create_dir(&long_root).expect("create long-path root");
    // With fixed artifact names, recovery.kit.database-anchor is the longest
    // artifact at base_len + 1 + 28. A 227-byte base therefore reproduces the
    // exact 256-character normal-path boundary that previously made fsutil
    // fail the 260-character verbatim validation path after mutation.
    let base_target_len = 227usize;
    let root_len = long_root.as_os_str().len();
    let filler_len = base_target_len
        .checked_sub(root_len + 1)
        .expect("test root leaves room for long-path fixture");
    let artifact_dir = long_root.join("x".repeat(filler_len));
    assert_eq!(artifact_dir.as_os_str().len(), base_target_len);
    assert_eq!(
        artifact_dir
            .join("recovery.kit.database-anchor")
            .as_os_str()
            .len(),
        256
    );

    let config_dir = dir.path().join("longpath-config");
    let output = run_init_with_paths(
        &artifact_dir.join("data.kvx"),
        &artifact_dir.join("owner.key"),
        &artifact_dir.join("recovery.kit"),
        &config_dir,
        master,
        recovery,
    );
    assert!(
        output.status.success(),
        "long-path initialization failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_compact_stdout_json(&output);
    for name in [
        "data.kvx",
        "owner.key",
        "owner.key.database-anchor",
        "recovery.kit",
        "recovery.kit.database-anchor",
    ] {
        assert!(
            artifact_dir.join(name).is_file(),
            "missing long-path artifact {name}"
        );
    }
    let verify = run_protected(&config_dir, master, &[], &["auth", "verify"]);
    assert!(
        verify.status.success(),
        "long-path verify failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&verify.stdout),
        String::from_utf8_lossy(&verify.stderr)
    );
}

#[test]
fn protected_stdin_places_optional_mongodb_uri_after_the_passphrase() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-frame-order-master-passphrase";
    let recovery = "blackbox-frame-order-recovery-passphrase";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    let verify = run_protected(
        &config_dir,
        master,
        &["mongodb://127.0.0.1:27017"],
        &["auth", "verify", "--database-url-stdin"],
    );
    assert!(
        verify.status.success(),
        "passphrase-first MongoDB frame ordering failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&verify.stdout),
        String::from_utf8_lossy(&verify.stderr)
    );
    let json = assert_compact_stdout_json(&verify);
    assert_eq!(json["passphraseAuthenticated"], true);
    assert_eq!(json["bindingVerified"], true);
    assert_eq!(json["databaseAccessVerified"], true);
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered missing-key/structural/authenticated evidence keeps setup and assertions explicit.
fn workspace_verify_with_passphrase_but_no_owner_key_fails_nonzero() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-workspace-verify-master-canary-003";
    let recovery = "blackbox-workspace-verify-recovery-canary-003";
    let workspace = dir.path().join("verify-workspace");
    let create_frames = format!("{master}\n{master}\n{recovery}\n{recovery}\n");
    let created = run_with_frames(
        &[
            "workspace",
            "create",
            "--json",
            "--passphrase-stdin",
            "--path",
            workspace.to_str().expect("utf8 workspace path"),
            "--label",
            "Verify",
            "--vault-name",
            "Personal",
        ],
        create_frames.as_bytes(),
    );
    assert!(
        created.status.success(),
        "workspace create failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&created.stdout),
        String::from_utf8_lossy(&created.stderr)
    );
    assert!(workspace.join("keys").join("owner.key").is_file());

    // Simulate a transferred workspace whose separate owner key is absent
    // (the revision anchor stays, as in an encrypted export): requested
    // authenticated verification must fail nonzero with the owner-key
    // recovery instruction, never silent structural success.
    let key_file = workspace.join("keys").join("owner.key");
    let parked = dir.path().join("parked-owner.key");
    std::fs::rename(&key_file, &parked).expect("park owner key");
    let verify_frames = format!("{master}\n");
    let missing_key = run_with_frames(
        &[
            "workspace",
            "verify",
            "--json",
            "--passphrase-stdin",
            workspace.to_str().expect("utf8 workspace path"),
        ],
        verify_frames.as_bytes(),
    );
    assert!(
        !missing_key.status.success(),
        "missing-key authenticated verify must exit nonzero\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&missing_key.stdout),
        String::from_utf8_lossy(&missing_key.stderr)
    );
    let missing_stdout = String::from_utf8(missing_key.stdout.clone()).expect("stdout utf8");
    assert!(missing_stdout.contains("\"ok\":false"), "{missing_stdout}");
    assert!(
        missing_stdout.contains("\"unlocked\":false"),
        "{missing_stdout}"
    );
    assert!(
        missing_stdout.contains("\"authenticated\":false"),
        "{missing_stdout}"
    );
    assert!(
        missing_stdout.contains("\"mode\":\"authenticated\""),
        "{missing_stdout}"
    );
    assert!(
        missing_stdout.contains(
            "no owner key was found; restore it, pass its path, or register its location"
        ),
        "{missing_stdout}"
    );
    assert_output_has_no_canaries(&missing_key, &[master, recovery]);

    // Without a passphrase, structural-only verification still succeeds and
    // is machine-readably labeled as structural.
    let structural = run_with_frames(
        &[
            "workspace",
            "verify",
            "--json",
            workspace.to_str().expect("utf8 workspace path"),
        ],
        b"",
    );
    assert!(
        structural.status.success(),
        "structural verify failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&structural.stdout),
        String::from_utf8_lossy(&structural.stderr)
    );
    let structural_stdout = String::from_utf8(structural.stdout.clone()).expect("stdout utf8");
    assert!(
        structural_stdout.contains("\"ok\":true"),
        "{structural_stdout}"
    );
    assert!(
        structural_stdout.contains("\"mode\":\"structural\""),
        "{structural_stdout}"
    );
    assert!(
        structural_stdout.contains("\"authenticated\":false"),
        "{structural_stdout}"
    );

    // With the key restored, authenticated verification passes and reports
    // the authenticated mode.
    std::fs::rename(&parked, &key_file).expect("restore owner key");
    let authenticated = run_with_frames(
        &[
            "workspace",
            "verify",
            "--json",
            "--passphrase-stdin",
            workspace.to_str().expect("utf8 workspace path"),
        ],
        verify_frames.as_bytes(),
    );
    assert!(
        authenticated.status.success(),
        "authenticated verify failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&authenticated.stdout),
        String::from_utf8_lossy(&authenticated.stderr)
    );
    let authenticated_stdout =
        String::from_utf8(authenticated.stdout.clone()).expect("stdout utf8");
    assert!(
        authenticated_stdout.contains("\"authenticated\":true"),
        "{authenticated_stdout}"
    );
    assert!(
        authenticated_stdout.contains("\"mode\":\"authenticated\""),
        "{authenticated_stdout}"
    );
    assert!(
        authenticated_stdout.contains("\"unlocked\":true"),
        "{authenticated_stdout}"
    );
    assert_output_has_no_canaries(&authenticated, &[master, recovery]);
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered paging evidence keeps seeding and page assertions explicit.
fn credential_list_paginates_past_one_hundred_without_silent_truncation() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let config_dir = init_adapter_vault(&dir);
    let config = config_arg(&config_dir);
    let pass = ADAPTER_MASTER;

    // Seed 102 credentials sequentially through the legacy add route.
    let names = (0..102)
        .map(|index| format!("pagecred-{index:03}"))
        .collect::<Vec<_>>();
    for name in &names {
        let created = run_with_frames(
            &[
                "add",
                name,
                "--passphrase-stdin",
                "--value-stdin",
                "--config-dir",
                &config,
                "--json",
            ],
            &frames_for(pass, &[&format!("{name}-value")]),
        );
        assert!(
            created.status.success(),
            "seed create {name} failed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&created.stdout),
            String::from_utf8_lossy(&created.stderr)
        );
    }

    // Page 1: total reported, continuation explicit, exactly 100 items.
    let page1 = run_protected(
        &config_dir,
        pass,
        &[],
        &["credential", "list", "--limit", "100"],
    );
    assert!(
        page1.status.success(),
        "credential list page 1 failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&page1.stdout),
        String::from_utf8_lossy(&page1.stderr)
    );
    let page1_json = assert_compact_stdout_json(&page1);
    assert_eq!(page1_json["total"].as_u64(), Some(102));
    assert_eq!(page1_json["hasMore"].as_bool(), Some(true));
    assert_eq!(page1_json["nextOffset"].as_u64(), Some(100));
    let page1_items = page1_json["items"].as_array().expect("page 1 items");
    assert_eq!(page1_items.len(), 100);
    let page1_names = page1_items
        .iter()
        .filter_map(|item| item["name"].as_str().map(str::to_owned))
        .collect::<std::collections::HashSet<_>>();

    // Page 2 via --offset: the remaining 2 rows, no overlap, final page.
    let page2 = run_protected(
        &config_dir,
        pass,
        &[],
        &["credential", "list", "--limit", "100", "--offset", "100"],
    );
    assert!(
        page2.status.success(),
        "credential list page 2 failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&page2.stdout),
        String::from_utf8_lossy(&page2.stderr)
    );
    let page2_json = assert_compact_stdout_json(&page2);
    assert_eq!(page2_json["total"].as_u64(), Some(102));
    assert_eq!(page2_json["hasMore"].as_bool(), Some(false));
    assert!(page2_json["nextOffset"].is_null());
    let page2_names = page2_json["items"]
        .as_array()
        .expect("page 2 items")
        .iter()
        .filter_map(|item| item["name"].as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    assert_eq!(page2_names.len(), 2);
    for name in &page2_names {
        assert!(
            !page1_names.contains(name),
            "pages must not overlap: {name}"
        );
    }

    // The union of both pages is the full seeded set.
    let mut union = page1_names.iter().cloned().collect::<Vec<_>>();
    union.extend(page2_names.iter().cloned());
    union.sort();
    let mut expected = names.clone();
    expected.sort();
    assert_eq!(union, expected);

    // Human output states the continuation instead of truncating silently.
    let human = run_protected_no_json(
        &config_dir,
        pass,
        &[],
        &["credential", "list", "--limit", "100"],
    );
    assert!(human.status.success());
    let human_stdout = String::from_utf8(human.stdout.clone()).expect("stdout utf8");
    assert!(
        human_stdout.contains("and 2 more (showing 100 of 102)"),
        "human list must show a continuation marker:\n{human_stdout}"
    );
    assert!(
        human_stdout.contains("--offset 100"),
        "human list must name the next page offset:\n{human_stdout}"
    );

    // ls machine output carries the same continuation fields and pages.
    let ls1 = assert_compact_stdout_json(&run_protected(
        &config_dir,
        pass,
        &[],
        &["ls", "--limit", "100"],
    ));
    assert_eq!(ls1["total"].as_u64(), Some(102));
    assert_eq!(ls1["hasMore"].as_bool(), Some(true));
    assert_eq!(ls1["nextOffset"].as_u64(), Some(100));
    let ls2 = assert_compact_stdout_json(&run_protected(
        &config_dir,
        pass,
        &[],
        &["ls", "--limit", "100", "--offset", "100"],
    ));
    assert_eq!(ls2["hasMore"].as_bool(), Some(false));
    assert!(ls2["nextOffset"].is_null());
    let ls_union = ls1["names"]
        .as_array()
        .expect("ls page 1 names")
        .iter()
        .chain(ls2["names"].as_array().expect("ls page 2 names").iter())
        .filter_map(|value| value.as_str().map(str::to_owned))
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(ls_union.len(), 102);

    // Malformed and out-of-range offsets fail as usage errors, never silently.
    for bad in ["banana", "-1"] {
        let rejected = run_protected(
            &config_dir,
            pass,
            &[],
            &["credential", "list", "--offset", bad],
        );
        assert!(
            !rejected.status.success(),
            "--offset {bad} must be rejected"
        );
        let envelope = error_envelope(&rejected);
        assert_eq!(envelope["error"]["code"].as_str(), Some("USAGE_ERROR"));
    }
    let beyond = run_protected(
        &config_dir,
        pass,
        &[],
        &["credential", "list", "--offset", "1000001"],
    );
    assert!(
        !beyond.status.success(),
        "offset beyond the engine bound must be rejected"
    );
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered keyless/keyed/plain import evidence keeps the exit contract explicit.
fn workspace_import_open_without_owner_key_reports_imported_not_opened() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-workspace-import-master-canary-004";
    let recovery = "blackbox-workspace-import-recovery-canary-004";
    let workspace = dir.path().join("import-source");
    let create_frames = format!("{master}\n{master}\n{recovery}\n{recovery}\n");
    let created = run_with_frames(
        &[
            "workspace",
            "create",
            "--json",
            "--passphrase-stdin",
            "--path",
            workspace.to_str().expect("utf8 workspace path"),
            "--label",
            "Import source",
            "--vault-name",
            "Personal",
        ],
        create_frames.as_bytes(),
    );
    assert!(
        created.status.success(),
        "workspace create failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&created.stdout),
        String::from_utf8_lossy(&created.stderr)
    );
    let owner_key = workspace.join("keys").join("owner.key");
    assert!(
        owner_key.is_file(),
        "the separately stored owner key must remain outside the archive"
    );

    let archive = dir.path().join("import-source.zip");
    let exported = run_with_frames(
        &[
            "workspace",
            "export",
            "--json",
            "--workspace",
            workspace.to_str().expect("utf8 workspace path"),
            "--mode",
            "encrypted",
            archive.to_str().expect("utf8 archive path"),
        ],
        b"",
    );
    assert!(
        exported.status.success(),
        "workspace export failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&exported.stdout),
        String::from_utf8_lossy(&exported.stderr)
    );
    assert!(archive.is_file());

    // The key stays separately stored: park it outside the workspace so
    // local key discovery cannot find the source copy either. The
    // destination machine in the reported scenario never had it.
    let parked_owner_key = dir.path().join("parked-owner.key");
    std::fs::rename(&owner_key, &parked_owner_key).expect("park owner key outside workspace");
    assert!(!owner_key.exists());

    // The reported transfer scenario: --open requested, but the separately
    // stored owner key is not supplied on this machine.
    let keyless_destination = dir.path().join("imported-keyless");
    let keyless = run_with_frames(
        &[
            "workspace",
            "import",
            "--json",
            "--open",
            "--destination",
            keyless_destination.to_str().expect("utf8 destination"),
            archive.to_str().expect("utf8 archive path"),
        ],
        b"",
    );
    assert_eq!(
        keyless.status.code(),
        Some(10),
        "requested-open import without a key must exit with the authentication class\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&keyless.stdout),
        String::from_utf8_lossy(&keyless.stderr)
    );
    assert!(
        keyless_destination.join("manifest.json").is_file(),
        "extracted files must be preserved even though activation did not happen"
    );
    assert!(
        keyless_destination
            .join("storage")
            .join("data.db")
            .is_file(),
        "the encrypted container must be preserved"
    );
    let keyless_json = assert_compact_stdout_json(&keyless);
    assert_eq!(keyless_json["status"].as_str(), Some("imported-not-opened"));
    assert_eq!(keyless_json["activationRequested"].as_bool(), Some(true));
    assert_eq!(keyless_json["activated"].as_bool(), Some(false));
    assert_eq!(keyless_json["opened"].as_bool(), Some(false));
    assert_eq!(keyless_json["ownerKeyPresent"].as_bool(), Some(false));
    assert_eq!(
        keyless_json["activationFailure"].as_str(),
        Some("missing-owner-key")
    );
    assert_output_has_no_canaries(&keyless, &[master, recovery]);

    // Human output says the same thing in plain language and names the
    // follow-up owner-key command with this destination.
    let keyless_text_destination = dir.path().join("imported-keyless-text");
    let keyless_text = run_with_frames(
        &[
            "workspace",
            "import",
            "--open",
            "--destination",
            keyless_text_destination
                .to_str()
                .expect("utf8 text destination"),
            archive.to_str().expect("utf8 archive path"),
        ],
        b"",
    );
    assert_eq!(keyless_text.status.code(), Some(10));
    assert!(
        keyless_text_destination.join("manifest.json").is_file(),
        "human-mode keyless import must also preserve files"
    );
    let keyless_text_stdout = String::from_utf8(keyless_text.stdout.clone()).expect("stdout utf8");
    assert!(
        keyless_text_stdout.contains("Workspace imported but not opened."),
        "human output must state the imported-but-not-opened outcome:\n{keyless_text_stdout}"
    );
    assert!(
        keyless_text_stdout.contains("Status: imported-not-opened"),
        "human output must carry the machine-readable status:\n{keyless_text_stdout}"
    );
    assert!(
        keyless_text_stdout.contains("workspace locate-key <owner-key-path> --workspace"),
        "human output must give the owner-key follow-up command:\n{keyless_text_stdout}"
    );
    assert!(
        keyless_text_stdout.contains(keyless_text_destination.to_str().expect("utf8 destination")),
        "follow-up command must name the imported destination:\n{keyless_text_stdout}"
    );
    assert_output_has_no_canaries(&keyless_text, &[master, recovery]);

    // A plain import (no --open) is a complete success at exit 0.
    let plain_destination = dir.path().join("imported-plain");
    let plain = run_with_frames(
        &[
            "workspace",
            "import",
            "--json",
            "--destination",
            plain_destination.to_str().expect("utf8 plain destination"),
            archive.to_str().expect("utf8 archive path"),
        ],
        b"",
    );
    assert!(
        plain.status.success(),
        "plain import must succeed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&plain.stdout),
        String::from_utf8_lossy(&plain.stderr)
    );
    let plain_json = assert_compact_stdout_json(&plain);
    assert_eq!(plain_json["status"].as_str(), Some("imported"));
    assert_eq!(plain_json["keySupplied"].as_bool(), Some(false));
    assert!(plain_json["keyNote"].is_null());
    assert_eq!(plain_json["activationRequested"].as_bool(), Some(false));
    assert_eq!(plain_json["activated"].as_bool(), Some(false));
    assert_eq!(plain_json["opened"].as_bool(), Some(false));
    assert!(plain_json["activationFailure"].is_null());

    // Import-only with --key: the key is deliberately NOT registered or
    // selected. Exit stays 0 (files imported), but the result must say so
    // and name locate-key as the next step; authenticated verification
    // still cannot see the key until it is registered.
    let import_only_destination = dir.path().join("imported-key-only");
    let import_only = run_with_frames(
        &[
            "workspace",
            "import",
            "--json",
            "--key",
            parked_owner_key.to_str().expect("utf8 owner key path"),
            "--destination",
            import_only_destination
                .to_str()
                .expect("utf8 import-only destination"),
            archive.to_str().expect("utf8 archive path"),
        ],
        b"",
    );
    assert!(
        import_only.status.success(),
        "import-only with --key must succeed as a plain import\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&import_only.stdout),
        String::from_utf8_lossy(&import_only.stderr)
    );
    let import_only_json = assert_compact_stdout_json(&import_only);
    assert_eq!(import_only_json["status"].as_str(), Some("imported"));
    assert_eq!(import_only_json["keySupplied"].as_bool(), Some(true));
    assert_eq!(import_only_json["ownerKeyPresent"].as_bool(), Some(false));
    assert_eq!(import_only_json["activated"].as_bool(), Some(false));
    let key_note = import_only_json["keyNote"]
        .as_str()
        .expect("import-only --key must carry an explicit keyNote");
    assert!(
        key_note.contains("not registered or selected"),
        "keyNote must state the key was not registered: {key_note}"
    );
    assert!(
        key_note.contains(&import_only_destination.to_string_lossy().into_owned()),
        "keyNote must name the imported destination: {key_note}"
    );
    assert_output_has_no_canaries(&import_only, &[master, recovery]);

    // Human output says the same contract and names the follow-up command.
    let import_only_text_destination = dir.path().join("imported-key-only-text");
    let import_only_text = run_with_frames(
        &[
            "workspace",
            "import",
            "--key",
            parked_owner_key.to_str().expect("utf8 owner key path"),
            "--destination",
            import_only_text_destination
                .to_str()
                .expect("utf8 import-only text destination"),
            archive.to_str().expect("utf8 archive path"),
        ],
        b"",
    );
    assert!(import_only_text.status.success());
    let import_only_text_stdout =
        String::from_utf8(import_only_text.stdout.clone()).expect("stdout utf8");
    assert!(
        import_only_text_stdout.contains("supplied --key was not registered or selected"),
        "text output must state the key was not registered:\n{import_only_text_stdout}"
    );
    assert!(
        import_only_text_stdout.contains("workspace locate-key <owner-key-path> --workspace"),
        "text output must name the locate-key next step:\n{import_only_text_stdout}"
    );

    // The key is still invisible to authenticated verification until the
    // operator registers it: requested authentication fails nonzero, and
    // the owner-key check reports that no registered key was found.
    let verify_frames_import_only = format!("{master}\n");
    let unverified = run_with_frames(
        &[
            "workspace",
            "verify",
            "--json",
            "--passphrase-stdin",
            import_only_destination.to_str().expect("utf8 destination"),
        ],
        verify_frames_import_only.as_bytes(),
    );
    assert!(
        !unverified.status.success(),
        "import-only --key must not make authenticated verification pass\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&unverified.stdout),
        String::from_utf8_lossy(&unverified.stderr)
    );
    let unverified_stdout = String::from_utf8(unverified.stdout.clone()).expect("stdout utf8");
    assert!(
        unverified_stdout.contains("no owner key was found"),
        "verification must report the unregistered key as not found:\n{unverified_stdout}"
    );

    // Registering the supplied key location is the supported next step:
    // locate-key resolves it against the imported workspace, and the next
    // authenticated verification passes.
    let located = run_with_frames(
        &[
            "workspace",
            "locate-key",
            "--json",
            "--workspace",
            import_only_destination.to_str().expect("utf8 destination"),
            parked_owner_key.to_str().expect("utf8 owner key path"),
        ],
        b"",
    );
    assert!(
        located.status.success(),
        "locate-key must register the supplied owner key\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&located.stdout),
        String::from_utf8_lossy(&located.stderr)
    );
    let located_json = assert_compact_stdout_json(&located);
    assert_eq!(located_json["matchesWorkspace"].as_bool(), Some(true));
    // Registration alone does not authenticate the workspace: verify now
    // resolves the registered key (owner-key check passes) but the
    // imported workspace still has no machine-local anchor beside the
    // key, so the supported open step must run first. It materializes
    // the runtime registry, publishes/verifies the anchor beside the
    // registered key, and selects the workspace.
    let opened_after_locate = run_with_frames(
        &[
            "workspace",
            "open",
            "--json",
            "--passphrase-stdin",
            import_only_destination.to_str().expect("utf8 destination"),
        ],
        verify_frames_import_only.as_bytes(),
    );
    assert!(
        opened_after_locate.status.success(),
        "workspace open must succeed after locate-key\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&opened_after_locate.stdout),
        String::from_utf8_lossy(&opened_after_locate.stderr)
    );
    let opened_json = assert_compact_stdout_json(&opened_after_locate);
    assert_eq!(opened_json["ownerKeyPresent"].as_bool(), Some(true));
    assert_eq!(opened_json["unlocked"].as_bool(), Some(true));
    assert_eq!(opened_json["active"].as_bool(), Some(true));
    let verified_after_locate = run_with_frames(
        &[
            "workspace",
            "verify",
            "--json",
            "--passphrase-stdin",
            import_only_destination.to_str().expect("utf8 destination"),
        ],
        verify_frames_import_only.as_bytes(),
    );
    assert!(
        verified_after_locate.status.success(),
        "authenticated verification must pass after locate-key and open\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&verified_after_locate.stdout),
        String::from_utf8_lossy(&verified_after_locate.stderr)
    );
    let verified_stdout =
        String::from_utf8(verified_after_locate.stdout.clone()).expect("stdout utf8");
    assert!(
        verified_stdout.contains("\"authenticated\":true"),
        "{verified_stdout}"
    );
    assert_output_has_no_canaries(&verified_after_locate, &[master, recovery]);

    // Supplying the correct owner key completes the requested activation.
    let keyed_destination = dir.path().join("imported-keyed");
    let keyed = run_with_frames(
        &[
            "workspace",
            "import",
            "--json",
            "--open",
            "--key",
            parked_owner_key.to_str().expect("utf8 owner key path"),
            "--destination",
            keyed_destination.to_str().expect("utf8 keyed destination"),
            archive.to_str().expect("utf8 archive path"),
        ],
        b"",
    );
    assert!(
        keyed.status.success(),
        "keyed requested-open import must succeed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&keyed.stdout),
        String::from_utf8_lossy(&keyed.stderr)
    );
    let keyed_json = assert_compact_stdout_json(&keyed);
    assert_eq!(keyed_json["status"].as_str(), Some("imported-and-opened"));
    assert_eq!(keyed_json["keySupplied"].as_bool(), Some(true));
    assert!(keyed_json["keyNote"].is_null());
    assert_eq!(keyed_json["activationRequested"].as_bool(), Some(true));
    assert_eq!(keyed_json["activated"].as_bool(), Some(true));
    assert_eq!(keyed_json["opened"].as_bool(), Some(true));
    assert_eq!(keyed_json["ownerKeyPresent"].as_bool(), Some(true));
    assert!(keyed_json["activationFailure"].is_null());
    assert_output_has_no_canaries(&keyed, &[master, recovery]);
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered all-missing/partial/allow-missing evidence keeps the exit contract explicit.
fn env_import_only_unmatched_names_fail_closed_and_are_reported() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-env-import-only-master-canary-005";
    let recovery = "blackbox-env-import-only-recovery-canary-005";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    let config = config_arg(&config_dir);
    let canaries = [master, recovery, "alpha-value", "beta-value"];

    let project = run_with_frames(
        &[
            "project",
            "create",
            "Demo",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        frames_for(master, &[]).as_slice(),
    );
    assert!(project.status.success(), "project create failed");
    let env = run_with_frames(
        &[
            "env",
            "create",
            "Demo",
            "dev",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        frames_for(master, &[]).as_slice(),
    );
    assert!(env.status.success(), "env create failed");

    let fixture = dir.path().join("fixture.env");
    std::fs::write(&fixture, "A=alpha-value\nB=beta-value\n").expect("write fixture");
    let fixture_arg = fixture.to_str().expect("utf8 fixture path");

    // All-missing selection: preview reports the typo and is invalid;
    // apply rejects the whole import instead of zero-addition success.
    let preview = run_with_frames(
        &[
            "env",
            "import",
            "Demo",
            "dev",
            fixture_arg,
            "--only",
            "WRONG",
            "--dry-run",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        frames_for(master, &[]).as_slice(),
    );
    assert!(
        !preview.status.success(),
        "invalid preview must be detectable by exit status (exit 2)\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&preview.stdout),
        String::from_utf8_lossy(&preview.stderr)
    );
    assert_eq!(preview.status.code(), Some(2));
    let preview_json = json_value(&preview);
    assert_eq!(preview_json["valid"].as_bool(), Some(false));
    assert_eq!(
        preview_json["unmatched"]
            .as_array()
            .expect("unmatched array"),
        &vec![serde_json::Value::String("WRONG".to_owned())]
    );
    assert!(
        preview_json["errors"]
            .as_array()
            .expect("errors array")
            .iter()
            .any(|error| error.as_str().is_some_and(|line| line.contains("WRONG"))),
        "preview error must name the typo: {preview_json}"
    );
    assert_output_has_no_canaries(&preview, &canaries);

    let apply_all_missing = run_with_frames(
        &[
            "env",
            "import",
            "Demo",
            "dev",
            fixture_arg,
            "--only",
            "WRONG",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        frames_for(master, &[]).as_slice(),
    );
    assert!(
        !apply_all_missing.status.success(),
        "all-missing apply must fail closed"
    );
    let error = json_error(&apply_all_missing);
    assert_eq!(error["error"]["code"].as_str(), Some("USAGE_ERROR"));
    assert!(
        error["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("WRONG")),
        "apply error must name the typo: {error}"
    );
    assert_output_has_no_canaries(&apply_all_missing, &canaries);

    // Partial selection: preview is invalid and names WRONG; apply fails
    // closed — A must not land partially.
    let partial_preview = run_with_frames(
        &[
            "env",
            "import",
            "Demo",
            "dev",
            fixture_arg,
            "--only",
            "A,WRONG",
            "--dry-run",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        frames_for(master, &[]).as_slice(),
    );
    assert_eq!(
        partial_preview.status.code(),
        Some(2),
        "partially missing preview is invalid and must exit 2"
    );
    let partial_preview_json = json_value(&partial_preview);
    assert_eq!(partial_preview_json["valid"].as_bool(), Some(false));
    assert_eq!(
        partial_preview_json["unmatched"]
            .as_array()
            .expect("unmatched array"),
        &vec![serde_json::Value::String("WRONG".to_owned())]
    );

    let partial_apply = run_with_frames(
        &[
            "env",
            "import",
            "Demo",
            "dev",
            fixture_arg,
            "--only",
            "A,WRONG",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        frames_for(master, &[]).as_slice(),
    );
    assert!(
        !partial_apply.status.success(),
        "partially missing apply must fail closed, not import A silently"
    );
    assert_output_has_no_canaries(&partial_apply, &canaries);

    // --allow-missing without --only is a usage error, not a silent no-op.
    let stray_flag = run_with_frames(
        &[
            "env",
            "import",
            "Demo",
            "dev",
            fixture_arg,
            "--allow-missing",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        frames_for(master, &[]).as_slice(),
    );
    assert!(!stray_flag.status.success());
    let stray_error = json_error(&stray_flag);
    assert_eq!(stray_error["error"]["code"].as_str(), Some("USAGE_ERROR"));
    assert!(
        stray_error["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("--allow-missing")),
        "stray flag error must explain itself: {stray_error}"
    );

    // With the explicit opt-in, the matched name imports and the receipt
    // reports the unmatched one (JSON and human text).
    let allowed = run_with_frames(
        &[
            "env",
            "import",
            "Demo",
            "dev",
            fixture_arg,
            "--only",
            "A,WRONG",
            "--allow-missing",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        frames_for(master, &[]).as_slice(),
    );
    assert!(
        allowed.status.success(),
        "allow-missing import must succeed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&allowed.stdout),
        String::from_utf8_lossy(&allowed.stderr)
    );
    let allowed_json = json_value(&allowed);
    assert_eq!(allowed_json["added"].as_u64(), Some(1));
    assert_eq!(
        allowed_json["unmatched"]
            .as_array()
            .expect("unmatched array"),
        &vec![serde_json::Value::String("WRONG".to_owned())]
    );
    assert_output_has_no_canaries(&allowed, &canaries);

    // A now lands exactly once; re-running the same allow-missing import
    // under the default skip-on-conflict behavior must not duplicate it.
    let again = run_with_frames(
        &[
            "env",
            "import",
            "Demo",
            "dev",
            fixture_arg,
            "--only",
            "A,B,WRONG",
            "--allow-missing",
            "--on-conflict",
            "skip",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        frames_for(master, &[]).as_slice(),
    );
    assert!(again.status.success());
    let again_stdout = String::from_utf8(again.stdout.clone()).expect("stdout utf8");
    assert!(
        again_stdout.contains("Not found in file (not imported): WRONG"),
        "human output must name the unmatched selection:\n{again_stdout}"
    );
    assert_output_has_no_canaries(&again, &canaries);
}

fn import_args<'a>(
    config: &'a str,
    environment: &'a str,
    file: &'a str,
    extra: &[&'a str],
) -> Vec<&'a str> {
    let mut args = vec![
        "env",
        "import",
        "Demo",
        environment,
        file,
        "--json",
        "--passphrase-stdin",
        "--config-dir",
        config,
    ];
    args.extend_from_slice(extra);
    args
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered oversize evidence keeps the bound/exit contract explicit.
fn env_import_oversize_bounds_are_numeric_and_preview_is_script_detectable() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-env-import-size-master-canary-006";
    let recovery = "blackbox-env-import-size-recovery-canary-006";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    let config = config_arg(&config_dir);
    let canaries = [master, recovery, "value-0", "value-1000"];

    let project = run_with_frames(
        &[
            "project",
            "create",
            "Demo",
            "--json",
            "--passphrase-stdin",
            "--config-dir",
            &config,
        ],
        frames_for(master, &[]).as_slice(),
    );
    assert!(project.status.success(), "project create failed");
    for environment in ["dev", "dev2"] {
        let created = run_with_frames(
            &[
                "env",
                "create",
                "Demo",
                environment,
                "--json",
                "--passphrase-stdin",
                "--config-dir",
                &config,
            ],
            frames_for(master, &[]).as_slice(),
        );
        assert!(created.status.success(), "env create {environment} failed");
    }

    let fixture = |count: usize| {
        let path = dir.path().join(format!("fixture-{count}.env"));
        let content = (0..count)
            .map(|index| format!("VAR_{index:04}=value-{index}"))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&path, format!("{content}\n")).expect("write fixture");
        path.to_str().expect("utf8 fixture path").to_owned()
    };
    let file1000 = fixture(1000);
    let file1001 = fixture(1001);
    // Control: exactly at the destination bound imports fully.
    let control = run_with_frames(
        &import_args(&config, "dev", &file1000, &[]),
        frames_for(master, &[]).as_slice(),
    );
    assert!(control.status.success(), "1000-entry control must import");
    assert_eq!(json_value(&control)["added"], 1000);
    assert_output_has_no_canaries(&control, &canaries);

    // Oversize full import: preview JSON is still rendered, but the run
    // exits 2 and the error states the numeric destination limit.
    let preview = run_with_frames(
        &import_args(&config, "dev2", &file1001, &["--dry-run"]),
        frames_for(master, &[]).as_slice(),
    );
    assert_eq!(
        preview.status.code(),
        Some(2),
        "invalid preview must exit 2\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&preview.stdout),
        String::from_utf8_lossy(&preview.stderr)
    );
    let preview_json = json_value(&preview);
    assert_eq!(preview_json["valid"].as_bool(), Some(false));
    assert!(
        preview_json["errors"]
            .as_array()
            .expect("errors array")
            .iter()
            .any(|error| error
                .as_str()
                .is_some_and(|line| line.contains("1001") && line.contains("1000"))),
        "preview error must state both counts and the limit: {preview_json}"
    );
    assert_output_has_no_canaries(&preview, &canaries);

    let apply = run_with_frames(
        &import_args(&config, "dev2", &file1001, &[]),
        frames_for(master, &[]).as_slice(),
    );
    assert!(!apply.status.success(), "oversize apply must fail");
    let error = json_error(&apply);
    assert_eq!(error["error"]["code"].as_str(), Some("USAGE_ERROR"));
    let message = error["error"]["message"].as_str().expect("error message");
    assert!(
        message.contains("1001") && message.contains("1000"),
        "apply error must state the destination limit numerically: {error}"
    );
    assert!(
        !message.contains("malformed or unsafe"),
        "size refusal must not masquerade as malformed input: {error}"
    );
    assert_output_has_no_canaries(&apply, &canaries);

    // Selecting one name from the oversized file is evaluated against the
    // destination bound for that subset only: it previews valid and lands.
    let subset_preview = run_with_frames(
        &import_args(
            &config,
            "dev2",
            &file1001,
            &["--only", "VAR_0000", "--dry-run"],
        ),
        frames_for(master, &[]).as_slice(),
    );
    assert_eq!(
        subset_preview.status.code(),
        Some(0),
        "subset preview must be valid\nstdout:\n{}",
        String::from_utf8_lossy(&subset_preview.stdout)
    );
    assert_eq!(json_value(&subset_preview)["valid"].as_bool(), Some(true));
    let subset = run_with_frames(
        &import_args(&config, "dev2", &file1001, &["--only", "VAR_0000"]),
        frames_for(master, &[]).as_slice(),
    );
    assert!(subset.status.success(), "subset apply must succeed");
    assert_eq!(json_value(&subset)["added"], 1);
    assert_output_has_no_canaries(&subset, &canaries);

    // Genuinely malformed input keeps its specific parse reason, not the
    // old catch-all, and its preview also exits 2.
    let malformed = dir.path().join("malformed.env");
    std::fs::write(&malformed, "A=${B}\n").expect("write malformed fixture");
    let malformed_arg = malformed.to_str().expect("utf8 fixture path");
    let malformed_preview = run_with_frames(
        &import_args(&config, "dev2", malformed_arg, &["--dry-run"]),
        frames_for(master, &[]).as_slice(),
    );
    assert_eq!(malformed_preview.status.code(), Some(2));
    let malformed_json = json_value(&malformed_preview);
    assert!(
        malformed_json["errors"]
            .as_array()
            .expect("errors array")
            .iter()
            .any(|error| error
                .as_str()
                .is_some_and(|line| line.contains("unsupported interpolation"))),
        "malformed preview must keep the parse reason: {malformed_json}"
    );
    assert_output_has_no_canaries(&malformed_preview, &canaries);
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered missing-executable evidence keeps the preflight contract explicit.
fn run_dry_run_missing_executable_fails_preflight_and_matches_real_run() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-run-preflight-master-canary-007";
    let recovery = "blackbox-run-preflight-recovery-canary-007";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    let canaries = [master, recovery, "alpha-value"];

    let project = run_protected(&config_dir, master, &[], &["project", "create", "Demo"]);
    assert!(project.status.success(), "project create failed");
    let env = run_protected(&config_dir, master, &[], &["env", "create", "Demo", "dev"]);
    assert!(env.status.success(), "env create failed");
    let fixture = dir.path().join("fixture.env");
    std::fs::write(&fixture, "A=alpha-value\n").expect("write fixture");
    let fixture_arg = fixture.to_str().expect("utf8 fixture path");
    let imported = run_protected(
        &config_dir,
        master,
        &[],
        &["env", "import", "Demo", "dev", fixture_arg],
    );
    assert!(imported.status.success(), "fixture import failed");

    let working = dir.path().to_str().expect("utf8 working path").to_owned();
    let missing = dir
        .path()
        .join("no-such-dir")
        .join("missing-target.exe")
        .to_str()
        .expect("utf8 missing path")
        .to_owned();

    // Dry-run against a nonexistent absolute executable: the full
    // preview JSON is still rendered, but preflight is a specific
    // failed status and the exit code matches the real run's refusal.
    let preview = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--dry-run",
            "--",
            &missing,
        ],
    );
    assert_eq!(
        preview.status.code(),
        Some(18),
        "unresolved-executable dry-run must exit 18\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&preview.stdout),
        String::from_utf8_lossy(&preview.stderr)
    );
    let preview_json = json_value(&preview);
    assert_eq!(preview_json["dryRun"].as_bool(), Some(true));
    assert_eq!(
        preview_json["preflight"].as_str(),
        Some("executable_unresolved")
    );
    assert!(
        preview_json["preflightFailure"]
            .as_str()
            .is_some_and(|line| line.contains("could not be resolved")),
        "preflight failure must be actionable: {preview_json}"
    );
    assert!(preview_json["resolvedExecutable"].is_null());
    assert_output_has_no_canaries(&preview, &canaries);

    // Human dry-run leads with the conspicuous warning.
    let human_preview = run_protected_no_json(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--dry-run",
            "--",
            &missing,
        ],
    );
    assert_eq!(human_preview.status.code(), Some(18));
    let human_stdout = String::from_utf8(human_preview.stdout.clone()).expect("stdout utf8");
    assert!(
        human_stdout.contains("WARNING: preflight failed (executable_unresolved)"),
        "human dry-run must lead with the preflight warning:\n{human_stdout}"
    );
    assert_output_has_no_canaries(&human_preview, &canaries);

    // Real run parity: same exit class, no greenlight from the preview.
    let real = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--",
            &missing,
        ],
    );
    assert_eq!(real.status.code(), Some(18));
    let real_error = json_error(&real);
    assert_eq!(
        real_error["error"]["code"].as_str(),
        Some("EXECUTION_FAILED")
    );
    assert_output_has_no_canaries(&real, &canaries);

    // Control: a resolvable executable previews ready and exits 0.
    let exe = env!("CARGO_BIN_EXE_trvaru");
    let control = run_protected(
        &config_dir,
        master,
        &[],
        &[
            "run",
            "-p",
            "Demo",
            "-e",
            "dev",
            "--confirm",
            "--working-directory",
            &working,
            "--dry-run",
            "--",
            exe,
            "--version",
        ],
    );
    assert_eq!(
        control.status.code(),
        Some(0),
        "resolvable-executable dry-run must exit 0\nstdout:\n{}",
        String::from_utf8_lossy(&control.stdout)
    );
    let control_json = json_value(&control);
    assert_eq!(control_json["preflight"].as_str(), Some("ready"));
    assert!(control_json["preflightFailure"].is_null());
    assert!(control_json["resolvedExecutable"].as_str().is_some());
    assert_output_has_no_canaries(&control, &canaries);
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered layer-count evidence keeps the budget contract explicit.
fn run_oversize_layers_fail_preflight_and_preserve_spawn_too_large_history() {
    use std::fmt::Write as _;
    const MAX_LAYERS: usize = 10;
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let master = "blackbox-launch-size-master-canary-011";
    let recovery = "blackbox-launch-size-recovery-canary-011";
    let config_dir = init_blackbox_vault(&dir, master, recovery);
    let secret_canary = "launch-size-secret-canary-value";

    let project = run_protected(&config_dir, master, &[], &["project", "create", "Demo"]);
    assert!(project.status.success(), "project create failed");

    let working = dir.path().to_str().expect("utf8 working path").to_owned();
    let exe = env!("CARGO_BIN_EXE_trvaru");

    // Compose ~822 kB layers one at a time until the launch estimate
    // crosses the host ceiling. The crossing count is host-dependent
    // (a 32,767-byte block on Windows; a probed ARG_MAX share on Unix,
    // which varies by runner image), so it is discovered from the
    // preview verdicts instead of assumed: every composition below the
    // ceiling must preview ready, and the first composition past it
    // must refuse with exit 18.
    let mut layer_names: Vec<String> = Vec::new();
    let mut crossing: Option<(usize, serde_json::Value)> = None;
    for count in 1..=MAX_LAYERS {
        let layer = count - 1;
        let name = format!("layer{count}");
        let created = run_protected(&config_dir, master, &[], &["env", "create", "Demo", &name]);
        assert!(created.status.success(), "env create {name} failed");
        // Each layer is individually valid: 200 variables of ~4 KiB each,
        // the reported fixture shape. Names are layer-prefixed so layers
        // compose instead of conflicting; one carries the canary value.
        let mut fixture = String::new();
        for index in 0..200 {
            let value = if layer == 0 && index == 0 {
                secret_canary.to_owned()
            } else {
                "x".repeat(4096)
            };
            writeln!(fixture, "L{layer}_VAR{index:03}={value}").expect("write fixture line");
        }
        let fixture_path = dir.path().join(format!("{name}.env"));
        std::fs::write(&fixture_path, fixture).expect("write layer fixture");
        let imported = run_protected(
            &config_dir,
            master,
            &[],
            &[
                "env",
                "import",
                "Demo",
                &name,
                fixture_path.to_str().expect("utf8 fixture path"),
            ],
        );
        assert!(imported.status.success(), "layer {name} import failed");
        layer_names.push(name);

        let mut args: Vec<&str> = vec!["run", "-p", "Demo"];
        for env in &layer_names {
            args.push("-e");
            args.push(env.as_str());
        }
        args.extend([
            "--confirm",
            "--working-directory",
            &working,
            "--dry-run",
            "--",
        ]);
        args.push(exe);
        args.push("--version");
        let preview = run_protected(&config_dir, master, &[], &args);
        let value = json_value(&preview);
        assert_output_has_no_canaries(&preview, &[master, recovery, secret_canary]);
        if value["preflight"].as_str() == Some("launch_too_large") {
            assert_eq!(
                preview.status.code(),
                Some(18),
                "{count}-layer preview must exit 18 once oversize"
            );
            crossing = Some((count, value));
            break;
        }
        assert_eq!(
            preview.status.code(),
            Some(0),
            "{count}-layer preview must stay ready below the ceiling"
        );
        assert_eq!(
            value["preflight"].as_str(),
            Some("ready"),
            "{count}-layer preview must report ready below the ceiling"
        );
    }
    let (crossing_count, three) =
        crossing.expect("composed layers must cross the host launch ceiling");

    // The crossing composition refuses in the estimate itself: the
    // preview fails with the specific verdict and byte totals, never a
    // green light. On Windows the first layer already crosses the
    // 32,767-byte block; on Unix the crossing is whatever composition
    // first exceeds the probed ARG_MAX share.
    if cfg!(windows) {
        assert_eq!(
            crossing_count, 1,
            "one ~822 kB layer exceeds the 32,767-byte Windows block"
        );
    }
    assert_eq!(three["preflight"].as_str(), Some("launch_too_large"));
    let (bytes, limit) = (
        three["launchBytes"].as_u64().expect("launchBytes reported"),
        three["launchLimitBytes"]
            .as_u64()
            .expect("launchLimitBytes probed"),
    );
    assert!(
        bytes > limit,
        "composed layers must estimate past the limit: {bytes} > {limit}"
    );
    let failure = three["preflightFailure"]
        .as_str()
        .expect("preflight failure detail");
    assert!(
        failure.contains(&bytes.to_string()) && failure.contains(&limit.to_string()),
        "failure must report counts/bytes only: {failure}"
    );
    assert!(
        !failure.contains(secret_canary)
            && !failure.contains("L0_VAR000")
            && !failure.contains("L2_VAR199"),
        "failure must never carry a name or value: {failure}"
    );

    // The real run must not greenlight an oversize block: the preview
    // above already refused it on every host. Whether the OS itself
    // rejects the spawn is host-dependent because the pre-launch probe is
    // deliberately conservative (ARG_MAX minus a quarter on Unix, while
    // the kernel may accept more; this Windows host accepts a ~2.46 MB
    // block despite the documented 32,767-character ceiling). Both honest
    // outcomes are asserted: an OS rejection must be the specific
    // launch-block error with a terminal spawn-too-large record and zero
    // delivered vars, and an OS acceptance must be recorded as one
    // completed run - never a misclassification or a fabricated failure.
    let envs: Vec<String> = layer_names.clone();
    let mut real_args: Vec<&str> = vec!["run", "-p", "Demo"];
    for env in &envs {
        real_args.push("-e");
        real_args.push(env.as_str());
    }
    real_args.extend(["--confirm", "--working-directory", &working, "--"]);
    real_args.push(exe);
    real_args.push("--version");
    let real = run_protected(&config_dir, master, &[], &real_args);
    assert_output_has_no_canaries(&real, &[master, recovery, secret_canary]);

    let history = json_success(&run_protected(
        &config_dir,
        master,
        &[],
        &["usage", "list", "--executions"],
    ));
    let items = history["items"].as_array().expect("execution items");
    match real.status.code() {
        Some(0) => {
            let succeeded: Vec<_> = items
                .iter()
                .filter(|row| row["status"].as_str() == Some("completed"))
                .collect();
            assert_eq!(
                succeeded.len(),
                1,
                "history must honestly record the one accepted run: {history}"
            );
            assert_eq!(
                succeeded[0]["deliveredVariableCount"].as_u64(),
                Some(u64::try_from(layer_names.len() * 200).expect("count fits u64"))
            );
            assert!(
                items
                    .iter()
                    .all(|row| row["failureClassification"].as_str() != Some("spawn-too-large")),
                "no spawn-too-large record may be fabricated when the OS accepted the block: {history}"
            );
        }
        Some(18) => {
            let real_error = json_error(&real);
            assert_eq!(
                real_error["error"]["code"].as_str(),
                Some("EXECUTION_FAILED")
            );
            let message = real_error["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            assert!(
                message.contains("launch block") && message.contains("bytes"),
                "real failure must be specific, not generic: {message}"
            );
            assert!(
                !message.contains("could not be spawned")
                    && !message.contains(secret_canary)
                    && !message.contains("L0_VAR000"),
                "real failure must not be generic or leak values: {message}"
            );

            let failed: Vec<_> = items
                .iter()
                .filter(|row| row["failureClassification"].as_str() == Some("spawn-too-large"))
                .collect();
            assert_eq!(
                failed.len(),
                1,
                "history must preserve exactly one spawn-too-large terminal record: {history}"
            );
            assert_eq!(failed[0]["status"].as_str(), Some("failed"));
            assert_eq!(failed[0]["deliveredVariableCount"].as_u64(), Some(0));
        }
        other => panic!(
            "oversize real run must be accepted honestly or rejected as too large, got {other:?}\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&real.stdout),
            String::from_utf8_lossy(&real.stderr)
        ),
    }
}

/// Regression: metadata-only profile lookups must never claim confirmed
/// MongoDB storage presence (the registry says "registered", nothing more),
/// and the separate authenticated live check (`db ping`) must classify
/// disconnected vs invalid — and, against a real server, not-authorized vs
/// available — instead of collapsing every failure into one string.
#[test]
#[allow(clippy::too_many_lines)] // Ordered evidence: registry setup, then each surface's honest output.
fn mongo_profile_status_never_claims_uninspected_storage_and_ping_states_are_typed() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let config_dir = init_adapter_vault(&dir);
    let cfg = config_dir.to_str().expect("utf8 config dir");

    // Append a synthetic MongoDB registration to the hardened registry in
    // place so metadata-only lookups have a remote profile to describe.
    // No server is contacted by status/list: presence must stay unknown.
    let registry_path = config_dir.join("profiles.json");
    let mut registry: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&registry_path).expect("read registry"))
            .expect("registry json");
    registry["profiles"]
        .as_array_mut()
        .expect("profiles array")
        .push(serde_json::json!({
            "id": "remote",
            "datastore": "mongodb",
            "database": "probe_db",
            "databaseCollection": "databases",
            "vaultCollection": "vaults",
            "databaseId": "db_11111111-2222-3333-4444-555555555555",
            "defaultVaultId": "vault_11111111-2222-3333-4444-555555555555",
            "keyFile": dir.path().join("remote.key").to_string_lossy(),
        }));
    std::fs::write(
        &registry_path,
        serde_json::to_vec(&registry).expect("registry json"),
    )
    .expect("rewrite registry in place");

    // The file-backed current profile still reports verified presence.
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["db", "profile", "status", "--config-dir", cfg, "--json"])
        .output()
        .expect("run file profile status");
    let file_status = json_success(&output);
    assert_eq!(file_status["storagePresent"], serde_json::json!(true));

    // The MongoDB profile is registered only: storagePresent is null
    // ("not checked"), never a confirmed-presence claim.
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "db",
            "profile",
            "status",
            "--profile",
            "remote",
            "--config-dir",
            cfg,
            "--json",
        ])
        .output()
        .expect("run mongo profile status");
    let mongo_status = json_success(&output);
    assert_eq!(mongo_status["id"], "remote");
    assert_eq!(mongo_status["storage"]["type"], "mongodb");
    assert_eq!(
        mongo_status["storagePresent"],
        serde_json::Value::Null,
        "metadata-only lookup must not claim MongoDB storage presence: {mongo_status}"
    );

    // Text mode says the same thing in words.
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "db",
            "profile",
            "status",
            "--profile",
            "remote",
            "--config-dir",
            cfg,
        ])
        .output()
        .expect("run mongo profile status text");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("not inspected"),
        "text status must say storage was not inspected: {text}"
    );

    // List agrees per profile.
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["db", "profile", "list", "--config-dir", cfg, "--json"])
        .output()
        .expect("run profile list");
    let listed = json_success(&output);
    let listed_profiles = listed["profiles"].as_array().expect("profiles array");
    assert_eq!(listed_profiles.len(), 2);
    for entry in listed_profiles {
        if entry["id"] == "remote" {
            assert_eq!(entry["storagePresent"], serde_json::Value::Null);
        } else {
            assert_eq!(entry["storagePresent"], serde_json::json!(true));
        }
    }

    // Database status is likewise registration-only for MongoDB.
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "db",
            "status",
            "--profile",
            "remote",
            "--config-dir",
            cfg,
            "--json",
        ])
        .output()
        .expect("run database status");
    let db_status = json_success(&output);
    assert_eq!(db_status["storagePresent"], serde_json::Value::Null);
    let detail = db_status["detail"].as_str().expect("detail");
    assert!(
        detail.contains("not inspected"),
        "database status detail must explain the uninspected state: {detail}"
    );

    // The live check is separate and typed: a dead port is disconnected.
    let output = run_with_frames(
        &[
            "db",
            "ping",
            "--profile",
            "remote",
            "--config-dir",
            cfg,
            "--json",
            "--database-url-stdin",
        ],
        b"mongodb://127.0.0.1:59997/admin?directConnection=true\n",
    );
    let ping = json_success(&output);
    assert_eq!(ping["ok"], serde_json::json!(false));
    assert_eq!(ping["state"], "disconnected");
    assert_eq!(ping["backend"], "mongodb");

    // A malformed URI is invalid before any network contact, and the URI
    // text is never echoed back.
    let output = run_with_frames(
        &[
            "db",
            "ping",
            "--profile",
            "remote",
            "--config-dir",
            cfg,
            "--json",
            "--database-url-stdin",
        ],
        b"not a uri at all\n",
    );
    let ping = json_success(&output);
    assert_eq!(ping["ok"], serde_json::json!(false));
    assert_eq!(ping["state"], "invalid");
    assert_eq!(ping["backend"], "mongodb");
    let ping_text = String::from_utf8_lossy(&output.stdout);
    assert!(
        !ping_text.contains("not a uri at all"),
        "ping output must never echo the connection string: {ping_text}"
    );

    // Without a per-operation URI the live check refuses rather than
    // guessing from registration metadata.
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "db",
            "ping",
            "--profile",
            "remote",
            "--config-dir",
            cfg,
            "--json",
        ])
        .output()
        .expect("run ping without uri");
    assert_eq!(output.status.code(), Some(2));

    // Regression: an explicit MongoDB probe must never be rerouted to a
    // saved file profile. With the file-backed profile selected and a dead
    // MongoDB URI supplied, ping rejects the combination naming the file
    // profile instead of reporting the local file as the MongoDB server.
    let output = run_with_frames(
        &[
            "db",
            "ping",
            "--datastore",
            "mongodb",
            "--config-dir",
            cfg,
            "--json",
            "--database-url-stdin",
        ],
        b"mongodb://127.0.0.1:59997/admin?directConnection=true\n",
    );
    let ping = json_success(&output);
    assert_eq!(ping["ok"], serde_json::json!(false));
    assert_eq!(ping["state"], "disconnected");
    assert_eq!(ping["backend"], "mongodb");

    let output = run_with_frames(
        &[
            "db",
            "ping",
            "--profile",
            "default",
            "--config-dir",
            cfg,
            "--json",
            "--database-url-stdin",
        ],
        b"mongodb://127.0.0.1:59997/admin?directConnection=true\n",
    );
    assert_eq!(output.status.code(), Some(2));
    let err = String::from_utf8_lossy(&output.stderr);
    let out = String::from_utf8_lossy(&output.stdout);
    assert!(
        err.contains("file profile") || out.contains("file profile"),
        "file-profile/Mongo-probe conflict must be named, stderr={err} stdout={out}"
    );
    assert!(
        !out.contains("\"available\""),
        "conflicting ping must never report available: {out}"
    );

    // A local-file target conflicts with a MongoDB probe outright.
    let output = run_with_frames(
        &[
            "db",
            "ping",
            "--datastore",
            "mongodb",
            "--data-file",
            dir.path().join("vault.db").to_string_lossy().as_ref(),
            "--config-dir",
            cfg,
            "--json",
            "--database-url-stdin",
        ],
        b"mongodb://127.0.0.1:59997/admin?directConnection=true\n",
    );
    assert_eq!(output.status.code(), Some(2));
}

/// Regression: a direct MongoDB probe works from an empty profile registry
/// (no saved profile to resolve) and reports the mongodb backend. It must
/// not demand a profile id or fall back to local state.
#[test]
fn mongo_ping_direct_probe_works_with_empty_registry() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let empty_config = dir.path().join("empty-config");
    std::fs::create_dir_all(&empty_config).expect("empty config dir");
    let cfg = empty_config.to_str().expect("utf8 config dir");

    let output = run_with_frames(
        &[
            "db",
            "ping",
            "--datastore",
            "mongodb",
            "--config-dir",
            cfg,
            "--json",
            "--database-url-stdin",
        ],
        b"mongodb://127.0.0.1:59997/admin?directConnection=true\n",
    );
    let ping = json_success(&output);
    assert_eq!(ping["ok"], serde_json::json!(false));
    assert_eq!(ping["state"], "disconnected");
    assert_eq!(ping["backend"], "mongodb");

    let output = run_with_frames(
        &[
            "db",
            "ping",
            "--datastore",
            "mongodb",
            "--config-dir",
            cfg,
            "--json",
            "--database-url-stdin",
        ],
        b"not a uri at all\n",
    );
    let ping = json_success(&output);
    assert_eq!(ping["ok"], serde_json::json!(false));
    assert_eq!(ping["state"], "invalid");
    assert_eq!(ping["backend"], "mongodb");

    // A named profile that does not exist is still an explicit error, not
    // a silent direct probe under a wrong name.
    let output = run_with_frames(
        &[
            "db",
            "ping",
            "--datastore",
            "mongodb",
            "--profile",
            "ghost",
            "--config-dir",
            cfg,
            "--json",
            "--database-url-stdin",
        ],
        b"mongodb://127.0.0.1:59997/admin?directConnection=true\n",
    );
    assert_eq!(output.status.code(), Some(11));
}

/// Regression: registering an additional profile must not silently reroute
/// the current profile (released adapters selected unconditionally, sending
/// the next operation — a TUI launch, say — to the new backend), and an
/// explicit switch must report both the previous and the new profile.
#[test]
#[allow(clippy::too_many_lines)] // Ordered evidence: add, add-json, use, use-json, use-again, list.
fn adding_a_profile_preserves_current_and_use_reports_both_profiles() {
    let _serial = blackbox_serial();
    let dir = TestDir::new();
    let config_dir = init_adapter_vault(&dir);
    let cfg = config_arg(&config_dir);
    let registry_path = config_dir.join("profiles.json");

    let registry_current = |path: &Path| -> String {
        let registry: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).expect("read registry"))
                .expect("registry json");
        registry["current"]
            .as_str()
            .expect("registry current pointer")
            .to_owned()
    };
    assert_eq!(registry_current(&registry_path), "default");

    let frames = framed_input(ADAPTER_MASTER, ADAPTER_RECOVERY);
    let add_initialized = |id: &str, json: bool| {
        let mut args = vec![
            "db".to_owned(),
            "profile".to_owned(),
            "add".to_owned(),
            id.to_owned(),
            "--initialize".to_owned(),
            "--datastore".to_owned(),
            "file".to_owned(),
            "--data-file".to_owned(),
            dir.path()
                .join(format!("{id}.vault"))
                .to_string_lossy()
                .into_owned(),
            "--key-file".to_owned(),
            dir.path()
                .join(format!("{id}.key"))
                .to_string_lossy()
                .into_owned(),
            "--recovery-file".to_owned(),
            dir.path()
                .join(format!("{id}.recovery"))
                .to_string_lossy()
                .into_owned(),
            "--config-dir".to_owned(),
            cfg.clone(),
        ];
        if json {
            args.push("--json".to_owned());
        }
        run_with_owned_frames(&args, frames.as_bytes())
    };

    // Registering a second profile leaves the working current profile alone
    // and says so in plain text.
    let output = add_initialized("second", false);
    assert!(
        output.status.success(),
        "add second must succeed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("current profile is unchanged"),
        "add output must state the current profile did not change: {text}"
    );
    assert_eq!(
        registry_current(&registry_path),
        "default",
        "registration must not reroute current"
    );

    // JSON mode reports the same decision machine-readably.
    let output = add_initialized("third", true);
    let added = json_success(&output);
    assert_eq!(added["profileId"], "third");
    assert_eq!(added["becameCurrent"], serde_json::json!(false));
    assert_eq!(registry_current(&registry_path), "default");

    // An explicit switch reports previous and new in text...
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["db", "profile", "use", "second", "--config-dir", &cfg])
        .output()
        .expect("run profile use");
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("from default to second"),
        "switch output must name previous and new profiles: {text}"
    );
    assert_eq!(registry_current(&registry_path), "second");

    // ...and in JSON, including the already-current no-op case.
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "db",
            "profile",
            "use",
            "second",
            "--config-dir",
            &cfg,
            "--json",
        ])
        .output()
        .expect("run profile use again");
    let reused = json_success(&output);
    assert_eq!(reused["selected"], "second");
    assert_eq!(reused["previous"], "second");

    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args([
            "db",
            "profile",
            "use",
            "third",
            "--config-dir",
            &cfg,
            "--json",
        ])
        .output()
        .expect("run profile use third");
    let switched = json_success(&output);
    assert_eq!(switched["selected"], "third");
    assert_eq!(switched["previous"], "second");
    assert_eq!(registry_current(&registry_path), "third");

    // Exactly one profile is current in listings after the switches.
    let output = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(["db", "profile", "list", "--config-dir", &cfg, "--json"])
        .output()
        .expect("run profile list");
    let listed = json_success(&output);
    let profiles = listed["profiles"].as_array().expect("profiles array");
    assert_eq!(profiles.len(), 3);
    let current: Vec<&str> = profiles
        .iter()
        .filter(|entry| entry["current"] == serde_json::json!(true))
        .map(|entry| entry["id"].as_str().expect("profile id"))
        .collect();
    assert_eq!(current, ["third"]);
}
