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
kavrix init
kavrix status
kavrix add <name>
kavrix list
kavrix get <credential>
kavrix edit <credential>
kavrix remove <credential>
kavrix vault create|list|use|lock|unlock
kavrix folder create|list
kavrix credential create|show|edit|history
kavrix policy create|check|explain
kavrix grant create|revoke
kavrix run -- <argv...>
kavrix agent run|exec
kavrix session enable|revoke
kavrix activity
kavrix backup create|restore
kavrix import env
kavrix export
kavrix doctor
kavrix tui
```

The desktop application is not a CLI route under ADR 0010; it is the separate synchronized `kavrix-desktop` executable shipped beside `kavrix` in native desktop packages.

These are proposals, not implemented contracts. Each must map to a legacy-compatible operation or be recorded as a deliberate enhancement. Advanced legacy namespaces remain available. The evidence-bound operational status is maintained in `docs/testing/interface-parity-matrix.md`; this proposal list must never be interpreted as proof that a route is implemented.

Current implementation note (2026-12-12): implemented shared-engine subsets include credential CRUD/fields/templates, organization folders/tags, secure notes, migration preview/apply, projects, environments and variables, dotenv import validation, run configurations, machine-local project roots, managed `run` and dry-run previews, usage listing/statistics/detail, onboarding initialization, public and compatibility key lifecycle routes, security inspection, and hidden authenticated file-backed destruction. `policy`, `grant`, brokered `agent`/`session`, backup/transfer, standalone recovery-kit maintenance, `generate`, and several compatibility routes still fail closed with typed `UNIMPLEMENTED` errors. Desktop startup is intentionally not a CLI route under ADR 0010; the windowed `kavrix-desktop` executable ships beside `kavrix`.

## Input/output contract

- Secrets never appear in argv.
- Stdin frames are strict UTF-8 lines, CR/LF normalized, at most 5 frames and 1 MiB/frame. The implemented post-initialization order is passphrase first, optional MongoDB URI second, then command-specific protected frames in parser declaration order; `kavrix init` is the documented exception because `--database-url-stdin` prepends its MongoDB frame.
- JSON success output is compact, redacted, one document per stdout line.
- Human output is control-sanitized and non-ANSI in non-interactive mode.
- Confirmation strings and destructive input are byte-exact where compatibility requires.

## Exit contract

Stable CLI exit codes are owned by `docs/contracts/error-codes.md`. Usage errors exit 2. Semantic failures use documented stable codes. Child execution propagates child exits/signals exactly as documented.

## Project/environment/usage implementation note (2026-12-04)

The typed managed project-environment subset now implements `project init/create/list/show/edit/rename/remove/duplicate/default-environment`, `env create/list/show/edit/rename/remove/clone/compare/validate`, `env import preview/apply`, `env variable add/update/remove/list`, `usage list/stats/show`, and typed `run --project ... --environment ... -- <executable> [args...]`. These routes use the protected stdin-frame contract: passphrase first, optional MongoDB URI second when configured, then command-specific protected value frames. JSON projections omit direct secret values. Legacy policy/grant/agent flags on `run` fail closed until those services exist.
