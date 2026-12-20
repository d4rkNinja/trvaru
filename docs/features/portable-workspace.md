# Portable workspace

**Related feature IDs:** `KAV-STOR-003`, `KAV-STOR-004`, `KAV-STOR-010`,
`KAV-DATA-002`, `KAV-DATA-005`, `KAV-DATA-008`, `KAV-UI-002`, `KAV-UI-003`
**Specification status:** implemented subset with evidence-bound status

## Purpose and user problem

Persistent Trvaru data traditionally lives in platform configuration and data
directories: a non-secret profile registry, an armored owner key, an encrypted
file-container database, a revision anchor, recovery material, and project-root
mappings. That layout ties the vault to one OS profile, makes moving to another
drive a manual copy of loosely related files, and lets users mistake machine
preferences for the vault itself.

A portable workspace gives the user one authoritative directory for persistent
data while the OS configuration directory keeps only machine-local state. The
workspace can live on a normal disk, a removable drive, a synced folder, or an
existing secure provider, and the owner key can live somewhere else entirely.

"Workspace" here is a storage root. It is not a Cargo workspace (the repository
is one package) and not the Projects workspace that stores project and
environment records inside the vault.

## Existing implementation status

Implemented in the shared Rust engine (`src/modules/workspace/`): the strict
canonical manifest, portable path validation and lexical containment, the
canonical layout, the machine-local workspace registry with runtime registry
materialization, bounded owner-key discovery and classification, workspace
export/import archives, transactional relocation, legacy migration, and the
shared `WorkspaceService`.

Interface status:

- CLI: `trvaru workspace create|open|list|info|verify|switch|move|export|import|locate-key|migrate` and `trvaru vault export|import|verify` are registered. The `workspace` group is listed in parent help (every leaf routes to the shared service); the `vault` group remains hidden. Every route maps arguments onto the shared service.
- Desktop: twelve Rust IPC commands are registered (`workspace_list`, `workspace_active`, `workspace_info`, `workspace_create`, `workspace_open`, `workspace_verify`, `workspace_switch`, `workspace_export`, `workspace_import`, `workspace_move`, `workspace_locate_key`, `workspace_migrate`) and the Workspace & Storage settings section leads with the active workspace name + location, groups Switch + Verify near it, Import + Export under Transfer, and Move + Migrate under Advanced. Move and Import show source + destination before confirmation, stay open on recoverable errors, and report what changed on success. Desktop onboarding was not redesigned.
- TUI: three workspace palette actions exist with keybindings H (status), J (verify), and K (export). Create, open, import, move, switch, and recovery flows are planned.
- Vault transfer: CLI only. It is not exposed in the TUI or the desktop UI.

Recorded evidence for this update (not rerun by the documentation change):
workspace engine integration tests cover the lifecycle
(`workspace_lifecycle_create_open_verify_export_import_move`), key
classification and manifest versioning
(`workspace_key_classification_and_manifest_versioning`), migration
idempotency including an authenticated reopen
(`legacy_installation_migrates_into_workspace_idempotently`), and vault
transfer across workspaces with real encrypted secrets
(`vault_transfer_round_trips_real_secrets_across_workspaces`). The full Rust
suite passed 567 unit and 32 integration tests; the desktop frontend passed 713
tests plus typecheck, lint, and build. The release build was still running when
this update was written and is not claimed as passed.

No cross-platform workspace matrix, interactive TUI session, packaged desktop
webview workflow, live MongoDB migration, or independent security review is
recorded. The feature is not complete or verified as a whole.

## Proposed improvements

The storage design is in place; the remaining work is interface breadth and
verification:

- Extend TUI flows beyond status, verify, and export to create, open, switch,
  move, import, and guided recovery.
- Expose vault transfer in the TUI and desktop UI over the same `VaultService`
  operations.
- Integrate workspace selection into desktop onboarding without weakening the
  existing onboarding contract.
- Complete the cross-platform matrix (Windows DACL and POSIX mode behavior),
  packaged desktop evidence, and independent security review.
- Record live MongoDB migration evidence against a transaction-capable
  deployment.
- Keep machine-local state explicitly disposable and never the only copy of
  persistent data.

## User journeys

- Create a workspace with its first identity and vault, then reopen it later from the CLI or desktop settings. TUI creation is planned.
- Keep the owner key on a separate encrypted drive and register its location on each machine.
- Move a workspace to a larger drive with a verified copy and optional source removal.
- Migrate an existing installation into a workspace while keeping the original files.
- Export an encrypted workspace, or a recovery-mode export carrying only the protected recovery kit, and import it on another machine without overwriting anything.
- Export one vault as a sealed transfer package, verify it, and import it into another workspace, even one owned by a different installation.
- Inspect status and verify integrity from the TUI palette.

## Business rules

- Requested authentication never silently degrades to structural success: supplying a passphrase to `workspace verify` makes the `authentication` check fail (and the CLI exit nonzero) when no matching owner key is available, with the classified instruction to restore the key, pass its path, or register its location. Verification without a passphrase is structural-only, reported with `mode: "structural"` and `authenticated: false`; authenticated reports carry `mode: "authenticated"` and `authenticated: true` only after a real unlock.
- Requested post-import activation never silently degrades to a plain import: `workspace import --open` extracts and verifies the archive into the vacant destination as usual, but when no matching owner key is available the receipt reports `status: "imported-not-opened"` with `activationRequested: true`, `activated: false`, and a typed `activationFailure` (`missing-owner-key`, `incorrect-owner-key`, or `locked-owner-key`), the extracted files stay in place, and the CLI renders plain follow-up guidance (the `workspace locate-key` command for the destination) and exits with the authentication-failed code (10) so scripts can distinguish it from both a completed import and an activation. A plain import reports `status: "imported"` at exit 0, and a requested activation that opens reports `status: "imported-and-opened"` at exit 0; desktop onboarding deliberately never requests activation, so its import remains a plain-import success with registration as the completion proof.
- A supplied owner key is only used with `--open`: `workspace import` without `--open` deliberately does not register the key location or select the workspace, even when `--key` is given. The receipt then carries `keySupplied: true` and a `keyNote` saying the key was not registered or selected and naming the next step (`workspace locate-key <owner-key-path> --workspace <destination>`, then `workspace open <destination>`), in JSON and text output; a bad or unmatched key path fails nothing in this mode because it is never consulted. With `--open` the key is resolved against the imported workspace, and the existing `imported-and-opened` / `imported-not-opened` outcomes apply unchanged. Both registration paths (`locate-key`, and `open` with an explicit or registered key) seed the machine-local `<key>.database-anchor` beside an external key from the workspace's verified in-workspace anchor when absent, never overwriting an existing sibling anchor; without that seed, unlock anchor reconciliation cannot succeed for an imported workspace whose key was stored separately.
- Exactly one active workspace per machine, tracked in machine-local state.
- The workspace directory is authoritative for persistent data; machine-local state is derived and deletable.
- Absolute external key locations exist only in machine-local state, never in the manifest.
- The owner-key revision anchor is published beside the owner key: inside the workspace for a workspace-owned key, machine-local for an external key.
- The manifest contains no secrets and no absolute paths, usernames, drive letters, or OS names.
- An existing workspace never receives a newly generated owner key.
- Identity binding is checked against the encrypted container before unlock; structural agreement is not authentication.
- Ambiguous or malformed input fails closed; links are never followed.
- Import and migration never overwrite an existing workspace, and migration never deletes the source installation.
- Relocation removes the source only with explicit authorization after a verified copy.
- Passphrases are accepted only through protected stdin frames, masked prompts, or typed secret IPC fields.
- MongoDB-backed profiles require an invocation-scoped URI and are reported honestly as limited; the URI is never persisted in the workspace or local registry.
- Vault transfer uses a dedicated transfer passphrase, separate from the vault passphrase, and never writes a plaintext payload.
- The workspace layer adds no new cryptography; it reuses the existing storage envelopes, key formats, and revision anchors.

## Domain entities

| Entity | Role |
| --- | --- |
| `WorkspaceManifest`, `OwnerKeyMode` | Validated portable manifest and its owner-key discriminator |
| `WorkspaceLayout` | Root-derived canonical paths |
| `LocalWorkspaceState`, `LocalWorkspaceEntry`, `ActiveWorkspace` | Machine-local registry and active projection |
| `KeyCandidate`, `KeySource`, `DiscoveredKey`, `KeyDiscovery` | Bounded owner-key discovery results |
| `WorkspaceService` | Shared create/open/verify/list/info/switch/move/export/import/locate-key/migrate service |
| `CreateWorkspaceRequest`, `OpenWorkspaceRequest` | Typed service requests |
| `WorkspaceSummary`, `WorkspaceInfo`, `WorkspaceVerification` | Typed service results |
| `KeyLocationRequest`, `KeyLocationReceipt` | External key registration |
| `RelocateWorkspaceRequest`, `WorkspaceRelocation` | Relocation request and receipt |
| `WorkspaceExportRequest`, `ExportMode`, `ImportRequest` | Workspace transfer requests |
| `MigrateWorkspaceRequest`, `MigrationReceipt`, `MigrationState` | Migration request, receipt, and resumable staging state |
| `VaultTransferExport`, `VaultTransferVerification`, `VaultMutationReceipt` | Single-vault transfer results |

## Request and response contracts

### Shared service

All interfaces call `WorkspaceService` for workspace behavior and `VaultService`
for vault transfer. Interfaces map arguments and render outcomes; they do not
parse manifests, copy files, or derive keys.

### CLI surface (implemented; `workspace` listed in help, `vault` hidden)

| Command | Options |
| --- | --- |
| `workspace create` | `--path` (required), `--key-path`, `--recovery-path`, `--label`, `--vault-name`, `--profile`, `--passphrase-stdin`, `--json` |
| `workspace open` | `[path]`, `--key`, `--vault`, `--passphrase-stdin`, `--no-activate`, `--json` |
| `workspace list` | `--json` |
| `workspace info` | `[path]`, `--json` |
| `workspace verify` | `[path]`, `--passphrase-stdin`, `--json` |
| `workspace switch` | `<workspace-id>`, `--json` |
| `workspace move` | `<destination>`, `--source`, `--remove-source`, `--yes`, `--json` |
| `workspace export` | `[output]`, `--workspace`, `--mode encrypted|recovery`, `--overwrite`, `--json` |
| `workspace import` | `<archive>`, `--destination` (required), `--key`, `--open`, `--json` |
| `workspace locate-key` | `<key-path>`, `--workspace`, `--json` |
| `workspace migrate` | `--path` (required), `--from`, `--profile`, `--database-url-stdin`, `--allow-insecure-transport`, `--recovery-file`, `--open`, `--json` |
| `vault export` | `<vault>`, `--output`, `--overwrite`, `--passphrase-stdin`, `--transfer-passphrase-stdin`, `--json`, profile-selection options |
| `vault import` | `<archive>`, `--name`, `--select`, `--passphrase-stdin`, `--transfer-passphrase-stdin`, `--json`, profile-selection options |
| `vault verify` | `<archive>`, `--transfer-passphrase-stdin`, `--json` |

### Protected stdin frames

- `workspace create --passphrase-stdin`: exactly four frames in order: master, master confirmation, recovery, recovery confirmation. Without the flag, masked terminal prompts are required and non-interactive use fails with a usage error.
- `workspace open` and `workspace verify --passphrase-stdin`: one optional owner-key passphrase frame.
- `workspace migrate --database-url-stdin`: the MongoDB URI as the first frame.
- `vault export` and `vault import`: vault passphrase first, then the MongoDB URI when `--database-url-stdin` is supplied, then the transfer passphrase when `--transfer-passphrase-stdin` is supplied. At most five frames are accepted.
- `vault verify --transfer-passphrase-stdin`: the transfer passphrase as the first frame.
- Secrets never appear in argv.

### Output and exit behavior

`--json` emits one compact, redacted JSON document. Human output is
control-sanitized. `workspace verify` exits with the security-integrity failure
code when its report is not `ok`. `workspace import` keeps the additive
`opened` field for compatibility and also reports `activationRequested`,
`activated`, `status` (`imported`, `imported-and-opened`, or
`imported-not-opened`), and `activationFailure`; when `--open` was requested
but activation did not happen, the CLI preserves the rendered receipt on
stdout, prints the owner-key follow-up command, and exits 10 (the
authentication-failed code). Workspace failure categories map onto stable
CLI error codes: `validation` to usage error, `not-found` to missing credential,
key and authentication failures to authentication failed, integrity and
unsupported-version failures to security-integrity failure, `conflict` to
revision conflict, `storage` to datastore failure, and `unsupported`/`internal`
to unclassified failure.

### Desktop IPC (registered)

`workspace_list`, `workspace_active`, `workspace_info`, `workspace_create`,
`workspace_open`, `workspace_verify`, `workspace_switch`, `workspace_export`,
`workspace_import`, `workspace_move`, `workspace_locate_key`, and
`workspace_migrate`, consumed by the Workspace & Storage settings section.
Vault transfer has no desktop command.

### Vault transfer

`trvaru vault export|import|verify` operate on the sealed single-vault package
defined in the [export archive contract](../contracts/workspace-export-archive.md).
The package preserves the vault identity and payload while the destination
generates a new vault root, so it is portable across installations.

## Validation rules and permissions

- Manifest, local-state, and archive paths follow the portable-relative rules in the [manifest contract](../contracts/workspace-manifest.md).
- Workspace roots are untrusted; lexical validation precedes filesystem access, and link inspection precedes reads.
- Unlock requires the matching owner key, share key, or recovery path plus the passphrase. Interfaces never decrypt on their own.
- Export mode is explicit; `encrypted` is the default. Recovery-mode export includes only protected recovery kits.
- Source removal during relocation requires both `--remove-source` and `--yes`.
- Transfer passphrases are 8 bytes through 1 MiB; the sealed envelope is bounded at 16 MiB; Argon2id parameters are validated before derivation.
- Machine-local registry writes require the registry lock and atomic protected publication.
- Interface convenience validation is never a security boundary; Rust validates again.

## CLI, TUI, and desktop interactions

- **CLI** — CLI owns scripting: exact exit codes, protected stdin frames, hidden routes, machine-readable JSON, and explicit confirmation for source removal. All workspace and vault-transfer routes are registered.
- **TUI** — TUI has three workspace palette actions (H status, J verify, K export). Create, open, import, move, switch, and recovery flows are planned. Vault transfer is not exposed.
- **Desktop** — Desktop has the twelve typed `workspace_*` IPC commands and a Workspace & Storage settings section. Onboarding workspace setup is in progress, and vault transfer is not exposed.

No interface owns workspace business rules.

## Service dependencies

`WorkspaceService`, `VaultService`, `CredentialService`, profile registry and `ProfileService`, `FileDatabaseStore`/`DatabaseStorePort`, `KeyService`, recovery-kit services, the protected filesystem and lock ports, the ZIP archive layer, activity/audit recording, and the `bootstrap` composition root.

## Edge cases and failure scenarios

| Scenario | Required behavior |
| --- | --- |
| Owner key missing | `missing-owner-key` with guidance to attach the drive or pass a path |
| Owner key from another workspace | `incorrect-owner-key`; never attempted against the database |
| Owner key needs passphrase | `locked-owner-key`; prompt through the protected channel |
| Manifest newer than the build | `unsupported-version`; do not touch the directory |
| Manifest non-canonical or container/anchor mismatch | `corrupted`; suggest backup or export |
| Anchor absent | Allowed; key discovery reports the actionable failure |
| External owner key | No manifest path or anchor; the anchor beside the key is machine-local |
| Links or broad permissions | `unsafe`; refuse the object |
| Removable drive disconnected | `inaccessible`; no data deleted |
| Machine-local registry deleted | Rebuild by opening the workspace path; no data loss |
| Active workspace path missing | Report stale routing and offer re-selection; never fall back silently |
| Two processes operate at once | Cross-process lock; loser reports `conflict` |
| Export during a write | Wait or report `conflict`; never read a torn container/anchor pair |
| Hostile archive | Reject before extraction |
| Import destination exists | `conflict`; never overwrite |
| Interrupted import or move | Staging only; destination untouched; retry is clean |
| MongoDB profile | Requires per-operation URI; honestly reported as limited |
| Disk full during copy | Partial staging removed; source preserved |
| Duplicate vault identity on transfer import | `conflict` |
| Duplicate vault label on transfer import | Duplicate-name error |

## Compatibility considerations

- Existing `profiles.json`, vault encryption, key armor, anchors, and recovery kits keep their formats; the workspace is an additional storage layer.
- Users who never create a workspace keep the current configuration-directory behavior.
- The materialized `<config>/profiles.json` remains the registry current services read; it is derived and not authoritative.
- Migration does not change encryption or database identity and keeps legacy artifacts.
- The word "workspace" collides with the Cargo workspace and the Projects workspace; interface copy must disambiguate.
- MongoDB profiles remain limited because the URI is supplied per operation.
- The `workspace` command group is listed in parent help; the vault-transfer group remains hidden, so documentation must not imply discoverability for `vault` that the CLI does not provide.
- ADR 0007 remains in force: TypeScript stays confined to `desktop/frontend/` presentation assets.

## Workspace operation status

Legend: **Implemented** means the engine and listed interface exist with the recorded evidence, not that the feature is verified. **In progress** means partial surface or incomplete evidence. **Planned** means designed only.

| Capability | Layer | Status | Evidence or gap |
| --- | --- | --- | --- |
| Manifest, paths, layout | Engine | Implemented | Unit tests plus lifecycle integration |
| Machine-local registry and runtime materialization | Engine | Implemented | Lifecycle integration |
| Owner-key discovery and classification | Engine | Implemented | Key-classification integration test |
| Create/open/switch/list/info/verify | Engine, CLI, Desktop IPC | Implemented | Lifecycle integration; CLI adapters; no black-box CLI matrix |
| Export/import archive | Engine, CLI, Desktop IPC | Implemented | Lifecycle integration; hostile-archive unit tests |
| Relocation | Engine, CLI, Desktop IPC | Implemented | Lifecycle integration; inventory-equality verification |
| Migration | Engine, CLI, Desktop IPC | Implemented | Idempotency integration with authenticated reopen; no live MongoDB migration evidence |
| Locate key | Engine, CLI, Desktop IPC | Implemented | No dedicated integration evidence recorded |
| Vault transfer export/import/verify | Engine, CLI | Implemented | Cross-workspace integration with real encrypted secrets |
| TUI workspace palette actions | TUI | In progress | H status, J verify, K export only |
| TUI create/open/import/move/switch/recovery | TUI | Planned | None |
| Desktop workspace IPC | Desktop | Implemented | Twelve typed commands registered; React Workspace & Storage section exists |
| Desktop workspace UI workflows | Desktop | In progress | Section exists; complete end-to-end workflow evidence not recorded |
| Desktop onboarding workspace setup | Desktop | In progress | Onboarding was not redesigned |
| Vault transfer in TUI and desktop | TUI, Desktop | Planned | CLI only today |
| Cross-platform, packaged desktop, interactive TUI, independent review | Verification | Planned | No evidence recorded |

## Interface parity intent

Parity is defined at the shared-service contract level, not identical screens.
This matrix records current status; parity is not claimed.

| Capability | CLI | TUI | Desktop |
| --- | --- | --- | --- |
| Create workspace | Implemented | Planned | Implemented (IPC) |
| Open workspace | Implemented | Planned | Implemented (IPC) |
| List/info | Implemented | In progress (H status) | Implemented (IPC) |
| Verify | Implemented | In progress (J) | Implemented (IPC) |
| Switch | Implemented | Planned | Implemented (IPC) |
| Move | Implemented | Planned | Implemented (IPC) |
| Export | Implemented | In progress (K) | Implemented (IPC) |
| Import | Implemented | Planned | Implemented (IPC) |
| Locate/register key | Implemented | Planned | Implemented (IPC) |
| Migrate | Implemented | Planned | Implemented (IPC) |
| Vault export/import/verify | Implemented | Planned | Planned |

## Security notes

- Existing authenticated encryption protects vault records; the workspace adds no ad-hoc cryptography.
- Manifests, indexes, local registries, logs, temporary paths, and errors contain no plaintext secrets.
- Untrusted paths and archives are validated and bounded before any filesystem write.
- Links are rejected; staging is isolated; publication is atomic.
- Imported workspace archives are not trusted for authenticity; opening the database with the owner key or recovery path is the authenticity check.
- External key locations are machine-local metadata and are never exported.
- Vault transfer seals a decrypted payload under a dedicated passphrase with Argon2id (65,536 KiB, 3 passes, 4 lanes) and XChaCha20-Poly1305; the transfer passphrase is therefore a confidentiality boundary and must not equal or be weaker than the vault passphrase.
- The feature does not protect against privileged or same-user host compromise, keyloggers, memory inspection, screen or clipboard capture, or malicious authorized child processes, and does not claim to.

## Limitations and open decisions

- Cross-platform evidence is incomplete: Windows uses per-file DACLs and POSIX uses modes, and only one host family can be verified at a time.
- Vault transfer is not available in the TUI or desktop UI.
- TUI workspace flows beyond H/J/K are absent.
- Desktop onboarding does not yet include workspace setup.
- Live MongoDB migration evidence is absent.
- Archive import does not case-fold entry names, and the portable path validator does not reject Windows reserved names or trailing dots/spaces; the protected filesystem adapter is the remaining defense.
- Key discovery scans at most 32 entries of the top-level `keys/` directory; a deeper key must be supplied explicitly or registered locally.
- Deleting machine-local state loses routing and preferences but not workspaces; losing the only owner key and recovery kit makes the database unrecoverable.
- Interactive PTY, packaged desktop webview, and independent security review evidence are absent.
- No release-build evidence is claimed for this update.

## Acceptance criteria

- One shared `WorkspaceService` owns workspace behavior and `VaultService` owns vault transfer; interface adapters only map inputs and outputs.
- Manifest, local-state, and archive round trips are canonical and reject every documented malformed input.
- Discovery distinguishes missing, incorrect, locked, corrupted, unsupported, and inaccessible workspaces with stable categories.
- Hostile archive import cannot write outside staging, exceed bounds, or overwrite an existing workspace.
- Relocation and migration never delete unverified sources.
- Vault transfer preserves vault identity and payload while the destination generates a new vault root, and repeated import conflicts.
- The test matrix below passes on the claimed platform, and interface parity rows cite real evidence.
- Documentation, feature status, traceability, migration notes, and validation evidence are updated in the same change.
- The feature is not marked complete or verified until cross-platform, packaged desktop, interactive TUI, vault-transfer UI, and independent review evidence exists.

## Test scenarios

- Unit: manifest and local-state canonical round trips, every rejection rule, path bounds, owner-key discriminator and optional anchor, discovery priority and de-duplication, error category mapping, archive index validation and hostile entries.
- Integration: workspace lifecycle (create/open/verify/export/import/move), key classification and manifest versioning, migration idempotency with authenticated reopen, vault transfer across workspaces with real encrypted secrets.
- Negative: wrong key, missing key, locked key, newer manifest, non-canonical manifest, container/anchor mismatch, links, broad permissions, oversized files, duplicate workspace entries, repeated vault import.
- Archive: both export modes, every hostile entry class, hash mismatch, non-vacant destination, interrupted import.
- Concurrency: two processes opening or writing, export during mutation, registry lock contention, stale-lock reconciliation.
- Interface: CLI adapter tests and black-box CLI coverage, raw desktop IPC probes, TUI state tests, parity matrix updates.
- Migration: legacy layout to workspace, resumability, MongoDB-limited profile reporting, legacy preservation.
- Security: plaintext canary scans of manifests, archives, sealed packages, staging paths, logs, and errors; no secret in argv.
- Platform: native Windows and POSIX protected-file behavior, removable-drive disappearance, case-insensitive destination.
