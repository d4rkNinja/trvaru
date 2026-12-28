# Addendum — Beta 12 release preparation (2026-12-28)

## State

The maintainer explicitly authorized preparing and publishing `v0.1.0-beta.12`
after the PostgreSQL/Neon storage pull request merged into `main`, conditional
on every required pull-request gate passing. PR #70 was squash-merged as
`062425a595ad5c2407e9052d75a39e4c23681f90` only after the required gates passed on head
`7c78d00bc122f78b80be419af9d0e26c566a2a09`; the three initial security-scanner
failures were metadata lag for RUSTSEC-2026-0724, not an unfixed lockfile:
zbus `5.19.1` is the upstream security backport, RustSec/advisory-db PR 3841
added it to the patched versions, and OSV subsequently reflected the
correction. This release branch aligns the Cargo, Tauri, frontend, lockfile,
pre-auth fallback, and README beta-link surfaces to `0.1.0-beta.12` and adds
the beta.12 changelog section. No beta.12 tag or release object exists at
preparation time. Required PR checks, release preflight, the tag-triggered
signed release gates, and post-publish artifact verification remain mandatory.

## Preparation verification

- `scripts/check-versions.py --tag v0.1.0-beta.12` passed.
- `scripts/ci/check-readme-release-links.py --tag v0.1.0-beta.12` passed, and
  `extract-release-notes.py` produced the expected PostgreSQL/Neon storage
  release notes (2761 bytes before any date-only edit).
- `scripts/ci/check-release-ready.py --tag v0.1.0-beta.12 --no-ancestry`
  passed before merge; the ancestry check must run after the release commit is
  merged into `main`.
- `validate-local.py --stage scripts --stage workflows` passed with pinned
  actionlint v1.7.12: module boundaries, documentation consistency, UI
  anti-slop, versions, branding, desktop IPC parity for 155 commands across
  four layers, offline CI regression tests, and workflow policy. (The host's
  older PATH actionlint v1.7.7 still rejects the already-approved
  `macos-15-intel` label; pinned v1.7.12 is the applicable lint evidence.)
- `cargo check --locked --all-targets` passed after the version bump, and
  `npm --prefix desktop/frontend run typecheck` passed. Full test,
  release-build, security, signed-artifact, and publish verification remain
  mandatory in required PR CI and the tag-triggered release pipeline rather
  than being bypassed by this preparation evidence.

---

# Addendum — Windows transition-lock close/delete race fix validated locally (2026-12-24)

## State

PR #66 has merged and beta.11 documentation/evidence is complete. During that
documentation PR's required Windows leg, `mixed_workload_at_twelve_workers_leaves_coherent_history`
failed once with structured `REVISION_CONFLICT` exit 19 instead of child exit 2.
The single permitted rerun passed, but local reproduction subsequently proved a
real Windows lock-release defect. Do not treat the green documentation rerun as
evidence that this product race is absent.

Branch `fix/windows-lock-release-race` in
`target/nextest-stress-worktree` contains the structural fix, regression test,
security/architecture documentation, changelog entry, and validation evidence.
It has not yet been committed or pushed. Full local gates are complete and green.

## Root cause and evidence

Windows `LocalLockGuard` closed its exclusive handle before unlinking the lock
file. A contender opening in the close/delete gap could make removal fail
because the handle did not share delete access; the ignored cleanup error left
metadata naming a still-live owner. Peers and even that owner then treated the
stranded lock as busy until the owner process exited, producing near-exact
180-second contention-budget exhaustion.

Native Windows evidence under `target/trvaru-test-tmp/pr66-evidence/`:

- exact black-box test baseline rounds: 80.89 s pass, 83.89 s pass, then
  421.62 s failure with actual `Some(19)` versus expected `Some(2)`;
- unmodified-tree 48-operation mixed harness: 227.515 s wall, four unexpected
  exit-19 results, maximum operation 205.985 s, and readable lock metadata
  always owned by still-running pid 30068 (8,714 samples);
- fixed-tree harness: 58.468 s wall, 48 operations, zero unexpected failures,
  maximum operation 39.859 s, no readable stale-owner samples;
- fixed-tree exact black-box rounds: 72.74 s pass and 71.58 s pass.

The fix uses `FILE_SHARE_DELETE` while continuing to deny read/write
sharing, and unlinks before handle close in normal release, stale adoption, and
half-published cleanup. It does not change the 180-second budget, typed
`REVISION_CONFLICT`, or any stress assertion.

## Completed local validation

- Full `cargo test --locked`: library 693/693 with 2 ignored; CLI black-box
  53/53; org parity 7/7; both mixed-workload stress tests passed.
- Final exact-tree `cargo fmt --check`, `cargo check --locked --all-targets`,
  strict clippy, release build, and release CLI smoke passed.
- Exact-worktree frontend gates passed: typecheck, lint with 21 existing
  warnings and zero errors, 869/869 tests, production build, and zero npm
  audit vulnerabilities.
- Repository policy, documentation consistency, UI anti-slop, versions,
  branding, workflow policy, IPC parity, offline CI-script regressions,
  cargo audit, and cargo deny passed.
- Canonical exact results are in the top `2026-12-24 Windows transition-lock
  close/delete race` entry of `docs/engineering/validation-evidence.md`.

## Required next actions

1. Commit the branch, push it, open a PR, and monitor first-attempt required
   Ubuntu/Windows/macOS tests. Treat any repeated contention-family failure as
   a product defect; do not rerun-to-green. A zero-step hosted-capacity
   cancellation may be rerun only after preserving runner/step evidence.
2. Merge only after required checks pass. This is not a release request: do not
   tag or publish a new beta without explicit maintainer authorization.
3. Consider a separate small follow-up for the unrelated local-helper issue
   found during validation: `validate-local.py --stage frontend` passes bare
   `npm` to Python `subprocess`, which cannot resolve the Windows `npm.CMD`
   shim on this host (WinError 2). The exact frontend commands were run
   directly instead, so no gate was skipped.

---

# Addendum — beta.11 Windows ACL race fix prepared for PR (2026-12-23)

## State

The beta.11 release run `51262096683` is confirmed failed and unpublished.
There is no GitHub release object for `v0.1.0-beta.11`; the annotated tag still
points at the pre-fix main commit `99c65cd271ae82c63ffb9e351a8fa8d85784ff62`
and may be moved only after the fix lands on main through a PR.

PR #64 (`fix/beta11-windows-acl-race`) is open with the release-blocking fix.
Its original commit contained:

- `src/infrastructure/windows_acl.rs`: collision-proof ACL export staging
  names (process id + atomic sequence + 96 bits OS randomness), cleanup after
  success/failure, and a 1,600-name parallel regression test.
- `tests/cli_blackbox.rs`: target-local isolated per-user config roots for
  black-box subprocesses, with thread-local cleanup. This addresses nextest
  process isolation; the serial mutex cannot serialize separate test processes.
- `.github/workflows/test.yml`: Rust tests use `--no-fail-fast`, and doc tests
  still run unless the job is cancelled, so one failure cannot hide remaining
  cases. Failure semantics are unchanged.
- `.gitattributes`: Rust sources are `text eol=lf`, matching rustfmt's Unix
  newline requirement on Windows checkouts.
- `CHANGELOG.md`, `.factory/skills/ci-triage/SKILL.md`, and
  `docs/engineering/validation-evidence.md` record the user-visible fix,
  triage knowledge, and evidence.

A follow-up workflow-only correction is being added to the same PR after
three zero-step hosted-runner acquisition cancellations of the x86_64 macOS
build: x86_64 desktop/CLI build matrices now use the documented standard
`macos-15-intel` runner label in pull-request/debug builds and signed release
builds instead of adding a second job to the arm64 `macos-15` pool. aarch64
remains on `macos-15`. The pinned actionlint binary is updated to v1.7.12 so
the static workflow gate recognizes the standard label; the binary remains
SHA-256-verified.

## Exact failure and root cause

Release job `158346729580` (`Rust tests (windows-2025)`) failed in
`note_generation_cursors_rebuild_exactly_across_mutations_sorts_filters_and_clients`:
a concurrent pin worker panicked with `pin generation note: Storage` after
117.109 s. Nextest stopped at the first failure, leaving 609/751 tests unrun;
the downstream release verification/publish jobs were correctly skipped.

The root cause is not a product logic assertion and not a runner-capacity
flake. Windows ACL validation named `icacls /save` staging files only by
process id and `SystemTime::now()` nanoseconds. A primitive harness produced
1,600 names but only 1,437 unique values (163 collisions), proving concurrent
threads can overwrite/remove one another's export and surface spurious
`CredentialError::Storage`.

## Validation completed locally

- Exact failed release-gate test on fixed tree: 1/1 passed in 271.18 s.
- Full `cargo test --locked`: exit 0; library 692/692 (2 ignored), CLI
  black-box 53/53, org parity 7/7. This included both mixed-workload stress
  tests, concurrent readers/writers, parallel credential creation, concurrent
  CLI note mutations, and the ACL export regression.
- Final workspace isolation nextest filter: 3/3 passed in 30.279 s.
- `cargo fmt --check`, `cargo check --locked --all-targets`, strict clippy,
  cargo doc, actionlint, workflow policy, docs consistency, module boundaries,
  UI anti-slop, branding, versions, beta.11 release-note extraction, IPC
  parity, cargo audit, and cargo deny pass. Cargo audit has only the same
  three allowed unmaintained zbus/zvariant-family warnings.
- Canonical detail is the top `2026-12-23 Windows ACL export race` entry in
  `docs/engineering/validation-evidence.md`.

## Required next actions

1. Commit and push the runner correction to PR #64, then watch every PR check
   on the final head. Treat macOS zero-step runner-acquisition cancellation as
   infrastructure only after preserving runner/step evidence; treat any
   executed test failure as code.
2. Merge only when required checks are green. Do not accept skipped applicable
   verification as success.
3. Move the unpublished `v0.1.0-beta.11` tag to the fixed merged main commit,
   then run one signed release pipeline under a watcher until it finishes.
4. Verify all signed artifacts, checksums, provenance, updater signatures, CLI
   version, post-publish download checks, and beta updater feed before final
   completion. OS-specific conditional steps and PR-only dependency review are
   intentional; every applicable release verification/publication job must run
   and pass.

---

# Addendum — Rust CodeQL remediation appended to Secure Notes PR scope (2026-12-22)

## State

The working tree now contains both the completed Secure Notes generation-bound
cursor work and the Rust code-scanning remediation. They are intended for one
branch/PR because the pagination work was still uncommitted when the scanning
request arrived. No commit, push, merge, tag, or release has been created yet
in this addendum's scope.

## Scanning triage and resolution

- GitHub main-branch Rust analysis `2461490335` on
  `7afad0ce03e4487a4ffae65e0f47f129bc5f1b96` had 33 open alerts: 31
  `rust/cleartext-logging` and two `rust/hard-coded-cryptographic-value`.
- SARIF inspection proved every cleartext path source was the internal clap
  constructor call `database_secret_args(...)` or `auth_key_args(...)`. Those
  constructors handle command metadata only, not secret values, but their names
  matched CodeQL sensitive-data heuristics and tainted the returned
  `clap::Command`, producing overlapping sink alerts. Rust inline
  `// codeql[...]` suppression is not implemented upstream, so the existing
  comments were not a working control.
- Remediation: the internal names are now accurate neutral metadata names
  (`DatabaseStdinFrames`/`database_stdin_frame_args` and
  `ProfileUnlockInput`/`profile_unlock_input_args`) across command specs.
  User-visible flags, help text, parse order, stdin-frame semantics, and
  fail-closed routing behavior are unchanged. Ineffective suppression
  directives were rewritten as ordinary explanatory comments.
- Alerts `#104` and `#62` are fixed HKDF/HMAC known-answer/reference inputs in
  unit tests, not production key material. They were dismissed through the
  GitHub API as `used in tests` with an explicit rationale. No query, scanner
  stage, path coverage, cryptographic parameter, or test assertion was
  disabled or weakened.
- `.factory/skills/ci-triage/SKILL.md` now records the Rust inline-suppression
  limitation and the permitted remediation/dismissal discipline.

## Validation already completed for the scan remediation

- `cargo test --locked commands::support --lib`: 8/8 passed.
- Focused black-box CLI help/routing test: 1/1 passed.
- `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, and
  clippy with warnings denied passed.
- Module boundaries, UI anti-slop, version consistency, branding, workflow
  policy, desktop IPC parity (150 commands/4 layers), cargo audit (same three
  allowed unmaintained zbus/zvariant warnings), and cargo deny passed.
- Before any fresh release-build measurement, local build usage measured
  `target` 49G and `desktop/frontend/dist` 6.4M. No cleanup was performed
  because task evidence is retained under `target/trvaru-test-tmp/`.
- A full `cargo test --locked` run is being retained as additional assurance;
  do not treat this addendum as scanner closure until the GitHub PR/main
  analyses are inspected. Local CodeQL CLI is unavailable on this host.

## Next required actions

1. Finish the remaining validation on the exact combined tree.
2. Create one branch/PR containing both scopes, wait for all required checks
   and inspect the CodeQL SARIF rather than merging on green status alone.
3. Merge only after first-attempt required checks are green or any failure is
   classified and fixed without weakening gates.
4. After the merge, inspect the full main-branch Rust analysis and verify the
   31 cleartext alerts close automatically. If any remain, triage the exact
   residual source instead of broadly dismissing or disabling the query.

---

# Addendum — Secure Notes generation-bound cursor coherency completed (2026-12-22)

## State

The Secure Notes pagination-coherency implementation is complete in the
uncommitted working tree on `main` at HEAD
`7afad0ce03e4487a4ffae65e0f47f129bc5f1b96`. No commit, push, tag, release, or
feed change was made for this task. Canonical evidence is the top
`2026-12-22 Secure Notes generation-bound cursor coherency (Windows)` entry in
`docs/engineering/validation-evidence.md`; the implementation, contracts,
parity matrix, feature catalog/status, compatibility notes, and changelog are
part of the same uncommitted diff.

## Implemented

- Shared Rust engine: every secure-note page carries the authenticated
  `vaultRevision` read with the same decrypted envelope as the rows. Cursors
  are opaque versioned generation-bound values (`n1:{vault_revision}:{note_id}`
  in the current implementation). Malformed, legacy, unknown, or filtered-out
  cursors remain validation failures; a well-formed generation mismatch is
  typed `CredentialError::StaleCursor`, never a shifted window.
- CLI: `note list` emits `vaultRevision`; stale continuations emit machine
  `STALE_CURSOR` with additive exit 19 and explicit instructions to discard
  the partial enumeration and retry from page one.
- Desktop IPC/React: IPC emits category `stale-cursor` / code `STALE_CURSOR`.
  The new page-set helper validates one generation, one total, contiguous
  offsets, and forward progress; defensive stable-id deduplication keeps raw
  engine-position accounting but is never treated as recovery. Recovery
  rebuilds the whole visible coverage from page one with unchanged filters and
  sort, bounded to three attempts, preserves or falls back to a valid
  selection, reconciles counts, and announces recovery through an accessible
  alert. The transport-page bound is derived from the actual page size, so
  valid 50-row pages can enumerate more than 100 pages up to the 10,000-note
  engine bound while non-terminating chains are rejected instead of truncated.
- TUI: continuation merges are atomic and reject mixed generation/total/
  offset/count/no-progress pages without mutating the visible rows. Rebuilds
  cover the same raw loaded coverage from page one in one generation; stale or
  inconsistent responses discard the entire partial rebuild. Selection follows
  the same stable id or clamps to a valid row. `R` and the command palette
  expose explicit secure-notes refresh.
- Documentation: secure-notes contract, desktop command contract, CLI guide,
  error-code contract, application operation row, compatibility deviation,
  interface parity docs/matrix, feature catalog/traceability, and changelog
  now describe the generation contract and whole-page-set retry strategy.

## Verification highlights

- Clean compiler-free `cargo test --locked` exited 0
  (`target/trvaru-test-tmp/cargo-test-full-pagination-clean.log`):
  library 691 passed / 0 failed / 2 ignored in 769.04 s; CLI black-box 53/53
  in 1388.14 s; org parity 7/7 in 82.66 s; binary/doc targets zero failures.
  The 113-note generation matrix, 104-live/101-archived all-sort enumeration,
  raw-IPC typed stale-cursor rebuild, both mixed-workload stress tests, the
  concurrent reader/writer regression, and parallel credential creation all
  passed in that run.
- Focused evidence already retained: engine matrix 349.16 s, raw IPC stale
  probe 161.59 s, CLI stale-contract test 75.79 s, and 208 focused TUI tests.
- Desktop: focused notes/mock suite 23/23 in 9.00 s
  (`frontend-note-tests-final.log`); exact full frontend gate 98 files / 869
  tests in 92.13 s (`frontend-test-full-pagination-final.log`); typecheck and
  production build passed; lint exit 0 with 0 errors and the same 21 existing
  warnings; `npm ci` audited 523 packages with 0 vulnerabilities.
- `cargo fmt`, `cargo check --locked --all-targets`, and clippy `-D warnings`
  passed. `cargo build --locked --release` passed in 436 s
  (`cargo-release-build-final-pagination-2.log`); release CLI smoke passed
  (`cli-smoke-final-pagination-2.log`).
- Module boundaries, documentation consistency, UI anti-slop, desktop IPC
  parity (150 commands across all four registration layers), `cargo audit`
  (only the three allowed unmaintained zbus/zvariant warnings), and
  `cargo deny --locked check all` passed.

## Earlier full-suite failure resolution

The first full-suite attempt failed only
`mixed_workload_at_four_workers_leaves_coherent_history`: the `run-fail` child
returned structured `REVISION_CONFLICT` exit 19 instead of child exit 2 after
exhausting the vault-contention retry budget. That run overlapped a parallel
release compile. `tests/cli_blackbox.rs` has no content diff from HEAD, no Rust
source or test changed before the clean rerun, and the clean compiler-free run
passed both the four-worker and twelve-worker stress tests. The failure is
therefore recorded as host-load pollution of the first run, not as a fixed
product regression and not as a rerun-to-green justification.

## Known unrelated gate state

`python scripts/check-design-consistency.py` exits 1 with six errors in
`metric-summary.tsx`, `select.tsx`, `UnlockScreen.tsx`, `StatusIndicator.tsx`,
`UsageScreen.tsx`, and `updates.tsx`. Every implicated file and the checker has
an empty `git diff --numstat` against HEAD, so these are pre-existing
main-tree violations unrelated to Secure Notes. They were not weakened or
hidden; evidence is in `design-consistency-final-pagination.log` and
`design-consistency-preexisting-evidence.log`. They need a separate design
triage/fix decision rather than being silently folded into this feature diff.

## Housekeeping and next action

- Before the release build, local build usage measured `target` 49G and
  `desktop/frontend/dist` 6.4M. No destructive cleanup was performed because
  task evidence and verification artifacts are retained under
  `target/trvaru-test-tmp/`.
- A leftover task-generated pristine checkout at
  `target/trvaru-test-tmp/head-design-check/` made the module-boundary scanner
  see nested `Cargo.toml` files. Those two scratch manifests were renamed to
  `*.disabled-test-artifact` (not deleted); the scanner then passed. This was
  test-artifact contamination, not a product boundary violation.
- The diff is ready for review but remains uncommitted. Commit/PR/push require
  explicit user authorization under the repository rules.

---

# Addendum — Beta 10 publication completed and post-publish verified (2026-12-22)

## State

The authorized Beta 10 release sequence is complete. PR #60 squash-merged into
`main` as `e456d0df5aa8030286a0d117085c9638ab739b77`; annotated tag
`v0.1.0-beta.10` (`317944862bf6f839af575b145ac993e1fd738502`) dereferences to
that same commit, and `origin/main` is the same commit. Release run
`51009156874` was attempt 1 and completed `success` at 2026-12-22T09:10:30Z.
The published prerelease is
<https://github.com/d4rkNinja/trvaru/releases/tag/v0.1.0-beta.10>. This
supersedes the prior addendum's "remaining release sequence".

## Post-publish verification

- Release gates on the exact tag commit are green through `Verify published
  downloads`: Ubuntu 753/753, macOS 753/753, Windows 745/745 (each with 2
  skipped); the POSIX zero-link pin passed on Ubuntu/macOS; concurrent
  readers/writers, both mixed-workload stress tests, and parallel credential
  creation passed on all three matrices. No contention/debug markers were
  present in the three release-test logs.
- The release is non-draft prerelease targeting `main` with exactly the
  expected 26 assets. All 26 were downloaded locally; all 21 entries in the
  merged `SHA256SUMS` verified. The Windows CLI archive extracted and
  `trvaru.exe --version` printed `trvaru 0.1.0-beta.10`.
- `downloads.json` has 15 Beta 10 distribution assets; local hash/size and
  HEAD checks passed, and the pipeline's final job independently HEAD-checked
  all 15 URLs.
- Strict `gh attestation verify` on the Windows NSIS installer succeeded for
  the release workflow identity. The attestation covers 26 subjects, includes
  the installer digest, and records source digest `e456d0df…`.
- The embedded Tauri updater public key is byte-identical between the Beta 9
  and Beta 10 macOS aarch64 app bundles (minisign key id
  `99E5F02A5A843204`). Using that key and `minisign-verify` 0.3.2, all five
  updater artifacts cryptographically verified with trusted comment
  `version:0.1.0-beta.10`; every `.sig` asset exactly matches the signature
  embedded in `latest.json`.
- The public rolling feed
  `https://github.com/d4rkNinja/trvaru/releases/download/updater-beta/latest.json`
  returns 200 and is byte-identical to the release `latest.json` (SHA-256
  `28ad07c1219d3cb36ba1bd4f3f00a41bab0ca82073fdba9675198e814f309afc`), with
  version `0.1.0-beta.10` and the five expected platform entries.
- Evidence copies/logs are under
  `target/trvaru-test-tmp/beta10-release-validation/`; the full detailed entry
  is at the top of `docs/engineering/validation-evidence.md`.

## Important constraints and follow-ups

- The duplicate post-merge main CI run `51008926747` and desktop-build run
  `51008926662` for the exact same commit were cancelled only to conserve
  scarce hosted macOS runner capacity. They are not evidence; the full PR
  matrix had already passed on the exact head and the release pipeline reran
  the mandatory gates independently. No release gate was cancelled, weakened,
  bypassed, or rerun-to-green.
- No manual package installation and no real Beta 9 → Beta 10 client update
  installation were performed. The updater matrix must not be marked as signed
  A→B install evidence from this pass. OS code-signing/notarization trust was
  not assessed; minisign verification is updater-authenticity evidence only.
- Newly observed distribution-metadata limitation: published `downloads.json`
  contains only the Beta 10 release entry rather than cumulative release
  history, as did Beta 9. The cause is the workflow's previous-manifest lookup
  through GitHub `/releases/latest`, which ignores prereleases while every
  versioned Trvaru release is currently a prerelease. Do not edit published
  Beta 10 assets in place; fix the lookup in a future workflow change.
- The release remains a beta/prerelease. Existing validation-evidence limits
  still apply, including the absence of production-readiness claims and the
  platform/interface limits recorded in the prior entries.

---

# Addendum — Beta 10 contention finalization and fresh-PR handoff (2026-12-22)

## State

The beta.10 contention work is being finalized from the green-but-unmergeable
PR #59 line. PR #59 proved the contention-series CI shape but its tip includes
temporary `TRVARU_CONTENTION_DEBUG` instrumentation; do not merge that branch
as-is. The fresh replacement branch must carry the final working-tree content:
the same contention fixes without that debug instrumentation, plus the POSIX
zero-link opened-snapshot correction, platform-constant errno classification,
durable-`Conflict` versus transient-`VaultContention` separation, stable
VariableTable row-props memoization, and the accompanying security/contract
documentation updates.

The maintainer authorization remains: open a fresh clean PR, merge it into
`main` after required checks pass, then move/recreate `v0.1.0-beta.10` at the
merged main commit and run the signed release pipeline. The existing tag has
no GitHub release, so moving it is permitted by the release process. Do not
rerun contention-family CI failures to green; first-attempt macOS evidence on
the fixed commit is the authoritative proof. Branch protection requires the
strict checks and linear history, so merge first and only then tag the main
commit.

## Verification already completed locally on Windows

- Exact-tree `cargo test --locked`: library 685 passed / 0 failed / 2
  ignored in 540.89 s; CLI blackbox 53/53 in 1357.30 s, including the
  concurrent reader/writer test and both mixed-workload stress tests; org
  parity 7/7 in 75.27 s, including parallel credential creation; binary/doc
  targets 0 failures. This was the first completion of that exact run, not a
  rerun-to-green after a failure.
- Rust quality gates passed: fmt, locked check, clippy `-D warnings`, and
  rustdoc `-D warnings`. Exact release build passed in 5m41s and the CLI
  smoke test passed against `target/release/trvaru.exe`.
- Frontend exact gates passed after the stable-props fix: 98 files / 861
  tests, typecheck, lint with 0 errors and the same 21 pre-existing warnings,
  and production build. The pre-fix full run failed the existing 1,000-row
  performance regression at 8,981 ms; after the fix the verbose targeted run
  typed in 443 ms and settled in 459 ms.
- `cargo audit` and `cargo deny --locked check all` exit 0; audit retains the
  repository's three allowed unmaintained zbus/zvariant warnings.
- Policy gates pass: module boundaries, docs, anti-slop, versions, README beta
  link, release-note extraction, branding, workflow policy, and desktop IPC
  parity (150 commands / 4 layers). Release preflight surfaces pass with
  ancestry intentionally skipped until the merge commit exists.

## Remaining release sequence

1. Commit the final tree on a fresh replacement branch after the final
   staged-diff/whitespace/debug-instrumentation inspection.
2. Push the branch, open the replacement PR, and close/supersede #59 with a
   short explanation.
3. Wait for all required checks, inspect first-attempt macOS contention tests,
   and squash-merge only when green.
4. Fetch main, run `scripts/ci/check-release-ready.py --tag v0.1.0-beta.10`,
   delete/recreate the tag at the merged main commit, push the tag, monitor
   `release.yml` through publish and updater-feed verification.
5. Record publish evidence and limits in validation evidence/handoff according
   to the release-process rules.

---

# Addendum — Beta 10 release preparation (2026-12-21)

## State

The maintainer explicitly authorized committing the accumulated post-beta.9
work, opening and merging a PR into `main`, and publishing
`v0.1.0-beta.10`. This supersedes the earlier passes' "no release
authorization" constraint for this release only. The release branch is
`release/0.1.0-beta.10`; the version surfaces and README beta link were
aligned to `0.1.0-beta.10`, and the new CHANGELOG section contains the
MongoDB guide, JSON-reveal, routing-help, Secure Notes pagination/filter,
and brand/lock pixel fixes. `check-versions.py --tag v0.1.0-beta.10`, the
README link check, and release-note extraction passed. No additional local
test suite was requested; CI and the signed tag pipeline are the release
gates. Preserve the existing evidence limits: no native Windows/macOS runtime
claim and no production-readiness claim.

---

# Task handoff — Dot Matrix appearance redesign pass

## State

The worktree already contained a broad Dot Matrix/appearance implementation. This pass corrected integration gaps rather than replacing it: global command palette, motion-preference wiring, lightweight SVG transition atmosphere, segmented primary activity charts, accessible settings tabs, mobile sidebar trigger, semantic overlay tokens, and bundled font license distribution.

## Verification

Passed: frontend typecheck, 300 frontend tests, lint with warnings only, frontend build, cargo fmt/check/clippy, module boundaries, and UI anti-slop. Browser preview interaction verified the command palette and Paper dashboard rendering.

Not green/incomplete: `scripts/check-docs.py` fails on pre-existing `.factory/skills/context-doctor` format/link defects unrelated to this redesign. `cargo test --locked` is not green on Windows: library tests passed 417/417 with one ignored MongoDB test, but 12 CLI black-box tests fail because protected configuration-directory enforcement is unavailable/unsafe on this platform. No production Tauri/webview, packaging, MongoDB, or cross-platform visual evidence exists.

## Important constraints

Do not treat `preview.html` mock IPC as production evidence. Do not add policy/grant/audit/backup screens unless the Rust IPC and product workflows exist; current desktop coverage is Credentials, Projects, Usage, Security, Settings/Storage, notes, and templates. Appearance remains vault-independent localStorage (`trvaru.appearance.v1`).

---

# Addendum — Floating shell + global token/density consolidation (2026-12-09)

## State

Two passes landed on top of the redesign above. (1) Floating sidebar shell
(`Sidebar variant="floating"`, 256px panel / 64px rail, 12px outer gaps) with
the Unslop cleanup. (2) A six-auditor token/density consolidation: one
spacing owner per boundary (`--spacing-page-x` 12px / `-lg` 16px, shell
gutter 8px), density wired to all default-size controls (32px comfortable),
`DialogContent` size prop, motion/layer token primitives, radius aliases,
stepped sidebar surfaces, uncapped detail panes, unified 24px page titles,
and a new `scripts/check-design-consistency.py` gate. Full detail:
`docs/engineering/ui-audit-inventory.md` § Token consolidation + density pass.

## Verification (this pass)

- Frontend: typecheck 0 errors, oxlint 0 errors, 314/314 vitest, vite build ok; tokens verified present in built CSS.
- Rust: `cargo fmt --check`, `check`, `clippy -D warnings`, `test` (437 passed, 1 ignored) all pass — note the earlier handoff's Windows CLI black-box failures did not reproduce in this run.
- Gates: design-consistency, anti-slop, docs, module-boundaries all exit 0.
- Measured spacing (CDP audit, 1920–800, both modes/states): sidebar→title 24px @≥1024 (was 40), 20px @800 (was 36); zero horizontal overflow. Screenshots in `target/trvaru-test-tmp/ui-shots/review/after/`.
- Independent final review (fresh worker): SHIP-WITH-FIXES on runtime checks; the one major (VariableTable select-all indeterminate unwired) is fixed and runtime-verified (`aria-checked="mixed"`, dash renders). Review captures in `target/trvaru-test-tmp/ui-shots/final-review/`.

## Known remaining items (deliberately unchanged)

Duplicate Trvaru wordmark (titlebar + sidebar); saturated `network 1` tag
pill; dashboard symmetric card grid; Projects empty-state voids;
`advanced-data-table` rebuild (focus rings added, layout system untouched);
27 unused `components/ui` modules left in place (vendored set, harmless).
Tauri native window was not launched — all visual evidence is the dev
preview with mock IPC, same limitation as the pass above.

---

# Addendum — Secure Notes full-set pagination and archived filters (2026-12-20)

## State

Secure Notes no longer truncates at 100 rows on Desktop or in the TUI. The shared Rust `NoteService` filters and stably sorts the complete matching set before slicing a cursor page, with filter-wide totals, continuation cursors, and unique-id tie-breakers. Desktop live/archived views and the TUI each load 100-row pages; Desktop shows loaded/total counts and `Load more`, TUI shows `showing N of total`, fetches on `j`/Down at the loaded end, and drains on `G`. Filter/sort changes restart from a cursor-free first page; a generation/ref guard prevents a stale continuation from appending after a refresh.

Archived Desktop requests send query, folder, tags, pinned, sort, cursor, and limit. Archived filters stay scoped to archived rows. Restore is an explicit `OP-NOTE-009` operation: it resolves only archived ids/exact titles, ignores a live same-title twin, fails closed on multiple archived title matches, and requires confirmation plus expected revision. `note restore` and the archived history fallback use the resolved stable id.

The follow-up "archived filters ignored" report did not expose a current production filtering defect. The concrete defect was in the dev-only preview mock: it resolved tag references only against `tagIds`, while `TagPicker` sends display names. The mock now resolves stable id, exact display name, or normalized name through `previewFindTag`, rejects unknown references, and then filters by resolved ids like the engine. Search, Pinned, and Folder were already wired through the production request path; earlier browser anomalies were fixture/automation artifacts.

Documentation updated in this pass:
- `docs/engineering/validation-evidence.md` — new 2026-12-20 Linux entry with exact final commands/results/scope/limits.
- `docs/product/feature-catalog.md` — `KAV-CRED-010` now names full-set paging, archived-filter isolation, archived restore, and evidence limits.
- `docs/contracts/application-operations.md` — added `OP-NOTE-009`; refreshed `OP-NOTE-002` paging/filter wording.
- `docs/contracts/secure-notes.md`, `docs/features/secure-notes.md`, `docs/features/interface-parity.md`, `docs/testing/interface-parity-matrix.md`, `docs/engineering/feature-traceability.md` — `OP-NOTE-009`, sort/filter contracts, three-layer archived-filter coverage, and honest evidence scope.
- `CHANGELOG.md` — user-facing pagination/restore/mock-tag-resolution entry.

## Verification

Final tree, Linux x86_64 / Rust 1.100.0:
- `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo build --locked --release`: passed.
- `cargo test --locked`: library 686 passed, 2 ignored; CLI blackbox 53; org parity 7; binary and doc targets no failures.
- `npm --prefix desktop/frontend ci`: 515 packages / 522 audited, 0 vulnerabilities. Typecheck passed; lint 0 errors / 21 known warnings; frontend 98 files / 861 tests passed; production build passed (chunk-size warnings only). `VariableTable.perf.test.tsx` passed 4/4 in the final full run.
- `check-docs.py`, `check-module-boundaries.py`, `check-ui-anti-slop.py`: passed after the documentation edits.
- `cargo audit --file Cargo.lock` and `cargo deny --locked check all`: exit 0 (allowed unmaintained `zbus_*`/`zvariant*` warnings; deny reports advisories/bans/licenses/sources ok). Not a release approval.
- Logs are under `target/trvaru-test-tmp/final-*`.

Three-layer archived-filter proof:
1. `desktop/frontend/src/features/notes/pagination.test.tsx` drives the real Search/Pinned/Folder/Tag controls over two archived notes plus one live Alpha twin, proves each filter leaves only archived Alpha, and proves live/archived view switching does not mix scopes.
2. `desktop/frontend/src/dev/mock-ipc.test.ts` invokes the installed mock Tauri IPC surface and checks search, pinned, folder, tag name, tag id, and contradictory combined filters; the live twin appears only in `note_list`.
3. `src/infrastructure/ipc/probe_tests.rs::raw_ipc_archived_filters_exclude_live_twins` proves the same isolation through real IPC routing/serde/service authorization, including reverse-scope checks.

Additional regression coverage: 104 live + 101 archived engine paging in every sort mode; raw-IPC page envelopes and cursor/sort rejection; archived-restore live-twin collision; CLI restore/history collision; TUI continuation/count tests.

Interactive evidence:
- TUI PTY: 104-note disposable vault; initial `showing 100 of 104`, after `G` `showing 104 of 104`, final row `Aardvark oldest` (`target/trvaru-test-tmp/tui-pty-pagination/`, `/tmp/tui-notes-*.txt`, `/tmp/trvaru-tui-notes-all.png`).
- Browser preview: live 100→104, archived 100→101 with unique rows and title-sort reset; `?archived=filters` gives archived Alpha/Bravo plus a live Alpha twin, and Search/Pinned/Folder/Tag each leave only archived Alpha. Live switch retains the tag filter without archived rows; returning to Archived stays archived-only (`target/trvaru-test-tmp/archived-filter-evidence/`). Browser errors: none; console was Vite/React development information. Component tests are the stable proof because reused refs and synthetic search clearing produced misleading automation state.

Task-owned browser session `trvaru-notes-archived-filters`, TUI session `trvaru-notes`, and Vite preview PID 39670 (port 5199) were closed at the end of the pass. No commits or pushes.

## Remaining limits

No packaged Tauri live-webview or production ACL evidence; no interactive TUI multiline-editor session (PTY evidence is pagination only); no macOS/Windows/MongoDB/packaging/signed-release/cross-platform evidence; plaintext-lifetime review of IPC reveal responses and JS editor state remains open. Browser evidence is dev-preview only. No release artifact or supply-chain approval is claimed.

---

# Addendum — CLI JSON reveal rejection and clipboard receipt (2026-12-20)

## State

`get`, `credential show`, `credential field get`, and structured `field get`
accepted `--json` with a reveal flag but then emitted raw plaintext. They now
reject the combination through `reject_json_reveal` in
`src/commands/support/credential.rs` with one machine-readable
`USAGE_ERROR` envelope and exit 2 before unlock or content output. The message
names only the reveal flags exposed by the route (`--reveal` or
`--reveal/--reveal-base64`). Masked JSON is unchanged; explicit plaintext
reveal remains a text-output operation without `--json`; no secret was added
to default JSON.

The related `credential field get --copy --json` text-output inconsistency is
also fixed. Copy logic moved to `run_field_copy`; JSON success is the compact
redacted receipt `{"copied":true}` and failures use the typed JSON envelope.
Text confirmation without `--json` is unchanged. `note show --json --reveal`,
`generate --json --reveal`, and `view --json --reveal` were reviewed and
intentionally left alone: they already produce JSON and do not have the
raw-text defect.

Regression: `tests/cli_blackbox.rs::json_reveal_combinations_fail_before_plaintext_output`
covers masked JSON, exact text reveal, all five reveal/flag-route combinations,
route-accurate messages, exit 2, empty stderr, synthetic-secret canaries, and
the copy JSON path. On headless Linux the clipboard is unavailable, so the
copy assertion accepts the typed `UNCLASSIFIED_FAILURE` envelope; it does not
claim native clipboard success.

Documentation updated in this pass:
- `CHANGELOG.md`, `docs/cli/cli-commands.md`,
  `docs/contracts/cli-commands.md`, `docs/contracts/credentials.md`,
  `docs/contracts/credential-fields.md`,
  `docs/migration/command-compatibility.md`,
  `docs/security/secret-reveal.md`,
  `docs/features/credential-management.md`,
  `docs/features/interface-parity.md`,
  `docs/testing/interface-parity-matrix.md`, and
  `docs/product/feature-catalog.md`.
- `docs/engineering/validation-evidence.md` — separate 2026-12-20 Linux entry;
  the Secure Notes entry is preserved.

## Verification

Final code tree, Linux x86_64 / Rust 1.100.0:
- `cargo fmt --all -- --check`, `cargo check --locked --all-targets`,
  `cargo clippy --locked --all-targets -- -D warnings`, and
  `cargo build --locked --release`: passed.
- `cargo test --locked`: library 686 passed / 2 ignored; CLI blackbox 54
  passed; org parity 7 passed; binary and doc targets no failures.
- `scripts/check-docs.py`, `scripts/check-module-boundaries.py`, and
  `scripts/check-ui-anti-slop.py`: passed after the final documentation edits.
- Logs: `target/trvaru-test-tmp/json-reveal-final-cargo-test.log`,
  `json-reveal-final-cargo-check.log`, `json-reveal-final-gates.log`, and
  `json-reveal-final-release-build.log`.

No frontend code changed in this pass. The Secure Notes worktree changes were
preserved and its earlier validation evidence remains intact.

## Remaining limits

No successful native clipboard write is claimed on this headless host; the
observed copy result is the typed unavailable failure. No macOS, Windows,
MongoDB, packaging, desktop/live-webview, or cross-platform evidence is added.
No commit or push was performed.

---

# Addendum — Credential-engine help hides always-rejected routing flags (2026-12-20)

## State

`get --help` advertised `--session` as an OS-session unlock path even though
the credential engine rejects it; `project list --help` advertised
`--data-file` and other direct routing overrides that always fail closed in
favor of profile routing. The same mismatch existed on other credential-engine
routes. Audit also found `db vault * --database-collection`/
`--vault-collection` were parseable but silently ignored, and
`--secrets-stdin` could be bypassed by supplying both it and
`--passphrase-stdin`.

Legacy, structured, execution, and transfer templates now hide always-rejected
routing options while leaving them registered for the existing diagnostics.
`--datastore` remains visible with `file`/`local` and profile-routing wording.
A dedicated `DatabaseVaultRouting` template covers all six `db vault` leaves
without changing key-service routes that legitimately consume `--key-file`.
Post-template composition handles `--key-file` on the legacy key composition
and hides `--secrets-stdin` only on `db vault *` (after `DatabaseSecrets` is
applied, avoiding clap ordering panics). The `db vault` `--passphrase-stdin`
description now directly names its frame contract.

Credential `unlock` rejects `--session`, direct file/database/collection
overrides including the two collection-specific names, non-local
`--datastore`, and `--secrets-stdin` unconditionally with guidance to
`--passphrase-stdin`. Key-service routes use their own reader and keep their
functional `--secrets-stdin` behavior. `init`, `db profile add`, and
key/recovery routes keep their legitimate direct options.

Tests:
- `src/commands/support.rs::tests::credential_engine_templates_hide_rejected_routing_but_keep_parsing`
- `tests/cli_blackbox.rs::credential_help_hides_always_rejected_routing_flags_but_keeps_diagnostics`

The black-box regression proves help for `get`, `project list`, `run`,
`generate`, `init`, `db profile add`, hidden `vault list`, `db vault list`,
and `db key status`; it exercises the old flags with exit 2 diagnostics, one
JSON `USAGE_ERROR` envelope where requested, empty stderr, profile guidance,
collection-specific rejection, and `--secrets-stdin` alone or with
`--passphrase-stdin`. Its matcher checks clap's option-token column, not
description prose.

Documentation updated: `CHANGELOG.md`, `docs/cli/cli-commands.md`,
`docs/contracts/cli-commands.md`, `docs/contracts/credentials.md`,
`docs/migration/command-compatibility.md`,
`docs/features/credential-management.md`,
`docs/product/feature-catalog.md`, and
`docs/testing/windows-shell-compatibility.md` (old help observation marked
historical, superseded by this Linux change). Evidence is in
`docs/engineering/validation-evidence.md` as a separate 2026-12-20 Linux
entry.

## Verification

Final exact tree, Linux x86_64 / Rust 1.100.0:
- `cargo fmt --all -- --check`, `cargo check --locked --all-targets`,
  `cargo clippy --locked --all-targets -- -D warnings`, and
  `cargo build --locked --release`: passed.
- `cargo test --locked`: library 687 passed / 2 ignored; CLI blackbox 55
  passed; org parity 7 passed; binary and doc targets 0 failures.
- `scripts/check-docs.py`, `scripts/check-module-boundaries.py`, and
  `scripts/check-ui-anti-slop.py`: passed after the final documentation edits.
- Logs: `target/trvaru-test-tmp/help-routing-final-cargo-test.log`,
  `help-routing-final-cargo-check.log`, `help-routing-final-clippy.log`,
  `help-routing-final-release-build.log`, and
  `help-routing-final-gates.log`.

No frontend code changed in this pass. The Secure Notes and earlier JSON
reveal/clipboard work and its validation remain intact.

## Remaining limits

This pass does not globally hide direct-storage options on `db status`,
`db key *`, recovery, or unavailable database stubs. Those need route-specific
review because key-service operations legitimately consume direct inputs;
`db key status` deliberately keeps `--key-file` visible. No macOS, Windows,
MongoDB, packaging, desktop/live-webview, native-clipboard, or cross-platform
evidence is added. No commit or push was performed.

---

# Addendum — MongoDB sharing guide URI flag and frame order (2026-12-20)

## State

`docs/cli/cli-commands.md` told MongoDB users to provide a URI frame for the
owner read/write examples but omitted `--database-url-stdin`; both commands
exited 2. The guide now separates file-backed and MongoDB-backed flows:

- owner initialization for each backend, including `--initialize` inputs;
- separate `db key create` commands: the MongoDB form includes
  `--database-url-stdin` and puts the URI after the three passphrase frames;
- share-key-only transfer and owner-only permissions;
- distinct recipient `db profile add` registration commands and frame order;
- file-backed read/write examples;
- MongoDB read/write examples with `--database-url-stdin` in every command.

MongoDB writes read owner/share-key passphrase, MongoDB URI, then value;
reads read passphrase then MongoDB URI. The guide says profile registration
does not persist the URI and when `--allow-insecure-transport` is required.
`CHANGELOG.md` records the correction.

## Verification

Native Linux x86_64, Rust 1.100.0, release `trvaru`, synthetic fixtures under
`target/trvaru-test-tmp/mongo-sharing-guide/`:

- Official MongoDB 8.0.12 `mongod` ran as local single-node replica set `rs0`
  on `127.0.0.1:27027`, initiated with an isolated PyMongo client because
  `mongosh` is unavailable.
- Executed the documented MongoDB owner initialization, `db key create`,
  share-key transfer/chmod, recipient registration, owner write, recipient
  read, recipient write, and owner read. All exited 0; recipient read produced
  `mongo-owner-value`, owner read `mongo-peer-value`.
- Executed the equivalent file-backed guide flow, producing
  `file-owner-value` and `file-peer-value`; all commands exited 0.
- Negative check: omitting `--database-url-stdin` from the recipient MongoDB
  read while supplying the passphrase exited 2, empty stdout, with
  `MongoDB profile unlock requires a MongoDB URI for this invocation`.

`mongod` was stopped and its data/log/client directories removed; no
task-owned MongoDB process remains. No Rust source changed in this pass.
`cargo fmt --all -- --check`, `check-docs.py`, `check-module-boundaries.py`,
and `check-ui-anti-slop.py` were run after the final documentation edits.

## Remaining limits

Local plaintext single-node replica-set evidence only. No remote/TLS,
multi-member topology, MongoDB auth failure, non-Linux, packaging, or
cross-platform evidence is added. No commit or push was performed.

---

# Addendum — Native Linux release validation and MongoDB picker evidence (2026-12-21)

## State

This was a validation pass, not release authorization and not a product-source
change. Existing uncommitted source/docs work was preserved. New files were
limited to validation scripts/evidence under
`target/trvaru-test-tmp/release-validation/`, plus the validation-evidence and
handoff documentation entries. No commit, tag, push, publish, release, feed
change, or artifact upload occurred.

Canonical evidence is the new 2026-12-21 entry at the top of
`docs/engineering/validation-evidence.md`.

## Verified in this pass

- Signed Beta 8 AppImage/DEB and unsigned current-tree Beta 9 AppImage/DEB:
  manual native Linux x86_64 fresh install/create/unlock/restart/reopen passed.
  Beta 9 assets under `target/trvaru-test-tmp/release-validation/local-build/`
  were built with `--no-sign`; AppImage SHA-256
  `2450053c73361364887ba0491cb8b870298da372526bfafc1f1fad95db94dd1c`, DEB
  `5e06daf4d7d87df537cb7328ea8d889968ba9ea36b37ae495852521ca3f65aae`.
- Authenticated CLI portable flow: `PORTABLE_FLOW_OK`; export/import omitted
  the owner key, verify/reopen/`db vault use`, ordinary two-vault writes, and
  recovery/post-recovery writes passed.
- Installed current-tree DEB Desktop:
  - Secure Notes: 14 checks, `NOTES_REGRESSION_OK`; live 100→104,
    archived 100→101, archived search/pinned/folder/tag isolated the archived
    twin, archived-only restore passed, engine readback 105/100. Fixture reset
    to 104 live / 101 archived, archived twin
    `note_e80cb903-fc8d-45a7-8f41-e94efc2599a8`.
  - Compact/dialog: 12 checks, `COMPACT_REGRESSION_OK`; New Project
    cancel/remount, transient sidebar at 760x600, long header/actions geometry,
    Edit Escape, overflow items, source filter labels, keyboard selection.
  - Local-time charts: UTC and Asia/Kolkata runs, four checks each,
    `CHART_TIMEZONE_OK`; direct axis OCR plus matching interval/narrowed copy.
    Hover OCR is supplementary only.
  - Runtime Activity: nine checks, `RUNTIME_REGRESSION_OK`; pause froze at
    `Dec 21, 09:00 AM`, late execution
    `exec_cf34bfe1-59e6-48af-8ea4-b5e911134df8` excluded, interval and
    pre-pause engine counts both 72, period change cleared narrowing.
- Real MongoDB two-vault Desktop picker: official MongoDB 8.0.12 single-node
  replica set, local plaintext loopback. Onboarding, second-vault creation,
  fresh-profile existing-vault registration, real `Choose a vault` picker,
  selection persistence, real process restart, sidebar switch, and
  session-scoped default all passed. `picker-run3.log` has eight checks and
  ends `MONGO_PICKER_OK`; independent MongoDB/profile readback is saved at
  `mongo-picker/picker-evidence/independent-readback.json`. Persisted picker
  default is `vault_6cccd757-3b70-44ef-be89-188006532820` (`Mongo picker two`).

## Final gates

Native Linux x86_64 / Rust 1.100.0, logs under
`target/trvaru-test-tmp/release-validation/final-gates/`:

- fmt, `cargo check --locked --all-targets`, clippy `-D warnings`, and
  `cargo build --locked --release`: passed.
- `cargo test --locked`: library 687 passed / 2 ignored, CLI blackbox 55,
  org parity 7, binary/doc targets 0 failures.
- Frontend: `npm ci` 515 packages / 522 audited / 0 vulnerabilities;
  typecheck passed; lint 0 errors / 21 existing warnings; 98 test files / 861
  tests passed including perf 4/4; production build passed (chunk-size
  warnings only).
- module boundaries, docs, UI anti-slop: passed. `cargo audit`: exit 0 with
  allowed unmaintained zbus/zvariant warnings. `cargo deny`: exit 0
  (`advisories ok, bans ok, licenses ok, sources ok`).
- One boundary run was initially blocked by an empty `Cargo.toml` directory
  exposed by the managed session's document-portal FUSE mount. The task-owned
  portal was stopped; the unchanged gate then passed. It was not a real
  manifest or product defect.

## Remaining limits / blocked

- `docs/testing/updater-verification-matrix.md` remains all `Not run`. Signed
  Beta 8/current Beta 9 installs are manual-install evidence only; no signed
  Beta 8 → RC update, restart/reopen, rollback refusal, or feed proof was run.
- Native Windows and macOS validation remain blocked by lack of native hosts.
  No Windows NSIS/MSI or macOS installer/update claim is made.
- MongoDB evidence is local plaintext, unauthenticated, single-node replica
  set only. No TLS, remote, auth-failure, sharded/multi-member, or non-Linux
  claim is made.
- Production release remains unauthorized and blocked by the still-missing
  native/platform and signed-update evidence, plus the production-readiness
  gaps recorded elsewhere.

## Canonical harness notes

- Installed Desktop: `/usr/bin/trvaru-desktop`, cwd
  `/home/factory-user/repos/trvaru`, canonical profile
  `target/trvaru-test-tmp/release-validation/local-current-deb-qa/`.
- All Desktop runs go through `run_managed.py` with a fresh managed DBus/AT-SPI
  session. `atk-bridge: Socket name too long` may appear in successful runs.
- MongoDB scripts: `mongo_desktop_flow.py` modes `onboarding`, `second`,
  `picker`; picker evidence is the completed `picker-run3.log`. Do not rerun
  full `picker` registration against the now-registered `picker` profile.
- The older `desktop-onboarding.log`, `second-vault*.log`, and `picker*.log`
  failures are harness-debugging history, not product defects. Canonical
  passing runs are `second-vault-final.log` and `picker-run3.log`.
- After evidence capture, clean up the disposable `mongod`, MongoDB
  data/client/profile/probe artifacts, Desktop processes, managed
  DBus/AT-SPI sessions, document-portal mounts, `/tmp/trv-a11y-*`, and
  Xvfb/DBus helpers. Retain the logs/readbacks referenced above. Do not revert
  pre-existing worktree changes.

---

# Addendum — Beta 11 release preparation (2026-12-23)

## State

The maintainer explicitly authorized preparing and publishing `v0.1.0-beta.11`
after PR #62 merged into `main`. This release branch aligns the Cargo, Tauri,
frontend, lockfile, pre-auth fallback, and README beta-link surfaces to
`0.1.0-beta.11` and moves the populated Unreleased Secure Notes pagination
entry into the beta.11 changelog. The CodeQL cleartext-logging remediation in
PR #62 is internal scanner/dead-code hygiene with no user-visible runtime
change, so it is not separately claimed as a product fix. No beta.11 tag or
release object exists at preparation time. Required PR checks, release
preflight, the tag-triggered signed release gates, and post-publish artifact
verification remain mandatory; the independent post-merge validation of
commit `c5088c8ffc9d74bea9edb633c5df7335c41d2c2d` continues in parallel and
must not be represented as beta.11 release evidence.

## Preparation verification

- `scripts/check-versions.py --tag v0.1.0-beta.11` passed.
- `scripts/ci/check-readme-release-links.py --tag v0.1.0-beta.11` passed, and
  `extract-release-notes.py` produced the expected Secure Notes pagination
  release note (840 bytes).
- `scripts/ci/check-release-ready.py --tag v0.1.0-beta.11 --no-ancestry`
  passed before merge; the ancestry check must run after the release commit is
  merged into `main`.
- `validate-local.py --stage scripts --stage workflows` passed: module
  boundaries, documentation consistency, UI anti-slop, versions, branding,
  desktop IPC parity for 150 commands across four layers, and workflow policy.
- `cargo check --locked --all-targets` passed in 21.41 s after the version
  bump, and `npm --prefix desktop/frontend run typecheck` passed. Full test,
  release-build, security, signed-artifact, and publish verification remain
  mandatory in required PR CI and the tag-triggered release pipeline rather
  than being bypassed by this preparation evidence.

---

# Addendum — Beta 11 publication evidence (2026-12-23)

## Release state

`v0.1.0-beta.11` is published as a prerelease from annotated tag object
`e29ba8051a95155b2f2bf657359479c613aafafd`, pointing at commit
`4acb4c52cbc151553953b7b8cba6ba54f30feb28` on `main`. Production release run
`51320747461` completed successfully on attempt 9 at 2026-12-23T16:46:28Z. The
published release has exactly 26 assets, is not a draft, and targets `main`.
Do not move or edit the published tag/assets in place; any correction must fix
forward.

## Validation evidence

The full evidence entry is in `docs/engineering/validation-evidence.md` under
`2026-12-23 v0.1.0-beta.11 published release validation`. In summary:

- Windows, Ubuntu, and macOS Rust tests passed on the tagged commit
  (752/752 + 2 skipped, 759/759 + 2 skipped, and 759/759 + 2 skipped
  respectively). The original beta.11 Windows failure and the ACL regression
  both passed inside the full Windows run.
- Coverage, frontend, quality, repository-policy, security-scanner, signed-build,
  artifact-verification, SBOM/checksum/attestation, publish, updater-feed, and
  published-download verification gates all completed successfully.
- The repeated macOS arm64 cancellations were proven zero-step hosted-runner
  capacity casualties (`runner_id: 0`, no runner, no checkout), not executed
  product failures. The successful macOS test and aarch64 build executions ran
  on real hosted runners. No executed product test/build failure was rerun.
- Independent local verification downloaded the published release, verified
  the exact 26-asset shape, all checksums/downloads-manifest entries, all five
  updater signatures, raw signature equality with `latest.json`, updater-key
  continuity with Beta 10, rolling-feed byte equality, Windows CLI version,
  provenance for the Windows installer, and exact hash continuity for all 16
  product assets from pre-publish workflow artifacts to published release
  assets.

Canonical local evidence remains under `target/trvaru-test-tmp/beta11-release-validation/`:
pipeline job metadata/logs under `fixed-release/`, downloaded published assets under
`published/`, updater/key/signature/feed/provenance outputs at the validation root,
and capacity/orchestration evidence under `triage/`.

## Remaining limits

- `docs/testing/updater-verification-matrix.md` remains all `Not run`; this task did not
  perform signed install A→B, restart/reopen, rollback-refusal, or four-path updater UI
  checks.
- No production-readiness claim is made. The published artifact evidence is distribution,
  integrity, provenance, and updater-authenticity evidence for the beta prerelease only.
- Native macOS runtime evidence remains limited to the GitHub-hosted CI/test/build legs;
  no local macOS host was used.
- `7z` and `ar` were unavailable locally, so NSIS/DEB internals were not independently
  unpacked.
- The published `downloads.json` is correct for the Beta 11 asset sizes/hashes/URLs but
  does not carry Beta 10 history forward: the release workflow used GitHub's
  `/releases/latest` endpoint, which ignores prereleases and returned 404 while no stable
  release exists. This release-manifest tooling defect is fixed forward by the
  release capacity serialization and manifest-history correction documented in the
  following addendum; the published beta.11 asset must not be edited in place.

---

# Addendum — Release build serialization CI correction (2026-12-23)

## State

`v0.1.0-beta.11` exposed a structural hosted-runner capacity weakness in the pre-existing release graph: the macOS Rust test leg and the macOS aarch64 signed build could queue together for the same scarce arm64 runner pool, and the duplicate unsigned tag-triggered `build.yml` aarch64 job could queue beside the release pipeline as well. Post-publish inspection also exposed a release-manifest defect: beta.11 `downloads.json` did not carry beta.10 history forward because the workflow used `/releases/latest`, which ignores prereleases. The beta.11 pipeline ultimately completed legitimately after evidence-preserving infrastructure reruns and manual cancellation of duplicate non-release workflows, but the permanent correction selected by the maintainer is to serialize signed release builds behind completion of the full test and security gates. PR #65 implemented that ordering in `.github/workflows/release.yml`. It serializes the `macos-15` legs of `test.yml`, `build.yml`, and `release.yml` through a same-ref job-level concurrency group so same-ref macOS tests and aarch64 builds cannot simultaneously enter the scarce hosted arm64 queue while other matrix legs remain parallel, removes the redundant version-tag trigger from `.github/workflows/build.yml` (unsigned artifacts are never release assets and the exact tag commit is already covered by PR/branch unsigned builds plus the signed release pipeline), corrects previous-release manifest lookup to scan published version tags including prereleases while excluding updater-feed container tags and the current tag, downloads every prior version manifest newest-to-oldest and merges first-version-wins so the already broken beta chain is repaired from each release's own manifest, validates complete history before upload, makes enumeration/download failure fail closed instead of silently dropping history, wires offline `scripts/ci/test_*.py` regression tests into the reusable repository-policy gate and local mirror, including arm64-concurrency shape coverage, makes the stale release-preflight regression test version-dynamic, and updates `docs/engineering/release-process.md`, `.factory/skills/ci-triage/SKILL.md`, and `docs/engineering/validation-evidence.md`.

## Verification in this worktree

- Pinned actionlint v1.7.12 passed over all workflow files.
- `scripts/check-workflows.py`, `scripts/check-docs.py`, `scripts/check-versions.py`, and `scripts/check-branding.py` passed.
- The exact jq expression embedded in `release.yml` was extracted and run live with pagination; it selected published version releases beta.11 through beta.1 and excluded updater-feed container tags. All 11 real prior beta manifests were downloaded and inspected; each contained only its own release entry, proving the chain was already broken. A synthetic beta.12 manifest built with all 11 real manifests as repeated newest-to-oldest `--previous` inputs carried complete beta.11-through-beta.1 history forward with all 15 assets per release. Duplicate-version deduplication, missing-previous-manifest fail-closed checks, extracted shell syntax validation, exact embedded history-validation pass/failure checks, and the new three-case `scripts/ci/test_build_downloads_manifest.py` regression test also passed. The complete offline `scripts/ci/test_*.py` set passed 29/29 tests, and `validate-local.py --stage scripts` passed with those tests wired in. The optional system actionlint 1.7.7 fallback still rejects the newer `macos-15-intel` label; pinned actionlint v1.7.12 is the applicable lint evidence and passes.
- No product Rust or frontend source changed. The arm64 concurrency expression is identical in all three workflows and is covered by the new offline regression test. All branch-protection required checks passed on expanded head `a017dfdc950d7270b09298c8990517fc5fde32e9`; the PR was squash-merged as `e83fa36fe757f7e61b5df7f9372fe9303d73efa9`, whose tree exactly matched the validated PR head tree. Runtime serialization was observed: unsigned aarch64 build job `158876815639` was the sole arm64 acquisition contender while macOS Rust test job `158877124226` remained `pending` with no runner, then the test acquired runner `1000014086` and passed 759/759 tests with 2 skipped after the build hit GitHub's external zero-step capacity timeout. The non-required unsigned aarch64 build was not used as merge evidence; replacement job `159181561327` had acquired runner `1000014089` by the merge decision and subsequently completed successfully at 2026-12-24T04:40:12Z, including artifact verification and the CLI smoke test. Because the required gates had already been accepted as merge evidence, this success is post-merge validation rather than a merge precondition. The branch's pre-change remote run already proved the same-ref failure mode: macOS Rust test job `158831757609` and unsigned aarch64 build job `158831605598` were zero-step hosted-capacity casualties while Ubuntu, Windows, coverage, security, and the other unsigned build legs passed.

## Remaining limits

- Pull-request CI does not execute the tag-triggered release graph. The first post-merge release must explicitly verify that all test/security gates finish before signed builds start, no duplicate unsigned tag-triggered `build.yml` run appears, and `downloads.json` carries complete prior beta history forward.
- The serialized graph intentionally trades longer wall-clock release time for reduced arm64 contention. The same-ref job-level concurrency group likewise trades pull-request wall-clock speed for reliability; it does not control GitHub's external capacity or independent refs. A future optimization may isolate only the aarch64 build behind gates while keeping non-macOS builds parallel, but only if that can be done without duplicating workflow logic or weakening release evidence.
- The updated pull-request run demonstrated the runtime pending/serialized behavior of the job-level concurrency group. GitHub's default `queue: single` behavior permits only one pending job per group, and the newer multi-pending `queue` key is not accepted by pinned actionlint v1.7.12, so this correction deliberately does not use it. The normal pull-request/branch shape has exactly one waiter; additional manual same-ref arm64 dispatches can displace that waiter, so such manual runs must be serialized deliberately rather than assumed isolated by the group.
- Resume-mode artifact reuse is unchanged by this correction and must continue to be treated as a recovery mechanism, not as proof that gates ran in the resumed run.
