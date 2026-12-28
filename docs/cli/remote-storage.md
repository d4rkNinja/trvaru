# Remote storage providers

Trvaru stores only ciphertext and minimum routing metadata in remote storage;
providers are structurally unable to decrypt vault records (zero-knowledge
storage). Connection URLs and passwords are supplied per operation — through
the documented stdin secret frames or masked prompts — and are never persisted
in profiles, configuration, logs, or process arguments.

## Supported providers

| `--datastore` | Backend | Transport | Notes |
|---|---|---|---|
| `file` / `local` | Owner-protected local container | n/a | Default; atomic single-file publication. |
| `mongodb` | MongoDB replica set | TLS required off-loopback | Multi-document mutations need transactions, so a transaction-capable replica set (or mongos) is required. |
| `postgresql` | PostgreSQL ≥ 13 (self-hosted or managed) | `postgres://` / `postgresql://`; `sslmode` policy enforced | Verified live against a real PostgreSQL 17 server on Windows (see `docs/engineering/validation-evidence.md`). |
| `neon` | Neon serverless Postgres (same adapter) | TLS always; insecure transport never valid | Pooled `-pooler` endpoints are supported (PgBouncer transaction mode: no session state, unnamed statements, 20 s default connect timeout for compute wake-up). **Not verified against a live Neon endpoint** — routing, TLS policy, and adapter behavior are shared with `postgresql` and covered by tests; end-to-end Neon evidence is outstanding. |

## PostgreSQL setup

The adapter uses a validated schema name (`^[a-z_][a-z0-9_]{0,62}$`, default
`trvaru`, `pg_` prefix rejected) containing three tables:

- `trvaru_meta(version int primary key, applied_at timestamptz)` — layout
  version marker. A recorded version newer than the adapter's is refused
  (`Unsupported`) on connect, probe, read, and mutation.
- `trvaru_databases(id text primary key, revision bigint, document text)` —
  one row per database; `document` is the canonical ciphertext JSON.
- `trvaru_vaults(database_id text references trvaru_databases, id text,
  revision bigint, document text, primary key(database_id, id))`.

Schema initialization is transactional and advisory-locked
(`pg_advisory_xact_lock`), runs only on writes that create data, and creates
the schema only when missing — it never drops or alters unrelated objects.
Reads against an uninitialized schema behave as empty; writes that update
existing rows do not initialize.

### Least-privilege roles

Two layouts are verified against the live test server
(`src/infrastructure/postgres_integration_test.rs`):

1. **DBA pre-creates the schema; the application role creates the tables** on
   first write:

   ```sql
   CREATE SCHEMA trvaru;
   GRANT USAGE, CREATE ON SCHEMA trvaru TO trvaru_app;
   ```

   The role then owns the tables it creates. After initialization, `CREATE`
   may optionally be revoked.

2. **DBA pre-creates schema and tables; the application role is DML-only**:

   ```sql
   GRANT USAGE ON SCHEMA trvaru TO trvaru_app;
   GRANT SELECT ON trvaru.trvaru_meta TO trvaru_app;
   GRANT SELECT, INSERT, UPDATE, DELETE
       ON trvaru.trvaru_databases, trvaru.trvaru_vaults TO trvaru_app;
   ```

Probe output reports which layout applies: "schema needs initialization"
(with whether the role can initialize), missing tables, insufficient
privileges, or an unsupported newer layout version.

### Docker PostgreSQL

A local container is a reasonable dev topology — for example a stock
`postgres:17` image with `-e POSTGRES_PASSWORD=… -p 127.0.0.1:5432:5432`.
**Unverified**: Docker is not available on the development host, so no
container-based evidence exists; the live evidence uses the official Windows
server binaries under `scripts/postgres-test-server.sh`.

### Example URLs (placeholders — not real credentials)

```text
postgresql://trvaru_app:APP_PASSWORD@db.example.internal:5432/trvaru_prod?sslmode=verify-full&sslrootcert=C%3A%5Cpki%5Ccorp-ca.pem
postgresql://trvaru_app:APP_PASSWORD@127.0.0.1:5432/trvaru_dev?sslmode=disable
postgresql://trvaru_app:APP_PASSWORD@ep-cool-name-a1b2c3-pooler.eu-central-1.aws.neon.tech/neondb?sslmode=verify-full
```

Percent-encode userinfo and query values (`@` → `%40`, `:` in passwords →
`%3A`, Windows paths in `sslrootcert` as shown). The CLI also accepts URLs
with an embedded `connect_timeout` (seconds); defaults are 10 s standard,
20 s Neon.

## TLS and custom CA

Transport policy is fail-closed and provider-labelled:

- Only `postgres://` / `postgresql://` URLs with a host and database name are
  accepted. `sslmode` and `sslrootcert` are parsed by Trvaru before the
  driver sees the URL.
- `require`, `verify-ca`, and `verify-full` all perform full chain **and**
  hostname verification (webpki roots; `sslrootcert` adds a PEM file as an
  extra trust anchor). No option disables certificate verification.
- Plaintext (`sslmode=disable`, or `prefer` without TLS) is accepted only for
  loopback hosts or with `--allow-insecure-transport`; every host and every
  `hostaddr` in a multi-host URL must be loopback for the local exception.
- Neon (`--datastore neon`) always requires TLS; insecure transport is never
  valid.
- Channel binding (SCRAM) continues to work over TLS.

## Centralized behavior — no replication or offline sync

A remote datastore is the single authoritative copy for the profiles routed
to it. There is **no** replication, offline cache, multi-writer merge, or
sync protocol in this codebase: when the server is unreachable the vault is
unavailable, and concurrent writers serialize on the database row's
compare-and-swap revision (the loser gets a typed conflict). Do not infer HA
or offline behavior that does not exist.

## Migration (`db migrate`)

`db migrate` moves a profile's encrypted database to different storage.
Records are copied verbatim — same ids, revisions, envelopes; nothing is
re-encrypted and the source is never modified or deleted.

```text
trvaru db migrate --source-profile <id> --datastore <type> \
    [--data-file <path> | --database/--database-collection/--vault-collection <names> | --schema <name>] \
    --backup <path> --preview|--yes [--secrets-stdin] [--json]
```

Flow: the local transition lock for the profile's key file is held for the
whole run; the source snapshot is fully authenticated including the HMAC
anchor rollback/fork check (tamper aborts); the destination is probed and
classified `Empty`, `Identical` (safe retry after interruption), or
`Conflicting` (abort, never overwrite). A run writes a verified encrypted
file-container backup first, then imports atomically, reads the destination
back and re-authenticates it, and finally re-reads the source — if the
source changed during the run the profile is not switched (the destination
holds a stale copy; re-run `db migrate` after it settles).

Rollback is bounded and honest: migrating back into the untouched old
location works **only until the first write after the migration** — while
the old copy is still `Identical`, it classifies safe and re-pointing
succeeds. After any write, the old copy is stale: it classifies
`Conflicting`, the run aborts, and re-pointing at it would fail the
revision-anchor check anyway. The correct rollback then is migrating to a
new empty destination (or restoring service at the current location). Other
devices still pointed at the old location keep writing there and are not
moved — stop all writers before migrating and re-point each device after.

`--preview` performs steps through classification and returns non-secret
counts (vaults, revisions, bytes, destination state, previous routing)
without writing. Stdin frames with `--secrets-stdin`: passphrase, then
source URL (remote source only), then destination URL (remote destination
only). Meaningful exit codes distinguish usage, authentication, conflict,
and datastore failures.

Desktop offers the same operation as "Move storage" on Settings → Profiles
(preview → confirm → progress → receipt). The TUI exposes it on the Storage
view (`8` → select profile → `M`): destination provider pick, routing fields,
masked URL/passphrase prompts, the same preview → explicit confirm → run with
stage progress → receipt, and the same warning that the old copy remains
reachable. Migrating the session's active profile locks and exits the TUI
after the receipt is acknowledged so no write can reach the old storage with
the session's cached connection URL.

## Operator-visible metadata

Operators can inspect `trvaru_meta.version` (layout version),
`trvaru_databases`/`trvaru_vaults` row counts, `revision` columns, and the
`document` payload size — all ciphertext. `db status` reports the routed
backend, database id, and per-vault revision/integrity summary;
`db ping --datastore postgresql|neon` reports reachability, transaction
capability, and schema detail. No plaintext user data is ever visible
server-side.

## Troubleshooting

| Probe state / symptom | Meaning | Action |
|---|---|---|
| `timeout` | Connect deadline hit | Check network/firewall; raise `connect_timeout` (Neon cold starts need the 20 s default). |
| `tls_failure` | Certificate or hostname verification failed | Provide `sslrootcert` for private CAs; use `verify-full` with a DNS name matching the certificate SAN; check the Neon endpoint spelling. |
| `authentication` | 28P01/28000 | Verify role/password; the URL is never logged — recheck percent-encoding. |
| `database missing` | Database name in the URL does not exist | Create it or fix the URL path segment. |
| `permission denied` | Role lacks required privileges | Apply the GRANT sets above for the layout in use. |
| "unsupported newer layout" | `trvaru_meta.version` newer than the adapter | Upgrade Trvaru; do not downgrade-point a newer database. |
| `Conflict` on writes | Another writer won the revision race | Re-read and retry the operation; conflicts are honest and typed. |

## CLI usage summary

```bash
# Init / onboarding
trvaru init --datastore postgresql --schema trvaru          # URL via prompt or frame
trvaru init --datastore neon                                # TLS enforced

# Profiles
trvaru db profile add <id> --datastore postgresql --schema <name> --key-file <path> [--initialize]
trvaru db ping --datastore postgresql --schema <name> --database-url-stdin
trvaru db ping --datastore neon --database-url-stdin
trvaru db status                                            # routed by profile

# Migration
trvaru db migrate --source-profile <id> --datastore postgresql --schema <name> --backup <path> --preview --secrets-stdin
```

`--database-url-stdin` / `--secrets-stdin` keep the URL out of argv; masked
prompts are used interactively.

## Known limitations

- One cached mutex-guarded connection per (URL digest, target) — not a
  configurable pool. Single-user vault workloads do not need more.
- No saved connection secrets: the URL is required per operation by design.
- No replication/offline sync (see above); remote storage is a hard
  dependency for routed profiles.
- Schema initialization happens lazily on first write, not at `db ping` —
  the probe reports `NeedsInit`/missing tables instead.
- A single vault document has a hard size cap
  (`MAX_ENVELOPE_CIPHERTEXT_BYTES` = 16,777,224 bytes); the 100 k-credential
  benchmark payload exceeded it and failed with `Crypto` on every backend —
  the limit is deliberate and was not raised.
- Neon end-to-end behavior is unverified (no live endpoint evidence).
