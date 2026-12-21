# CLI command contract

## Authority

The exact legacy executable surface is `docs/migration/command-inventory.md`. The compatibility/adaptation matrix is `docs/migration/command-compatibility.md`. This document defines target CLI architecture and the proposed simplified surface.

## Parsing contract

- One centralized clap parser in `src/cli/`.
- One executable route catalog in `src/commands/mod.rs`.
- Every executable leaf has a dedicated folder matching its route.
- No aliases unless an explicit compatibility decision adds them.
- Hidden legacy routes remain deliberate.
- Bare interactive invocation enters onboarding/TUI when implemented; bare non-interactive invocation renders help without waiting.

## Proposed simplified beginner surface

```bash
trvaru init
trvaru status
trvaru add <name>
trvaru list
trvaru get <credential>
trvaru edit <credential>
trvaru remove <credential>
trvaru vault create|list|use|lock|unlock
trvaru folder create|list
trvaru credential create|show|edit|history
trvaru policy create|check|explain
trvaru grant create|revoke
trvaru run -- <argv...>
trvaru agent run|exec
trvaru session enable|revoke
trvaru activity
trvaru backup create|restore
trvaru env import <project> <environment> <file>
trvaru export
trvaru doctor
trvaru tui
```

The desktop application is not a CLI route under ADR 0010; it is the separate synchronized `trvaru-desktop` executable shipped beside `trvaru` in native desktop packages.

## Beta availability and hidden surfaces

These registered routes are not available in this beta. Their help entries are
hidden so the CLI does not advertise behavior it does not have; invoking them
still fails closed with a typed `UNIMPLEMENTED` error instead of pretending to
succeed.

- `backup create|verify|restore|restore-firewall` is unavailable in this beta.
  Backup is not a substitute for password recovery: it cannot restore access
  after a lost passphrase or key material, and no working backup-based recovery
  path is exposed in this beta.
- `export` (including `--structured`), `import archive`, and `import env` are
  unavailable in this beta. Credential transfer is deferred, so these routes
  are hidden from help and direct invocation returns a clear unavailable
  message instead of a bare `UNIMPLEMENTED` failure. This is separate from
  database backup: `backup` seals one local-file database container, while
  these routes would move credentials between vaults. For project environment
  variables use `trvaru env import <project> <environment> <file>`; that is a
  distinct operation, not credential import. For portable workspace archives
  use `trvaru workspace import <archive> --destination <directory>`.
- `status` is unavailable; use `trvaru auth status` for authentication and
  unlock state.
- `doctor` and `doctor health` are unavailable; use `trvaru security verify`
  to verify the local vault and key material.
- `run --secret`, `run --policy`, `run --grant`, and `run --agent` are
  unavailable. Bind credentials through project environments instead:
  `trvaru run --environment <name> -- <executable> [args...]`.

These are proposals, not implemented contracts. Each must map to a legacy-compatible operation or be recorded as a deliberate enhancement. Advanced legacy namespaces remain available. The evidence-bound operational status is maintained in `docs/testing/interface-parity-matrix.md`; this proposal list must never be interpreted as proof that a route is implemented.

Current implementation note (2026-12-12, updated 2026-12-17): implemented shared-engine subsets include credential CRUD/fields/templates, organization folders/tags, secure notes, migration preview/apply, projects, environments and variables, dotenv import validation, run configurations, machine-local project roots, managed `run` and dry-run previews, usage listing/statistics/detail, onboarding initialization, public and compatibility key lifecycle routes, security inspection, hidden authenticated file-backed destruction, and `generate` (reveal prints an unbiased OS-random secret without opening a vault; storing writes the primary secret field, or replaces it with `--overwrite`). The remaining Phase 1 deferred surfaces — `policy`, `grant`, brokered `agent`/`session`, `context`/`service`, `update`, backup/transfer, standalone recovery-kit maintenance (`recovery` and `db recovery`), `db doctor health`, `db init`, `db migrate`, `status`, `doctor`, `stats`, `backup`, `export`, `import archive`, and `import env` — are hidden from help and fail closed with exit 2 and route-specific guidance to the supported equivalent; none reports a silent or empty success. The unsupported `run` execution flags are hidden for the same reason. Desktop startup is intentionally not a CLI route under ADR 0010; the windowed `trvaru-desktop` executable ships beside `trvaru`.

## Input/output contract

- Secrets never appear in argv.
- Stdin frames are strict UTF-8 lines, CR/LF normalized, at most 5 frames and 1 MiB/frame. One leading UTF-8 byte-order mark is tolerated and stripped because Windows PowerShell 5.1 may prepend it to native-command stdin. The implemented post-initialization order is passphrase first, optional MongoDB URI second, then command-specific protected frames in parser declaration order; `trvaru init` is the documented exception because `--database-url-stdin` prepends its MongoDB frame.
- JSON success output is compact, redacted, one document per stdout line.
- JSON is redacted-only for credential reads: `get`, `credential show`, `credential field get`, and `field get` reject `--json` combined with `--reveal`/`--reveal-base64` as a `USAGE_ERROR` (exit 2) before unlock or content output. Plaintext reveal remains available only through the explicit text-output path without `--json`; the error is a machine-readable envelope, never a raw value.
- Human output is control-sanitized and non-ANSI in non-interactive mode.
- Credential-engine help, including `db vault *`, advertises only supported routing inputs. `db vault *` also hides the key-service `--secrets-stdin` alias and rejects it with a pointer to the supported `--passphrase-stdin` frame. `--session`, `--data-file`, `--key-file`, `--database`, and `--collection` remain parseable compatibility flags but are hidden because they fail closed and direct users to `--profile`/`--config-dir`/`--profile-config-dir`; `--datastore` is documented as an optional local `file`/`local` assertion, not a remote routing override. Direct-path onboarding, profile registration, and key/recovery routes keep their legitimate direct options visible.
- Confirmation strings and destructive input are byte-exact where compatibility requires.

## Exit contract

Stable CLI exit codes are owned by `docs/contracts/error-codes.md`. Usage errors exit 2. Semantic failures use documented stable codes. Child execution propagates child exits/signals exactly as documented.

## Project/environment/usage implementation note (2026-12-04)

The typed managed project-environment subset now implements `project init/create/list/show/edit/rename/remove/duplicate/default-environment`, `env create/list/show/edit/rename/remove/clone/compare/validate`, `env import preview/apply`, `env variable add/update/remove/list`, `usage list/stats/show`, and typed `run --project ... --environment ... -- <executable> [args...]`. These routes use the protected stdin-frame contract: passphrase first, optional MongoDB URI second when configured, then command-specific protected value frames. JSON projections omit direct secret values. Legacy policy/grant/agent flags on `run` fail closed until those services exist.
