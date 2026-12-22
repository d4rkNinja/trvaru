# Secret-memory model

**Status:** centralized best-effort protection; no absolute erasure guarantee is claimed.

## Types

`SecretBytes`, `SecretString`, `FixedSecretBytes`, `SecretFieldValue`, `SecureNoteSecret`, `MongoUri`, and `KeyBytes` keep secret-bearing fields private, redact `Debug`, do not implement ordinary `Display`, require explicit `expose_secret`, avoid uncontrolled serialization, and zeroize owned memory best-effort on drop.

## Runtime ownership

Database/vault root keys exist in invocation-scoped authenticated context guards. Failed authentication or integrity checks do not publish partial root access. Locking clears the active context. Profile switching uses fresh invocation state rather than permanent global plaintext caches.

## Residual exposure

Rust zeroization cannot guarantee complete erasure across compiler optimization, allocator reuse, copies, operating-system memory, swap, crash dumps, terminal/webview buffers, keyloggers, debuggers, or already delivered plaintext. Tauri IPC strings may exist in JavaScript and webview memory beyond Rust control. Secret-bearing mutation inputs are intentionally retained in zeroizing request types while the bounded vault-contention loop is active; attempts borrow those inputs or, for moved credential field values, consume explicitly independent zeroized copies. Inputs are dropped when the operation ends, but contention can therefore extend plaintext input lifetime up to that operation's retry budget. This documentation intentionally avoids stronger claims.
