---
name: ci-triage
description: Diagnose and fix failing GitHub Actions checks in this repository. Maps every required check to its local gate, separates code failures from runner-capacity flakes, and states the release-tag rules so a release publishes on the first attempt.
---

# CI Triage skill

## Purpose

Get a pull request, main, or release tag back to green with the fewest possible
revisions by classifying a failure before changing anything.

Trvaru CI is intentionally heavy (three OS test matrices, coverage, fuzzing,
CodeQL, signed desktop builds). Most "CI failed" cycles come from one of four
causes, and each has a different response:

1. A real code failure - reproduce locally with the narrowest gate, fix, push.
2. A stale release prerequisite - README link, CHANGELOG section, or version
   mismatch - fix on main through a PR before tagging.
3. Runner capacity - macOS arm64 jobs are often never acquired - rerun. This
   is the only rerun-first class.
4. A contention-family failure (a concurrency stress test failing with a
   child `DATASTORE_FAILURE`, `REVISION_CONFLICT`, or an authentication
   failure from a peer write) - treat repeated same-signature failures on
   the same commit as a code defect until proven otherwise. The beta.9
   release shipped only after reruns while two different macOS stress
   tests failed with the same child signature; that was wrong. Root causes
   were a `Busy` publication misclassified as `Operation` in the file
   store, ~35 single-attempt `mutate` call sites that never entered the
   contention loop, and POSIX read-time validation treating the zero-link
   opened object left by a peer's atomic replacement as hard-link exposure.
   Fix classification/retry coverage through a PR; never rerun a release to
   green over this class.

## Activation conditions

Use whenever a check fails on a pull request, main, a version tag, or the
release workflow, or before pushing a change whose gates are expensive.

## Required inputs

Failing run or job URL/ID, the PR or tag it belongs to, the exact failing step,
and its log.

## Required documentation

1. `AGENTS.md`
2. `rules/00-source-of-truth.md` and the numbered rule relevant to the change
3. `.github/workflows/ci.yml`, `test.yml`, `security.yml`, `fuzz.yml`,
   `build.yml`, `release.yml`
4. `docs/engineering/validation-evidence.md`

## Branch and merge rules

- `main` is protected: changes land only through a pull request. A direct
  `git push origin main` is rejected with `GH006: Protected branch update
  failed`.
- Required checks are the jobs below. A red check blocks merge.
- Never rewrite published history. The one accepted exception is moving a
  version tag that has not produced a release yet (no GitHub release exists
  for it).

## Runbook: a macOS job never got a runner

GitHub-hosted standard runners cost nothing for this public repository. Do not
propose paid or larger runners, and do not add a self-hosted runner to a public
repository.

Where macOS runs:

| Trigger | Rust tests | Desktop builds |
| --- | --- | --- |
| Pull request | `macos-15-intel` | Intel only |
| Push to `main` | `macos-15` (arm64) | arm64 and Intel |
| Release tag | `macos-15` (arm64) | arm64 and Intel |

1. Confirm it is capacity, not code. All must hold: conclusion `cancelled`, no
   steps, empty `runner_name`, and the annotation `was not acquired by Runner`.

   ```sh
   gh run view <run-id> --json jobs --jq '.jobs[] | "\(.conclusion) \(.databaseId) \(.name)"'
   gh api repos/d4rkNinja/trvaru/check-runs/<job-id>/annotations --jq '.[].message'
   ```

   Or get the automation's verdict without changing anything:

   ```sh
   GITHUB_REPOSITORY=d4rkNinja/trvaru python -B scripts/ci/rerun_unacquired.py --run-id <run-id>
   ```

2. `CI` and `Build desktop app`: wait. `rerun-unacquired.yml` re-runs up to
   attempt 5. Do not stack manual re-runs on top of it.
3. After attempt 5, or for `Production release`: `gh run rerun <run-id> --failed`
   once the run is terminal. Release re-runs need maintainer authorization.
4. The `frontend-dist` artifact is kept for one day. On an older run, `--failed`
   fails with `Artifact not found`; use `gh run rerun <run-id>` (all jobs).
5. Any job that ran and failed is not this runbook. Classify it as code,
   prerequisite, or contention.

Before tagging a release, the `main` tip must have green `CI` and
`Build desktop app` runs. Pull requests never test arm64, so this is the first
arm64 evidence for a change. To check arm64 before merging, dispatch
`debug.yml` with `macos-15`.

## The complete gate inventory

### CI entry point (`ci.yml`, runs on PRs and pushes to main)

Reusable workflows: Test gate, Security gate, Fuzz (short).

### Test gate (`test.yml`)

| Check | What it runs | Local equivalent |
| --- | --- | --- |
| Frontend dist (shared) | `npm ci` + `npm run build`, SHA-256 manifest | `npm --prefix desktop/frontend ci; npm --prefix desktop/frontend run build` |
| Rust quality | fmt, check, clippy `-D warnings`, `cargo doc -D warnings` | `cargo fmt --all -- --check; cargo check --locked --all-targets; cargo clippy --locked --all-targets -- -D warnings; cargo doc --locked --no-deps --all-features` |
| Headless CLI (no GTK/WebKit) | release build `--no-default-features` + `scripts/ci/headless-cli-smoke.sh` | `cargo build --locked --release --bin trvaru --no-default-features` |
| Rust tests (ubuntu-24.04, macos-15-intel on PRs or macos-15 on main, windows-2025) | `cargo nextest run --locked --all-targets --no-fail-fast`, then `cargo test --locked --doc` | same (build the frontend dist first: tauri-codegen needs `desktop/frontend/dist`) |
| Frontend | `npm ci`, typecheck, lint, test, build (Node 22) | `npm --prefix desktop/frontend run typecheck; ... run lint; ... run test; ... run build` |
| Repository policy checks | `check-module-boundaries.py`, `check-docs.py`, `check-ui-anti-slop.py`, `check-versions.py`, `check-branding.py`, `check-workflows.py`, `check-desktop-ipc-parity.py`, `scripts/ci/test_*.py` | the same `python -B scripts/...` commands |
| Coverage gate | `cargo llvm-cov --locked --all-targets --lcov`, then `scripts/check-coverage.py` (overall 60%, critical 80%, desktop IPC 40%) | same with `cargo llvm-cov` installed |

Rust tests are the long pole (about 18 to 32 minutes per OS). `nextest` is
installed with `continue-on-error`, so a Windows install-action flake falls back
to `cargo test` instead of failing the job. Both paths use `--no-fail-fast` so
one failing case cannot hide the remaining test evidence, and documentation
tests still run unless the job itself is cancelled; any failed step keeps the
job red.

### Security gate (`security.yml`)

| Check | What it runs | Local equivalent |
| --- | --- | --- |
| Cargo audit | `cargo audit --file Cargo.lock` | `cargo audit --file Cargo.lock` |
| Cargo deny | `cargo deny --locked check all` | same (policy in `deny.toml`) |
| OSV scanner | OSV-Scanner over `Cargo.lock` and `desktop/frontend/package-lock.json`, ignores in `.github/osv-scanner.toml` | run the pinned container if Docker is available |
| Gitleaks | full-history secret scan; reviewed false positives go in `.gitleaksignore` | `gitleaks` if installed |
| Dependency review | PR-only, fails on moderate or higher | n/a locally |
| CodeQL | Rust and JavaScript/TypeScript analysis | n/a locally |
| Actionlint and workflow policy | `actionlint .github/workflows/*.yml` + `scripts/check-workflows.py` | `python -B scripts/check-workflows.py` |

Every scanner step fails closed; there is no `continue-on-error` on scanner
steps.

Rust CodeQL does not currently honor inline `// codeql[...]` suppression
comments (upstream `github/codeql` issue #21637 / PR #21638). Do not add those
comments as a remediation mechanism. For heuristic false positives, first fix
inaccurate internal identifiers or dataflow shape without changing security
behavior; for intentional known-answer test inputs, dismiss the exact alert as
`used in tests` with a precise rationale. Never disable a query, broad-path
exclude source, or obfuscate literals merely to silence the scanner.

### Fuzz short (`fuzz.yml`)

Builds the `fuzz/` targets on nightly and replays the committed corpus.

### Build desktop app (`build.yml`)

Unsigned Tauri installers for windows-x86_64, macos-aarch64, macos-x86_64,
linux-x86_64 plus the standalone CLI archive, then `scripts/ci/verify-artifacts.py`
and `scripts/smoke-cli.py`. macOS aarch64 uses the arm64 `macos-15` pool;
macOS x86_64 uses the standard Intel `macos-15-intel` pool so it does not
consume scarce arm64 capacity merely to cross-compile. Runs on PRs (without
the aarch64 leg), main pushes (docs-only pushes are skipped), and manual
dispatch. Version tags do
not trigger this unsigned duplicate matrix: the tag-triggered production
release reruns the complete gates and signed platform builds, so the duplicate
aarch64 job would only compete with the release for scarce hosted arm64
capacity.

### Scarce macOS arm64 serialization

The `macos-15` matrix legs in `test.yml`, `build.yml`, and `release.yml` share
a same-ref job-level concurrency group named `trvaru-macos-arm64-<ref>`.
Ubuntu, Windows, and `macos-15-intel` matrix legs use run-unique groups and
remain parallel. This means the macOS Rust test and unsigned/signed aarch64
build for one ref cannot enter the scarce hosted arm64 runner pool at the same
time. `cancel-in-progress` is false at that job level; a later workflow does
not kill a running arm64 job merely by reaching the group. Superseded PR runs
are still cancelled by the top-level workflow concurrency policy.

A job waiting for this concurrency group is waiting by design, not yet a
runner-capacity casualty. Classify capacity only after it leaves that ordering
state and use the zero-step evidence rule below. GitHub's external arm64
capacity shortage can still delay or cancel the serialized job, and jobs from
independent refs can still coexist; the workflow rule removes same-ref
self-contention without removing any test, build, or security gate.

GitHub's default `queue: single` behavior permits only one pending job per
group, and the newer multi-pending `queue` key is not accepted by pinned
actionlint v1.7.12, so this correction deliberately does not use it. The
normal pull-request/branch shape has exactly one waiting arm64 job.
Additional manual same-ref arm64 dispatches can displace that waiter, so
serialize such manual runs deliberately rather than assuming the group
isolates them.

### Production release (`release.yml`)

Only a pushed `v*.*.*` tag (or a manual dispatch) starts it; merging a PR never
does. The comment at the top of the file is authoritative: validate -> complete
gates (test + security) -> signed builds -> verify -> SBOM, checksums,
attestation -> draft release -> publish -> verify downloads. Signed builds wait
for the gates so the macOS Rust test leg and the aarch64 build never compete
for the same scarce hosted arm64 runner pool. Downloads-manifest history lookup
uses the unfiltered releases API with a version-tag filter because
`/releases/latest` ignores prereleases and would lose beta history. Every
prior version release's manifest is downloaded newest-to-oldest and merged
with first-version-wins deduplication so a broken generation is repaired
from that release's own manifest; enumeration, download, or missing-history
validation failure fails closed.

## Release prerequisites (checked by the validate job)

Before any signed build starts, all of these must already be true on the tagged
commit:

1. Tag matches `^v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$` and the version equals
   `Cargo.toml`'s `version`.
2. `desktop/tauri.conf.json` has `productName: Trvaru`,
   `identifier: app.trvaru.desktop`, and both updater endpoints
   (`updater-beta` and `updater-stable` `latest.json`).
3. `CHANGELOG.md` contains a `## [<version>]` section.
4. The tagged commit is an **ancestor of `origin/main`**
   (`git merge-base --is-ancestor HEAD origin/main`). A tag on an unmerged
   branch commit fails here even if everything else is right.
5. `README.md` contains exactly one
   `Latest beta: <https://github.com/d4rkNinja/trvaru/releases/tag/vX.Y.Z-beta.N>`
   link and, for a prerelease tag, it must name that exact tag. The
   `/releases/latest` route is rejected because GitHub ignores prereleases.
6. `scripts/check-versions.py` passes: `Cargo.toml`, `Cargo.lock`,
   `desktop/tauri.conf.json`, `desktop/frontend/package.json` and its lockfile,
   and `CHANGELOG.md` all agree.

The correct release order is therefore: land every change (including the
README link bump) on main through a PR, then tag the main tip and push it.

## Known infrastructure flakes (not code)

- macOS arm64: `The job was not acquired by Runner of type hosted even after
  multiple attempts` (with a capacity-constraints notice). The job is
  cancelled after a queue timeout. Follow the runbook above; it is not a code
  failure. If the x86_64 build is involved,
  verify it is on `macos-15-intel` rather than competing for the arm64 pool.
  When recovering a release created before serialized release ordering, do not
  requeue two long arm64 casualties together: once the run is terminal, requeue
  one proven zero-step job, preserve the other's successful or cancelled state,
  and requeue the next only after the first reaches a terminal state. This is
  not a gate bypass; it is runner-pool serialization.
- Node.js 20 deprecation annotations and CodeQL database-cleanup notices are
  noise.
- Contention-family failures are **code until proven otherwise**, not load
  flakes. Evidence (beta.9, 2026-12-20): the macOS Rust test job failed
  attempts 1 and 2 of the same commit - attempt 1 in
  `concurrent_readers_and_writers_never_report_authentication_failure`
  (child `DATASTORE_FAILURE`, exit 15), attempt 2 in
  `parallel_credential_creates_with_distinct_names_all_persist_exactly_once`
  (child `DATASTORE_FAILURE`, exit 15) - then passed attempt 3. Two
  different tests, one signature, one commit: systematic, not load. The
  proven root causes were (a) `write_container` mapping a transient `Busy`
  publication to `StoreError::Operation`, escaping every retry loop, (b)
  most user-facing mutations running single-attempt outside the transient
  `VaultContention` loop, and (c) POSIX read-time validation
  requiring exactly one link for an already-opened file even though a peer's
  atomic replacement can unlink that object between open and `fstat`; zero
  links are an already-published snapshot with no directory alias, not
  hard-link exposure. All are fixed in the beta.10 contention series (see
  TODO section 1). Response: reproduce
  locally with a stress loop, fix the classification or retry coverage,
  land via PR. Do not rerun-to-green a release over this class. A single
  isolated `REVISION_CONFLICT` (exit 19) after the full 180-second budget
  with no other failures may be recorded as load evidence and rerun once;
  a second same-family failure on the same commit stops the release.

## Step-by-step workflow

1. Identify the failing check by name and open its job log:
   `gh pr checks <pr-number>`, `gh run view <run-id>`,
   `gh run view <run-id> --log-failed`.
   When a run is still in progress, `gh run view --log` refuses; download the
   completed job's log through the API instead:
   `gh api repos/d4rkNinja/trvaru/actions/jobs/<job-id>/logs`.
2. Classify the failure using the four causes at the top. Read the actual
   error line before acting.
3. For a code failure, reproduce with the narrowest local gate from the table
   above, fix, and rerun that gate. Do not push a guess.
4. For a stale prerequisite, fix it on main through a PR (main is protected),
   then move the tag if it was already pushed and no release exists.
5. For runner capacity, `rerun-unacquired.yml` re-runs `CI` and
   `Build desktop app` automatically (up to attempt 5). For other workflows, or
   after the limit, use `gh run rerun <run-id> --failed` and watch:
   `gh run watch <run-id> --interval 60 --exit-status`.
6. For a contention-family failure, record the evidence (test name, child
   exit code, platform, attempt count on this commit) and stop: reproduce
   locally with a repeated stress loop of the failing test, trace the
   classification/retry leak, fix, and land through a PR. At most one
   rerun is allowed for a single isolated contention result with no other
   failure on the same commit; a second same-family failure on the same
   commit is a release stopper, not a rerun candidate.
7. Never weaken a test, threshold, permission, or assertion to make a check
   pass. Fix the cause or rerun the infrastructure failure.

## Architectural rules

Never change workflow semantics to make a check pass: no `continue-on-error` on
scanner steps, no lowered coverage thresholds, no path filters that leave a
required check pending forever, and no test retries that hide flakes. A rerun is
only for proven infrastructure failures (runner capacity, `hdiutil` busy,
cancelled jobs). Repeated same-signature or same-family failures on the same
commit are a code defect until proven otherwise: reproduce locally, fix, land
through a PR - never rerun-to-green, and never publish a release on a later
attempt of a commit whose earlier attempt failed in the contention family.
Code fixes land through a pull request to protected `main`;
a version tag may be moved only while no release exists for it.

## PowerShell notes on this host

- PowerShell 5.1 does not support `&&`/`||`; chain with `;`.
- Inner double quotes are stripped when passing arguments to native tools, so
  `gh ... --jq 'select(.conclusion=="failure")'` breaks. Prefer `--json` and
  parse the JSON in the driver, or fetch the endpoint and filter in JavaScript.
- `python` is not always on PATH; use
  `C:\Users\alien\AppData\Local\Programs\Python\Python312\python.exe` (or `py`).

## Validation commands (full local gate before a release-impacting push)

```sh
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
python3 -B scripts/check-module-boundaries.py
python3 -B scripts/check-docs.py
python3 -B scripts/check-ui-anti-slop.py
npm --prefix desktop/frontend ci
npm --prefix desktop/frontend run typecheck
npm --prefix desktop/frontend run lint
npm --prefix desktop/frontend run test
npm --prefix desktop/frontend run build
cargo audit --file Cargo.lock
cargo deny --locked check all
```

On Windows replace `python3` with the interpreter path above. Test artifacts
stay inside the repository (`target/trvaru-test-tmp/`).

## Open CI improvements (TODO)

Ordered backlog for making CI pass on the first attempt. Keep this list honest:
mark items done only with evidence, and never weaken a gate to shorten it.

### 1. Harden the vault-contention path

Status in the beta.10 contention series: `Busy` publication now classifies
as retryable `Conflict` in `write_container` (regression test
`busy_publication_failure_is_conflict_not_operation`), and every
user-facing `mutate`/`mutate_with_snapshot_context` site plus the vault
catalog operations (create, import, rename, remove) run under the bounded
contention loop. Store revision/CAS conflicts map to transient
`CredentialError::VaultContention`; operation-generated caller/item revision
preconditions remain durable `CredentialError::Conflict` and fail on the
first attempt rather than consuming the retry budget. Earlier classification
work (#44): transient OS lock errors classify as `Busy`, mutation budget
raised to 180 s. The remaining macOS exit-15 leak was proven by debug run
50886881626: `read_container` received `Unsafe`/`protected file failed
read-time validation` because a peer atomic replacement unlinked the
already-opened POSIX object before `fstat`. Opened-file validation now
treats that zero-link object as an already-published snapshot while path
inspection and counts above one stay strict; first-attempt macOS CI on the
carrying commit is the authoritative proof. Raw errno matching uses
platform constants, so macOS/Linux errno-number differences do not
misclassify stable errors. Beta.11 release run 51262096683 exposed one
additional Windows-only race: `read_dacl_sddl` staged `icacls /save` output
at a sibling name derived only from process id and `SystemTime::now()`.
Windows timer granularity lets concurrent threads in one process choose the
same name (a primitive 8x200 harness produced 1,600 names but only 1,437
unique values), so one mutation could remove or overwrite another mutation's
ACL export and surface a spurious `CredentialError::Storage`. The fix uses
an atomic per-process sequence plus 96 bits of OS randomness in the staging
name and always attempts cleanup. Response for a Windows concurrent mutation
`Storage` panic remains the same: reproduce/trace, fix through a PR, and do
not rerun-to-green.

The twelve-worker `REVISION_CONFLICT` family is now reproduced and root-caused
separately. Windows lock release closed the exclusive handle before unlinking
the lock file. A contender opening in that close/delete gap made removal fail
because the handle did not share delete access; the ignored cleanup error left
metadata naming a still-live owner, so peers and even that owner treated the
lock as busy until the owner process exited. This produced near-exact 180 s
retry exhaustion and exit 19 without any lost update or authentication failure.
The structural fix is delete-sharing plus unlink-before-close in normal release,
stale adoption, and half-published cleanup; the 180 s budget, structured
`REVISION_CONFLICT`, and stress assertions stay unchanged. Remaining items
below stay open until their own evidence lands.

- [x] Reproduce and explain the
      `mixed_workload_at_twelve_workers_leaves_coherent_history`
      `REVISION_CONFLICT` with a local stress loop before changing the retry
      budget. Reproduction was intermittent rather than deterministic, but it
      occurred on native Windows without nextest sibling tests: an
      unmodified-tree harness ran 48 mixed operations in 227.515 s with four
      unexpected exit-19 results and stale live-owner lock metadata, while the
      fixed tree ran the same harness in 58.468 s with zero unexpected
      failures; the exact black-box test then passed two fixed-tree rounds.
      Root cause is the Windows close/delete race above, not the contention
      budget.
- [x] Audit every user-facing mutation for a plain `mutate` call site
      (credential field ops, notes, projects, run configurations,
      environments, tags, folders, history, migration): all now run under
      `retry_vault_contention` via `FnMut` closures re-applied to fresh
      payloads; per-item revision preconditions fail closed immediately as
      durable `Conflict` rather than consuming the contention budget.
- [x] Classify lock errors precisely: transient OS errors from lock
      acquisition/adoption (interrupted, too many open files, lock-table
      exhaustion) are retryable contention, not an immediate
      `StoreError::Operation`/`DATASTORE_FAILURE` (#44 plus publication
      `Busy` -> `Conflict` in this fix).
- [x] Validate the POSIX opened-snapshot replacement fix on first-attempt
      macOS CI. Regression pin:
      `opened_snapshot_unlinked_by_atomic_replacement_is_not_hardlink_exposure`;
      the beta.10 fixed-commit macOS leg and signed release matrix passed.
- [x] Remove the Windows ACL export staging-name race. Regression pin:
      `acl_export_staging_names_are_unique_across_parallel_threads`; exact
      beta.11 release failure was job 158346729580,
      `note_generation_cursors_rebuild_exactly_across_mutations_sorts_filters_and_clients`
      -> `pin generation note: Storage`.
- [x] Isolate black-box CLI per-user config state under nextest. Because
      nextest runs each test in a separate process, the in-process serial
      mutex cannot serialize machine-local workspace/profile registries;
      `run_with_frames` now gives each test thread/process an isolated
      target-local `HOME`/`APPDATA`/`XDG_CONFIG_HOME` root.
- [ ] Audit every remaining profile-registry read caller: transient
      `ProfileAccessError::Busy` is now distinct at the access boundary, and
      database-status/vault-default paths map it to conflict-class errors, but
      some credential/key/workspace/onboarding callers still collapse it into
      their pre-existing storage/unsafe categories. Fix deliberately with
      caller-appropriate bounded retry or typed conflict behavior; do not hide
      the audit gap.
- [x] Re-evaluate `MUTATION_CONTENTION_TIMEOUT` (was 60 s): raised to 180 s
      with 50 ms to 500 ms jittered backoff in #44; revisit only with
      reproduced exhaustion evidence.
- [ ] Keep `REVISION_CONFLICT` as the honest structured result when the budget
      really is exhausted; never swallow it into a success.

### 2. Make CI faster

- [ ] Record the per-job critical path per run (Rust tests about 18 to 32 min,
      coverage about 33 to 42 min, fuzz about 18 min) and compare after changes.
- [ ] Skip the three-OS Rust matrix and the desktop build matrix on
      docs-only pull requests (build.yml already does this for branch pushes).
- [ ] Split or shrink the slowest blackbox tests (`credential_list_paginates...`
      about 10 min, `project_environment_lifecycle...` about 3 min) without
      dropping assertions.
- [ ] Check nextest profile settings and artifact reuse between the Rust tests
      and coverage jobs.
- [ ] Do not add test retries as a way to hide flakes; if retries are used,
      they must be reported in the summary.

### 3. Fix the release flow

- [ ] Add a local `scripts/ci/check-release-ready.py` that runs the validate
      job's conditions before tagging: tag/version match, README beta link,
      CHANGELOG section, tag commit is an ancestor of `origin/main`.
- [ ] Document the exact release command sequence in this skill (merge the
      README bump first, then tag the main tip, then push the tag).
- [ ] Consider a manual-dispatch helper that opens the README/CHANGELOG bump PR
      and, after a human merges it, tags main. Human authorization stays
      mandatory.

### 4. Runner capacity

- [x] Treat `The job was not acquired by Runner of type hosted` as
      infrastructure-only (see the runbook).
- [ ] Confirm `rerun-unacquired.yml` re-runs a real unacquired job after it
      reaches `main`, including chaining from one attempt to the next.
- [ ] Validate the serialized release ordering on the first tag-triggered
      release after it merges: the complete test/security gates must finish
      before any signed build is created, no duplicate unsigned tag-triggered
      `build.yml` run may appear, `downloads.json` must carry the complete
      prior beta release history forward, and no two long macOS arm64 release
      jobs may queue concurrently.
- [ ] Record whether the longer serialized release wall-clock is acceptable or
      whether a follow-up should isolate only the aarch64 build behind gates
      while keeping non-macOS builds parallel without duplicating workflow
      logic.

## Required outputs

A classified failure (code, prerequisite, capacity, or contention) with the exact
error line, the narrowest local gate that reproduces it, the fix or rerun
result, and a background watcher for anything rerun. Update the TODO list in
this skill when an item is proven.

## Failure handling

Report exactly which check failed, on which platform, with the error line, and
whether it was code, prerequisite, capacity, or contention. Never claim a rerun
passed until the watcher reports it.

## Completion criteria

The failing check is green (or proven infrastructure-only and rerun green),
the root cause is stated, no gate was weakened, and any release prerequisite is
fixed on main before the tag is pushed. A green later attempt of the same
commit after a contention-family failure does not satisfy completion: the
classification/retry defect must be fixed through a PR first, and the release
must pass on the first attempt of the fixed commit.
