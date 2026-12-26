# Interface parity matrix

Operation-level evidence for INT-013. Statuses use the task vocabulary:
**Implemented and verified**, **Implemented but not fully verified**,
**Partially implemented**, **Blocked**, **Not implemented**.

Evidence date: 2026-12-11 (Windows host, `main-rust` branch), except rows
that explicitly name later host-specific evidence. Methods:
mechanical IPC registry diff (Rust defined vs split `generate_handler!`
routers vs `build.rs` manifest vs capabilities vs frontend call sites), full
test suites (444 lib + 18 CLI black-box + 2 organization parity + 555
frontend), installed release-binary CLI onboarding/verification, and a real
production Windows WebView2 unlock/About/opener smoke. Live MongoDB,
Linux/macOS runtime, full business-webview workflow, visual resizing, and
interactive PTY evidence remain unavailable for the 2026-12-11 baseline (see
`end-to-end-verification.md`). The Secure Notes row carries separate later
scopes: 2026-12-20 Linux evidence (one TUI PTY continuation session and browser-preview
interaction with dev-only mock IPC) and 2026-12-22 Windows evidence for the
113-note generation-bound cursor matrix, raw IPC typed stale cursors, CLI
exit-19 recovery, TUI state/rebuild tests, and jsdom recovery. These do not
upgrade the baseline's packaged-webview or macOS claims.

## Engine → interface matrix

| Feature | Rust Engine | CLI | Tauri IPC | Desktop | TUI | Persistence | Verified |
|---|---|---|---|---|---|---|---|
| Onboarding / init | OnboardingService | `init` | 14 `onboarding_*` commands | Onboarding screens | n/a (CLI-guided) | File + MongoDB + PostgreSQL + Neon adapters | Implemented and verified (Windows release-binary non-interactive CLI lifecycle + 53 adapter tests; desktop via raw-IPC probes + jsdom; PostgreSQL init verified against a real server via integration tests + CLI E2E; Neon shares the PostgreSQL adapter, no live Neon endpoint evidence; no PTY automation) |
| Credential CRUD + fields | CredentialService (3153-line service) | `add/get/ls/edit/rm/mv`, `credential *`, `field *` | 17 `credential_*` | Credentials workspace | Full TUI screens | Encrypted vault payload, revision-checked | Implemented and verified (black-box + live CLI; desktop/TUI test suites) |
| Credential reveal/copy | Service reveal policy | `get` masked default, explicit text reveal; JSON rejects reveal flags; copy JSON receipt/typed error | `credential_reveal_field`, `credential_copy_field` | SensitiveValue reveal/copy | Masked reveal overlay, clipboard port | Audit/usage events | Implemented and verified (CLI black-box + interface tests; native clipboard success not claimed on headless Linux) |
| Credential history | History service | `item history list/show/restore` | via credential service | History UI | TUI history | Versioned records | Implemented but not fully verified (restore confirmation path) |
| Templates | Template service | `template *` | Not exposed as `template_*` IPC in the current registry | No independent desktop template-management workflow verified | TUI template names | Vault payload | Partially implemented: CLI/TUI/service evidence exists, but the old desktop-template parity claim was stale and must not be cited |
| Folders / tags / move | FolderService, TagService | `folder *`, `tag *` | 15 org commands | Organization sidebar/dialogs | TUI tree/tags screens | Vault payload | Implemented and verified (parity tests) |
| Secure notes | NoteService, generation-bound full-set cursor paging | `note *` including archived restore/history fallback | 16 `note_*` including paged archived reads and restore | Notes screen + editor; 100-row generation pages, loaded/total counts, full-set sort/filter reset, mixed-generation rejection/rebuild, accessible recovery notice | Zeroizing multiline editor; 100-row generation continuation, mixed-generation rebuild, `G` drain, keyboard/palette refresh | Vault payload | Implemented and verified in engine/raw-IPC/CLI regressions, including a Windows 113-note generation matrix; one Linux TUI PTY continuation session, jsdom generation recovery + browser-preview; no packaged-live-webview or editor PTY evidence |
| Projects CRUD | ProjectService | `project *` | 7 `project_*` | Projects screen | TUI projects screen | Vault payload, stable IDs | Implemented and verified (live CLI lifecycle) |
| Dynamic environments + variables | EnvironmentService | `env *`, `env variable *` | 15 `environment_*` | Project workspace, variable table | TUI env screens | Vault payload | Implemented and verified (live CLI lifecycle) |
| .env import / compare / validate | EnvironmentService dotenv | `env import`, `env compare` | `environment_import_preview`, `environment_import`, `environment_compare`, `environment_validate` | Import/compare dialogs | TUI import | Conflict strategies fail closed | Implemented but not fully verified (conflict-resolution UX paths) |
| Credential references in env vars | `resolve_authorized` (deny Never/Always-reauth; Confirm needs flag) | via `run` | via `execution_run` | Reference picker | TUI reference picker | Broken refs fail closed | Implemented and verified (denial exit 17 without `--confirm`; redacted confirmed run) |
| Secure execution | ExecutionService + ProcessRunner port | `run` (dry-run, timeout, exit codes) | `execution_run` | RunEnvironmentSheet | TUI managed-run dialog (`request_source=tui`) | Usage records | Implemented and verified on Windows via `node.exe`; Unix `/bin/sh` scenarios gated `#[cfg(unix)]` in black-box tests |
| Run configurations + working directories | RunConfigurationService, FsProjectRootResolver (machine-local mappings) | `run-config *`, `project root show/set/clear`, `run --run-config/--working-directory/--on-conflict` | `run_configuration_*`, `project_root_*`, `project_pick_directory`, `execution_preview` | RunConfigurations section, run panel preflight, settings editors | TUI run draft (`working_directory`, unpersisted) | Schema v5 additive fields; absolute roots only in machine-local store | Implemented and verified (probe scenario + Vitest + preview); preflight never authorizes (execution re-resolves); no process-directory fallback |
| Agent instructions | `agent-instructions.ts` generator over metadata only | `run` documented; broker deferred | — (clipboard/download only) | AgentInstructionsDialog (3 formats, opt-in names/cwd/run configs) | — | No values, keys, or tokens; teaches only verified CLI | Implemented and verified (generator + dialog tests; POSIX-quoted, sanitized) |
| Usage & audit | UsageService + Activity analytics | `usage list/show/stats` (`--event-type` for event rows) | 4 `usage_*` + 2 analytics commands | Runtime Activity & Execution Monitor, dashboards | TUI usage screen | Redacted records, no secret values/output | Implemented and probe/frontend verified (rows carry correlation/profile/source/run-config name/strategy/injection-count metadata); no live-process control, liveness verification, per-decision policy traces, or stdout/stderr retention |
| Dashboards / analytics | `modules/activity/analytics.rs` (gated forecast) | via usage stats | `analytics_*_dashboard` | Both dashboards | TUI dashboards | Derived from usage records | Implemented and verified; forecast honestly gated (volume/period), empty states when no data |
| Desktop application updates | Official Tauri updater plugin adapter; no custom package cryptography | n/a for update installation; CLI/desktop synchronized versions come from one Cargo package | 5 `updater_*` commands | Settings → Updates, update dialog, What's New | n/a | Non-secret local updater preferences/acknowledgement | Implemented but not fully verified: typed state/concurrency tests, Windows production-webview status smoke, workflow/packaging evidence pass; signed end-to-end update, invalid-signature/interruption matrix, and macOS/Linux runtime remain unverified |
| About/external resources | Static non-secret application metadata plus scoped official opener plugin | `trvaru --version` for CLI package version | `plugin:opener|open_url` only, exact-URL scope; no custom shell-open IPC | Settings → About, sanitized Copy System Information | n/a | No vault/user paths in copied diagnostics | Implemented and verified for Windows production-webview smoke: exact seven links enumerated, off-scope URL denied, in-scope invocation resolved; external browser completion and other platforms unverified |
| Profiles / vault admin / database | ProfileService, DatabaseService, VaultService, StorageMigrationService | `db profile/vault/*` incl. `db profile rename`, `db migrate` | 16 storage commands | Storage/Settings screens incl. profile rename and Move storage dialogs (preview → confirm → progress → receipt) | Storage view (`8` nav): list with provider/routing/current/session-active markers, add (register existing or initialize new), rename, use, remove (confirm, data preserved), test connection with typed `ProbeState`, and Move storage (provider pick → routing fields → masked URL/passphrase → preview → confirm → stage receipt); migrating the session-active profile locks and exits after the receipt | File + MongoDB + PostgreSQL + Neon adapters | Implemented and verified after 2026-12-09 ACL fix (manifest + capabilities + permission files were missing and would deny production calls); PostgreSQL profile register/ping/rename/remove verified via raw-IPC probe against a live server; `db migrate` verified live in all provider directions on the CLI; `migration_preview` verified via raw-IPC probe, `migration_run` is Wry-only (AppHandle progress events, same as `onboarding_initialize`) so its end-to-end evidence is the CLI surface. The TUI Storage view is verified by state/key-level tests driving real file-backed services (add→list→rename→use→remove, masked-buffer render, preview-cancel writes nothing, confirmed file→file migrate switches routing and locks the session, small-terminal render) plus one live file→PostgreSQL migration against the loopback test server. |
| Key lifecycle / security inspection | KeyService, SecurityService | `auth *`, `key *`, `security *` | 6 `key_*` + 5 `security_*` | Security screen | TUI security screen | Key file + recovery kit | Implemented but not fully verified (share/rewrap flows need platform evidence) |
| Recovery kit | Recovery via KeyService | `auth recover`, `db recovery *` | `key_recovery_reset` | Recovery reset dialog | Pre-launch only | Recovery kit artifacts | Partially implemented (desktop reset verified by tests; full kit lifecycle partially CLI-backed) |
| Policy / grant / session / backup / transfer / agent / audit / utility | Deferred wrappers (`DeferredFeatureService`) | Routes registered, return typed `UNIMPLEMENTED` | Not exposed | Not exposed (no fake UI) | Not exposed | — | Not implemented (fail-closed, honest); 9 areas, ~57 CLI routes, hidden from CLI help in this beta. Credential transfer routes (`export`, `import archive`, `import env`) are hidden; direct invocation explains the supported alternatives (`env import`, `workspace import`). The legacy `audit` route is likewise hidden and fails closed with a usage error naming `trvaru usage list` as the supported event workflow; it never returns an empty or fabricated audit |
| Agent broker execution | AgentService deferred | `agent exec/run` fail closed | Not exposed | Not exposed | Not exposed | — | Not implemented; `run --agent` returns a typed error and is hidden from help, never simulated |

## IPC registration parity (2026-12-11)

- Defined custom Rust commands: 155. Registered across the three split
  `generate_handler!` routers: 155/155.
- Production frontend literal command references cover 154/155; the sole
  uncovered command is `workspace_create` (workspaces are created through
  `workspace_open`, which is covered).
- `build.rs` manifest covers 155/155 and the production capability grants the
  matching `trvaru:allow-*` permissions. Generated permission files are
  build artifacts; stale ignored files from historical command sets are not
  registration evidence.
- External opening is intentionally not a custom command. The only plugin
  permission is scoped `opener:allow-open-url`; production WebView2 evidence
  rejects an off-scope URL and resolves an in-scope repository URL.
- No unrestricted/generic IPC command exists; every custom command is a
  narrow, typed, deny-unknown-fields transport over a shared service or the
  official updater adapter.
