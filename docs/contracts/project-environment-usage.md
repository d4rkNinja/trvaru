# Project, environment, execution, and usage contracts

## Shared service operations

`ProjectService` (over `CredentialService` read/mutation ports):

- `create(vaultId?, name, description?, icon?, color?) -> { projectId, projectRevision, vaultRevision }`
- `list(vaultId?, query?) -> ProjectSummary[]`
- `get(vaultId?, projectRef) -> { summary, environments }`
- `update(vaultId?, projectRef, expectedRevision, name?, description?, icon?, color?) -> receipt`
- `rename(vaultId?, projectRef, newName) -> receipt`
- `remove(vaultId?, projectRef, confirmationName) -> receipt`
- `duplicate(vaultId?, projectRef, newName, copyDirectValues, explicitlyAuthorized) -> receipt`
- `set_default_environment(vaultId?, projectRef, environmentRef?) -> receipt`

`EnvironmentService`:

- `create / list / get / remove / update_metadata / clone_environment`
- `add_variable / update_variable / remove_variable`
- `preview_dotenv_import / import_dotenv(strategy: reject|skip|replace)`; selective preview/import additionally report `unmatched` selection names (original spelling) that match no parsed entry: preview is invalid and apply fails closed before mutation unless the caller explicitly allows missing names, in which case the receipt lists them. Two distinct size bounds apply: the input-file safety bound (at most 10,000 parsed entries in one dotenv document) is enforced by the parser and reported with its specific reason; the destination bound (at most 1,000 variables per environment) is evaluated on the planned selection only, so a small `--only` subset of an oversized file previews valid and imports, while a full import that would overflow the destination is invalid in preview and fails apply with the existing/new/total counts and the 1,000 limit stated. CLI `--dry-run` renders the preview JSON either way but exits with code 2 when the preview is invalid, so scripts can detect preflight failure from the exit status alone
- `compare(vaultId?, projectRef, leftRef, rightRef)`
- `validate(vaultId?, projectRef, environmentRef, strict)`
- `resolve_authorized(vaultId?, projectRef, orderedEnvironmentRefs, confirmed) -> resolved variables (internal)`

`ExecutionService`:

- `preview(...)` (secret-free resolution summary)
- `run_managed(ManagedRunRequest) -> ManagedRunResult`
- `execute_operation(...)` (single authorized operation path)

`UsageService`:

- `list_events(UsageListRequest) -> { events, nextCursor }`; Pagination uses the stable total order (timestamp descending, unique
  event id descending as tie-breaker — burst writes share timestamps).
  `nextCursor` is the last event id of the page; the next page resumes
  strictly after its (timestamp, id) position, so every event is
  returned exactly once at any page size. An unknown cursor is a
  validation error. filters include project/environment/credential/execution/agent, exact `eventType`, time bounds, cursor, and limit
- `list_executions(UsageListRequest) -> { items, total, nextCursor }`; execution pagination uses the stable total order (requested-at descending, unique execution id descending as tie-breaker — burst runs share timestamps). `total` is the count matching every filter (project/environment/credential/agent/time bounds plus execution-only `status` and `activeOnly`), independent of page length. `nextCursor` is the last execution id of the page; the next page resumes strictly after its (requested-at, id) position, so every matching execution is returned exactly once at any page size. An unknown cursor is a validation error. Status/active filters are applied before paging, never after taking a page. Summaries include stable execution/correlation ids, project/environment snapshots, lifecycle timestamps and outcome, agent/source metadata, run-configuration id and execution-time name snapshot, conflict metadata, and authorized/delivered-variable plus credential-reference counts
- `get_execution(vaultId?, executionId) -> { execution: { summary fields, arguments, working-directory metadata, environment/credential references, counts, process ids, timeline } }`; desktop IPC and frontend use this nested evidence shape
- `statistics(vaultId?) -> aggregate counts`; `totalEvents` counts all timeline events. Dimension/status buckets count each execution once per referenced dimension plus independent non-execution events; execution lifecycle events are not counted repeatedly merely because a process emitted request/start/exit rows
- `append_event(...)` / `upsert_execution_with_event(...)` / `update_execution_lifecycle_with_event(...)` (internal writers; combined forms commit the execution mutation and lifecycle event in one vault mutation)

## Request/response rules

- Requests are typed and reject unknown fields.
- References accept stable IDs or exact names where documented; ambiguity fails closed.
- Mutations are revision-checked and return the new environment/project and vault revisions.
- Responses never include direct environment values or referenced credential values. Resolution results are internal to the authorized execution boundary.
- Usage responses contain metadata only, ordered deterministically, with bounded pagination. They never contain injected values, decrypted credential material, or retained child stdout/stderr. Missing records are absence of retained evidence, not proof that no activity occurred.
- Errors are typed (`validation`, `not-found`, `conflict`, `authorization-denied`, `confirmation-required`, `unsupported`, `internal`, ...) with safe messages.

## CLI families

- `project create|init|list|show|edit|rename|remove|duplicate|default-env`
- `env create|list|show|edit|rename|remove|clone|compare|validate|import|variable ...`
- `run [--vault] [--project] [--env ...] [--dry-run] [--json] [--timeout-ms] -- <executable> [args...]`
- `usage list|show|stats ...`

Secrets are supplied only through masked prompts, protected files, or the documented stdin-frame contract, never ordinary argv.

## Desktop IPC

Registered Tauri commands: `project_list/get/create/update/remove/duplicate/set_default_environment`, `environment_list/get/create/update/remove/clone/import_preview/import/compare/validate`, `environment_variable_add/update/remove`, `execution_run`, `usage_list/stats/get_execution/trace`. Each has an explicit capability permission and delegates to the same service. See `docs/contracts/desktop-commands.md`.

## Invariants

- One package, one executable, one shared engine.
- No interface reimplements validation, authorization, encryption, resolution, execution, or usage recording.
- No generic decrypted-environment endpoint and no unrestricted process-control endpoint.
- Environment names never determine authorization.
- Interrupting a CLI run (Ctrl+C/SIGINT or SIGTERM sent to the Trvaru
  process; the child runs in its own Unix process group and never receives
  the terminal signal directly) forwards the interruption into the shared
  supervision loop: the child group gets SIGTERM with a bounded 500 ms grace
  period, then SIGKILL; on Windows the whole child tree is terminated
  (taskkill /T /F, since a parent has no graceful primitive for a
  console-less child). The execution record is persisted terminal
  cancelled with operator-interrupted / operator-cancelled
  classifications and a completion timestamp, cleanup is recorded as
  direct-child-terminated or truthfully direct-child-force-killed, the
  CLI exits 130 (128+signal when the child exit carried the signal), and
  both the CLI JSON and desktop IPC results carry cancelled: true.
- If the runner itself dies before persisting a terminal record (SIGKILL,
  power loss), the next unlocked CLI run / usage list / usage show
  invocation reconciles the leftover non-terminal record to terminal
  interrupted (runner-interrupted / restart-reconciliation) in the
  same encrypted vault mutation. A record is reconciled only when its
  runner is provably gone (dead recorded pid, or a reused pid past the
  one-hour staleness bound); records owned by live concurrent runners are
  never touched, and no lifecycle event is appended by reconciliation.
  History is preserved and reconciliation is idempotent. Usage list
  --active is exactly the non-terminal set, so a reconciled record never
  appears there.

