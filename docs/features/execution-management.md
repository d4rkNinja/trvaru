# Secure execution management

**Feature IDs:** `KAV-EXEC-001` through `KAV-EXEC-008`  
**Specification status:** target specification with evidence-bound implementation status

## Purpose and user problem

Users need credentials injected only into explicitly authorized child processes without shell interpolation, plaintext arguments, temporary files, broad environment exposure, or false sandbox claims.

## Existing implementation status

Legacy ships shell-free execution, multiple secret/field injection, environment mappings, project configs, executable resolution/hash checks, pre-execution policy/grant evaluation, confirmation, lifecycle/signals/exit propagation, time/output limits, redaction, audit, and cross-platform restrictions. Rust is scaffolded only.

## Proposed improvements

- Guided command construction and policy explanation.
- More explicit stable-ID field references while preserving legacy syntax.
- Clear output-limit termination contract and platform matrix.

## User journeys

Run one command with one or multiple credentials; inject selected structured fields; use project mappings; confirm when required; timeout or output-limit a child; propagate exit code/signal; audit sanitized outcome.

## Business rules

- Authorization precedes decryption and spawn.
- Use argv arrays only; never a shell for untrusted input.
- Secrets enter only the authorized child environment, not user-wide environment/arguments/temp files.
- Captured output is bounded, concurrently drained, redacted, and control-sanitized.
- Process injection is not OS sandboxing; the child can use secrets it receives.
- Child exit codes/signals propagate exactly as documented, including output-limit termination.

## Domain entities

`ExecutionRequest`, `ResolvedExecutable`, `ExecutableFingerprint`, `EnvironmentInjection`, `CredentialReference`, `FieldReference`, `WorkingDirectory`, `ExecutionPolicyDecision`, `ChildProcess`, `ExecutionResult`, `OutputCapture`, `ExecutionAudit`.

## Request and response contracts

Run/dry-run/validate project mapping. Request contains argv vector, cwd, env mappings, credential/field references, timeout/output limits, confirmation state, policy/grant authority. Response includes exit semantics, redacted bounded output, termination reason, sanitized audit id; not plaintext.

Dry-run is a preflight, not a green light: the preview projection carries `preflight` (`ready`, `executable_unresolved`, or `launch_too_large`) and, on failure, an actionable `preflightFailure`. When the executable cannot be resolved to a usable file, CLI `--dry-run` still renders the full preview (JSON on stdout; a leading `WARNING: preflight failed (executable_unresolved)` line in human mode) but exits with code 18, the same execution-failed class the real run returns at spawn — never exit 0 with a bare `resolvedExecutable: null`. Desktop `execution_preview` surfaces the same fields, the run sheet blocks Run behind a destructive preflight alert, and `execution_run` refuses the typed preflight failure before spawning or recording. Spawn-time disappearance (the file vanishes between preflight and spawn) remains the recorded `spawn-not-found` execution failure.

The combined launch block also has a pre-launch budget. Each environment layer is individually valid (up to 1,000 variables of up to 1 MiB), but the OS caps the whole argv + environment block (`CreateProcess` on Windows; `ARG_MAX` on Unix), so three individually valid layers can exceed it together. The preview therefore reports `launchBytes` (executable + arguments + inherited environment + secret entries, each counted once with its NUL), `launchSecretBytes`, and `launchLimitBytes`; when the estimate exceeds the probed limit the verdict is `launch_too_large` with counts/bytes only (never a variable name or value), and the same exit-18 refusal applies as for an unresolved executable. A spawn the OS nevertheless rejects for size (error 203 / `E2BIG` / `ENOMEM`) is classified `spawn-too-large`, distinct from the generic spawn failure, and history preserves that terminal record with zero delivered variables. Evidence: the three-layer black-box test (`run_three_oversize_layers_fail_preflight_and_preserve_spawn_too_large_history`) and the budget/classifier unit tests in `src/modules/execution/process.rs` and `src/infrastructure/process/local.rs`. This Windows host accepts a ~2.46 MB block despite the documented 32,767-character ceiling, so on Windows the refusal is enforced at preview while the spawn classification is evidenced by the synthetic-error classifier test; Unix hosts enforce both.

## Validation rules and permissions

Validate executable path/hash/script restrictions, argv bounds/control bytes, cwd existence/binding, env names/sizes/counts, duplicate mappings, output/time limits, target authorization, and platform support. Fail closed if executable identity changes between verification and spawn where detectable.

## CLI, TUI, and desktop interactions

- **CLI** — CLI: owns exact process execution semantics, stdin/scripting behavior, exit/signal propagation, dry-run, machine-readable output, and automation.
- **TUI** — TUI: may construct and launch approved operations but must show policy explanation, confirmation, bounded redacted output state, cancellation, and termination honestly.
- **Desktop** — Desktop: may provide guided execution workflows through typed IPC, but Rust owns validation/authorization/spawn and the UI must not imply sandboxing.
## Service dependencies

Authorization evaluator, grant consumption, credential decryption, executable identity service, process runner, audit/redaction, project config parser, platform adapter, storage freshness.

## Edge cases and failure scenarios

ENOENT/EACCES, hash mismatch, symlink/script interpreter, stdout/stderr flood, deadlock, large env, signal death, timeout/output-limit race, revoked grant mid-queue, confirmation cancellation, Windows process differences, malicious child exfiltration outside scope.

## Compatibility considerations

Preserve pinned legacy behavior unless an explicit approved deviation/migration exists. Record command and data deviations in the migration matrices.

## Acceptance criteria

- One shared Rust service owns business behavior.
- Required positive/negative/security/concurrency/interface evidence exists before verification.
- Interface adapters share validation, authorization, transactions, cryptography, and audit outcomes.
- Feature status, contracts, matrices, and validation evidence are updated with implementation.

## Test scenarios

Use synthetic secrets and isolated/disposable infrastructure. Include malformed input, tampering, authorization denial, expiration/revocation/conflict, cancellation, bounds, redaction/plaintext-canary, migration/compatibility, and real-platform integration tests appropriate to the feature.

## Rust project-environment managed execution update

The current implementation now provides typed managed execution for vault projects. It resolves one to eight dynamic environments in order, rejects duplicate variable names, enforces underlying credential-field reveal restrictions, creates an encrypted execution record, spawns shell-free with a minimal inherited environment, injects resolved variables only into the child environment, supports bounded captured output and timeout termination, mirrors child exit status in the CLI, and redacts exact injected values from captured output. Reveal-policy and confirmation refusals produced after project/environment selection are persisted as terminal `denied` execution records with zero delivered variables; malformed requests, unsupported agent/policy/grant flags, missing projects, and working-directory/config validation failures still occur before a durable execution context exists and are not execution records.

Unix direct-child/process-group termination uses `rustix`; detached-descendant cleanup remains best-effort process hygiene, not sandboxing. Windows `.cmd`/`.bat` targets remain refused and no Windows Job Object evidence is claimed. Stored policy, grant, approval, broker, and authenticated agent execution remain fail-closed because those underlying services are not yet implemented; supplying policy/grant flags is an error rather than a decorative no-op.

Non-secret project configuration discovery supports exactly one `trvaru.yaml`, `trvaru.yml`, or `trvaru.json` in the working directory unless `--config` selects a file or `--no-config` disables discovery. The supported YAML subset is strict: scalar `project`/`name`, scalar `defaultEnvironment`, and an `environments` list. JSON accepts equivalent object forms. Configuration never supplies secret values or bypasses explicit confirmation/authorization.


## Operator cancellation and restart reconciliation (2026-12-16)

Ctrl+C/SIGTERM during a CLI managed run is forwarded by the CLI adapter into
the shared ExecutionService supervision loop (the child runs in its own
Unix process group, so the terminal signal never reaches it directly). The
child receives SIGTERM with a bounded 500 ms grace period and then SIGKILL
on Unix; on Windows the child tree is terminated via 	askkill /T /F
because a parent has no graceful primitive for a console-less child. The
record is persisted terminal cancelled (operator-interrupted /
operator-cancelled) with a completion timestamp and truthful cleanup
outcome; the CLI exits 130. Timeout and output-limit terminations use the
same bounded-grace interrupt path. Runners killed before persisting a
terminal record (SIGKILL/power loss) are reconciled to interrupted on the
next unlocked CLI run/usage invocation only when the recorded runner pid
is provably gone (dead pid, or pid reuse past the one-hour staleness
bound), so live concurrent runners are never touched; history is never
deleted. Evidence:
Unix black-box test sigint_and_sigterm_stop_the_managed_child_and_persist_cancelled
in 	ests/cli_blackbox.rs (child finish marker never reached; record
cancelled with timestamp; absent from --active) and the 
econcile_record
unit tests in src/modules/execution/service.rs. Windows evidence is
limited to tree-kill/reconciliation behaviour; no graceful Windows
console-control cancellation is claimed.
