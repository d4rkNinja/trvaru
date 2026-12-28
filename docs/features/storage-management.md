# Storage management

**Feature IDs:** `KAV-STOR-001` through `KAV-STOR-010`

## Purpose and user problem

Users need default encrypted local storage that “just works,” while advanced users can choose named profiles and zero-knowledge remote storage (MongoDB, PostgreSQL, or Neon) without weakening transaction, identity, rollback, or transport security.

## Existing implementation status

Legacy ships protected local files, direct MongoDB storage, up to 64 profiles, schema-v1-read/v2-write profile registry, atomic publication, ACL repair, transaction requirements, TLS policy, private catalogs, and revision anchors. Rust now has concrete local-file and zero-knowledge remote adapters (MongoDB, PostgreSQL, Neon via the PostgreSQL adapter) behind `DatabaseStorePort`, onboarding initialization with revision anchors, authenticated catalog/vault lifecycle operations, a typed profile-registry service, cross-provider storage migration (`db migrate` plus desktop/TUI Move storage), and CLI/desktop/TUI adapters for the implemented subset. The current implementation is **in progress**, not complete feature closure: repair/key/recovery administration commands remain scaffolded, and legacy `datastore-profiles.json` byte compatibility is still unimplemented. Live evidence now recorded for the profile workflows: typed `db ping`/status states against a local replica set, registration preserving the current profile across file and MongoDB adds, and independent-client synchronization on a shared replica set (owner-issued share key, per-device anchors, bidirectional visibility, vault creation by a peer, honest integrity failures) verified on one- and three-member replica sets. See `docs/security/revision-integrity.md` for the anchor advancement rules and their limits.

## Proposed improvements

Storage profiles live under advanced settings. Beginners use default local encrypted storage. Diagnostics and repair are guided but never silently weaken transport or permissions.

## User journeys

Initialize default storage; run connectivity checks; create named local/remote profile; set default; inspect identity; repair permissions; migrate a profile's database across providers; detect fork/rollback; back up before destructive repair.

## Business rules

- Storage profiles contain references/metadata, never secrets.
- Registering an additional profile never silently changes the current profile. A newly registered profile becomes current only when no current profile is set (first-ever registration or an orphaned current pointer); switching stays the explicit `db profile use` operation, which reports both the previous and the new profile. Earlier adapters selected the added route unconditionally, rerouting subsequent operations (including TUI launches) to the new backend without naming the switch.
- Remote providers are zero-knowledge and cannot decrypt records.
- Multi-document mutations require transactions on a transaction-capable deployment.
- Remote plaintext transport is rejected for every provider; localhost plaintext is a documented local exception; `--allow-insecure-transport` only relaxes non-local plaintext transport and is never valid for Neon.
- Atomic writes, exact expected revisions, and rollback/fork anchors are mandatory.
- Legacy identity binding must be preserved.

## Domain entities

`StorageProfile`, `ProfileId`, `DatastoreIdentity`, `LocalFileBackend`, `RemoteBackend` (`RemoteTarget` routing: MongoDB collections or PostgreSQL/Neon schema), `PrivateCatalog`, `RevisionAnchor`, `ExpectedRevision`, `StorageTransaction`, `StorageHealth`, `RepairPlan`.

## Request and response contracts

Operations accept typed profile/backend/identity/revision/repair inputs and return redacted status, health, conflict, and migration reports. Secrets or credential-bearing URIs are never response data.

Profile and database status presence is evidence-bound. `storagePresent` is `true`/`false` only when the backend was actually inspected (local files, verified by path inspection); for remote profiles, metadata-only lookups (`db profile status`, `db profile list`, `db status`) report `storagePresent: null` — the profile is registered, but remote storage was not checked and reachability must never be inferred from registration. Live remote reachability is reported only by the separate authenticated check (`db ping`, desktop `database_ping`), which takes a per-operation connection URL and returns a typed `state` covering `available`, `disconnected`, `not-authorized`, `invalid`, plus the typed distinctions the probe reports (timeout, TLS failure, database missing, permission denied). Consumers must switch on `state`, never on the human-readable `detail` text. Ping routing is explicit: a supplied per-operation URL is probed directly without resolving any saved profile (so a direct probe works from an empty registry); naming a profile scopes the probe only when that profile is a remote profile, and a file profile combined with remote inputs (`--datastore mongodb|postgresql|neon`, `--database-url-stdin`, or `--data-file` conflicts) is rejected instead of substituting the local file for the requested server. Every ping response names the backend actually checked in `backend` (`file`, `mongodb`, `postgresql`, or `neon`); without a URL, ping checks the resolved saved profile and reports `file` for local profiles. Earlier builds resolved a profile first and silently reported a selected file profile's local status for an explicit remote probe. Earlier builds reported `storagePresent: true` for every registered remote profile; that was a metadata flag, not liveness, and consumers must not treat it as such.

## Validation rules and permissions

Validate paths, permissions, URI shape, TLS mode, transaction capability, schema versions, registry bounds, identity bindings, and destructive repair authority.

Operations: initialize, list/show/create/update/remove/rename/select-default, check connectivity/identity, validate configuration, repair, migrate. Validate paths, permissions, connection-URL shape/credentials, TLS mode, replica-set transaction capability (MongoDB) or transaction/version/privilege state (PostgreSQL/Neon), schema versions, registry size/count, atomically published files, ownership, and cross-platform protected paths.

## CLI, TUI, and desktop interactions

- **CLI** — CLI: keep advanced datastore/profile/db compatibility routes, diagnostics, repair dry-run/apply, and scriptable JSON output.
- **TUI** — TUI: the Storage view (`8` navigation) lists profiles with provider label, non-secret routing, and current/session-active markers, and exposes add (register existing or initialize new), rename, use, remove (confirm; data preserved), test connection (typed `ProbeState`, masked URL prompt for remote profiles), and Move storage (preview → confirm → stage progress → receipt; a session-active migrated profile locks and exits after acknowledgement). Connection URLs and passphrases enter through masked dialogs and are held as zeroizing buffers converted to `SecretString` only at the service boundary.
- **Desktop** — Desktop: present beginner local-storage setup by default and advanced profile management behind explicit settings; no interface implements storage logic independently.
## Service dependencies

Protected filesystem/ACL, MongoDB and PostgreSQL drivers, transaction runner, crypto envelopes, key registry, revision anchor files, configuration validation, diagnostics/audit.

## Edge cases and failure scenarios

Standalone MongoDB lacking transactions, unreachable or insufficient-privilege PostgreSQL, TLS mismatch, credential-bearing URLs, non-owner file permissions, symlink/hardlink attacks, partial atomic publication, concurrent profile registry writes, externally edited database, rollback/fork, quota/index failures, clock/source confusion, and cross-platform path differences.

## Compatibility considerations

Preserve byte/read compatibility for pinned legacy artifacts unless this specification or an ADR explicitly declares a migration. Record intentional deviations in `docs/migration/feature-parity.md` and, for commands, `docs/migration/command-compatibility.md`.

## Acceptance criteria

- Shared service implementation is the single business owner for the feature.
- Positive, negative, tamper, conflict, cancellation, and redaction behavior are tested at the appropriate boundary.
- CLI/TUI/desktop adapters, when present, invoke the same typed application operation and cannot bypass validation or authorization.
- Documentation, feature status, traceability, migration notes, and validation evidence are updated in the same change.

## Test scenarios

Tests use synthetic credentials, temporary storage, disposable infrastructure, and isolated homes. Required scenarios are selected from domain, service, crypto vector, storage integration, authorization regression, concurrency, migration, backup/recovery, CLI contract, Tauri IPC, React contract, TUI interaction, native platform, and performance categories according to the feature.
