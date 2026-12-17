//! Managed shell-free execution over authorized project environments.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use zeroize::{Zeroize, Zeroizing};

use crate::core::context::AppContext;
use crate::core::contracts::{CommandInvocation, CommandOutcome, FeatureService};
use crate::core::errors::{AppError, ErrorCode};
use crate::modules::activity::UsageService;
use crate::modules::activity::model::{ExecutionCredentialReference, ExecutionRecord};
use crate::modules::credential::domain::CredentialError;
use crate::modules::environment::{EnvironmentService, ExecutionConflictStrategy};
use crate::modules::execution::process::{
    ProcessExit, ProcessInvocation, ProcessRunner, ProcessSpawn, ProcessSpawnFailure,
    SecretEnvironment, base_environment, environment_entry_bytes, launch_size_bytes,
};
use crate::modules::project::model::{MAX_TIMEOUT_MS, normalize_name};
use crate::modules::project::{ProjectService, RunConfigurationService, RunConfigurationSummary};
use crate::security::secrets::SecretBytes;
use crate::shared::identifiers::prefixed_uuid4_from_bytes;
use crate::shared::time::format_canonical_timestamp;

const MAX_CAPTURE_BYTES: usize = 64 * 1024;
const MAX_ENVIRONMENTS: usize = 8;
const MAX_ARGS: usize = 128;

/// Machine-local lookup of the absolute directory a project lives in on
/// this machine. Vaults store only portable relative segments below that
/// root; the mapping itself never enters the vault. Implementations are
/// infrastructure adapters over protected local storage.
pub(crate) trait ProjectRootResolver: Send + Sync {
    /// Returns the mapped root for one profile/vault/project triple in the
    /// active profile-config directory, or `None` when no mapping exists
    /// (execution then fails closed).
    fn project_root(
        &self,
        config_dir: Option<&str>,
        profile_id: &str,
        vault_id: &str,
        project_id: &str,
    ) -> Option<PathBuf>;
}

#[derive(Debug, Clone)]
pub(crate) struct ManagedRunRequest {
    pub vault_id: Option<String>,
    /// Non-secret profile-registry override used by the interface's unlock.
    /// Machine-local project roots must resolve beside that same registry;
    /// desktop and default-configuration callers use `None`.
    pub config_dir: Option<String>,
    /// Unlocked profile that owns the vault session. Required to resolve
    /// stored working-directory segments against machine-local roots and
    /// recorded as execution evidence.
    pub profile_id: Option<String>,
    pub project: String,
    pub environments: Vec<String>,
    pub executable: String,
    pub arguments: Vec<String>,
    /// One-time working directory override. Never persisted; wins over any
    /// stored segment. `None` means "resolve from run configuration,
    /// environment, then project storage".
    pub working_directory: Option<PathBuf>,
    /// Reusable run configuration to execute as saved. When present, its
    /// executable, arguments, environments, conflict strategy, and timeout are
    /// authoritative; interfaces reject conflicting invocation input instead of
    /// silently diverging from the saved definition.
    pub run_configuration_id: Option<String>,
    /// Conflict strategy for an ad-hoc run. It is rejected when a saved run
    /// configuration is selected because the configuration's saved strategy is
    /// authoritative; `None` falls back to that saved strategy, then `reject`.
    pub conflict_strategy: Option<ExecutionConflictStrategy>,
    pub confirmed: bool,
    pub timeout_ms: Option<u64>,
    pub capture_output: bool,
    pub request_source: String,
    pub agent_id: Option<String>,
    /// Interface-registered interruption flag (SIGINT/SIGTERM). The
    /// supervision loop polls it alongside timeout and output limits: when
    /// set, the child is interrupted with a bounded grace period, the record
    /// is persisted as terminal `cancelled`, and the result reports
    /// `cancelled: true` (mirroring how `timed_out` is reported). Interfaces
    /// without a signal source pass `None` and never observe cancellation.
    pub cancel_requested: Option<Arc<CancellationFlag>>,
}

/// Latching interruption flag shared between an interface's signal handlers
/// (the only writers) and the supervision loop (the reader). Records which
/// interrupting signal arrived so adapters can mirror the shell convention
/// for the signal the operator actually sent (SIGINT → 130, SIGTERM → 143)
/// instead of deriving the exit code from the forwarded child termination,
/// which is always SIGTERM. The per-signal bools are handed to
/// `signal_hook::flag::register`, whose handlers only store to an
/// `AtomicBool` — the safe, blessed registration path (the `low_level`
/// register API is `unsafe` and stays unused). If both signals arrive,
/// SIGINT wins, matching the conventional 130 default.
#[derive(Debug)]
pub struct CancellationFlag {
    sigint: Arc<AtomicBool>,
    sigterm: Arc<AtomicBool>,
}

impl Default for CancellationFlag {
    fn default() -> Self {
        Self {
            sigint: Arc::new(AtomicBool::new(false)),
            sigterm: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl CancellationFlag {
    /// The SIGINT latch, for registration with the safe `signal_hook::flag`
    /// API. Uncalled off Unix (the CLI adapter registers only there).
    #[cfg_attr(not(unix), allow(dead_code))]
    #[must_use]
    pub fn sigint_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.sigint)
    }

    /// The SIGTERM latch, for registration with the safe `signal_hook::flag`
    /// API. Uncalled off Unix (the CLI adapter registers only there).
    #[cfg_attr(not(unix), allow(dead_code))]
    #[must_use]
    pub fn sigterm_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.sigterm)
    }

    /// Records an interruption by `signal` (2 or 15) in its latch. Used by
    /// tests; production writers are the registered handlers above.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn request(&self, signal: i32) {
        match signal {
            2 => self.sigint.store(true, Ordering::Relaxed),
            15 => self.sigterm.store(true, Ordering::Relaxed),
            _ => {}
        }
    }

    /// Whether any interruption has been requested.
    #[must_use]
    pub fn is_requested(&self) -> bool {
        self.sigint.load(Ordering::Relaxed) || self.sigterm.load(Ordering::Relaxed)
    }

    /// The interrupting signal number (SIGINT preferred when both latched).
    #[must_use]
    pub fn interrupting_signal(&self) -> Option<i32> {
        if self.sigint.load(Ordering::Relaxed) {
            Some(2)
        } else if self.sigterm.load(Ordering::Relaxed) {
            Some(15)
        } else {
            None
        }
    }
}

#[derive(Debug)]
pub(crate) struct ManagedRunResult {
    pub execution_id: String,
    pub status: String,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub stdout: Option<Zeroizing<Vec<u8>>>,
    pub stderr: Option<Zeroizing<Vec<u8>>>,
    pub timed_out: bool,
    pub output_limit: bool,
    /// True when the operator interrupted the run (Ctrl+C/SIGTERM). The
    /// record is persisted as terminal `cancelled`; the CLI adapter mirrors
    /// the conventional 130/143 exit codes.
    pub cancelled: bool,
    /// The signal the operator sent (2 = SIGINT, 15 = SIGTERM) when one was
    /// recorded by the interface; distinct from `signal`, which is how the
    /// child itself exited (forwarded termination is always SIGTERM).
    pub interrupting_signal: Option<i32>,
    pub failure_classification: Option<String>,
    pub termination_reason: Option<String>,
    pub duration_ms: u64,
}

/// Secret-free execution plan projection shared by `--dry-run` and future
/// interfaces. It contains identities, counts, and source kinds only; resolved
/// values never leave the resolver that produced them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ManagedRunPreview {
    pub vault_id: String,
    pub project_id: String,
    pub project_name: String,
    pub environment_ids: Vec<String>,
    pub environment_names: Vec<String>,
    pub environment_revisions: Vec<u64>,
    pub executable: String,
    pub resolved_executable: Option<String>,
    /// `ready` when the executable resolved to a usable file and the
    /// combined launch block fits the OS limit; otherwise
    /// `executable_unresolved` or `launch_too_large`. A preview is a
    /// preflight, so either failure is a conspicuous status, never a
    /// silent green light a caller can mistake for runnable.
    pub preflight_status: &'static str,
    /// Actionable preflight failure detail when `preflight_status` is not
    /// `ready`; `None` otherwise.
    pub preflight_failure: Option<String>,
    pub arguments: Vec<String>,
    pub working_directory: String,
    /// Which precedence tier supplied the working directory: `oneTime`,
    /// `runConfiguration`, `environment`, or `project`.
    pub working_directory_source: &'static str,
    pub authorized_variable_count: usize,
    pub delivered_variable_count: usize,
    /// Definitions overridden by later environments under `lastWins`.
    pub overridden_variable_count: usize,
    /// Effective conflict strategy wire value (`reject` or `lastWins`).
    pub conflict_strategy: &'static str,
    pub run_configuration_id: Option<String>,
    pub run_configuration_name: Option<String>,
    pub source_kinds: Vec<(String, usize)>,
    pub sensitive_variable_count: usize,
    pub credential_reference_count: usize,
    /// Combined argv + environment launch block in bytes (names and lengths
    /// only). `None` when the plan carries an unresolved executable, which
    /// is reported through the preflight status instead.
    pub launch_bytes: Option<usize>,
    /// Secret-environment bytes within `launch_bytes`. Never a value.
    pub launch_secret_bytes: Option<usize>,
    /// OS launch-size limit the estimate was checked against, when probed.
    pub launch_limit_bytes: Option<usize>,
}

/// One resolved variable owned by the execution module. The environment
/// service's resolved type is deliberately not re-exported, so this module
/// maps it into a locally owned zeroizing representation.
struct PlannedVariable {
    name: String,
    value: Zeroizing<String>,
    sensitive: bool,
    credential_id: Option<String>,
    credential_revision: Option<u64>,
    field_key: Option<String>,
}

impl PlannedVariable {
    fn source_kind(&self) -> &'static str {
        if self.credential_id.is_some() {
            "credentialReference"
        } else {
            "direct"
        }
    }
}

/// One authorized execution plan produced by the single resolver path shared
/// by managed execution and secret-free preview.
struct ExecutionPlan {
    vault_id: String,
    project_id: String,
    project_name: String,
    environment_ids: Vec<String>,
    environment_names: Vec<String>,
    environment_revisions: Vec<u64>,
    credential_references: Vec<ExecutionCredentialReference>,
    variables: Vec<PlannedVariable>,
    working_directory: PathBuf,
    working_directory_source: &'static str,
    executable: String,
    resolved_executable: Option<PathBuf>,
    arguments: Vec<String>,
    timeout_ms: Option<u64>,
    conflict_strategy: ExecutionConflictStrategy,
    overridden_variable_count: usize,
    run_configuration_id: Option<String>,
    run_configuration_name: Option<String>,
    /// Combined launch-block estimate in bytes (see `launch_size_bytes`),
    /// computed from names and lengths only. Populated only when the
    /// executable resolved; an unresolved executable is reported through
    /// the preflight status instead.
    launch_bytes: Option<usize>,
    /// Secret-environment share of `launch_bytes`.
    launch_secret_bytes: Option<usize>,
}

pub(crate) struct ExecutionService {
    projects: Arc<ProjectService>,
    environments: Arc<EnvironmentService>,
    run_configurations: Arc<RunConfigurationService>,
    usage: Arc<UsageService>,
    process: Arc<dyn ProcessRunner>,
    roots: Arc<dyn ProjectRootResolver>,
}

/// Requested environments resolved in caller order, retaining zero-variable
/// environments for evidence and canonical names for authorization.
struct ResolvedEnvironmentSelection {
    ids: Vec<String>,
    names: Vec<String>,
    revisions: Vec<u64>,
    working_directory_segments: Vec<Option<String>>,
    canonical_references: Vec<String>,
}

fn resolve_environment_selection(
    available: &[crate::modules::environment::EnvironmentSummary],
    environments: &[String],
) -> Result<ResolvedEnvironmentSelection, CredentialError> {
    let mut selection = ResolvedEnvironmentSelection {
        ids: Vec::with_capacity(environments.len()),
        names: Vec::with_capacity(environments.len()),
        revisions: Vec::with_capacity(environments.len()),
        working_directory_segments: Vec::with_capacity(environments.len()),
        canonical_references: Vec::with_capacity(environments.len()),
    };
    for reference in environments {
        let normalized = normalize_name(reference);
        let Some(environment) = available.iter().find(|candidate| {
            candidate.id == *reference
                || candidate.name.to_lowercase() == normalized
                || normalize_name(&candidate.name) == normalized
        }) else {
            return Err(CredentialError::NotFound);
        };
        if selection.ids.contains(&environment.id) {
            return Err(CredentialError::Validation(
                "environments must be unique".into(),
            ));
        }
        selection.ids.push(environment.id.clone());
        selection.names.push(environment.name.clone());
        selection.revisions.push(environment.revision);
        selection
            .working_directory_segments
            .push(environment.working_directory.clone());
        selection
            .canonical_references
            .push(environment.name.clone());
    }
    Ok(selection)
}

fn credential_references(variables: &[PlannedVariable]) -> Vec<ExecutionCredentialReference> {
    let mut references = variables
        .iter()
        .filter_map(|variable| {
            Some(ExecutionCredentialReference {
                credential_id: variable.credential_id.clone()?,
                credential_revision: variable.credential_revision?,
                field_key: variable.field_key.clone()?,
            })
        })
        .collect::<Vec<_>>();
    references.sort_by(|a, b| {
        a.credential_id
            .cmp(&b.credential_id)
            .then(a.field_key.cmp(&b.field_key))
    });
    references.dedup_by(|a, b| a.credential_id == b.credential_id && a.field_key == b.field_key);
    references
}

fn now_timestamp() -> Result<String, CredentialError> {
    format_canonical_timestamp(std::time::SystemTime::now()).ok_or(CredentialError::Internal)
}

fn opaque_id(prefix: &str) -> Result<String, CredentialError> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| CredentialError::Crypto)?;
    Ok(prefixed_uuid4_from_bytes(prefix, &bytes))
}

fn validate_invocation(
    agent_id: Option<&str>,
    environments: &[String],
    executable: &str,
    arguments: &[String],
    timeout_ms: Option<u64>,
) -> Result<(), CredentialError> {
    if agent_id.is_some() {
        return Err(CredentialError::Unsupported);
    }
    if environments.is_empty() || environments.len() > MAX_ENVIRONMENTS {
        return Err(CredentialError::Validation(
            "one to eight environments may be selected".into(),
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for reference in environments {
        if !seen.insert(normalize_name(reference)) {
            return Err(CredentialError::Validation(
                "environments must be unique".into(),
            ));
        }
    }
    if executable.is_empty() || executable.len() > 4096 || executable.chars().any(char::is_control)
    {
        return Err(CredentialError::Validation(
            "executable is outside bounds".into(),
        ));
    }
    if cfg!(windows)
        && Path::new(executable)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("cmd") || extension.eq_ignore_ascii_case("bat")
            })
    {
        return Err(CredentialError::Validation(
            "Windows command scripts cannot be spawned shell-free".into(),
        ));
    }
    if arguments.len() > MAX_ARGS
        || arguments
            .iter()
            .any(|arg| arg.len() > 4096 || arg.chars().any(char::is_control))
    {
        return Err(CredentialError::Validation(
            "child arguments are outside bounds".into(),
        ));
    }
    if timeout_ms.is_some_and(|timeout| timeout == 0 || timeout > MAX_TIMEOUT_MS) {
        return Err(CredentialError::Validation(
            "timeout must be between 1 millisecond and 24 hours".into(),
        ));
    }
    Ok(())
}

/// Resolves an executable name against a PATH value without spawning it.
/// Explicit paths (absolute or containing a separator) are checked directly.
fn resolve_executable(executable: &str, path_value: Option<&str>) -> Option<PathBuf> {
    fn usable_file(path: &Path) -> Option<PathBuf> {
        let metadata = std::fs::metadata(path).ok()?;
        if !metadata.is_file() {
            return None;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            if metadata.permissions().mode() & 0o111 == 0 {
                return None;
            }
        }
        std::fs::canonicalize(path).ok()
    }
    let direct = Path::new(executable);
    if direct.is_absolute() || direct.components().count() > 1 {
        return usable_file(direct);
    }
    let path_value = path_value.unwrap_or_default();
    for directory in std::env::split_paths(path_value) {
        let candidate = directory.join(executable);
        if let Some(found) = usable_file(&candidate) {
            return Some(found);
        }
        #[cfg(windows)]
        if let Some(found) = usable_file(&candidate.with_extension("exe")) {
            return Some(found);
        }
    }
    None
}

fn redact_bytes(
    mut input: Zeroizing<Vec<u8>>,
    secrets: &[Zeroizing<String>],
) -> Zeroizing<Vec<u8>> {
    for secret in secrets {
        if secret.is_empty() {
            continue;
        }
        // Windows text-mode children commonly translate LF to CRLF on stdout.
        // Treat that transformed byte sequence as the same secret for
        // redaction while retaining the exact original for binary/write-through
        // children. This is deliberately conservative: plaintext must not leak
        // merely because a child runtime normalized newline bytes.
        let mut needles = vec![Zeroizing::new(secret.as_bytes().to_vec())];
        let crlf = Zeroizing::new(secret.replace('\n', "\r\n"));
        if crlf.as_str() != secret.as_str() {
            needles.push(Zeroizing::new(crlf.as_bytes().to_vec()));
        }
        for needle in needles {
            let mut next = Vec::with_capacity(input.len());
            let mut cursor = 0usize;
            while cursor < input.len() {
                if input[cursor..].starts_with(&needle) {
                    next.extend_from_slice(b"[REDACTED]");
                    cursor += needle.len();
                } else {
                    next.push(input[cursor]);
                    cursor += 1;
                }
            }
            // Move the redacted allocation into its zeroizing owner before
            // erasing the prior buffer, so plaintext capture never becomes a
            // second unmanaged copy inside this transformation chain.
            let mut previous = std::mem::replace(&mut input, Zeroizing::new(next));
            previous.zeroize();
        }
    }
    input
}

struct CaptureState {
    bytes: Zeroizing<Vec<u8>>,
    limit_exceeded: bool,
}

fn spawn_capture(
    mut reader: impl Read + Send + 'static,
    limit_flag: Arc<AtomicBool>,
) -> std::thread::JoinHandle<CaptureState> {
    std::thread::spawn(move || {
        let mut state = CaptureState {
            bytes: Zeroizing::new(Vec::new()),
            limit_exceeded: false,
        };
        let mut buffer = [0u8; 8192];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let remaining = MAX_CAPTURE_BYTES.saturating_sub(state.bytes.len());
                    if count > remaining {
                        state.limit_exceeded = true;
                        limit_flag.store(true, Ordering::Relaxed);
                    }
                    state
                        .bytes
                        .extend_from_slice(&buffer[..count.min(remaining)]);
                }
            }
        }
        buffer.zeroize();
        state
    })
}

fn update_record_status(
    usage: &UsageService,
    vault_id: Option<&str>,
    execution_id: &str,
    mutate: impl FnMut(&mut ExecutionRecord),
) {
    let _ = usage.update_execution(vault_id, execution_id, mutate);
}

struct EffectiveInvocation {
    configuration: Option<RunConfigurationSummary>,
    executable: String,
    arguments: Vec<String>,
    environments: Vec<String>,
    timeout_ms: Option<u64>,
    conflict_strategy: ExecutionConflictStrategy,
}

/// Resolved working-directory display state for an interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkingDirectoryStatus {
    pub path: Option<String>,
    pub source: Option<&'static str>,
    pub error: Option<String>,
}

impl ExecutionService {
    pub(crate) fn new(
        projects: Arc<ProjectService>,
        environments: Arc<EnvironmentService>,
        run_configurations: Arc<RunConfigurationService>,
        usage: Arc<UsageService>,
        process: Arc<dyn ProcessRunner>,
        roots: Arc<dyn ProjectRootResolver>,
    ) -> Self {
        Self {
            projects,
            environments,
            run_configurations,
            usage,
            process,
            roots,
        }
    }

    /// Resolves the effective invocation inputs. A saved run configuration is
    /// authoritative for executable, arguments, environments, conflict
    /// strategy, and timeout; conflicting caller input fails closed instead of
    /// silently diverging from the saved definition.
    fn effective_invocation(
        &self,
        request: &ManagedRunRequest,
    ) -> Result<EffectiveInvocation, CredentialError> {
        let configuration = match &request.run_configuration_id {
            Some(reference) => Some(self.run_configurations.resolve_for_execution(
                request.vault_id.as_deref(),
                &request.project,
                reference,
            )?),
            None => None,
        };
        if configuration.is_some()
            && (!request.executable.is_empty()
                || !request.arguments.is_empty()
                || !request.environments.is_empty()
                || request.timeout_ms.is_some()
                || request.conflict_strategy.is_some())
        {
            return Err(CredentialError::Validation(
                "run configuration executable, arguments, environments, conflict strategy, and timeout are authoritative; remove conflicting invocation input".into(),
            ));
        }
        let executable = configuration
            .as_ref()
            .map_or_else(|| request.executable.clone(), |c| c.executable.clone());
        let arguments = configuration
            .as_ref()
            .map_or_else(|| request.arguments.clone(), |c| c.arguments.clone());
        let environments = configuration
            .as_ref()
            .map_or_else(|| request.environments.clone(), |c| c.environments.clone());
        let timeout_ms = configuration
            .as_ref()
            .map_or(request.timeout_ms, |c| c.timeout_ms);
        let conflict_strategy = configuration
            .as_ref()
            .and_then(|c| c.conflict_strategy.as_deref())
            .and_then(ExecutionConflictStrategy::from_wire)
            .or(request.conflict_strategy)
            .unwrap_or_default();
        validate_invocation(
            request.agent_id.as_deref(),
            &environments,
            &executable,
            &arguments,
            timeout_ms,
        )?;
        Ok(EffectiveInvocation {
            configuration,
            executable,
            arguments,
            environments,
            timeout_ms,
            conflict_strategy,
        })
    }

    /// Authorizes one managed invocation and returns its resolved plan. Both
    /// real execution and secret-free preview use this single resolver path so
    /// a dry run cannot disagree with an actual run about authorization,
    /// duplicate effective names, or argument safety.
    fn plan(&self, request: &ManagedRunRequest) -> Result<ExecutionPlan, CredentialError> {
        let effective = self.effective_invocation(request)?;
        let configuration = effective.configuration;
        let executable = effective.executable;
        let arguments = effective.arguments;
        let environments = effective.environments;
        let timeout_ms = effective.timeout_ms;
        let conflict_strategy = effective.conflict_strategy;

        let project = self
            .projects
            .get(request.vault_id.as_deref(), &request.project)?;

        // Evidence lists follow the *requested* environment order and keep
        // environments that contribute no variables, so the record shows
        // exactly what was selected, in selection order.
        let resolved_selection =
            resolve_environment_selection(&project.environments, &environments)?;
        let (resolved, resolution) = self.environments.resolve_authorized(
            request.vault_id.as_deref(),
            &request.project,
            &resolved_selection.canonical_references,
            request.confirmed,
            conflict_strategy,
        )?;
        let variables = resolved
            .into_iter()
            .map(|variable| PlannedVariable {
                name: variable.name,
                value: variable.value,
                sensitive: variable.sensitive,
                credential_id: variable.credential_id,
                credential_revision: variable.credential_revision,
                field_key: variable.field_key,
            })
            .collect::<Vec<_>>();
        if variables.iter().any(|variable| {
            !variable.value.is_empty()
                && arguments
                    .iter()
                    .any(|argument| argument.contains(variable.value.as_str()))
        }) {
            return Err(CredentialError::Validation(
                "child arguments must not contain resolved secret values".into(),
            ));
        }
        let credential_references = credential_references(&variables);

        let (working_directory, source) = self.resolve_working_directory(
            request,
            &project.summary,
            configuration
                .as_ref()
                .and_then(|c| c.working_directory.as_deref()),
            &resolved_selection.working_directory_segments,
        )?;
        let path_value = base_environment()
            .get("PATH")
            .map(String::as_str)
            .map(str::to_owned);
        let resolved_executable = resolve_executable(&executable, path_value.as_deref());
        let (launch_bytes, launch_secret_bytes) =
            launch_budget(resolved_executable.as_ref(), &arguments, &variables);

        Ok(ExecutionPlan {
            vault_id: project.summary.vault_id,
            project_id: project.summary.id,
            project_name: project.summary.name,
            environment_ids: resolved_selection.ids,
            environment_names: resolved_selection.names,
            environment_revisions: resolved_selection.revisions,
            credential_references,
            variables,
            working_directory,
            working_directory_source: source,
            executable,
            resolved_executable,
            arguments,
            timeout_ms,
            conflict_strategy,
            overridden_variable_count: resolution.overridden_count,
            run_configuration_id: configuration.as_ref().map(|c| c.id.clone()),
            run_configuration_name: configuration.as_ref().map(|c| c.name.clone()),
            launch_bytes,
            launch_secret_bytes,
        })
    }

    /// Working-directory precedence: one-time override, run-configuration
    /// segment, first environment segment in requested order, project
    /// segment. There is deliberately no fallback to the Trvaru process
    /// directory: an unconfigured run blocks with an actionable error.
    /// Stored segments resolve under the machine-local project root and the
    /// final candidate must exist as a directory.
    fn resolve_working_directory(
        &self,
        request: &ManagedRunRequest,
        summary: &crate::modules::project::ProjectSummary,
        configuration_segment: Option<&str>,
        environment_segments: &[Option<String>],
    ) -> Result<(PathBuf, &'static str), CredentialError> {
        let profile_present = request
            .profile_id
            .as_deref()
            .is_some_and(|id| !id.is_empty());
        let project_root = request
            .profile_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .and_then(|profile_id| {
                self.roots.project_root(
                    request.config_dir.as_deref(),
                    profile_id,
                    &summary.vault_id,
                    &summary.id,
                )
            });
        Self::resolve_working_directory_inputs(
            request.working_directory.as_deref(),
            configuration_segment,
            environment_segments,
            summary.working_directory.as_deref(),
            project_root.as_deref(),
            profile_present,
        )
    }

    /// Resolves and displays the working directory for an interface without
    /// starting a child process. This is the same precedence and validation
    /// the runner uses: one-time override, run configuration, environment,
    /// then project (joined under the machine-local project root).
    #[allow(clippy::too_many_arguments)] // One explicit non-secret input per resolution tier.
    pub(crate) fn working_directory_status(
        &self,
        vault_id: &str,
        project_id: &str,
        project_segment: Option<&str>,
        environment_segments: &[Option<String>],
        override_path: Option<&Path>,
        profile_id: Option<&str>,
        config_dir: Option<&str>,
    ) -> WorkingDirectoryStatus {
        let profile_present = profile_id.is_some_and(|id| !id.is_empty());
        let project_root = profile_id
            .filter(|id| !id.is_empty())
            .and_then(|profile_id| {
                self.roots
                    .project_root(config_dir, profile_id, vault_id, project_id)
            });
        match Self::resolve_working_directory_inputs(
            override_path,
            None,
            environment_segments,
            project_segment,
            project_root.as_deref(),
            profile_present,
        ) {
            Ok((path, source)) => WorkingDirectoryStatus {
                path: Some(path.to_string_lossy().into_owned()),
                source: Some(source),
                error: None,
            },
            Err(CredentialError::Validation(message)) => WorkingDirectoryStatus {
                path: None,
                source: None,
                error: Some(message),
            },
            Err(_) => WorkingDirectoryStatus {
                path: None,
                source: None,
                error: Some("the working directory could not be resolved safely".to_owned()),
            },
        }
    }

    /// Precedence and validation shared by execution planning and interface
    /// display. Kept free of storage so all four resolution tiers are
    /// testable with synthetic directories.
    fn resolve_working_directory_inputs(
        override_path: Option<&Path>,
        configuration_segment: Option<&str>,
        environment_segments: &[Option<String>],
        project_segment: Option<&str>,
        project_root: Option<&Path>,
        profile_present: bool,
    ) -> Result<(PathBuf, &'static str), CredentialError> {
        let (candidate, source): (PathBuf, &'static str) = if let Some(override_path) =
            override_path
        {
            (override_path.to_path_buf(), "oneTime")
        } else {
            let (segment, source) = if let Some(segment) = configuration_segment {
                (Some(segment.to_owned()), "runConfiguration")
            } else if let Some(segment) = environment_segments.iter().flatten().next() {
                (Some(segment.clone()), "environment")
            } else {
                (project_segment.map(str::to_owned), "project")
            };
            let Some(segment) = segment else {
                return Err(CredentialError::Validation(
                    "no working directory is configured for this run; choose one in the run panel or with --working-directory (Trvaru never substitutes its own process directory)"
                        .into(),
                ));
            };
            if !profile_present {
                return Err(CredentialError::Validation(
                    "a profile-scoped local working directory cannot be resolved without the active profile id"
                        .into(),
                ));
            }
            let Some(root) = project_root else {
                return Err(CredentialError::Validation(
                    "no local project root is mapped on this machine for this project; choose the project directory once and Trvaru will remember it locally"
                        .into(),
                ));
            };
            let mut joined = root.to_path_buf();
            for component in segment.split('/').filter(|part| !part.is_empty()) {
                joined.push(component);
            }
            (joined, source)
        };
        // A relative one-time override resolves against the invoker's
        // directory (the user named it explicitly); stored segments always
        // join under an absolute mapped root above. Either way the final
        // candidate must canonicalize to an existing directory.
        let working_directory = std::fs::canonicalize(&candidate).map_err(|_| {
            CredentialError::Validation(format!(
                "working directory {} does not exist or is not a directory",
                candidate.display()
            ))
        })?;
        if !working_directory.is_dir() {
            return Err(CredentialError::Validation(format!(
                "working directory {} does not exist or is not a directory",
                candidate.display()
            )));
        }
        Ok((working_directory, source))
    }
    /// Best-effort encrypted evidence for an authorization refusal. The
    /// refusal itself remains authoritative; recording must never turn it
    /// into a success or a different error. Only errors produced after the
    /// project/environment selection was validated are recorded here.
    #[allow(clippy::too_many_lines)] // Denial evidence is one coherent encrypted record construction; splitting it would obscure the lifecycle invariant.
    fn record_authorization_denial(&self, request: &ManagedRunRequest, error: &CredentialError) {
        let classification = match error {
            CredentialError::ConfirmationRequired => "confirmation-required",
            CredentialError::AuthorizationDenied => "authorization-denied",
            _ => return,
        };
        let configuration = match &request.run_configuration_id {
            Some(reference) => match self.run_configurations.resolve_for_execution(
                request.vault_id.as_deref(),
                &request.project,
                reference,
            ) {
                Ok(configuration) => Some(configuration),
                Err(_) => return,
            },
            None => None,
        };
        let executable = configuration
            .as_ref()
            .map_or_else(|| request.executable.clone(), |c| c.executable.clone());
        let arguments = configuration
            .as_ref()
            .map_or_else(|| request.arguments.clone(), |c| c.arguments.clone());
        let environments = configuration
            .as_ref()
            .map_or_else(|| request.environments.clone(), |c| c.environments.clone());
        let conflict_strategy = request
            .conflict_strategy
            .or_else(|| {
                configuration
                    .as_ref()
                    .and_then(|c| c.conflict_strategy.as_deref())
                    .and_then(ExecutionConflictStrategy::from_wire)
            })
            .unwrap_or_default();
        let Ok(project) = self
            .projects
            .get(request.vault_id.as_deref(), &request.project)
        else {
            return;
        };
        let Ok(selection) = resolve_environment_selection(&project.environments, &environments)
        else {
            return;
        };
        let working_directory = self
            .resolve_working_directory(
                request,
                &project.summary,
                configuration
                    .as_ref()
                    .and_then(|c| c.working_directory.as_deref()),
                &selection.working_directory_segments,
            )
            .map(|(path, _)| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(timestamp) = now_timestamp() else {
            return;
        };
        let (Ok(execution_id), Ok(correlation_id)) = (opaque_id("exec_"), opaque_id("corr_"))
        else {
            return;
        };
        let credential_references = self
            .environments
            .credential_references_until_authorization_boundary(
                request.vault_id.as_deref(),
                &request.project,
                &selection.canonical_references,
                request.confirmed,
                conflict_strategy,
            )
            .unwrap_or_default();
        let record = ExecutionRecord {
            id: execution_id.clone(),
            correlation_id,
            vault_id: project.summary.vault_id.clone(),
            profile_id: request.profile_id.clone(),
            database_id: None,
            project_id: project.summary.id.clone(),
            project_name: project.summary.name.clone(),
            environment_ids: selection.ids,
            environment_names: selection.names,
            environment_revisions: selection.revisions,
            // References reached before the authorization boundary are evidence
            // of what was requested, not what was delivered; delivery remains zero.
            credential_references,
            requester: "local-user".into(),
            request_source: request.request_source.clone(),
            agent_id: request.agent_id.clone(),
            working_directory,
            executable,
            arguments,
            process_id: None,
            runner_process_id: std::process::id(),
            status: "denied".into(),
            requested_at: timestamp.clone(),
            started_at: None,
            completed_at: Some(timestamp),
            duration_ms: None,
            authorized_variable_count: 0,
            delivered_variable_count: 0,
            run_configuration_id: configuration.as_ref().map(|c| c.id.clone()),
            run_configuration_name: configuration.as_ref().map(|c| c.name.clone()),
            overridden_variable_count: 0,
            conflict_strategy: Some(conflict_strategy.as_wire().to_owned()),
            exit_code: None,
            failure_classification: Some(classification.into()),
            termination_reason: Some("authorization".into()),
            cleanup_outcome: Some("not-needed".into()),
            revision: 0,
        };
        let _ = self.usage.upsert_execution_with_event(
            request.vault_id.as_deref(),
            record,
            "execution-denied",
            "execution",
            Some(execution_id.clone()),
            Some(execution_id),
            Some(project.summary.id.clone()),
            None,
            None,
            "denied",
            Some(serde_json::json!({"reason": classification})),
        );
    }

    /// Produces the secret-free dry-run projection. No child is spawned, no
    /// usage record is written, and only identities, counts, and source kinds
    /// leave this method. When the executable cannot be resolved the
    /// projection still returns (interfaces render the full plan), but it
    /// carries the `executable_unresolved` preflight failure so callers
    /// can refuse the run before anything is spawned or recorded.
    pub(crate) fn preview(
        &self,
        request: &ManagedRunRequest,
    ) -> Result<ManagedRunPreview, CredentialError> {
        let plan = self.plan(request)?;
        let mut source_kinds = BTreeMap::<String, usize>::new();
        for variable in &plan.variables {
            *source_kinds
                .entry(variable.source_kind().to_owned())
                .or_insert(0) += 1;
        }
        let resolved_executable = plan
            .resolved_executable
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned());
        let launch_limit_bytes = self.process.launch_size_limit();
        let (preflight_status, preflight_failure) = if plan.resolved_executable.is_none() {
            (
                "executable_unresolved",
                Some(format!(
                    "executable `{}` could not be resolved to a usable file; check the path or PATH before running",
                    plan.executable
                )),
            )
        } else if let (Some(bytes), Some(limit)) = (plan.launch_bytes, launch_limit_bytes)
            && bytes > limit
        {
            (
                "launch_too_large",
                Some(launch_too_large_message(
                    bytes,
                    plan.launch_secret_bytes.unwrap_or(0),
                    plan.variables.len(),
                    plan.arguments.len(),
                    Some(limit),
                )),
            )
        } else {
            ("ready", None)
        };
        Ok(ManagedRunPreview {
            vault_id: plan.vault_id,
            project_id: plan.project_id,
            project_name: plan.project_name,
            environment_ids: plan.environment_ids,
            environment_names: plan.environment_names,
            environment_revisions: plan.environment_revisions,
            executable: plan.executable,
            resolved_executable,
            preflight_status,
            preflight_failure,
            arguments: plan.arguments,
            working_directory: plan.working_directory.to_string_lossy().into_owned(),
            working_directory_source: plan.working_directory_source,
            authorized_variable_count: plan.variables.len(),
            delivered_variable_count: 0,
            overridden_variable_count: plan.overridden_variable_count,
            conflict_strategy: plan.conflict_strategy.as_wire(),
            run_configuration_id: plan.run_configuration_id,
            run_configuration_name: plan.run_configuration_name,
            source_kinds: source_kinds.into_iter().collect(),
            sensitive_variable_count: plan
                .variables
                .iter()
                .filter(|variable| variable.sensitive)
                .count(),
            credential_reference_count: plan.credential_references.len(),
            launch_bytes: plan.launch_bytes,
            launch_secret_bytes: plan.launch_secret_bytes,
            launch_limit_bytes,
        })
    }

    /// Executes one authorized child shell-free. The child is deliberately not
    /// a sandbox: it receives plaintext environment values and may disclose them.
    /// This service enforces no-shell invocation, minimal inherited environment,
    /// bounded captured output, timeout termination, and encrypted redacted traces.
    ///
    /// One lifecycle transaction is kept together deliberately: authorization,
    /// encrypted record writes, spawn, supervision, and terminal classification
    /// must not be reordered by a caller. The request stays by value because the
    /// shared CLI and desktop IPC contract construct it owned.
    #[allow(clippy::too_many_lines, clippy::needless_pass_by_value)]
    pub(crate) fn run_managed(
        &self,
        request: ManagedRunRequest,
    ) -> Result<ManagedRunResult, CredentialError> {
        let plan = match self.plan(&request) {
            Ok(plan) => plan,
            Err(error) => {
                self.record_authorization_denial(&request, &error);
                return Err(error);
            }
        };
        let requested_at = now_timestamp()?;
        let execution_id = opaque_id("exec_")?;
        let correlation_id = opaque_id("corr_")?;
        let cwd_text = plan.working_directory.to_string_lossy().into_owned();
        let authorized_variable_count = plan.variables.len();
        let mut record = ExecutionRecord {
            id: execution_id.clone(),
            correlation_id,
            vault_id: plan.vault_id.clone(),
            profile_id: request.profile_id.clone(),
            database_id: None,
            project_id: plan.project_id.clone(),
            project_name: plan.project_name.clone(),
            environment_ids: plan.environment_ids.clone(),
            environment_names: plan.environment_names.clone(),
            environment_revisions: plan.environment_revisions.clone(),
            credential_references: plan.credential_references.clone(),
            requester: "local-user".into(),
            request_source: request.request_source.clone(),
            agent_id: request.agent_id.clone(),
            working_directory: cwd_text,
            executable: plan.executable.clone(),
            arguments: plan.arguments.clone(),
            process_id: None,
            runner_process_id: std::process::id(),
            status: "requested".into(),
            requested_at,
            started_at: None,
            completed_at: None,
            duration_ms: None,
            authorized_variable_count,
            delivered_variable_count: 0,
            run_configuration_id: plan.run_configuration_id.clone(),
            run_configuration_name: plan.run_configuration_name.clone(),
            overridden_variable_count: plan.overridden_variable_count,
            conflict_strategy: Some(plan.conflict_strategy.as_wire().to_owned()),
            exit_code: None,
            failure_classification: None,
            termination_reason: None,
            cleanup_outcome: None,
            revision: 0,
        };
        self.usage.upsert_execution_with_event(
            request.vault_id.as_deref(),
            record.clone(),
            "execution-requested",
            "execution",
            Some(execution_id.clone()),
            Some(execution_id.clone()),
            Some(record.project_id.clone()),
            None,
            None,
            "requested",
            None,
        )?;

        let mut secret_environment = SecretEnvironment::default();
        let mut secrets = Vec::new();
        for variable in &plan.variables {
            secret_environment.insert(
                variable.name.clone(),
                SecretBytes::from_slice(variable.value.as_bytes()),
            );
            // Redaction only runs over captured output; without capture the
            // child writes straight to the inherited descriptors, so no
            // second copy of each secret is needed in this process.
            if request.capture_output {
                secrets.push(Zeroizing::new(variable.value.to_string()));
            }
        }
        let attempt_started = Instant::now();
        let Some(resolved_executable) = plan.resolved_executable.as_ref() else {
            finalize_failure(
                self,
                &request,
                &execution_id,
                "spawn-not-found",
                "failed",
                attempt_started,
            );
            return Err(CredentialError::ExecutableNotFound);
        };
        let invocation = ProcessInvocation::new(
            resolved_executable.to_string_lossy().into_owned(),
            plan.arguments.clone(),
        )
        .with_working_directory(Path::new(&record.working_directory).to_path_buf());
        let spawn = ProcessSpawn::new(invocation, secret_environment, request.capture_output);

        let mut child = match self.process.spawn(&spawn) {
            Ok(child) => child,
            Err(ProcessSpawnFailure::NotFound) => {
                finalize_failure(
                    self,
                    &request,
                    &execution_id,
                    "spawn-not-found",
                    "failed",
                    attempt_started,
                );
                return Err(CredentialError::ExecutableNotFound);
            }
            Err(ProcessSpawnFailure::TooLarge) => {
                finalize_failure(
                    self,
                    &request,
                    &execution_id,
                    "spawn-too-large",
                    "failed",
                    attempt_started,
                );
                let limit = self.process.launch_size_limit();
                let message = launch_too_large_message(
                    plan.launch_bytes.unwrap_or(0),
                    plan.launch_secret_bytes.unwrap_or(0),
                    authorized_variable_count,
                    plan.arguments.len(),
                    limit,
                );
                return Err(CredentialError::LaunchTooLarge(message));
            }
            Err(ProcessSpawnFailure::Failed) => {
                finalize_failure(
                    self,
                    &request,
                    &execution_id,
                    "spawn-failed",
                    "failed",
                    attempt_started,
                );
                return Err(CredentialError::Validation(
                    "child process could not be spawned".into(),
                ));
            }
        };
        let started_clock = Instant::now();
        record.process_id = Some(child.id());
        record.status = "running".into();
        record.started_at = Some(now_timestamp()?);
        record.delivered_variable_count = authorized_variable_count;
        let _ = self.usage.update_execution_lifecycle_with_event(
            request.vault_id.as_deref(),
            &execution_id,
            &record.project_id,
            "process-started",
            "running",
            None,
            |existing| {
                existing.process_id = record.process_id;
                existing.status = "running".into();
                existing.started_at.clone_from(&record.started_at);
                existing.delivered_variable_count = authorized_variable_count;
            },
        );

        let output_limit_flag = Arc::new(AtomicBool::new(false));
        let stdout_handle = child
            .take_stdout()
            .map(|reader| spawn_capture(reader, Arc::clone(&output_limit_flag)));
        let stderr_handle = child
            .take_stderr()
            .map(|reader| spawn_capture(reader, Arc::clone(&output_limit_flag)));
        let timeout = plan.timeout_ms.map(Duration::from_millis);
        let mut timed_out = false;
        let mut interrupted = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {
                    if output_limit_flag.load(Ordering::Relaxed) {
                        break child.interrupt();
                    }
                    if request
                        .cancel_requested
                        .as_ref()
                        .is_some_and(|flag| flag.is_requested())
                    {
                        interrupted = true;
                        break child.interrupt();
                    }
                    if timeout.is_some_and(|limit| started_clock.elapsed() >= limit) {
                        timed_out = true;
                        break child.interrupt();
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break None,
            }
        };
        let stdout_capture = stdout_handle.and_then(|handle| handle.join().ok());
        let stderr_capture = stderr_handle.and_then(|handle| handle.join().ok());
        let output_limit = stdout_capture
            .as_ref()
            .is_some_and(|capture| capture.limit_exceeded)
            || stderr_capture
                .as_ref()
                .is_some_and(|capture| capture.limit_exceeded);
        let duration_ms = u64::try_from(started_clock.elapsed().as_millis()).unwrap_or(u64::MAX);
        let exit_code = status.and_then(ProcessExit::code);
        let signal = status.and_then(ProcessExit::signal);
        let force_killed = status.is_some_and(ProcessExit::force_killed);
        // Operator cancellation is terminal and truthful: the child was
        // interrupted by Trvaru itself, so the record must never stay
        // `running` (which `usage list --active` and analytics treat as
        // live) or be misreported as a child failure.
        let final_status = if interrupted {
            "cancelled"
        } else if timed_out {
            "timed-out"
        } else if output_limit || signal.is_some() || exit_code.is_some_and(|code| code != 0) {
            "failed"
        } else if status.is_some() {
            "completed"
        } else {
            "unknown"
        };
        let failure_classification = if interrupted {
            Some("operator-interrupted")
        } else if timed_out {
            Some("timeout")
        } else if output_limit {
            Some("output-limit")
        } else if signal.is_some() {
            Some("child-signal")
        } else if exit_code.is_some_and(|code| code != 0) {
            Some("child-exit")
        } else {
            None
        };
        let termination_reason = if interrupted {
            Some("operator-cancelled")
        } else if timed_out {
            Some("timeout")
        } else if output_limit {
            Some("output-limit")
        } else {
            None
        };
        let _ = self.usage.update_execution_lifecycle_with_event(
            request.vault_id.as_deref(),
            &execution_id,
            &record.project_id,
            "process-exited",
            final_status,
            None,
            |existing| {
                existing.status = final_status.into();
                existing.completed_at = format_canonical_timestamp(std::time::SystemTime::now());
                existing.duration_ms = Some(duration_ms);
                existing.exit_code = exit_code;
                existing.failure_classification = failure_classification.map(str::to_owned);
                existing.termination_reason = termination_reason.map(str::to_owned);
                existing.cleanup_outcome = Some(
                    if (timed_out || output_limit || interrupted) && force_killed {
                        "direct-child-force-killed".into()
                    } else if timed_out || output_limit || interrupted {
                        "direct-child-terminated".into()
                    } else {
                        "not-needed".into()
                    },
                );
            },
        );
        let stdout = stdout_capture.map(|capture| redact_bytes(capture.bytes, &secrets));
        let stderr = stderr_capture.map(|capture| redact_bytes(capture.bytes, &secrets));
        drop(secrets);
        Ok(ManagedRunResult {
            execution_id,
            status: final_status.into(),
            exit_code,
            signal,
            stdout,
            stderr,
            timed_out,
            output_limit,
            cancelled: interrupted,
            interrupting_signal: if interrupted {
                request
                    .cancel_requested
                    .as_ref()
                    .and_then(|flag| flag.interrupting_signal())
            } else {
                None
            },
            failure_classification: failure_classification.map(str::to_owned),
            termination_reason: termination_reason.map(str::to_owned),
            duration_ms,
        })
    }

    /// Legacy generic feature dispatch remains fail-closed; real execution enters
    /// through typed `run_managed` use cases rather than stringly operation replay.
    pub(crate) fn execute_operation(
        _invocation: &CommandInvocation,
        _context: &AppContext,
    ) -> Result<CommandOutcome, AppError> {
        Err(AppError::new(
            ErrorCode::Unimplemented,
            "execution is only available through typed managed-run use cases",
        ))
    }
}

/// Launch-size estimate from names and lengths only. Each layer is
/// individually valid (up to 1,000 variables of up to 1 MiB), so the combined
/// block is the quantity the OS caps and the one preview must report before
/// a spawn rejection does. `None` pairs when the executable did not resolve:
/// that failure is reported through the preflight status instead.
fn launch_budget(
    resolved_executable: Option<&PathBuf>,
    arguments: &[String],
    variables: &[PlannedVariable],
) -> (Option<usize>, Option<usize>) {
    let Some(resolved) = resolved_executable else {
        return (None, None);
    };
    let mut secret_environment = SecretEnvironment::default();
    for variable in variables {
        secret_environment.insert(
            variable.name.clone(),
            SecretBytes::from_slice(variable.value.as_bytes()),
        );
    }
    let secret_bytes = secret_environment
        .iter()
        .map(|(name, value)| environment_entry_bytes(name, value.expose_secret().len()))
        .fold(0usize, usize::saturating_add);
    (
        Some(launch_size_bytes(
            &resolved.to_string_lossy(),
            arguments,
            &secret_environment,
        )),
        Some(secret_bytes),
    )
}

/// Counts-and-bytes-only description of an oversize launch block. This is
/// the one message shape shared by preflight estimation and spawn-time OS
/// rejection, so both report identical numbers and neither ever embeds a
/// variable name or value.
fn launch_too_large_message(
    total_bytes: usize,
    secret_bytes: usize,
    variable_count: usize,
    argument_count: usize,
    limit_bytes: Option<usize>,
) -> String {
    let limit_clause = limit_bytes.map_or_else(
        || "the OS limit could not be probed".to_owned(),
        |limit| format!("the OS limit is {limit} bytes"),
    );
    format!(
        "the combined launch block is {total_bytes} bytes ({secret_bytes} secret-environment bytes across {variable_count} variables, {argument_count} arguments), but {limit_clause}; reduce the number of selected environments or the size of their values, or split the work across runs"
    )
}

fn finalize_failure(
    service: &ExecutionService,
    request: &ManagedRunRequest,
    execution_id: &str,
    classification: &'static str,
    status: &'static str,
    started: Instant,
) {
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    update_record_status(
        &service.usage,
        request.vault_id.as_deref(),
        execution_id,
        |record| {
            record.status = status.into();
            record.completed_at = format_canonical_timestamp(std::time::SystemTime::now());
            record.duration_ms = Some(duration_ms);
            record.failure_classification = Some(classification.into());
        },
    );
}

/// Startup reconciliation for executions whose runner died before the
/// terminal record could be persisted (SIGKILL, power loss, a wedged second
/// interruption). A leftover record is reconciled only when its runner is
/// provably gone: the recorded runner pid is dead (or is this process, which
/// cannot own another live run), or — when the pid is alive but belongs to
/// an unrelated process (pid reuse) — the record has been untouched past the
/// staleness bound. Records owned by live concurrent runners are never
/// touched. Reconciled records move to the terminal `interrupted` state
/// with a completion timestamp; history is preserved, never deleted, and a
/// second pass is a no-op because `interrupted` is terminal.
///
/// Must be called with the vault unlocked. The service's injected runner
/// provides only the never-signalling liveness probe.
impl ExecutionService {
    pub(crate) fn reconcile_incomplete_executions(
        &self,
        vault_id: Option<&str>,
    ) -> Result<usize, crate::modules::credential::domain::CredentialError> {
        let usage = &self.usage;
        let now_ms = crate::modules::activity::analytics::now_millis();
        let candidates = usage.incomplete_execution_candidates(vault_id)?;
        let mut reconciled = 0usize;
        for candidate in &candidates {
            if !runner_is_stale(candidate, self.process.as_ref(), now_ms) {
                continue;
            }
            let completed_at =
                format_canonical_timestamp(std::time::SystemTime::now()).unwrap_or_default();
            let mut changed = false;
            // Plain record update, deliberately without a lifecycle event:
            // the transition happens inside the same vault mutation, and an
            // event appended for a record that turned out terminal under a
            // concurrent runner would corrupt that execution's timeline.
            let updated = usage.update_execution(vault_id, &candidate.id, |record| {
                changed = reconcile_record(record, &completed_at);
            });
            if updated.is_ok() && changed {
                reconciled += 1;
            }
        }
        Ok(reconciled)
    }
}

/// Whether one incomplete record's runner is provably gone: dead pid, this
/// process, or a reused pid whose record is older than the staleness bound.
fn runner_is_stale(
    candidate: &crate::modules::activity::IncompleteExecutionCandidate,
    process: &dyn ProcessRunner,
    now_ms: i64,
) -> bool {
    let pid = candidate.runner_process_id;
    if pid == 0 || pid == std::process::id() || !process.process_is_alive(pid) {
        return true;
    }
    // Pid alive but not ours: either a live concurrent runner (fresh
    // record) or a reused pid (stale record). Only age distinguishes them;
    // an unparseable anchor fails closed (never reconcile on age alone).
    let anchor = candidate
        .started_at
        .as_deref()
        .unwrap_or(candidate.requested_at.as_str());
    crate::modules::activity::analytics::parse_timestamp_ms(anchor).is_some_and(|started_ms| {
        u64::try_from(now_ms.saturating_sub(started_ms)).unwrap_or(0)
            >= crate::modules::activity::analytics::STALE_EXECUTION_BOUND_MS
    })
}

/// Moves one incomplete record to the terminal `interrupted` state in
/// place. Returns whether the record changed, so already-terminal rows
/// (possible when a live runner finished between the id scan and this
/// mutation) are never rewritten.
fn reconcile_record(record: &mut ExecutionRecord, completed_at: &str) -> bool {
    if crate::modules::activity::terminal_execution_status(&record.status)
        || record.completed_at.is_some()
    {
        return false;
    }
    record.status = "interrupted".into();
    record.completed_at = Some(completed_at.to_owned());
    record.failure_classification = Some("runner-interrupted".into());
    record.termination_reason = Some("restart-reconciliation".into());
    record.cleanup_outcome = Some("not-needed".into());
    true
}

/// Reconciles every incomplete record inside one payload. Extracted so the
/// transition itself is unit-tested without a vault; the service-level
/// function above applies the same transition through the transactional
/// usage mutation (one vault revision per record, with lifecycle events).
#[cfg(test)]
fn reconcile_in_payload(
    payload: &mut crate::modules::credential::legacy::StructuredVaultPayload,
    completed_at: &str,
) -> usize {
    payload
        .executions
        .iter_mut()
        .map(|record| reconcile_record(record, completed_at))
        .filter(|changed| *changed)
        .count()
}

/// Conventional interruption exit code shared by adapters: 128+signal when
/// the interrupting signal is known, otherwise the SIGINT convention.
pub(crate) fn interruption_exit_code_for(signal: Option<i32>) -> i32 {
    signal.map_or(130, |signal| 128 + signal)
}

impl FeatureService for ExecutionService {
    fn execute(
        &self,
        invocation: &CommandInvocation,
        context: &AppContext,
    ) -> Result<CommandOutcome, AppError> {
        Self::execute_operation(invocation, context)
    }
}

#[cfg(test)]
mod tests {
    use zeroize::Zeroizing;

    use super::{
        CancellationFlag, ExecutionService, PlannedVariable, interruption_exit_code_for,
        launch_budget, launch_too_large_message, reconcile_in_payload, redact_bytes,
        resolve_executable,
    };
    use crate::modules::activity::model::ExecutionRecord;
    use crate::modules::credential::legacy::StructuredVaultPayload;

    fn sample_record(status: &str, completed_at: Option<&str>) -> ExecutionRecord {
        ExecutionRecord {
            id: "exec_sample".into(),
            correlation_id: "corr_sample".into(),
            vault_id: "vault-1".into(),
            profile_id: None,
            database_id: None,
            project_id: "proj-1".into(),
            project_name: "Demo".into(),
            environment_ids: vec!["env-1".into()],
            environment_names: vec!["dev".into()],
            environment_revisions: vec![1],
            credential_references: vec![],
            requester: "local-user".into(),
            request_source: "cli".into(),
            agent_id: None,
            working_directory: "/tmp".into(),
            executable: "/bin/true".into(),
            arguments: vec![],
            process_id: Some(4242),
            runner_process_id: 7,
            status: status.into(),
            requested_at: "2026-01-01T00:00:00Z".into(),
            started_at: Some("2026-01-01T00:00:01Z".into()),
            completed_at: completed_at.map(str::to_owned),
            duration_ms: None,
            authorized_variable_count: 0,
            delivered_variable_count: 0,
            run_configuration_id: None,
            run_configuration_name: None,
            overridden_variable_count: 0,
            conflict_strategy: None,
            exit_code: None,
            failure_classification: None,
            termination_reason: None,
            cleanup_outcome: None,
            revision: 0,
        }
    }

    #[test]
    fn reconciliation_moves_only_incomplete_records_to_terminal_interrupted() {
        // A runner that died mid-run leaves `running` with no completion
        // timestamp; that row (and only that row) is reconciled, in place,
        // with history preserved.
        let mut payload = StructuredVaultPayload {
            version: 5,
            vault_id: "vault-1".into(),
            project_contexts: vec![],
            groups: vec![],
            items: vec![],
            folders: vec![],
            tag_definitions: vec![],
            secure_notes: vec![],
            projects: vec![],
            run_configurations: vec![],
            usage_events: vec![],
            executions: vec![],
            organization_migration: None,
            attachments: vec![],
            history: vec![],
            snapshots: None,
            execution_policy: None,
            policy_candidates: None,
        };
        payload.executions = vec![
            sample_record("running", None),
            sample_record("completed", Some("2026-01-01T00:01:00Z")),
            sample_record("cancelled", Some("2026-01-01T00:02:00Z")),
        ];
        payload.executions[1].id = "exec_done".into();
        payload.executions[2].id = "exec_cancelled".into();

        let reconciled = reconcile_in_payload(&mut payload, "2026-01-01T01:00:00Z");
        assert_eq!(reconciled, 1);

        let stuck = &payload.executions[0];
        assert_eq!(stuck.status, "interrupted");
        assert_eq!(stuck.completed_at.as_deref(), Some("2026-01-01T01:00:00Z"));
        assert_eq!(
            stuck.failure_classification.as_deref(),
            Some("runner-interrupted")
        );
        assert_eq!(
            stuck.termination_reason.as_deref(),
            Some("restart-reconciliation")
        );
        assert!(
            crate::modules::activity::terminal_execution_status(&stuck.status),
            "reconciled rows must leave the Active set"
        );

        // Terminal history is untouched.
        assert_eq!(payload.executions[1].status, "completed");
        assert_eq!(
            payload.executions[1].completed_at.as_deref(),
            Some("2026-01-01T00:01:00Z")
        );
        assert_eq!(payload.executions[2].status, "cancelled");

        // Idempotent: a second pass reconciles nothing new.
        assert_eq!(
            reconcile_in_payload(&mut payload, "2026-01-01T02:00:00Z"),
            0
        );
    }

    #[test]
    fn interruption_exit_codes_follow_the_shell_convention() {
        assert_eq!(interruption_exit_code_for(Some(2)), 130);
        assert_eq!(interruption_exit_code_for(Some(15)), 143);
        assert_eq!(interruption_exit_code_for(None), 130);
    }

    #[test]
    fn cancellation_flag_is_default_off_and_latches() {
        // The supervision loop polls exactly this shared flag shape; the
        // signal registration in the CLI adapter is the only writer. The
        // recorded signal drives the exit code (SIGINT 2 -> 130,
        // SIGTERM 15 -> 143); SIGINT wins when both latch.
        let flag = CancellationFlag::default();
        assert!(!flag.is_requested());
        assert_eq!(flag.interrupting_signal(), None);
        flag.request(15);
        assert!(flag.is_requested());
        assert_eq!(flag.interrupting_signal(), Some(15));
        flag.request(2);
        assert_eq!(flag.interrupting_signal(), Some(2));
    }

    fn working_directory_root(name: &str) -> std::path::PathBuf {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(format!("wd-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create working-directory test root");
        root
    }

    #[test]
    fn working_directory_precedence_reports_the_actual_path_and_source() {
        let root = working_directory_root("precedence");
        let override_dir = root.join("override");
        let environment_dir = root.join("environment").join("nested");
        let project_dir = root.join("project").join("nested");
        for directory in [&override_dir, &environment_dir, &project_dir] {
            std::fs::create_dir_all(directory).expect("create tier directory");
        }

        let (path, source) = ExecutionService::resolve_working_directory_inputs(
            Some(&override_dir),
            Some("run-config-segment"),
            &[Some("nested".into())],
            Some("nested"),
            Some(&root),
            true,
        )
        .expect("override wins");
        assert_eq!(source, "oneTime");
        assert_eq!(
            path,
            std::fs::canonicalize(&override_dir).expect("canonical override")
        );

        let (path, source) = ExecutionService::resolve_working_directory_inputs(
            None,
            None,
            &[Some("nested".into())],
            Some("nested"),
            Some(&root.join("environment")),
            true,
        )
        .expect("environment resolves");
        assert_eq!(source, "environment");
        assert_eq!(
            path,
            std::fs::canonicalize(&environment_dir).expect("canonical env")
        );

        let (path, source) = ExecutionService::resolve_working_directory_inputs(
            None,
            None,
            &[],
            Some("nested"),
            Some(&root.join("project")),
            true,
        )
        .expect("project resolves");
        assert_eq!(source, "project");
        assert_eq!(
            path,
            std::fs::canonicalize(&project_dir).expect("canonical project")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn working_directory_missing_cases_fail_closed_with_actionable_reasons() {
        let root = working_directory_root("missing");
        let error = ExecutionService::resolve_working_directory_inputs(
            None,
            None,
            &[],
            None,
            Some(&root),
            true,
        )
        .expect_err("no configured segment");
        assert!(format!("{error}").contains("no working directory is configured"));
        let error = ExecutionService::resolve_working_directory_inputs(
            None,
            None,
            &[Some("nested".into())],
            None,
            None,
            true,
        )
        .expect_err("no mapped project root");
        assert!(format!("{error}").contains("no local project root"));
        let error = ExecutionService::resolve_working_directory_inputs(
            None,
            None,
            &[Some("nested".into())],
            None,
            Some(&root),
            false,
        )
        .expect_err("no active profile");
        assert!(format!("{error}").contains("profile id"));
        let missing = root.join("does-not-exist");
        let error = ExecutionService::resolve_working_directory_inputs(
            Some(&missing),
            None,
            &[],
            None,
            Some(&root),
            true,
        )
        .expect_err("missing directory");
        assert!(format!("{error}").contains("does not exist"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn executable_resolution_never_spawns_and_fails_closed() {
        assert!(resolve_executable("relative/not-here", None).is_none());
        assert!(
            resolve_executable(
                "definitely-not-a-real-executable-trvaru",
                Some("/bin:/usr/bin")
            )
            .is_none()
        );
        #[cfg(unix)]
        {
            // resolve_executable canonicalizes (symlink resolution is part of
            // the security contract), so expectations compare against the
            // canonical path: /bin/sh is a symlink to dash on many distros.
            let canonical_sh = std::fs::canonicalize("/bin/sh").ok();
            assert_eq!(resolve_executable("/bin/sh", None), canonical_sh);
            assert_eq!(
                resolve_executable("sh", Some("/bin:/usr/bin")),
                canonical_sh
            );
        }
    }

    #[test]
    fn redaction_covers_exact_and_crlf_transformed_multiline_values() {
        let secret = Zeroizing::new("line-one\nline-two".to_owned());
        let exact = redact_bytes(
            Zeroizing::new(b"prefix line-one\nline-two suffix".to_vec()),
            std::slice::from_ref(&secret),
        );
        assert_eq!(exact.as_slice(), b"prefix [REDACTED] suffix");
        let transformed = redact_bytes(
            Zeroizing::new(b"prefix line-one\r\nline-two suffix".to_vec()),
            std::slice::from_ref(&secret),
        );
        assert_eq!(transformed.as_slice(), b"prefix [REDACTED] suffix");
    }

    #[test]
    fn planned_variable_source_kinds_are_classified_without_values() {
        let direct = PlannedVariable {
            name: "DIRECT".into(),
            value: Zeroizing::new("synthetic-secret".into()),
            sensitive: true,
            credential_id: None,
            credential_revision: None,
            field_key: None,
        };
        assert_eq!(direct.source_kind(), "direct");
        let reference = PlannedVariable {
            name: "REFERENCE".into(),
            value: Zeroizing::new("synthetic-secret".into()),
            sensitive: false,
            credential_id: Some("cred_reference".into()),
            credential_revision: Some(1),
            field_key: Some("value".into()),
        };
        assert_eq!(reference.source_kind(), "credentialReference");
    }

    #[test]
    fn launch_budget_reports_counts_without_values() {
        // The budget is computed over names and lengths only: a canary value
        // must never be reachable from the estimate or its message.
        let canary = "launch-canary-value-never-reported";
        let variable = |name: &str, value: &str| PlannedVariable {
            name: name.to_owned(),
            value: Zeroizing::new(value.to_owned()),
            sensitive: true,
            credential_id: None,
            credential_revision: None,
            field_key: None,
        };
        let variables = vec![variable("SMALL", "x"), variable("CANARY", canary)];
        let resolved = std::path::PathBuf::from("/usr/bin/true");
        let (total, secret) = launch_budget(Some(&resolved), &["--flag".to_owned()], &variables);
        let total = total.expect("resolved executable budgets");
        let secret = secret.expect("secret share budgets");
        assert!(total > secret, "argv and inherited env join the total");
        assert!(
            secret > canary.len(),
            "names and NULs join the secret share"
        );

        let message = launch_too_large_message(total, secret, variables.len(), 1, Some(1024));
        // Failure messages stay static: interpolating the message
        // itself would put launch-derived text into test output.
        assert!(message.contains("bytes"), "message reports byte totals");
        assert!(message.contains("1024"), "message reports the limit");
        assert!(
            !message.contains(canary),
            "message must never carry a value"
        );
        assert!(
            !message.contains("CANARY"),
            "message must never carry a name"
        );

        // An unresolved executable budgets nothing: the preflight status
        // reports that failure instead.
        assert_eq!(launch_budget(None, &[], &variables), (None, None));
    }
}
