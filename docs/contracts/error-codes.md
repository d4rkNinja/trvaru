# Error and exit-code contract

## Process exit codes

The pinned legacy stable process codes are defined by `packages/schemas/src/cli-exit-codes.ts` and inventoried in `docs/migration/command-inventory.md`:

| Code | Stable meaning |
| --- | --- |
| 0 | success |
| 1 | unclassified failure |
| 2 | command-line usage, parse, validation, or invocation-shape failure |
| 10 | authentication failed |
| 11 | requested credential or protected object is missing |
| 12 | authorization denied |
| 13 | temporary grant is missing, expired, exhausted, or invalid |
| 14 | non-secret configuration is invalid |
| 15 | datastore operation failed |
| 16 | authenticity, rollback, or integrity verification failed |
| 17 | explicit operator confirmation is required or declined |
| 18 | supervised executable failed or could not start |
| 19 | retryable optimistic-concurrency conflict on the additive modern organization/notes surface; includes typed stale pagination cursors, whose retry is a fresh first page rather than cursor reuse |

Exact command-specific usage must be tested against the legacy binary before the Rust implementation is frozen. Do not invent narrower meanings merely because they seem convenient. Exit 19 is additive Rust-surface vocabulary and is never emitted by frozen legacy-compatible routes.

`trvaru run` and `trvaru agent run` propagate the child's own exit code. Child signal death maps to conventional `128+n`. Output-limit termination uses 143 with `termination: "output-limit"` in the documented execution output contract.

## CLI JSON error envelope

```json
{"error":{"code":"STRING_CODE","exitCode":1,"message":"safe redacted message"}}
```

The document is compact UTF-8 JSON, emitted exactly once on stdout in machine-error mode, with stable code spelling and control characters escaped. The human error line is not duplicated on stderr when this envelope is emitted.

## Error-code spelling

The Rust foundation's current `ErrorCode` enum uses stable machine spellings for the classes above plus temporary Phase 1 `UNIMPLEMENTED`. `UNIMPLEMENTED` is a truthful development-preview failure with exit code 1; it must disappear from implemented workflow outcomes rather than be reused as a permanent product error.

## Usage-error compatibility

Legacy unknown-command output is exactly `error: unknown command '<name>'` printed once, with usage text on stderr and exit code 2. The current scaffold currently emits clap's `error: unrecognized subcommand '<name>'`; this is a documented compatibility gap in `docs/migration/command-compatibility.md`, not accepted final behavior.

## Internal typed errors

Typed module errors map to stable external codes at interface boundaries. Never expose raw backend errors, secrets, tokens, key material, plaintext, or panic/debug details. Human and machine messages are redacted, bounded, and control-sanitized.
