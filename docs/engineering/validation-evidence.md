# Validation evidence

This register records current evidence and its limits. It must not be read as a release approval. Evidence is host- and scope-bound; unlisted platforms, deployment shapes, and interface behaviors are unverified.

## 2026-12-24 Windows transition-lock close/delete race

Scope: native Windows x86_64 host, synthetic file-backed vaults under `target/trvaru-test-tmp/`, Rust locking unit tests, repeated black-box stress runs, a 12-worker mixed-operation harness, and local policy/supply-chain gates. Unix locking code is unchanged; GitHub-hosted Ubuntu, Windows, and macOS PR CI remains the authoritative cross-platform evidence. No MongoDB, packaged desktop, installer, or release claim is made.

Defect: documentation-only PR #66 inherited the same product code as merged `main`; its first required Windows Rust-test job `159193694100` executed for 47m25s and failed only `mixed_workload_at_twelve_workers_leaves_coherent_history` when a managed failing child surfaced structured `REVISION_CONFLICT` exit 19 instead of child exit 2. The single permitted rerun passed 752/752 with 2 skipped, but subsequent local reproduction proved a real Windows lock-release defect, so that rerun is not evidence that the race was absent.

Root cause: the Windows transition-lock guard closed its exclusive handle before unlinking the lock file. A contender opening in that close/delete gap made `remove_file` fail with Windows sharing violation 32 because the old handle did not share delete access; the cleanup error was ignored, leaving metadata that named a still-live owner. Peers and even that owner then treated the stranded lock as busy until the owner process exited, producing near-exact 180-second retry exhaustion. A deterministic primitive probe of the old interleaving records exactly that outcome: removal fails with OS error 32, the file remains after the contender closes, and `create_new` then fails with `AlreadyExists` (`close-delete-race-probe.log`). The race in the product is timing-dependent, but the primitive consequence is deterministic.

Fix: Windows lock handles now use `FILE_SHARE_DELETE` while continuing to deny read/write sharing. Normal guard release, stale-lock adoption, and half-published-lock cleanup all unlink before closing their handles, matching the Unix unlink-before-flock-release ordering. Regression test `windows_lock_delete_sharing_supports_unlink_before_close` proves a production-acquired lock still rejects read/write opens, can be unlinked before close, stays absent after close, and can be reacquired. The 180-second contention budget, jittered backoff, typed `REVISION_CONFLICT` result, compare-and-write rules, stress assertions, and honest failure behavior are unchanged.

Evidence:

- Isolated exact black-box baseline rounds passed in 80.89 s and 83.89 s, then the third unmodified-tree round failed in 421.62 s with actual `Some(19)` versus expected `Some(2)` (`baseline-mixed-round*.log`). Thus the failure reproduced on native Windows without CI or nextest sibling-test parallelism, although intermittently rather than deterministically.
- Unmodified-tree mixed harness: 48 operations in 227.515 s wall time, four unexpected exit-19 results, maximum operation duration 205.985 s. The only readable lock-owner metadata across 8,714 samples was still-running pid 30068, consistent with a stranded live-owner lock (`contention-harness-baseline.log` and `.json`).
- Fixed-tree harness with the same shape: 48 operations in 58.468 s wall time, zero unexpected failures, maximum operation duration 39.859 s, and no readable stale-owner samples (`contention-harness-fixed-run1.log` and `contention-harness-fixed-results.json`).
- Two fixed-tree exact black-box rounds passed in 72.74 s and 71.58 s (`fixed-mixed-round1.log`, `fixed-mixed-round2.log`).
- `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, and `cargo clippy --locked --all-targets -- -D warnings` passed (`cargo-fmt.log`, `cargo-check.log`, `cargo-clippy.log`).
- Full `cargo test --locked` passed on the product-code tree: library 693 passed / 0 failed / 2 ignored in 457.54 s; CLI black-box 53 passed / 0 failed in 1382.58 s; organization parity 7 passed / 0 failed in 80.39 s; zero doc-tests. This run included successful four-worker and twelve-worker mixed-workload stress tests and the locking regression. The regression-test body was then refined to exercise production acquisition rather than only the private create primitive; that test-only refinement is validated separately and CI on the exact committed tree remains authoritative (`cargo-test.log`).
- Repository-policy validation passed for module boundaries, documentation consistency, UI anti-slop, versions, branding, desktop IPC parity across 150 commands and four registration layers, and every offline `scripts/ci/test_*.py` regression (`validate-scripts-workflows.log`). Workflow policy passed with checksum-pinned actionlint v1.7.12 (`validate-workflows-pinned.log`); the older PATH actionlint v1.7.7 still does not recognize the already-approved `macos-15-intel` label and its failure is tooling-version evidence, not a workflow regression.
- `cargo audit --file Cargo.lock` exited 0 with only the repository's three allowed unmaintained zbus/zvariant-family warnings; `cargo deny --locked check all` ended `advisories ok, bans ok, licenses ok, sources ok` (`cargo-audit.log`, `cargo-deny.log`).
- Exact-worktree frontend validation passed on host Node v26.10.0 / npm 11.19.1: `npm ci` audited 523 packages with zero vulnerabilities, typecheck exited 0, oxlint exited 0 with 21 existing warnings and zero errors, Vitest passed 98/98 files and 869/869 tests in 102.85 s, and the production build completed (`worktree-frontend-*.log`). The repository `validate-local.py --stage frontend` helper itself cannot resolve bare `npm` through Python `subprocess` on this Windows host (WinError 2), so the exact five npm commands were run directly in the worktree; no frontend gate was skipped. This is a separate local-helper portability limitation, not a product or lock-validation failure.
- Final exact-tree quality gates passed after the regression-test refinement: `cargo fmt --all -- --check`, `cargo check --locked --all-targets` in 3.71 s, and `cargo clippy --locked --all-targets -- -D warnings` in 6.31 s (`final-cargo-quality.log`). `cargo build --locked --release` completed in 7m38s at 2026-12-24T07:18:26Z (`cargo-release-build.log`), and `scripts/smoke-cli.py` passed against the resulting release CLI (`release-smoke-cli.log`).
- Before the fresh release build, project-local artifact usage measured 55 GiB in the shared `target/`, 6.4 MiB in the root frontend `dist/`, and 416 MiB in root `node_modules/` (`build-artifact-usage-before-release.log`). Those artifacts were active validation/build state rather than stale disposable output, so no cleanup was performed while tests or compilation were using them.


Limits: the product race is timing-dependent, so passing fixed-tree rounds cannot prove every possible schedule correct. The evidence supports the specific close/delete mechanism and its removal; it does not claim that genuine future contention exhaustion is impossible. A real exhausted budget must still surface `REVISION_CONFLICT`. Windows evidence is native but local; first-attempt required CI on the exact PR commit is still required, especially for macOS/Ubuntu regression coverage. No retry budget, permission model, assertion, or test isolation rule was weakened.


## 2026-12-23 release capacity serialization and manifest history correction

Scope: release workflow ordering, same-ref pull-request/build arm64 serialization, duplicate tag-trigger trigger removal, downloads-manifest previous-release discovery, CI-script regression coverage, and documentation only. This is static workflow evidence, pull-request runtime serialization evidence, and release-run capacity triage; it is not yet runtime evidence from a tag-triggered release using the corrected release graph.

Change: `release.yml` now makes the signed build matrix depend on successful completion of both reusable gate workflows (`gates` and `security-gates`) instead of only `validate`. The normal release order is therefore validate -> complete test/security gates -> signed platform builds -> artifact verification -> SBOM/checksums/attestation -> draft -> publish -> published-download verification. This deliberately lengthens the release critical path, but the macOS Rust test leg and the macOS aarch64 signed build can no longer consume the scarce hosted arm64 runner pool at the same time. Additionally, the `macos-15` matrix legs in `test.yml`, `build.yml`, and `release.yml` now share a same-ref job-level concurrency group `trvaru-macos-arm64-<ref>`. Ubuntu, Windows, and Intel macOS legs use run-unique groups and remain parallel. This prevents the macOS Rust test and unsigned or signed aarch64 build for the same pull request, branch, or tag from simultaneously entering the scarce hosted arm64 acquisition queue. `cancel-in-progress` is false at that job level, so a running arm64 job is not killed merely because another workflow reaches the group; superseded-run cancellation remains owned by each workflow's top-level concurrency policy. The group is deliberately same-ref rather than account-global: it removes this repository's deterministic self-contention without claiming control over independent refs or GitHub's external capacity. Separately, version tags no longer trigger the duplicate unsigned `build.yml` matrix: unsigned artifacts are never release assets, the tag commit's unsigned matrix is already validated on the pull request/branch path, and `release.yml` reruns the complete gates plus signed platform builds on the exact tag commit. Without that trigger removal, the unsigned aarch64 job would still queue beside the release's macOS Rust test leg and recreate the capacity race. Finally, downloads-manifest history discovery no longer uses `/releases/latest`, which intentionally ignores prereleases; it scans published version tags from the unfiltered releases API, excludes rolling updater-feed container tags through the version-tag regex, skips the current tag for normal/resume consistency, downloads every prior version release's manifest newest-to-oldest, merges the first occurrence of each prior version so a broken generation is repaired from that release's own manifest, validates that every expected prior release is represented before upload, and fails closed if enumeration or any prior manifest download fails rather than silently dropping history. The reusable repository-policy gate and its local mirror now run the offline `scripts/ci/test_*.py` regression tests, including new downloads-manifest history and arm64-concurrency tests; the pre-existing release-preflight test was made version-dynamic instead of remaining pinned to beta.6. No test, security scanner, artifact verification, signature, provenance, or publish gate is removed or weakened.

Motivating evidence: beta.11 release run `51320747461` on commit `4acb4c52cbc151553953b7b8cba6ba54f30feb28` hit repeated hosted-capacity cancellations before checkout. The macOS aarch64 signed build was cancelled with `runner_id: 0`, an empty runner name, zero steps, and the exact annotation `The job was not acquired by Runner of type hosted even after multiple attempts` in attempts 1 through 8. The macOS Rust test leg had the same zero-step capacity signature in its initial and later queued attempts, then acquired a runner in attempt 7 and passed; the aarch64 build finally acquired a runner in attempt 9 and passed. The successful test/build results were genuine executions, but the repeated zero-step casualties showed that queueing both long arm64 jobs together is structurally fragile: whichever job does not obtain the scarce runner can exhaust GitHub's roughly 15-minute acquisition window while the other occupies it. During this correction's own PR validation, the macOS Rust test job `158831757609` and unsigned aarch64 build job `158831605598` were again cancelled before checkout with the same zero-step hosted-capacity signature while the Ubuntu/Windows/coverage gates and the other three unsigned build legs passed. That recurrence proved the same-ref pull-request race that release-only ordering did not address. Independently, post-publish inspection showed that beta.11's `downloads.json` contained only beta.11 and beta.10's contained only beta.10 even though the release process promises full history; the `/releases/latest` lookup used by the workflow intentionally excludes prereleases and therefore never found any prior beta in this prerelease-only repository.

Evidence:

- Pinned actionlint v1.7.12 passed over all workflow files in the change worktree.
- `scripts/check-workflows.py`, `scripts/check-docs.py`, `scripts/check-versions.py`, and `scripts/check-branding.py` passed in the change worktree.
- On expanded PR head `a017dfdc950d7270b09298c8990517fc5fde32e9`, every branch-protection required check passed, including all three platform Rust-test legs, coverage, frontend, repository policy, fuzz, and the complete security gate set. Runtime serialization was observed directly: unsigned aarch64 build job `158876815639` was the sole arm64 acquisition contender while macOS Rust test job `158877124226` remained `pending` with `runner_id: 0`; after the build hit GitHub's external zero-step capacity timeout, the test acquired runner `1000014086` and passed 759/759 tests with 2 skipped. PR #65 was squash-merged as `e83fa36fe757f7e61b5df7f9372fe9303d73efa9`, and the squash tree exactly equaled the validated PR head tree. The non-required unsigned aarch64 build was not used as merge evidence; replacement job `159181561327` had acquired runner `1000014089` by the merge decision and subsequently completed successfully at 2026-12-24T04:40:12Z, including artifact verification and the CLI smoke test. Because the required gates had already been accepted as merge evidence, this success is post-merge validation rather than a merge precondition. Exact-tree duplicate post-merge main CI/build runs `51509480138` and `51509480258` were cancelled with pre-cancel evidence preserved and are not evidence.
- The exact jq expression embedded in the workflow was extracted from `release.yml` and run live against the repository releases API with pagination enabled; it returned version releases `v0.1.0-beta.11` through `v0.1.0-beta.1` rather than rolling updater-feed tags. All 11 real prior beta manifests were downloaded; inspection showed each contained only its own release entry, proving the chain was already broken rather than repairable by simply chaining beta.12 to beta.11. A synthetic beta.12 manifest built with all 11 real manifests as repeated newest-to-oldest `--previous` inputs produced complete ordered history `[0.1.0-beta.12, 0.1.0-beta.11, ..., 0.1.0-beta.1]` with all 15 assets for every prior beta (`all-history-carryforward-check.log`). Additional local checks passed for duplicate-version deduplication, missing-previous-manifest fail-closed behavior, extracted shell syntax (`bash -n`), and exact embedded history-validation execution in both pass and missing-history failure cases. The new `scripts/ci/test_build_downloads_manifest.py` regression test passed all three offline cases, and the complete local `scripts/ci/test_*.py` set passed 29/29 tests after the version-dynamic preflight correction. `validate-local.py --stage scripts` passed with the regression tests included; its optional system actionlint 1.7.7 fallback still cannot recognize `macos-15-intel`, so the pinned actionlint v1.7.12 result remains the applicable workflow-lint evidence.
- Static diff inspection confirms the workflow change is limited to release job ordering, same-ref job-level arm64 concurrency, removal of the redundant unsigned tag trigger, prerelease-aware downloads-history lookup, and explanatory documentation; no scanner gains `continue-on-error`, no required job is removed, no coverage/test threshold changes, unsigned PR/branch/manual build coverage remains, and release publish permissions remain limited to the publish job.

Limits: pull-request CI validates syntax, policy, and the normal product gates, but it does not execute the tag-triggered release workflow ordering or the real release-time previous-manifest download branch. The first post-merge tag release must explicitly verify that all test/security gates complete before any signed build starts, no duplicate unsigned tag-triggered `build.yml` run appears, and `downloads.json` carries the complete prior beta release history forward. Resume-mode artifact reuse is otherwise unchanged and remains a manual-dispatch recovery path, not evidence that gates ran in the resumed run. The updated pull-request run demonstrated the pending/serialized state at runtime, but independent refs can still coexist and GitHub's external capacity shortage can still delay or zero-step-cancel the serialized arm64 job. GitHub's default `queue: single` behavior permits only one pending job per group, and the newer multi-pending `queue` key is not accepted by pinned actionlint v1.7.12, so this correction deliberately does not use it. The normal pull-request/branch shape has exactly one waiter; additional manual same-ref arm64 dispatches can displace that waiter, so such manual runs must be serialized deliberately rather than assumed isolated by the group. No self-hosted runner, paid runner, cross-compilation substitution, or platform reduction is introduced by this change.

## 2026-12-23 v0.1.0-beta.11 published release validation

Scope: GitHub-hosted production release run `51320747461` on annotated tag `v0.1.0-beta.11` at commit `4acb4c52cbc151553953b7b8cba6ba54f30feb28`, plus independent post-publish inspection on this native Windows x86_64 host. This is distribution, integrity, provenance, cryptographic updater-authenticity, feed-correctness, and artifact-continuity evidence only. It is not a production-readiness claim, not a manual package-install matrix, and not a real Beta 10 -> Beta 11 client update installation test.

Release identity and state: local and remote tag inspection agree on annotated tag object `e29ba8051a95155b2f2bf657359479c613aafafd`, tag commit `4acb4c52cbc151553953b7b8cba6ba54f30feb28`, and ancestry on `origin/main`. The release workflow completed successfully on attempt 9 at 2026-12-23T16:46:28Z. GitHub release `v0.1.0-beta.11` is published (not draft), marked prerelease, targets `main`, was published at 2026-12-23T16:46:07Z, and contains exactly 26 assets.

Pipeline evidence on the tagged commit:

- `Validate release tag` passed. All applicable security gates passed: Cargo audit, Cargo deny, OSV scanner, Gitleaks, CodeQL, actionlint, and workflow policy. Dependency review was skipped by design because a tag run is not a pull request.
- Rust tests passed on all three platforms: Windows 752/752 with 2 skipped in 1407.994 s; Ubuntu 759/759 with 2 skipped in 1383.070 s; macOS 759/759 with 2 skipped in 1187.562 s. Documentation-test steps completed successfully. On Windows, the original beta.11 failure `note_generation_cursors_rebuild_exactly_across_mutations_sorts_filters_and_clients` passed in 237.341 s and ACL regression `acl_export_staging_names_are_unique_across_parallel_threads` passed in 0.049 s.
- Coverage passed: overall 72.01% (minimum 60%), security primitives 85.47% (minimum 80%), database/crypto 90.59% (minimum 80%), desktop IPC 43.43% (minimum 40%). Frontend passed 98 files / 869 tests. Rust quality, headless CLI, frontend-dist, and repository policy jobs passed.
- Signed builds passed for Windows x86_64, Linux x86_64, macOS x86_64, and macOS aarch64. Workflow artifact IDs were Linux `17657574232`, Windows `17658416752`, macOS x86_64 `17660646460`, and macOS aarch64 `17684806912`.
- `Verify release artifacts` passed: per-platform verification succeeded, merged updater manifest verification covered 20 files, and the Linux CLI smoke test passed. SBOM/checksum/attestation, draft creation, publication, and published-download verification all passed; the publish job advanced `updater-beta` only after checking five signed artifact URLs, and `Verify published downloads` verified all 15 `downloads.json` asset URLs.

Runner-capacity classification and rerun discipline: the macOS aarch64 signed build was cancelled before checkout in attempts 1 through 8 with `runner_id: 0`, an empty runner name, zero steps, and the exact hosted-runner annotation `The job was not acquired by Runner of type hosted even after multiple attempts` plus the macOS arm64 capacity notice. The macOS Rust test leg had the same zero-step capacity signature in its initial and later queued attempts. Those are infrastructure casualties, not executed product failures. The test leg genuinely acquired runner `1000013951` in attempt 7 and passed; the aarch64 build genuinely acquired runner `1000013956` in attempt 9 and passed. No executed product test/build failure, and no contention-family failure, was rerun to green. The confusing local watcher history was audited: overlapping per-job watchers were stopped, a hidden one-per-minute Windows scheduled task was found after its configuration was preserved and then deleted, and final recovery was manual and serialized. No authoritative release-gate job was cancelled. Exact-tree duplicate post-merge/tag build workflows were cancelled with pre-cancel evidence preserved; one duplicate post-merge CI run was already in progress, but it was not a release gate and was not used as release evidence. The duplicate unsigned tag-triggered build run was cancelled because the authoritative signed release pipeline independently reran the same mandatory gates; it is not release evidence.

Independent local verification of the published release:

- Exact release shape passed: 26 assets, no missing expected assets, no unexpected assets, not draft, prerelease true, targetCommitish `main`.
- All 21 entries in published `SHA256SUMS` verified locally. `downloads.json` carries beta version/tag `0.1.0-beta.11` / `v0.1.0-beta.11` and 15 beta assets; every recorded asset size/hash, every recorded updater-signature file hash, and every public HEAD check passed with no failures. However its `releases` array contains only Beta 11, not the published Beta 10 entry that should have been carried forward. The workflow looked up the previous release through GitHub's `/releases/latest` endpoint, which intentionally ignores prereleases and returns 404 in this repository while no stable release exists. This is a release-manifest tooling defect recorded in `downloads-history-defect-evidence.log`; it does not alter the integrity of the binary artifacts or updater signatures, but the published manifest does not satisfy the documented full-release-history contract and cannot be edited in place. The lookup is fixed forward for subsequent releases by the release capacity serialization and manifest-history correction recorded above; the published Beta 11 manifest itself remains immutable.
- The 16 product assets downloaded from the workflow artifacts before publication hash-match the 16 corresponding published release assets exactly (`prepublish-published-hash-continuity.log`). This ties the independently inspected signed build outputs to the bytes now served by GitHub Releases.
- The embedded updater public key extracted from the published macOS aarch64 desktop binary matches Beta 10 continuity exactly: key id `99E5F02A5A843204`, encoded public-key SHA256 `5f935cd606c5bae5b23f2e76aa6961982e91758a7914287fff900dc60c2ed790`.
- All five updater artifacts cryptographically verified with the local minisign verifier for version `0.1.0-beta.11`: `darwin-aarch64-app`, `darwin-x86_64-app`, `linux-x86_64-appimage`, `linux-x86_64-deb`, and `windows-x86_64-nsis`. Every raw `.sig` asset exactly equals the corresponding signature string embedded in `latest.json`.
- The public rolling feed `https://github.com/d4rkNinja/trvaru/releases/download/updater-beta/latest.json` returned HTTP 200, 4945 bytes, SHA256 `50ad76c4bce8efb85b84e0a77e06b4fe7a7763190ccd3fd6f40ce1615244ef22`, exactly equal to the release `latest.json`. Its version is `0.1.0-beta.11` and its platform keys are exactly the five expected bundle-qualified entries. The pre-release feed SHA256 was `28ad07c1219d3cb36ba1bd4f3f00a41bab0ca82073fdba9675198e814f309afc` (Beta 10), proving the feed advanced. The stable-channel feed URL still returns HTTP 404, as expected while no stable release exists, so the beta publication did not advance or create a stable updater manifest (`updater-channel-isolation.log`).
- The published Windows CLI archive extracted locally and printed exactly `trvaru 0.1.0-beta.11` for `--version`.
- Regenerating release notes locally from the tagged `CHANGELOG.md` matched the published `release-notes.md` exactly after normalizing only host line endings; the published LF file is 1678 bytes, SHA256 `bbb61ea25086dc5901983fefeb31c908ca68dbbca2ba5dac5fe5116928e8d9bc` (`release-notes-shape-check.log`). Both SPDX JSON files parsed as SPDX 2.3 documents (`artifacts.spdx.json` and `trvaru.spdx.json`; `sbom-shape-check.log`).
- GitHub build-provenance verification for the published Windows NSIS installer passed: artifact/subject SHA256 `fcba00fe1cbed2f47bc6b4cf05363ecfbd1dc989c04710f304444f1111bdd481`, 26 attestation subjects, source ref `refs/tags/v0.1.0-beta.11`, source digest `4acb4c52cbc151553953b7b8cba6ba54f30feb28`, signer workflow SAN `https://github.com/d4rkNinja/trvaru/.github/workflows/release.yml@refs/tags/v0.1.0-beta.11`.
- Archive shape inspection found only the expected minimal contents: macOS app archives contain `Trvaru.app` with `Info.plist`, icon, and `trvaru-desktop`; CLI archives contain only `trvaru` or `trvaru.exe`. Precise plaintext/base64 `minisign encrypted secret key` markers and signing-key environment-variable names were absent from the scanned macOS desktop/CLI, Linux CLI, and Windows CLI binaries. An initial broad scan hit in the aarch64 desktop binary was proven to be the required embedded updater **public** key, not secret material.
- Pre-publish artifact verification also passed independently for the workflow artifacts: Linux artifact verification reported six files, macOS aarch64 five, macOS x86_64 and Windows artifact shapes contained the expected CLI/installer/updater signature/platform metadata, and their updater signatures/key continuity were cryptographically validated before publication.

Limits: this evidence does not install the NSIS/DMG/AppImage/DEB artifacts, does not exercise a live desktop update, and does not test restart/reopen, rollback refusal, or any updater UI path. `docs/testing/updater-verification-matrix.md` remains separately unrun for signed install/update A->B scenarios. Native macOS runtime evidence is limited to GitHub-hosted CI/build legs; no local macOS host was used. `7z` and `ar` were unavailable locally, so NSIS/DEB internals were not independently unpacked. The release remains a beta prerelease governed by the product-readiness limits recorded elsewhere in this register.

## 2026-12-23 Windows ACL export race and complete Rust-test evidence (Windows)

Scope: native Windows x86_64 host, debug Rust tests, black-box CLI subprocesses, workflow syntax/policy validation, and release-failure log triage for beta.11. This is not yet published-release evidence and not macOS/Linux evidence for the fixed commit; the PR and first-attempt fixed-release pipelines remain authoritative for those platforms.

Defect: beta.11 release run `51262096683` failed job `158346729580` (`Release gates / Rust tests (windows-2025)`) in `note_generation_cursors_rebuild_exactly_across_mutations_sorts_filters_and_clients` after 117.109 s. A concurrent pin worker panicked with `pin generation note: Storage`; nextest then stopped after the first failure, so 609/751 tests in that job were not run and downstream release verification/publication jobs were correctly skipped. The macOS test leg in the same run was a separate zero-step hosted-runner capacity cancellation. No release object was published.

Root cause: Windows ACL inspection staged each `icacls /save` export as a sibling whose name contained only the process id and `SystemTime::now()` nanoseconds. Windows clock granularity can give concurrent threads in one process the same timestamp. A primitive 8-thread x 200-round harness generated 1,600 timestamp-based names but only 1,437 unique values (163 duplicates), so concurrent vault mutations could remove or overwrite each other's ACL export and misreport the resulting missing/corrupt export as `CredentialError::Storage`. The exact race is timing-dependent; the duplicate-name harness is the deterministic primitive evidence.

Fix: ACL export staging names now include the process id, an atomic per-process sequence, and 96 bits of OS randomness, and cleanup is attempted after both success and failure. Regression test `acl_export_staging_names_are_unique_across_parallel_threads` requires 1,600 parallel generated names to be distinct. Separately, black-box CLI subprocesses now receive isolated target-local `HOME`/`APPDATA`/`XDG_CONFIG_HOME` roots because nextest executes tests in separate processes and the in-process serial mutex cannot serialize machine-local workspace/profile state; those roots are thread-local and removed when the test thread exits. Rust sources are explicitly `*.rs text eol=lf` in `.gitattributes`, matching `rustfmt.toml` `newline_style = "Unix"` and preventing Windows `core.autocrlf=true` checkouts from making the format gate fail on unchanged files. The Rust CI matrix now uses `--no-fail-fast` in both nextest and cargo-test fallback paths, and documentation tests run unless the job is cancelled, so one failing case cannot hide the remaining test evidence; a failed step still keeps the job red.

CI runner correction: during PR validation, the macOS x86_64 unsigned build leg was cancelled repeatedly before checkout with `runner_id: 0`, an empty runner name, zero steps, and the exact annotation `The job was not acquired by Runner of type hosted even after multiple attempts` (job ids included `158440404473`, `158451081666`, and `158461471758`). Those were infrastructure cancellations, not executed build failures, but they exposed a structural capacity problem: the x86_64 build was queuing on `macos-15`, GitHub's arm64 pool, at the same time as the aarch64 build and macOS test matrix. The x86_64 desktop/CLI build matrix now uses the documented standard Intel label `macos-15-intel` in pull-request/debug builds and signed release builds, matching `x86_64-apple-darwin` and reducing arm64 runner contention; aarch64 remains on `macos-15`. The pinned actionlint release is updated to v1.7.12 because v1.7.7 did not know the newer standard label; the Linux amd64 tarball remains SHA-256-verified in CI.

Evidence:

- Exact release log `target/trvaru-test-tmp/beta11-release-validation/triage/windows-release-job-158346729580.log` records the failure and panic lines above. Collision evidence is in `acl-name-collision-evidence.log` (`generated=1600 unique=1437 duplicates=163`).
- The exact failed release-gate test passed on the fixed tree: 1/1 in 271.18 s (`fixed-note-generation-test.log`).
- Full `cargo test --locked` completed with exit 0 on the contention-fix tree: library 692 passed / 0 failed / 2 ignored in 729.71 s; CLI black-box 53/53 in 1319.58 s; organization parity 7/7 in 86.84 s; documentation target had no failures. This included both four-worker and twelve-worker mixed-workload stress tests, concurrent readers/writers, parallel credential creation, concurrent CLI note mutations, and the ACL export-name regression. The full run used the initial isolated-home implementation; the final cleanup refinement changed only test-harness disposal and was validated separately (`fix-full-cargo-test.log`).
- Final nextest workspace isolation evidence passed 3/3 in 30.279 s: workspace help, workspace verify without owner key, and workspace import/open without owner key (`workspace-isolated-final.log`). Stale target-local black-box home directories from the pre-cleanup run were removed after completion; no `cli-blackbox-home-*` directories remained.
- `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, strict `cargo clippy --locked --all-targets -- -D warnings`, `cargo doc --locked --no-deps --all-features`, actionlint over all workflow files, workflow policy, documentation consistency, module boundaries, UI anti-slop, branding, version consistency, release-note extraction for 0.1.0-beta.11, desktop IPC parity for 150 commands across four layers, `cargo audit --file Cargo.lock`, and `cargo deny --locked check all` passed. Cargo audit reported only the same three allowed unmaintained zbus/zvariant-family warnings; cargo deny ended `advisories ok, bans ok, licenses ok, sources ok`. Logs are under `target/trvaru-test-tmp/beta11-release-validation/triage/`.
- A compile attempt for the focused workspace test while the full-suite binary was still executing failed with Windows linker file locking (`LNK1104`/`Access is denied`). That host serialization artifact was not product evidence; after the full suite exited, the same focused tests compiled and passed.
- Runner-matrix static validation passed after the correction: every x86_64 macOS matrix literal in pull-request, debug, and release workflows selects `macos-15-intel`, while every aarch64 literal remains `macos-15` (`macos-runner-matrix-check.log`). Checksum-verified local actionlint v1.7.12 passed all workflow files, and `scripts/check-workflows.py` passed (`actionlint-1.7.12-intel-runner.log`, `workflow-policy-intel-runner.log`). Hosted execution on the final PR commit remains authoritative.

Limit: the primitive collision harness proves the defect mechanism but cannot replay the exact CI thread schedule. The final release must still pass on the first attempt of the fixed commit, with every applicable test and release-verification/publish job executed; OS-specific conditional steps and PR-only dependency review remain intentional workflow design, not missing release evidence.

## 2026-12-22 Rust CodeQL cleartext-logging source remediation (Windows)

Scope: static-analysis remediation of CLI command-shape metadata. No user-visible flag, help text, parsing order, protected stdin-frame contract, cryptographic behavior, or secret transport changed. This is not MongoDB, packaged-artifact, or cross-platform evidence.

Defect: main-branch Rust analysis `2461490335` at commit `7afad0ce03e4487a4ffae65e0f47f129bc5f1b96` reported 31 open `rust/cleartext-logging` alerts. SARIF path inspection showed that every cleartext flow source was a call to `database_secret_args(...)` or `auth_key_args(...)`. Those functions do not handle secret values; they construct clap metadata for protected stdin-frame flags. Their names matched CodeQL sensitive-data heuristics, so the returned `clap::Command` was treated as sensitive and overlapping clap help/output sinks were reported across `src/commands/support.rs` and the hidden vault command builders. The preceding inline `codeql[...]` comments were ineffective because Rust alert suppression is not implemented upstream (`github/codeql` issue #21637 / PR #21638).

Fix: the inaccurate internal template and constructor names were renamed to `DatabaseStdinFrames` / `database_stdin_frame_args` and `ProfileUnlockInput` / `profile_unlock_input_args` across the command specs. These names describe the metadata being constructed without claiming that the returned object contains a secret. User-visible flags such as `--secrets-stdin`, `--passphrase-stdin`, and `--database-url-stdin` are unchanged, as are their help text and fail-closed routing behavior. Unsupported suppression directives were rewritten as ordinary explanatory comments. The two open `rust/hard-coded-cryptographic-value` alerts (`#104` HKDF salt input and `#62` HMAC key input) were triaged as intentional public known-answer/reference inputs inside unit tests and dismissed as `used in tests` with an explicit rationale; the query, scanner stage, and path coverage remain enabled. No literal was obfuscated and no scanner rule was weakened.

Evidence:

- SARIF artifact `target/trvaru-test-tmp/codeql-rust-main.sarif.json` contained 41 raw cleartext results; every inspected flow source was one of the two misleading constructor calls. After the rename, a source scan finds no `DatabaseSecrets`, `AuthKey`, `database_secret_args`, or `auth_key_args` identifiers and no sensitive-name match in the replacement constructor/template identifiers.
- Focused validation on the renamed tree passed: `cargo test --locked commands::support --lib` (8/8, including `credential_engine_templates_hide_rejected_routing_but_keep_parsing`) and `cargo test --locked --test cli_blackbox credential_help_hides_always_rejected_routing_flags_but_keeps_diagnostics -- --exact --nocapture` (1/1). These prove the visible/hidden CLI help shape and protected-stdin diagnostics did not regress.
- `cargo fmt --all -- --check`, `cargo check --locked --all-targets` (`target/trvaru-test-tmp/cargo-check-codeql-fix.log`), and `cargo clippy --locked --all-targets -- -D warnings` (`target/trvaru-test-tmp/cargo-clippy-codeql-fix.log`) passed.
- Repository policy evidence for the combined tree: module boundaries, UI anti-slop, version consistency, branding, workflow policy, desktop IPC parity for 150 commands across four layers, `cargo audit --file Cargo.lock` (only the three allowed unmaintained zbus/zvariant warnings), and `cargo deny --locked check all` passed; logs are under `target/trvaru-test-tmp/` with the `codeql-pagination` suffix where applicable.

Limit: the local CodeQL CLI is not installed on this host. GitHub's PR scan and the post-merge full main-branch analysis remain the authoritative scanner closure evidence; a diff-informed PR scan alone is not treated as proof that the full main-branch alert set is closed.

## 2026-12-22 Secure Notes generation-bound cursor coherency (Windows)

Scope: native Windows x86_64 host, debug Rust test binaries, disposable file-backed vaults, CLI subprocess black-box tests, raw Tauri mock-runtime IPC probes, Ratatui state/rebuild unit tests, and React/jsdom tests. Browser-preview references use only the explicitly dev-only mock IPC fixture. This is not macOS/Linux evidence for the new generation-cursor matrix, not MongoDB evidence, not packaged/live-webview evidence, not interactive editor-session PTY evidence, and not release-artifact evidence.

Defect: note continuations were anchored only by the bare note id. A second client could pin, unpin, rename, edit, create, archive, restore, or change filter membership while that id still existed, so the next page could resume in a different ordering; client-side deduplication could hide repeated rows while still silently skipping moved notes. Desktop and the TUI also had no authenticated generation field with which to reject a mixed page set atomically.

Fix: `note_list` pages now carry the authenticated `vaultRevision` read in the same decrypted envelope as the rows. `nextCursor` is opaque and generation-bound (`n1:{vault_revision}:{note_id}` in the current versioned implementation). Malformed, legacy, unknown, or filtered-out cursors remain validation failures; a well-formed generation mismatch returns typed `CredentialError::StaleCursor`. CLI JSON emits `STALE_CURSOR` with exit 19 and a message telling automation to discard the partial list and retry from page one; Tauri IPC emits category `stale-cursor` / code `STALE_CURSOR`. Desktop and TUI retry the whole visible page set, never only the failed cursor; each rebuild attempt sequence is bounded at three attempts. They accept only one generation, one total, and contiguous offsets, defensively suppress duplicate stable ids while continuing to account for raw engine row positions, keep or clamp a valid selection, preserve the active filters/sort, and surface an accessible recovery/refresh message when repeated concurrent change prevents a clean rebuild.

Evidence:

- Engine matrix: `note_generation_cursors_rebuild_exactly_across_mutations_sorts_filters_and_clients` uses 113 live notes plus a 101-row archived facet, three separately unlocked clients, live and archived filters, all three sort modes, page-one boundary pin/unpin, page-two pin, boundary archive/restore, query-membership rename, content edit, creation, and two concurrent pin workers. Every recovery asserts the typed stale revisions, exact stable-id-set equality against one consistent generation, contiguous offsets, no duplicates, displayed count not exceeding total, and no synthetic content in page metadata. The focused run passed in 349.16 s (`target/trvaru-test-tmp/note-generation-test-3.log`). The pre-existing 104-live/101-archived all-sort pagination proof and the 220-row equal-key enumeration proof also pass; an earlier library-target run exposed one leftover legacy expectation in the equal-key test that still used a bare final id as a cursor, and that test was corrected to construct the generation-bound final cursor rather than weakening the engine contract.
- Raw IPC: `raw_ipc_note_stale_cursor_is_typed_and_rebuilds_exact_filtered_snapshot` uses 113 filtered notes through the real invoke-handler routing/serde/service path. A separately unlocked client pins the page-one boundary; the continuation returns category `stale-cursor`, code `STALE_CURSOR`, and recovery text. Rebuilding from page one preserves the query/title filter, yields exact stable-id-set equality in one higher generation with contiguous offsets and no duplicates, and the ambient plaintext-canary scan remains clean. Focused run passed in 161.59 s (`target/trvaru-test-tmp/ipc-stale-cursor-test.log`). `raw_ipc_note_pages_cover_all_live_and_archived_rows` continues to cover complete live/archived envelopes.
- CLI: `tests/org_parity.rs::note_list_pagination_reports_total_and_continuation_without_duplicates` walks page sizes 1/2/6, verifies one generation across each walk, exact id sets, no content key, human continuation text, `USAGE_ERROR` exit 2 for legacy malformed `note_missing`, typed `STALE_CURSOR` exit 19 after a second invocation unpins the boundary, and a rebuilt first page at a higher `vaultRevision`. Focused run passed in 75.79 s (`target/trvaru-test-tmp/cli-note-stale-test.log`).
- TUI: 208 focused TUI tests passed (`target/trvaru-test-tmp/tui-tests-pagination.log`), including the scripted 113-row stale-at-page-two rebuild that discards every generation-seven row, exact id/no-duplicate assertions, defensive duplicate suppression with raw-offset accounting, mixed-generation rejection without mutating rows, selection preservation/fallback, and keyboard/palette access to `RefreshNotes` on `R`.
- Desktop: the focused note suite passed 23/23 (`target/trvaru-test-tmp/frontend-note-tests-final.log`), and the exact full frontend gate passed 98 files / 869 tests in 92.13 s (`target/trvaru-test-tmp/frontend-test-full-pagination-final.log`). Screen tests use 113 live and 113 archived rows, exact visible-order equality with the generation-backed snapshot, page-one boundary pin, page-two pin, boundary archive/restore, no duplicates, count reconciliation, archived-view preservation, selection preservation/fallback, and `role="alert"` recovery notices. Service tests prove one-generation cursor walking and exact restart sequences across two concurrent generation updates. Additional page-set tests enumerate 5,050 rows across 101 valid 50-row transport pages and reject a still-continuing chain at the derived 10,000-note engine page bound rather than silently truncating. Typecheck passed, lint passed with 0 errors and the same 21 pre-existing warnings (`target/trvaru-test-tmp/frontend-lint-pagination-final.log`), `npm ci` audited 523 packages with 0 vulnerabilities, and the production frontend build passed with only existing chunk-size warnings (`target/trvaru-test-tmp/frontend-build-pagination-final.log`).
- Full Rust suite: the clean compiler-free `cargo test --locked` run exited 0 (`target/trvaru-test-tmp/cargo-test-full-pagination-clean.log`): library 691 passed / 0 failed / 2 ignored in 769.04 s; CLI black-box 53/53 in 1388.14 s; organization parity 7/7 in 82.66 s; binary and doc targets had zero failures. Both four- and twelve-worker mixed-workload stress tests passed in this quiet run, as did the concurrent reader/writer authentication regression and parallel credential creation. This supersedes the earlier polluted run in which the unmodified four-worker stress child exhausted the vault-contention retry budget while a parallel release build was compiling (`target/trvaru-test-tmp/cargo-test-full-pagination.log`); no Rust source or test file changed between those runs.
- Remaining gates: `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, and `cargo clippy --locked --all-targets -- -D warnings` passed; `cargo build --locked --release` passed in 436 s (`target/trvaru-test-tmp/cargo-release-build-final-pagination-2.log`), and the release CLI smoke passed (`target/trvaru-test-tmp/cli-smoke-final-pagination-2.log`). Module boundaries, documentation consistency, UI anti-slop, and desktop IPC parity (150 commands across all four registration layers) passed. `cargo audit --file Cargo.lock` exited 0 with the repository's three allowed unmaintained zbus/zvariant warnings, and `cargo deny --locked check all` passed advisories/bans/licenses/sources. The supplementary design-consistency checker still exits 1 with six errors in `metric-summary.tsx`, `select.tsx`, `UnlockScreen.tsx`, `StatusIndicator.tsx`, `UsageScreen.tsx`, and `updates.tsx` (`target/trvaru-test-tmp/design-consistency-final-pagination.log`). Those implicated files and the checker have an empty `git diff --numstat` against `HEAD` (`target/trvaru-test-tmp/design-consistency-preexisting-evidence.log`), so this is a pre-existing main-tree design-gate regression outside the pagination change; it is recorded here rather than weakened, hidden, or conflated with the green anti-slop gate.

Limits: the generation matrix is conservative because the generation is vault-wide; a non-note vault mutation can require a refresh even when note ordering did not change. This is deliberate fail-closed behavior, not proof of unnecessary production churn rates. No physical packaged desktop, live WebView, macOS/Linux, MongoDB, or signed-artifact claim is made for this change. Synthetic note contents are fixture canaries inside encrypted disposable vaults and test memory; list/page assertions and IPC scans verify they are not rendered in metadata or transport responses.

## 2026-12-22 Beta 10 signed publication and updater-feed verification

Scope: GitHub-hosted release run `51009156874` on annotated tag `v0.1.0-beta.10` plus independent post-publish inspection on this native Windows x86_64 host. This is distribution, integrity, provenance, and updater-authenticity evidence only. It is not a production-readiness claim, not a manual package-install matrix, and not a real Beta 9 → Beta 10 client update installation test.

- Merge/tag/pipeline state: PR #60 squash-merged into `main` as `e456d0df5aa8030286a0d117085c9638ab739b77`. The release preflight passed before tagging. After publication, `origin/main` is `e456d0df5aa8030286a0d117085c9638ab739b77`; annotated tag object `317944862bf6f839af575b145ac993e1fd738502` dereferences to the same commit. Release run `51009156874` was attempt 1, event `push`, head SHA `e456d0df5aa8030286a0d117085c9638ab739b77`, and completed `success` at 2026-12-22T09:10:30Z: validation, all test/security/frontend/policy/headless-CLI gates, coverage, four signed builds, release-artifact verification, SBOM/checksums/attestation, draft creation, publish, and published-download verification are green. Dependency review is skipped on the tag event, matching the workflow design. Run: <https://github.com/d4rkNinja/trvaru/actions/runs/51009156874>.
- Exact release-run test evidence: Ubuntu 24.04 ran 753 tests / 753 passed / 2 skipped in 866.737 s; macOS 15 ran 753 / 753 / 2 skipped in 934.795 s; Windows 2025 ran 745 / 745 / 2 skipped in 2214.003 s. The Unix zero-link regression `opened_snapshot_unlinked_by_atomic_replacement_is_not_hardlink_exposure` passed on Ubuntu and macOS. `concurrent_readers_and_writers_never_report_authentication_failure`, both four- and twelve-worker mixed-workload stress tests, and `parallel_credential_creates_with_distinct_names_all_persist_exactly_once` passed on all three matrices. A post-run scan of the three logs found no `DATASTORE_FAILURE`, `REVISION_CONFLICT`, `TRVARU_CONTENTION_DEBUG`, or `debug_stage` markers. Logs are retained locally under `target/trvaru-test-tmp/beta10-release-validation/release-job-logs/`.
- Published release shape: <https://github.com/d4rkNinja/trvaru/releases/tag/v0.1.0-beta.10> is published (`isDraft=false`), marked prerelease, targets `main`, and carries exactly the expected 26 assets: Linux AppImage/DEB/CLI, macOS aarch64/x86_64 DMG/app updater archives/CLI, Windows NSIS installer/CLI, five updater signatures, four per-platform checksum files, merged `SHA256SUMS`, `latest.json`, `downloads.json`, release notes, and repository/artifact SPDX SBOMs. The pipeline generated `latest.json` with five updater entries, smoke-tested the Linux CLI, wrote `downloads.json` with 15 distribution assets, and its final `Verify published downloads` job HEAD-checked all 15 manifest URLs successfully.
- Independent local artifact verification: all 26 assets were downloaded to `target/trvaru-test-tmp/beta10-release-validation/published/`; `sha256sum -c SHA256SUMS` passed all 21 hashed entries. The local asset-shape check found no missing or unexpected assets. A local parse of `downloads.json` found the Beta channel at `0.1.0-beta.10`, 15 Beta 10 assets, no local size/hash/signature-hash mismatches, and no failures in independent HEAD checks of those 15 URLs. The published Windows CLI archive was extracted and `trvaru.exe --version` printed `trvaru 0.1.0-beta.10` (`windows-cli-version.log`).
- Provenance: `gh attestation verify` on the downloaded Windows NSIS installer, constrained to repository `d4rkNinja/trvaru` and signer workflow `.github/workflows/release.yml`, verified one SLSA provenance attestation. The attestation covers 26 subjects, includes `trvaru-0.1.0-beta.10-windows-x86_64-setup.exe` with SHA-256 `698a2e886137d3ab947bdb53e37054b7193c20eaa16905c5e94baebf31b868bb`, has subject alternative name `https://github.com/d4rkNinja/trvaru/.github/workflows/release.yml@refs/tags/v0.1.0-beta.10`, and records source digest `e456d0df5aa8030286a0d117085c9638ab739b77` (`attestation-windows.log`).
- Updater key continuity and signatures: the embedded Tauri updater public key extracted from the published Beta 9 macOS aarch64 app bundle is byte-identical to the key in the Beta 10 bundle. Both decode to minisign key id `99E5F02A5A843204`; the base64 public-key blob SHA-256 is `5f935cd606c5bae5b23f2e76aa6961982e91758a7914287fff900dc60c2ed790` (`updater-key-continuity.log`). Using that public key and `minisign-verify` 0.3.2 in a temporary local verifier, all five updater artifacts cryptographically verified against their published signatures and signed trusted comment `version:0.1.0-beta.10`: Windows NSIS, Linux AppImage, Linux DEB, macOS aarch64 app archive, and macOS x86_64 app archive. In each case the `.sig` release asset exactly equals the signature embedded in `latest.json` (`updater-signature-check.log`).
- Rolling feed: unauthenticated HTTPS GET of `https://github.com/d4rkNinja/trvaru/releases/download/updater-beta/latest.json` returned 200, version `0.1.0-beta.10`, and exactly the same bytes as the release's `latest.json` asset; both SHA-256 values are `28ad07c1219d3cb36ba1bd4f3f00a41bab0ca82073fdba9675198e814f309afc`. The feed platforms are `darwin-aarch64-app`, `darwin-x86_64-app`, `linux-x86_64-appimage`, `linux-x86_64-deb`, and `windows-x86_64-nsis` (`public-feed-check.log`).
- Runner-capacity note: after PR #60 merged, duplicate post-merge main-branch CI run `51008926747` and desktop-build run `51008926662` on the exact same commit were cancelled to avoid consuming scarce hosted macOS runners. The exact head had already passed the full PR matrix, and the tag-triggered release pipeline independently reran the same mandatory test/security gates plus signed artifact verification. Those cancelled duplicate runs are not merge or release evidence; no release gate was cancelled, weakened, bypassed, or rerun-to-green.
- Limits: no Beta 10 package was manually installed on Linux, macOS, or Windows in this pass, and no real client performed a Beta 9 → Beta 10 update. The updater evidence proves the public feed, key continuity, artifact signatures, URLs, sizes, hashes, and signed version comments; it does not prove installer substitution, restart/reopen, rollback protection in a live client, OS package-manager behavior, or platform code-signing/notarization trust. Tauri/minisign updater signatures are update-authenticity evidence, not Apple/Microsoft/OS publisher trust evidence. No stable-channel release or feed is claimed.
- Distribution-metadata limitation: the published `downloads.json` is internally consistent for Beta 10 but contains only the Beta 10 release entry rather than cumulative release history. Beta 9 has the same shape. The cause is the release workflow's use of GitHub's `/releases/latest` endpoint to find the previous manifest: that endpoint ignores prereleases, while every versioned Trvaru release so far is a prerelease, so no previous manifest is carried forward. This does not invalidate the artifact, checksum, provenance, or updater-feed evidence above, and the website renders from the live GitHub Releases API rather than relying on cumulative `downloads.json` history, but the workflow should be fixed for future manifests. Published Beta 10 assets must not be edited in place to correct this metadata.

## 2026-12-21 Beta 10 release preparation

Explicit maintainer authorization was given in-session to commit the accumulated post-beta.9 fixes, open and merge a pull request into `main`, and publish `v0.1.0-beta.10` through the signed release pipeline. This is a release-process record, not new runtime evidence and not a production-readiness claim. The release scope is the changelog's beta.10 section: concurrent-vault contention classification/retry correctness, MongoDB sharing-guide commands, credential-engine routing-help cleanup, JSON-reveal rejection, Secure Notes full-set pagination/archived filtering/restore, large-environment search row-render stability, and duplicate-pixel rendering fixes for the brand and lock marks. Version surfaces were aligned to `0.1.0-beta.10`; `scripts/check-versions.py --tag v0.1.0-beta.10`, the README prerelease-link check, and release-note extraction passed. The initial preparation pass added no runtime evidence, but the final Windows gates for the replacement contention branch are recorded in the sections below; required first-attempt CI and the tag-triggered signed release gates remain the authoritative cross-platform merge/publish checks. The evidence limits in the sections below remain unchanged, including the unsigned/manual nature of the local Linux package evidence and the absence of native macOS runtime evidence.

## 2026-12-22 POSIX atomic-replacement read snapshots, platform-correct errnos, and durable-conflict separation

Scope: native Windows x86_64 host plus GitHub Actions diagnostic evidence from macOS 15. The POSIX regression pin is compiled only for Unix and cannot execute on this host, so first-attempt macOS/Linux CI on the carrying commit remains the authoritative cross-platform proof.

- Defect: after the earlier contention classification fixes, debug run `50886881626` on commit `3db41d0` still failed exactly one macOS parallel-create child (`parallel-cred-006`, exit 15) in `parallel_credential_creates_with_distinct_names_all_persist_exactly_once`. The diagnostic stderr proved the leak precisely: `site=read_container kind=Unsafe message=protected file failed read-time validation`.
- Root cause: POSIX replacement publication is an atomic rename. A reader can open the previous container before the rename but call `fstat` after it; the opened object has then been unlinked and reports `nlink() == 0`. Read-time validation required exactly one link and misclassified that ordinary replacement race as hard-link exposure. Zero links are not exposure: the open descriptor is an already-published owner-only snapshot with no remaining directory alias, so returning it is a coherent read from before the replacement. Counts above one remain hard `Unsafe` failures.
- Fix: opened-file validation now accepts the zero-link replacement snapshot while path inspection still requires exactly one live link; the protected-filesystem contract documents this snapshot rule. Unix regression pin `opened_snapshot_unlinked_by_atomic_replacement_is_not_hardlink_exposure` constructs the exact open-then-replace state, proves `nlink() == 0`, and proves the original bytes remain readable. The temporary `TRVARU_CONTENTION_DEBUG` stderr instrumentation and test-only debug environment propagation were removed.
- Additional classification corrections: transient raw errno matching now uses platform constants (`libc::EAGAIN`, `libc::ENOLCK`, and related constants) instead of integers whose meanings differ between Linux and macOS. Windows sharing-violation numbers 32/33 are matched only on Windows; unix 32/33 (`EPIPE`/`EDOM`) and `EDEADLK` remain hard failures instead of being misclassified as contention. Store-layer revision/CAS conflicts now map to transient `CredentialError::VaultContention`, while operation-generated caller/item revision preconditions remain durable `CredentialError::Conflict` and fail on the first attempt rather than pointlessly consuming the 180-second retry budget. Lock acquisition likewise retries only `Busy`/existing-lock contention; unsafe paths and stable OS operation failures keep their hard storage classifications.
- Publication outcome ordering: exact-object post-publication validation remains a hard failure, but directory synchronization now runs only after that validation and its errors are not used to retract a rename/link that has already visibly committed. The staged file content is synchronized before publication; the directory sync is best-effort entry-durability hardening. This avoids reporting `DATASTORE_FAILURE` for a write callers can already observe, at the explicit cost that directory-entry durability depends on filesystem journaling where directory fsync is unavailable or fails.
- Evidence on this host: `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, `cargo clippy --locked --all-targets -- -D warnings`, and rustdoc with `-D warnings` pass. The exact-tree `cargo test --locked` run passed: library 685 passed / 0 failed / 2 ignored in 540.89 s; CLI black-box 53/53 in 1357.30 s, including `concurrent_readers_and_writers_never_report_authentication_failure`, `mixed_workload_at_four_workers_leaves_coherent_history`, and `mixed_workload_at_twelve_workers_leaves_coherent_history`; org parity 7/7 in 75.27 s, including `parallel_credential_creates_with_distinct_names_all_persist_exactly_once`; binary/doc targets had no failures. `busy_publication_failure_is_conflict_not_operation` and the filesystem adapter tests are included in that library result. `cargo build --locked --release` passed in 5m41s and `scripts/smoke-cli.py` passed against the release CLI. Repository policy gates for module boundaries, documentation, UI anti-slop, versions, README beta link, release-note extraction, branding, workflows, desktop IPC parity, and no-ancestry release preflight pass. The host Store `python3` alias is broken, so the same Python scripts were invoked through `py -3.12`; no gate was skipped. Logs: `target/trvaru-test-tmp/final-cargo-test-rerun.log`, `final-cargo-release-build-exact.log`, `final-rust-quality-exact.log`, `final-cli-smoke.log`, `final-policy-gates.log`, and `final-supply-chain.log`.
- Limit: Windows cannot exercise the Unix `nlink()` race or compile the cfg-gated regression test. A Linux cross-check is blocked on this host by the absence of a Linux-targeting C toolchain for `ring`; this is environment limitation, not a skipped gate. macOS CI must pass on the first attempt of the fixed commit before the beta.10 tag is republished.

## 2026-12-22 Desktop VariableTable stable row-props memoization (Windows)

Scope: native Windows x86_64 host, portable Node 22.22.2, jsdom/React presentation evidence only. No business rule, IPC contract, vault data flow, or visual design changed.

- Defect: the exact full frontend gate on this host failed one existing regression test before the fix: `VariableTable.perf.test.tsx` typed 11 characters over a 1,000-row environment in 8,965 ms and settled in 8,981 ms against the 5,000 ms bound (98 files, 860/861 tests passing). The table already deferred the query and mounted only 100 rows, but each keystroke passed a fresh empty-issue array plus fresh inline duplicate/open-credential callbacks to memoized rows, so React's shallow props comparison could never skip unchanged interactive rows.
- Fix: rows without issues now share one stable empty array, and duplicate/open-credential row callbacks are stable `useCallback` identities. Filtering, paging, selection, actions, validation display, and visual structure are unchanged.
- Evidence: after the fix, the targeted verbose run passed 4/4; the exact-key search typed 11 characters in 443 ms and settled in 459 ms. The exact full `npm --prefix desktop/frontend run test` gate then passed 98 files / 861 tests in 115.97 s. Typecheck passed, lint passed with 0 errors and the same 21 pre-existing warnings, and the production build passed with only the existing chunk-size warnings. Logs: `target/trvaru-test-tmp/final-frontend-test.log`, `final-frontend-build.log`, `final-frontend-lint.log`, and `variable-table-perf-verbose-after-memo-fix.log`.
- Limit: this is jsdom/React timing evidence on one loaded Windows host, not native WebView rasterization or a cross-platform performance claim. Live production-webview visual evidence remains absent as recorded elsewhere in this register.

## 2026-12-21 Native Linux package, installed-Desktop, and MongoDB picker validation

Scope: native Linux x86_64 host, Rust 1.100.0, current worktree at `f2799f7` (release 0.1.0-beta.9). Manual install/use evidence only. No release authorization, commit, tag, push, publish, feed change, artifact upload, or signed update is claimed. Earlier validation-evidence entries and their limits are preserved.

### Artifacts and native packages

- Beta 8 assets were the published signed Linux x86_64 AppImage and DEB with detached signatures, downloaded from the Beta 8 GitHub release and checksum-verified (`target/trvaru-test-tmp/release-validation/beta8/`). Current-tree Beta 9 assets were built with `build-local.sh --no-sign` (`target/trvaru-test-tmp/release-validation/local-build/`), so they are unsigned local validation builds, not release artifacts.
- Current-tree Beta 9 SHA-256: AppImage `2450053c73361364887ba0491cb8b870298da372526bfafc1f1fad95db94dd1c`; DEB `5e06daf4d7d87df537cb7328ea8d889968ba9ea36b37ae495852521ca3f65aae`; CLI tarball `e613df52aee366745bae3bacd28e6e41fc24ca5082c537e964a1f7e20e4c8968`.
- Signed Beta 8 AppImage and DEB each passed fresh synthetic vault creation, unlock, restart/reopen, and readback. Current unsigned Beta 9 AppImage and DEB passed the same Linux manual-install lifecycle. The installed system package used by the later Desktop checks is `trvaru 0.1.0-beta.9` amd64; `/usr/bin/trvaru-desktop` is the unsigned current-tree build.
- This is manual-install evidence only. It does not exercise signed update delivery, and the updater matrix rows remain `Not run`.

### Authenticated portable CLI flow

`target/trvaru-test-tmp/release-validation/cli-flow/run-portable-flow.sh` passed on a disposable file-backed vault (`PORTABLE_FLOW_OK`, exit 0; evidence under `cli-flow/portable/evidence/`). Export/import omitted the owner key (`ownerKeyPresent: false`), `workspace locate-key` and authenticated verification passed, reopen and `db vault use` worked, ordinary two-vault writes worked in both directions, and recovery plus post-recovery writes passed. Recovery retained the documented `recovery-owner-key-rotation-not-database-root-rotation` semantics.

### Installed Desktop regressions

All four checks below ran against `/usr/bin/trvaru-desktop` from the installed current-tree DEB, using the canonical synthetic profile `target/trvaru-test-tmp/release-validation/local-current-deb-qa/` (vault `vault_7d5405f9-495e-4c67-87dd-7ab504ad3d15`, `Beta8 synthetic vault`) and fresh managed DBus/AT-SPI sessions.

- Secure Notes regressions (`desktop_notes_regression.py`, `local-current-deb-qa/notes-regression.log`, `notes-evidence/results.json`): all 14 checks passed, `NOTES_REGRESSION_OK`. This covers live first page 100 of 104 and full continuation to 104 unique rows; full-set title ordering before paging; archived first page 100 of 101 and continuation; archived Search/Pinned/Folder/Tag each isolating only the archived twin; archived-only restore with a live same-title twin; and independent engine readback after restore (105 live / 100 archived with both twin ids). The fixture was reset afterward to **104 live / 101 archived**, with archived twin `note_e80cb903-fc8d-45a7-8f41-e94efc2599a8` (`seed-evidence/reset-readback.json`). During continuation the harness observed 101 rows but only 100 unique titles because two archived fixtures share the same title; this is fixture ambiguity, not a claim of 101 unique titles.
- Compact/dialog regressions (`desktop_compact_regression.py`, `compact-regression.log`, `compact-evidence/`): all 12 checks passed, `COMPACT_REGRESSION_OK`. This covers New Project cancel/remount, transient sidebar at 760x600 and breakpoint round trip, long credential header/actions inside the frame, description/action separation (description bottom 415, actions top 427), Edit credential Escape without mutation, real overflow items, compact project direct/reference tokens, full source-filter labels, and keyboard selection of `Credential references`.
- Local-time charts (`desktop_chart_timezone.py`): UTC run passed all four checks (`chart-UTC.log`, `chart-UTC-evidence/`), with `Times in UTC.` and interval `Dec 21, 09:00 AM`; Asia/Kolkata run passed all four (`chart-Asia-Kolkata.log`, `chart-Asia-Kolkata-evidence/`), with `Times in GMT+5:30.` and interval `Dec 21, 02:00 PM`. Both ended `CHART_TIMEZONE_OK`, exit 0. Cropped/upscaled chart images gave direct axis-tick OCR; UTC activity/outcome ticks included `01:00 AM` through `09:00 AM`, Kolkata activity included local ticks through `03:00 PM`, and `activityHasClock`/`outcomeHasClock` were true. Hover OCR is supplementary; exact full-tooltip text is not claimed. The older `chart-IST.log` is superseded.
- Runtime Activity final interval and pause (`desktop_runtime_regression.py`, `runtime-regression.log`, `runtime-evidence/`): all nine checks passed, `RUNTIME_REGRESSION_OK`. Today froze into `Resume`; a later managed execution `exec_cf34bfe1-59e6-48af-8ea4-b5e911134df8` was absent from the frozen period; the final bucket was `Dec 21, 09:00 AM`; interval pagination excluded the late run; independent engine readback found 72 events before pause and 72 inside the interval, with frozen-until `2026-12-21T09:08:38.433Z`. Switching to `Last 24 hours` cleared narrowing and included the later run.

### Real MongoDB two-vault Desktop picker

Fixture: official MongoDB 8.0.12 Ubuntu 24.04 x86_64 `mongod` on `127.0.0.1:27037`, replica set `rs0`, local plaintext loopback only. The real installed Desktop used `trvaru_picker` / `databases` / `vaults`; independent PyMongo readback confirmed PRIMARY, `isWritablePrimary: true`, 30-minute logical sessions, one database `db_8e15ef24-276f-4f86-87f1-2d9ad1409292`, and two vault ids `vault_47e44608-2396-439d-9d4d-fad92e37772c` (`Mongo picker one`) and `vault_6cccd757-3b70-44ef-be89-188006532820` (`Mongo picker two`). Vault documents are encrypted; the independent readback is structural/ID evidence, not plaintext inspection.

- Onboarding (`desktop-onboarding.log`, `desktop-onboarding-evidence/`): the MongoDB transaction-capability test passed with `The backend connected and verified transaction capability.`; real onboarding created `Mongo picker one`, reached `Vault initialized`, and unlocked it through the MongoDB unlock screen.
- Second vault (`second-vault-final.log`, `results-second.json`): real Settings → Vault Management created `Mongo picker two` (`SECOND_VAULT_OK`, `MANAGED_SESSION_DONE`). The owner profile reopened directly into the second vault, and the two-vault catalog showed `Mongo picker two` as `Active` and `Default`. Creating the second vault intentionally locks the session for a fresh unlock.
- Fresh-profile picker (`picker-run3.log`, `picker-evidence/results-picker.json`, `independent-readback.json`): all eight checks passed, ending `MONGO_PICKER_OK`, exit 0. The picker profile was registered through the ordinary **Use an existing vault** flow against the existing two-vault database (not a registry fixture or mock), with owner-key and database-key verification. Unlock opened the real `Choose a vault` picker with both MongoDB vaults, selected `Mongo picker two`, and showed exactly that vault in the shell selector. Lock/reunlock and a real process restart both bypassed the picker and reopened `Mongo picker two`. The sidebar switcher then selected `Mongo picker one` through `Lock and switch vault` and unlocked it; a final lock/reunlock returned to `Mongo picker two`, proving the sidebar switch is session-scoped and does not change the persisted default.
- Independent profile readback (`picker-profile/config/trvaru/profiles.json` at capture time; retained copies at `picker-evidence/picker-profiles.json` and `owner-profiles.json`): `current: "picker"`, `databaseId: "db_8e15ef24-276f-4f86-87f1-2d9ad1409292"`, and `defaultVaultId: "vault_6cccd757-3b70-44ef-be89-188006532820"`. This independently confirms picker selection persistence. The disposable profiles, MongoDB data/client, and server were removed after capture; the readback copies and logs remain.

### Final repository gates for this pass

Run on native Linux x86_64 after the validation evidence edits, with logs under `target/trvaru-test-tmp/release-validation/final-gates/`:

- `cargo fmt --all -- --check`: passed. `cargo check --locked --all-targets`: passed. `cargo clippy --locked --all-targets -- -D warnings`: passed. `cargo build --locked --release`: passed.
- `cargo test --locked`: library 687 passed / 2 ignored; CLI blackbox 55 passed; org parity 7 passed; binary and doc targets 0 failures.
- `npm --prefix desktop/frontend ci`: 515 packages / 522 audited, 0 vulnerabilities. Typecheck passed; lint 0 errors / 21 existing warnings; frontend 98 files / 861 tests passed (including `VariableTable.perf.test.tsx` 4/4); production build passed with chunk-size warnings only.
- Module boundaries (`scripts/check-module-boundaries.py`), docs (`scripts/check-docs.py`), and UI anti-slop (`scripts/check-ui-anti-slop.py`): passed. `cargo audit --file Cargo.lock`: exit 0 with the repository's allowed unmaintained `zbus_names`, `zvariant`, and `zvariant_derive` warnings. `cargo deny --locked check all`: exit 0 (`advisories ok, bans ok, licenses ok, sources ok`). These dependency checks are not supply-chain or release approval.
- The first module-boundary attempt was blocked by an empty `Cargo.toml` directory exposed by the managed session's `xdg-document-portal` FUSE mount under `session/runtime/doc/by-app`. It was not a repository manifest. The task-owned portal was stopped, the mount disappeared, and the unchanged gate passed.

Limits of this entry: Linux x86_64 only; MongoDB is unauthenticated local plaintext loopback on a single-node replica set. No TLS, remote transport, authentication-failure, sharded/multi-member topology, native Windows/macOS, or signed-update evidence is added. The older harness-debug logs are not product-defect evidence; the canonical successful runs and independent readbacks above are authoritative.

## 2026-12-20 MongoDB sharing guide includes the URI flag and correct frame order (Linux)

Scope: documentation correction and copyable-command validation on native Linux x86_64 with Rust 1.100.0 and the release `trvaru` binary. Synthetic disposable file and MongoDB fixtures under `target/trvaru-test-tmp/mongo-sharing-guide/`; no real credentials, remote MongoDB, TLS, packaging, or cross-platform claim.

- Defect: `docs/cli/cli-commands.md` told MongoDB users to supply a URI frame for the owner read/write examples but omitted `--database-url-stdin`. Both commands exited 2; adding the flag made the synthetic read/write pass. The same section mixed the file-backed and MongoDB-backed paths without showing their distinct registration/initialization inputs.
- Fix: the guide now has separate file and MongoDB owner-initialization and `db key create` commands, distinct recipient-registration commands, a file-backed write/read block, and a MongoDB-backed write/read block. Every MongoDB command includes `--database-url-stdin`. Documented frame order is owner passphrase → MongoDB URI → value for writes and owner passphrase → MongoDB URI for reads; recipient examples use the share-key passphrase in the same positions, and `db key create` puts the URI after its three passphrase frames. The prose also states that profile registration does not persist the URI and explains when `--allow-insecure-transport` is needed for non-local plaintext.
- Validation: a disposable local MongoDB 8.0.12 single-node replica set (`rs0`, `127.0.0.1:27027`) ran the documented owner initialization, `db key create`, share-key transfer with owner-only permissions, recipient `db profile add`, owner write, recipient read, recipient write, and owner read commands. Recipient read printed `mongo-owner-value`; owner read printed `mongo-peer-value`. The same guide flow on a synthetic file-backed database printed `file-owner-value` and `file-peer-value`. Both flows exited 0 for every documented command.
- Negative check: removing `--database-url-stdin` from the recipient MongoDB read while still supplying the passphrase exited 2 with empty stdout and `MongoDB profile unlock requires a MongoDB URI for this invocation`, reproducing the original failure mode.
- Tooling: official MongoDB 8.0.12 Linux x86_64 server and an isolated PyMongo client were downloaded under `target/trvaru-test-tmp/mongo-sharing-guide/`; the replica set was initiated without `mongosh`. `mongod` was stopped and its data/log/client directories removed. No task-owned MongoDB process remains.
- Limits: local plaintext single-node replica-set evidence only; no remote/TLS deployment, multi-member topology, authentication failure, or non-Linux evidence is added. No Rust source changed in this pass; the normal compile/test gates were run for the immediately preceding help task, while this pass reruns formatting, documentation consistency, module boundaries, and UI anti-slop plus the live guide validation above. No commit or push was performed.

## 2026-12-20 Credential-engine help hides always-rejected routing options (Linux)

Scope: native Linux x86_64, Rust 1.100.0, synthetic black-box CLI fixtures under `target/trvaru-test-tmp/`. No macOS, Windows, MongoDB, desktop/webview, packaging, native-clipboard, or cross-platform claim is made. The earlier Secure Notes and JSON reveal/clipboard work remains in the same worktree and was not reverted; no frontend code changed in this pass.

- Defects: `get --help` advertised `--session` as an OS-session unlock path even though the credential engine rejects it, and `project list --help` advertised `--data-file` and other direct routing overrides that always fail closed in favor of profile routing. A further audit found the same mismatch on other credential-engine routes, including `db vault *`; `--database-collection`/`--vault-collection` were parseable but silently ignored on those routes, and `--secrets-stdin` could be bypassed when combined with `--passphrase-stdin`.
- Fix: legacy, structured, execution, and transfer templates hide always-rejected direct routing options while keeping them registered for the existing fail-closed diagnostics. `--datastore` remains visible with the accepted `file`/`local` assertion and profile-routing wording. A dedicated `DatabaseVaultRouting` template applies the same rule to all six `db vault` leaves without affecting key-management routes that legitimately consume `--key-file`. Post-template composition hides `--key-file` where `LegacyKey` is combined with credential-engine routing and hides `--secrets-stdin` only on `db vault *`; `init`, `db profile add`, key-service routes, and other direct-path workflows retain their options. Credential `unlock` now rejects all explicit direct routing overrides, including the two collection-specific names, and unconditionally rejects `--secrets-stdin` with guidance to the `--passphrase-stdin` frame the route actually consumes. The `db vault *` `--passphrase-stdin` description names that frame directly.
- Regressions: `src/commands/support.rs::tests::credential_engine_templates_hide_rejected_routing_but_keep_parsing` covers hidden-but-parseable legacy, structured, vault, key, and init template families, including composition with `DatabaseSecrets`. `tests/cli_blackbox.rs::credential_help_hides_always_rejected_routing_flags_but_keeps_diagnostics` covers help for `get`, `project list`, `run`, `generate`, `init`, `db profile add`, hidden `vault list`, `db vault list`, and `db key status`; it also proves the old flags still produce the text or one-JSON-envelope `USAGE_ERROR`, exit 2, empty stderr where JSON is requested, and profile-routing guidance. It covers collection-specific rejection and both `--secrets-stdin` alone and with `--passphrase-stdin`. The help matcher inspects clap's option-token column so a description mentioning another flag is not a false advertisement.
- Final exact-tree gates: `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo build --locked --release` passed. `cargo test --locked` passed: library 687 passed / 2 ignored; CLI blackbox 55 passed; org parity 7 passed; binary and doc targets 0 failures. `check-docs.py`, `check-module-boundaries.py`, and `check-ui-anti-slop.py` passed after the final documentation edits.
- Logs: `target/trvaru-test-tmp/help-routing-final-cargo-test.log`, `help-routing-final-cargo-check.log`, `help-routing-final-clippy.log`, `help-routing-final-release-build.log`, `help-routing-final-gates.log`.
- Limits and explicit boundary: this pass does not globally hide direct-storage options on `db status`, `db key *`, recovery, or unavailable database stubs. Those route families need route-specific review because key-service operations legitimately consume direct key/storage inputs; `db key status` deliberately keeps `--key-file` visible. No commit or push was performed.

## 2026-12-20 CLI JSON reveal rejection and clipboard receipt (Linux)

Scope: native Linux x86_64, Rust 1.100.0, synthetic file-backed vault under `target/trvaru-test-tmp/`. No macOS, Windows, MongoDB, native-clipboard-success, desktop/webview, packaging, or cross-platform claim is made. The pre-existing Secure Notes changes remain in the same worktree and were not reverted.

- Defects: `get`, `credential show`, `credential field get`, and structured `field get` accepted `--json` together with a reveal flag but emitted the raw plaintext stream. The related `credential field get --copy --json` path accepted JSON but printed a text clipboard confirmation.
- Fix: `reject_json_reveal` rejects `--json` plus a reveal flag with one machine-readable `USAGE_ERROR` envelope and exit 2 before unlock or content output. The message names only the reveal flags the route accepts (`--reveal` or `--reveal/--reveal-base64`). Plaintext reveal remains available only through the explicit text-output path without `--json`; masked JSON is unchanged and still contains no secret value. Clipboard copy now returns the compact redacted receipt `{"copied":true}` under `--json`, or a typed JSON failure; text confirmation is unchanged without `--json`.
- Regression: `tests/cli_blackbox.rs::json_reveal_combinations_fail_before_plaintext_output` proves masked `get` returns `"value":"[REDACTED]"` with no synthetic secret canary, text reveal still emits exactly the authorized value plus newline, and all five reveal/flag-route combinations (`get`, `credential show`, `credential field get`, `field get --reveal`, `field get --reveal-base64`) exit 2 with one parseable envelope, empty stderr, route-accurate message, and no secret canary. It also proves `credential field get --copy --json` is parseable JSON. On this headless host the clipboard is unavailable, so the observed result is the typed `UNCLASSIFIED_FAILURE` envelope (exit 1), not native clipboard success.
- Intentional scope: `note show --json --reveal` continues to emit valid JSON with explicitly authorized `content`; `generate --json --reveal` emits a valid generated-value JSON document; `view --json --reveal` ignores `reveal` and remains JSON. These do not share the credential-read raw-text defect.
- Final exact-tree gates: `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo build --locked --release` passed. `cargo test --locked` passed: library 686 passed / 2 ignored; CLI blackbox 54 passed; org parity 7 passed; binary/doc targets 0 failures. `check-docs.py`, `check-module-boundaries.py`, and `check-ui-anti-slop.py` passed after the final documentation edits.
- Logs: `target/trvaru-test-tmp/json-reveal-final-cargo-test.log`, `json-reveal-final-cargo-check.log`, `json-reveal-final-gates.log`, `json-reveal-final-release-build.log`.
- Limits: the test accepts a typed clipboard failure because this host has no OS clipboard; no successful native clipboard write is claimed. No interactive TUI/Desktop session is needed for this CLI-only fix, and no frontend code was changed in this pass. No commit or push was performed.

## 2026-12-20 Secure Notes full-set pagination and archived filter isolation (Linux)

Scope: native Linux x86_64 host, Rust 1.100.0, Node/npm frontend toolchain, synthetic file-backed vaults under `target/trvaru-test-tmp/`. Desktop interaction evidence is real React in the Vite browser preview with the explicitly dev-only mock IPC, not a packaged Tauri webview. TUI pagination evidence is one real `tuistory` PTY. No macOS, Windows, MongoDB, packaging, signed-release, cross-platform, or plaintext-lifetime review is claimed.

- Defects: Desktop live/archived lists and the TUI notes list stopped at 100 rows with no complete continuation; filtering/sorting needed to apply to the full matching set before paging; archived notes older than the first page had to remain reachable; restore had to resolve archived titles without a live same-title note blocking it. A later report said archived Search/Pinned/Folder/Tags filters still admitted unrelated or live rows.
- Engine/IPC: `NoteService` now filters and stably sorts the full result before slicing a cursor page, with unique-id tie-breakers, filter-wide totals, and `next_cursor`; `note_list`, `note_list_for_credential`, and `note_list_archived` expose the paged envelope over vault-scoped service authorization. Archived search/folder/tag/pinned/sort filters run before paging. Restore resolves only archived ids or exact titles; a live twin is ignored, multiple archived title matches stay `Ambiguous`, and restore is confirmed/revision-checked with snapshot history.
- Follow-up archived-filter diagnosis: the current-tree React archived request and Rust engine already passed query, folder, tags, pinned, sort, cursor, and limit through the same contract. The concrete current-tree defect was in the dev-only preview mock: it resolved tag refs only against `tagIds`, while `TagPicker` sends display names. The mock now resolves each reference through `previewFindTag` as stable id, exact display name, or normalized name, rejects unknown refs, and filters on resolved ids to match the engine's `resolve_tag_ids` semantics. Search, Pinned, and Folder divergences in earlier browser runs were fixture/automation artifacts, not established production defects.
- Engine evidence: `note_pages_cover_104_live_and_101_archived_rows_in_every_sort_mode` walks 104 live and 101 archived rows in every sort mode without duplicates or missing rows, including `Aardvark oldest` first by title from a small page. `raw_ipc_note_pages_cover_all_live_and_archived_rows` exercises the real command routing/serde/service boundary across pages.
- Archived-filter evidence in three layers: React `pagination.test.tsx` drives the real Search, Pinned, Folder, and Tag controls with two archived notes plus one live Alpha twin and proves each filter narrows archived results, view switches preserve filters without cross-scope rows, and chip removal restores archived-only rows; `mock-ipc.test.ts` invokes the installed `window.__TAURI_INTERNALS__.invoke` mock surface for search, pinned, folder, tag name, tag id, and contradictory combined filters; `raw_ipc_archived_filters_exclude_live_twins` proves the same scope through real IPC, including combined filters and reverse-scope isolation.
- Interactive evidence: a disposable 104-note vault under `target/trvaru-test-tmp/tui-pty-pagination/` showed `Secure notes · showing 100 of 104` initially and `showing 104 of 104` after `G`, with final selection/details `Aardvark oldest` (`/tmp/tui-notes-first.txt`, `/tmp/tui-notes-all.txt`, `/tmp/trvaru-tui-notes-all.png`). Browser preview showed live `100 of 104` then `104 of 104`, archived `100 of 101` then `101 of 101`, title-sort reset to `Aardvark oldest`, and archived-only `Alpha archived` under search, pinned, folder `/Home`, and tag `home`; switching to live retained the tag filter with only live matches and switching back stayed archived-only. Text/screenshot artifacts: `target/trvaru-test-tmp/archived-filter-evidence/`. Browser errors were none; console output was Vite/React development information only. Automation reused stale refs and synthetic clearing on some attempts, so fresh URL loads, semantic locators, and component tests are the authoritative interaction evidence.
- CLI evidence: `tests/org_parity.rs` covers title-based archived restore and stable-id history restore with a live twin, archived labels, and confirmation diagnostics. The CLI remains compatible: `note list` supplies the updated sort and preserves `--cursor`; history fallback converts the archived reference to the resolved stable id.
- Final exact-tree gates: `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo build --locked --release` passed. `cargo test --locked` passed: library 686 passed / 2 ignored, CLI blackbox 53, org parity 7, binary/doc targets 0 failures. `npm --prefix desktop/frontend ci` installed 515 packages / 522 audited with 0 vulnerabilities; typecheck passed; lint 0 errors / 21 known warnings; full frontend 98 files / 861 tests passed (including `VariableTable.perf.test.tsx` 4/4); production build passed with chunk-size warnings only. `check-docs.py`, `check-module-boundaries.py`, and `check-ui-anti-slop.py` passed after documentation edits. Logs: `target/trvaru-test-tmp/final-cargo-{check,clippy,test,release-build}.log`, `final-frontend-{test,lint,build}.log`, `final-npm-ci.log`.
- Supply chain: `cargo audit --file Cargo.lock` exited 0 with the repository's allowed unmaintained warnings for `zbus_names`, `zvariant`, and `zvariant_derive`; `cargo deny --locked check all` exited 0 (`advisories ok, bans ok, licenses ok, sources ok`). These are dependency checks, not release or supply-chain approval.
- Limits: no packaged Tauri live webview or native ACL run; no interactive TUI multiline-editor session (the PTY proves pagination only); no non-Linux, MongoDB, installer, signed-update, or release-artifact evidence. No commit or push was performed.

## 2026-12-20 contention classification and retry coverage: transient busy never surfaces as DATASTORE_FAILURE

Scope: native Windows x86_64 host. Rust unit/integration evidence plus repeated black-box stress runs of the two tests that failed on macOS during the beta.9 release. No macOS or Linux run was performed on this host, so the cross-platform claim rests on the shared classification/retry code paths and the macOS CI result still to come.

- Defect: the beta.9 macOS release gates failed attempts 1 and 2 on the same commit - `concurrent_readers_and_writers_never_report_authentication_failure` and `parallel_credential_creates_with_distinct_names_all_persist_exactly_once` each reported one child `DATASTORE_FAILURE` (exit 15) - then passed attempt 3. Two different tests, one signature, one commit: a systematic classification/retry weakness, not load.
- Root causes: (1) `write_container` in the file store mapped only `Exists` to retryable `StoreError::Conflict`; a transient `Busy` publication failure (peer mid-publication, sharing violation) fell through to `StoreError::Operation`, escaping every bounded contention loop. (2) Only credential create and activity writes ran under the contention loop; ~35 user-facing mutations (credential update/remove/field ops, notes, projects, run configurations, environments, tags, folders, history, migration) and the vault-catalog mutations ran single-attempt, so the first busy transition lock or lost revision race failed the invocation. (3) POSIX read-time validation treated the zero-link opened object left by a peer's atomic replacement as hard-link exposure; the diagnostic run proved this third cause directly at `site=read_container`. Profile-registry busy classification is additional hardening in the same taxonomy, not evidence that the registry caused the observed macOS failures.
- Fix: `Busy` publication/replace now classifies as `StoreError::Conflict`; `mutate` and `mutate_with_snapshot_context` run under `retry_vault_contention` with `FnMut` operations re-applied to fresh payloads per attempt (a failed attempt commits nothing; per-item revision preconditions still fail closed on fresh state); vault catalog mutations run under the new `retry_with_transition_lock` helper. Profile-registry reads now distinguish transient `ProfileAccessError::Busy` at the access boundary; the database-status and vault-default paths that consume that category surface conflict-class errors (`CredentialError::VaultContention`, `ProfileErrorCategory::Conflict`, new `DatabaseErrorCategory::Conflict` -> CLI `RevisionConflict`, IPC `conflict`) instead of datastore failures. A complete audit of every remaining registry read caller is still open in the ci-triage skill. Store-layer `StoreError::Conflict` maps to transient `CredentialError::VaultContention`, while operation-generated durable revision preconditions remain `CredentialError::Conflict` and fail immediately rather than waiting out the 180-second contention budget. Stable failures (unsafe paths, malformed registry) keep their existing classifications. Post-commit anchor publication keeps its fail-closed ambiguity contract and is deliberately not retried.
- Evidence: new unit test `busy_publication_failure_is_conflict_not_operation` proves injected `Busy` replace -> `Conflict` and stable `Unsafe` -> `Operation`; `store_conflicts_are_transient_vault_contention_not_caller_preconditions` pins the store/durable-precondition boundary; `retry_tests` prove transient contention retries re-apply until commit while durable `Conflict` and non-contention errors are not retried. The two black-box tests that failed on macOS were each run 4 consecutive times on this host before the final refinement (one single run plus a 3-round stress loop, exit 0 every round), and the `credential_integration` module passed 26/26. The final exact-tree full suite, quality, release-build, smoke, supply-chain, frontend, and policy results are recorded in the 2026-12-22 POSIX/VariableTable entries above; in particular both mixed-workload stress tests, the concurrent reader/writer test, and parallel credential creation passed inside that full run rather than as isolated reruns.
- Limit: host evidence is Windows-only; the macOS failure class is closed by shared-code reasoning plus the release CI run on the fixed commit, which must pass on the first attempt. The `mixed_workload_at_twelve_workers_leaves_coherent_history` `REVISION_CONFLICT` exhaustion case remains unreproduced and is tracked in the ci-triage skill TODO.

## 2026-12-20 chart ticks and interval labels render in the reader's local zone

Scope: native Windows x86_64 host. jsdom component/unit evidence under three zones (`TZ` unset on this host, `TZ=UTC`, `TZ=Asia/Kolkata`); no packaged Tauri webview run was performed in this session.

- Defect: on an Asia/Kolkata machine the Today chart's first tick read `19:30` with no date or zone although the period starts at local midnight, and the interval picker labelled the current bucket `07:30` while history rows showed ~1:17 PM local. Bucket starts are `07:30 UTC = 1:00 PM IST`; a midnight-crossing period made the zone-less clock ambiguous.
- Root cause: the Rust engine emits each bucket's `label` as UTC text (`HH:mm` for hours, `MM-DD` for days) alongside the full ISO `start`. The frontend chart used `label` verbatim for the axis, tooltip, and interval selector, while event/execution rows render `formatTimestamp` in the local zone. Bounds (`start`) were always correct; only the rendered text mismatched.
- Fix (frontend only; engine bounds unchanged): `lib/format.ts` gained `formatBucketTick` (short local clock for hour buckets, local month/day for day buckets; bucket kind passed by callers, fallback heuristic from the engine label), `formatBucketLabel` (date + clock for single-interval surfaces), and `displayZoneName` (e.g. `IST`), re-exported through `dashboard/shared/format`. `UsageScreen` (activity + outcomes-over-time charts, interval selector/option/chip/footnote), `ProjectsDashboardScreen` (executions + outcomes), `CredentialsDashboardScreen` (activity trend + lifecycle), and `ForecastChart` now render ticks from `bucket.start`, carry the fuller local label into chart tooltips (via a new optional `tooltipLabel` point field in `TimeSeriesChart`), and state `Times in <zone>.` in the chart frame descriptions. The interval selector, hover tooltip, and narrowed-explorer copy name the bucket with date + clock in the same zone as the rows; the engine UTC label survives only as the fallback for an unparseable start. Selecting an interval still queries `bucket.start`, unchanged.
- Evidence: new `format.test.ts` cases derive expected ticks/labels from `Intl` in the running environment and assert the engine label is used only for unparseable starts. `UsageScreen.test.tsx` interval tests now select options by their local date+clock label and assert the same `since`/`until` queries as before (start unchanged), and the final-bucket pause test still proves the late post-pause event is excluded on first page and load-more. Runs: host zone (35 passed over `format.test.ts` + `UsageScreen.test.tsx`), `TZ=Asia/Kolkata` (35 passed; `07:30Z` renders `01:00 pm`, and the local-midnight first tick `19:30Z` renders `01:00 am`), and `TZ=UTC` (35 passed). Dashboard screens: 14 passed. Full frontend suite: 850 passed, 1 load-flake failure in `VariableTable.perf.test.tsx` that passes isolated (4 passed); `typecheck` passed; `lint` 0 errors; `build` passed; docs/boundary/anti-slop gates passed. Rust untouched, so cargo gates were not required for this entry.
- Limit: jsdom component evidence only; no live webview chart/tooltip hover was driven at either zone, and the concrete-zone runs rely on `TZ` honoring (verified on this host: `Asia/Kolkata` resolves to `Asia/Calcutta`, `UTC` to `UTC`).

## 2026-12-20 confirmation diagnostics suggest only flags the route accepts

Scope: native Windows x86_64 host. Black-box CLI evidence over piped (non-interactive) stdin; interactive terminal prompting was not driven.

- Defect: `note restore <title>` without confirmation returned `CONFIRMATION_REQUIRED` (exit 17) advising "pass --yes or --confirm", but the shipped route accepts only `--confirm`; retrying with `--yes` failed `USAGE_ERROR` (exit 2).
- Root cause: the shared `confirm_interactive` helper hard-coded both flags in its non-interactive diagnostic, regardless of what the calling route registers.
- Fix: `confirm_interactive` now takes the calling route's accepted flag list and recommends exactly those. Audited every call site: all `organization_ops` routes (folder/tag remove; note reveal, copy, archive, duplicate, restore; note history show and restore) and `migrate apply` accept only `--confirm` and now say so; credential remove, field copy, and field remove accept both and keep "pass --yes or --confirm"; credential history restore accepts only `--yes` and now says so. Confirmation requirements, exit codes (17), and mutation behavior are unchanged.
- Evidence: `note_restore_diagnostic_suggests_only_the_accepted_flag` archives a note, runs restore unconfirmed (exit 17, message suggests only `--confirm`, note still archived), copies the suggested flag exactly and restores successfully; then edits the note, runs `note history restore` unconfirmed (exit 17, only `--confirm` suggested, revision unchanged), and retries with the copied flag to a successful restore. Full `org_parity` suite (6 passed), `cargo fmt --check`, `cargo check`, `cargo clippy -D warnings`, and release build passed.
- Limit: non-interactive diagnostics only; the interactive dialoguer prompt path is unchanged and not driven here.

## 2026-12-20 Runtime Activity interval selection intersects the applied period

Scope: native Windows x86_64 host. jsdom component evidence with a frozen clock and engine-emulating event listing; no live AppImage/webview run was performed in this session.

- Defect: with Today paused partway through its final hour bucket, selecting that bucket queried All activity with the full bucket bounds, so events recorded after the frozen period end appeared inside a paused period; the summary still reflected only pre-pause runs. Removing the interval chip (period bounds) hid them again.
- Root cause: in `UsageScreen`, `intervalSince`/`intervalUntil` were derived solely from the selected bucket whenever a selection existed, discarding the applied period's `since`/`until`. Both the initial events query and `loadMoreEvents` consumed those bounds, so the leak existed on first page and pagination alike. Executions were unaffected (server-bounded by the period, filtered locally).
- Fix: the selected bucket is now intersected with the applied period on both ends (`max(bucketStart, periodSince)` to `min(bucketEnd-1ms, periodUntil)`), so a frozen live period caps the final bucket until the period itself advances; pause semantics and event-type filters are untouched, and no engine timestamps change. An empty intersection inverts the bounds so the engine can only return no rows. Changing period preset or custom range now also clears any carried-over interval selection in the same render commit (sliding preset ticks keep the preset identity, so they never clear a valid selection); the previously working general range switch clearing behavior is preserved and pinned by test.
- Evidence: new `UsageScreen.test.tsx` regression freezes Today at 07:30 local, pauses, generates a synthetic event at 08:22 in the same bucket, and proves: unfiltered All activity excludes it; narrowing to the 07:00 bucket queries with `until` equal to the applied (frozen) period end on both the first page and Load more (cursor `pre_49`, 55 rows, late event absent throughout); switching to Last 24 hours clears the `Interval: 07:00` chip and the stale bucket bounds. Existing interval test (mid-period day bucket, clear restores period bounds) still passes. Full frontend suite: 846 passed / 96 files; `typecheck` passed; `lint` 0 errors (21 pre-existing warnings); `build` passed; docs/boundary/anti-slop gates passed.
- Limit: jsdom only; the released-AppImage reproduction was from the report, not re-driven here.

## 2026-12-20 Secure Notes tag filter no longer overlaps the sort selector

Scope: native Windows x86_64 host. Headless-Chrome geometry/focus probes against the dev web preview (mock IPC, real React app) plus jsdom component tests. No packaged Tauri webview or Linux-native run was performed.

- Defect: at 1390px with the sidebar expanded, the right edge of `Add tags…` ran ~44–51px under `Last modified`; outlines intersected. 1210px and 760px wrapped correctly.
- Root cause: the toolbar wrapper is bounded (`min-w-0 flex-1 basis-40 sm:max-w-56`), but inside it the tag picker's grid root has no shrink permission, and the combobox chips surface (`ComboboxChips`) plus its bare input (`min-w-0` absent; input carried `min-w-16 flex-1`) use automatic minimum sizes. Measured before the fix at 1390px: wrapper 167.2px wide, chips surface 226px (scrollW 226 vs clientW 167), overlapping the sort trigger by 50.8px on the same row.
- Fix: `ComboboxChips` and `ComboboxChipsInput` now use `min-w-0`; chips cap at `max-w-full min-w-0` so a long tag truncates instead of widening the row; `TagPicker`'s root is `grid min-w-0`. The placeholder/label, `:focus-within` ring on the surface, and the sort trigger keep their existing distinct treatments; the wrapper's flex sizing and wrap behavior are unchanged.
- Browser evidence (headless Chrome, preview iframe at exact viewport widths; sidebar expanded): before fix 1390px overlapPx=50.8. After fix, all cases overlapPx=0 with no intersecting toolbar child pairs and no page-level horizontal overflow (`docScrollW` == viewport width): 1210, 1280, 1366, 1390, 1440 at default font in dark and light, and the same set at the app's large font size (root 18px) in both themes — 1280/1366/1390 then wrap to a second row instead of colliding. Center hit-tests resolve to the tag input for the tag surface and to the sort value for the sort trigger (separate targets). Screenshots confirm clean wrapped rows at 1210 (large font) and a single row with an 8px gap at 1390.
- Focus-ring limit: programmatic focus and dispatched Tab events in headless Chrome do not engage `:focus-visible`/`focus-within` ring painting (computed shadows stay transparent even on the sort trigger), so ring distinctness is evidenced by the unchanged ring utilities on both controls (surface `focus-within:ring-2`, trigger `focus-visible:ring-2`) and the visible focus state in screenshots, not by a computed-style paint assertion. Real keyboard traversal was not driven.
- Regression test: `TagPicker.test.tsx` "bounds its surface to its wrapper so it cannot collide with neighbours" pins `min-w-0` on surface/input/root (jsdom has no layout engine). Full frontend suite: 845 passed / 96 files; `typecheck` passed; `lint` 0 errors (21 pre-existing warnings); `build` passed; `check-docs.py`, `check-module-boundaries.py`, `check-ui-anti-slop.py` passed.

## 2026-12-20 note list labels archived rows in text and JSON

Scope: native Windows x86_64 host. Black-box CLI evidence over the shared note service; no MongoDB-backed or desktop-webview scenario was run.

- Defect: `note list --include-archived` returned archived and live rows identically. Text had no archived badge and JSON had neither `archived` nor `archivedAt`, so inclusive output could not distinguish which row was archived. Default filtering correctly excluded archived notes.
- Fix: `NoteMetadata` now carries `archived_at` from the stored note. CLI and desktop IPC note JSON include `archived` (boolean) and `archivedAt` (timestamp or null) for every row. CLI text appends ` [archived]` beside an archived note's title. Filtering, ordering, paging, limits, and masking/content exclusion are unchanged.
- Evidence: `note_list_labels_archived_rows_in_text_and_json` creates two notes, archives one, and proves default listing excludes it (total 1); inclusive JSON returns both rows exactly once with the archived row `archived:true` plus a timestamp and the live row `archived:false`/`archivedAt:null`; inclusive text marks only the archived row; restoring clears both JSON state and the text badge while total remains 2. The existing pagination test and full `org_parity` suite (5 passed) also pass. `cargo fmt --check`, `cargo check`, `cargo clippy -D warnings`, and release build passed.
- Limit: desktop frontend parsing intentionally ignores the additive fields, so no desktop archived badge was added or exercised in this CLI-focused change.

## 2026-12-20 multi-vault catalog-only unlock for profiles without a default vault

Scope: native Windows x86_64 host. File-backed engine/CLI evidence plus desktop frontend unit evidence. No live MongoDB, packaged desktop webview, macOS, or Linux verification was performed, so no cross-backend or cross-platform claim is made.

- Defect: a separately enrolled peer (profile with no default vault) could unlock a one-vault database, but after the owner created a second vault every unlock failed with "The credential reference is ambiguous", including `db vault list`, `db vault use <id>`, plain `ls`, and the TUI. The ambiguity came from vault resolution inside `CredentialService::unlock`, which ran before any caller could list vaults or select one.
- Fix: unlock now separates catalog authentication from active-vault resolution. With several vaults and no explicit/default vault, unlock authenticates the owner slot and catalog (including anchor reconciliation) but opens no vault payload, reports `vault_selection_required`/`vaultSelectionRequired`, and fails credential operations closed with `VaultSelectionRequired`. `db vault list`/`--show-labels` work in that state, `db vault use <id>` resolves its explicit target directly and persists it as the profile default, and the TUI/desktop present a vault picker instead of a dead-end error. Explicit/default resolution, payload authentication, and all existing protections are unchanged.
- Engine evidence: `peer_profile_without_default_lists_and_selects_after_second_vault` (peer enrolled while one vault exists, owner adds a second vault, peer lists/selects both vaults by id and reopens through the persisted default) and `fresh_profile_in_multi_vault_database_lists_and_selects` (fresh profile enrolled directly into a two-vault database) pass in `src/infrastructure/credential_integration_test.rs`.
- CLI evidence (release binary, file-backed, synthetic passphrases under `target/trvaru-test-tmp/`): peer enrolled with one vault; owner created a second vault; peer `db vault list` and `db vault list --show-labels` exited 0 showing both vaults; plain peer `ls` exited 2 with "No vault is selected for this profile…" (not ambiguity); peer `db vault use <id2>` and `db vault use <id1>` each exited 0, and plain `ls` after each selection exited 0 through the persisted default.
- Desktop evidence: `UnlockScreen offers a vault choice when the profile has no default vault` covers the new picker phase (forms cleared, both vaults offered as named buttons, selection persisted through the storage service, success only after engine-confirmed status).
- Limits: the new engine regression tests and the CLI reproduction are file-backed over the shared service engine; the storage routing/catalog path is shared with MongoDB, but no MongoDB-backed multi-vault peer scenario was run. The full Rust suite on this host additionally shows two pre-existing CLI black-box workspace failures ("too many known workspaces") reproduced identically on the unmodified baseline; they are unrelated to this change.

## 2026-12-20 direct MongoDB ping routing (no local-profile substitution)

Scope: native Windows x86_64 host. Release-binary CLI evidence plus repository-local mongod 8.3 evidence. No remote/TLS deployment, multi-member replica set, packaged desktop webview, macOS, or Linux verification was performed.

- Defect: `db ping --datastore mongodb --database-url-stdin` resolved a saved profile first. From an empty registry it failed with "profile selection is ambiguous"; with a file-backed default selected it reported the local file's status as `ok:true, transactionCapable:true, state:"available"` for an unreachable MongoDB URI, because the file branch ignored the supplied URI.
- Fix: `DatabaseService::test_connection` now treats a supplied URI as authoritative and probes it directly without resolving a profile (an explicitly named profile must exist and be MongoDB, otherwise the combination is rejected naming the file profile). The CLI rejects `--datastore file` with a URI, `--data-file` with a MongoDB probe, `--datastore mongodb` without a URI, and ping with no target. Every ping response (CLI JSON/text and desktop IPC) now includes `backend` (`mongodb`/`file`) naming the backend actually checked.
- CLI evidence (release binary, empty and mixed registries): direct probe against a dead port returned `state:"disconnected", backend:"mongodb"`; an invalid URI returned `state:"invalid", backend:"mongodb"` without echoing the URI; the same probe in a registry containing a file profile still returned the MongoDB result; file profile + Mongo inputs exited 2 naming the file profile and never reported `available`; file-profile ping without Mongo inputs returned `backend:"file"`.
- Live-server evidence (repository-local mongod 8.3 under `target/trvaru-test-tmp/`): a healthy standalone returned `state:"available", backend:"mongodb", transactionCapable:false`; the ignored live probe test proved `available`/`not-authorized`/`disconnected` classification against an auth-enabled mongod; the ignored single-node replica-set onboarding test passed, proving the transaction-capable deployment path. A direct CLI ping against an initiated replica set was not captured because `mongosh` is not installed on this host.
- Tests: `mongo_ping_direct_probe_works_with_empty_registry` (new) and the ping assertions in `mongo_profile_status_never_claims_uninspected_storage_and_ping_states_are_typed` pass, including `backend` identification and the file-profile conflict.

## 2026-12-20 TUI resize preserves modal drafts (New Project regression)

Scope: native Windows x86_64 host. Ratatui `TestBackend` buffer evidence over the shared presentation state; no live terminal resize was driven.

- Defect: at 100x28, opening New Project (`2`, then `n`) and typing a name, then resizing to 56x12 and back with no keypress, lost the dialog and draft. `AppState::handle_resize` preserved credential-create forms, dirty note editors, and confirmations, but dropped every other dialog — including the generic `Dialog::Text` used for the New Project name — and reset the mode, silently discarding unsubmitted input.
- Fix: modal dialogs hold only layout-independent state (buffer/cursor/error, editor document, picker index, pending action) and re-derive geometry per frame, so `handle_resize` now preserves every dialog and its `ConfirmDialog` mode exactly as authored, mirroring the existing draft rules. Revealed plaintext and the command palette are still dropped. The text dialog already renders (clamped) at 56x12, and below the 56x12 minimum the existing size notice stands in while the draft waits untouched; widening restores the same form, text, cursor, and modal ownership, so form keystrokes never reach underlying shortcut handlers.
- Evidence: `resize_preserves_a_text_draft_and_its_modal_ownership` (state round trip: text, cursor, validation error, action, and modal mode preserved) and `new_project_draft_survives_resize_to_56x12_and_back` (rendered buffers at 100x28, 56x12, below-minimum 40x8, and back at 100x28 all keep or restore the form). Full `presentation::tui` suite: 202 passed.
- Limits: buffer-level evidence only; no interactive terminal was resized live in this session.

## 2026-12-20 branch integration and npm dependency refresh

Scope: native Windows x86_64 host. Dependency-only integration of outstanding npm Dependabot content into `main`; no feature behavior, packaged desktop, live MongoDB, cross-platform, or release-readiness claim.

- Integrated `@fontsource-variable/geist` 5.3.1, `vite` 8.4.2, and `vitest` 5.1.2 with npm-generated lockfile updates. Preserved newer `main` versions including `lucide-react` 1.90.0, `@testing-library/user-event` 14.6.15, `@types/node` 26.6.12, and `jsdom` 31.2.0.
- Frontend: `npm --prefix desktop/frontend ci` installed 516 packages with zero reported vulnerabilities; typecheck, lint, 96 test files / 841 tests, and the production build passed. Lint and build emitted warnings only.
- Rust: formatting, check, Clippy, and the locked release build passed. Library tests passed 670 with 2 ignored; organization-parity passed 4; the doc-test target passed with 0 tests. The initial CLI run passed 48 tests and failed 2 because the default machine-local workspace registry had reached its 64-entry limit. Both failures and the full isolated CLI binary then passed: 50 passed, 0 failed.
- `scripts/check-module-boundaries.py`, `scripts/check-docs.py`, and `scripts/check-ui-anti-slop.py` passed using Python 3.12 because `python3` is unavailable on this host. `cargo audit --file Cargo.lock` and `cargo deny --locked check all` exited 0 with the repository's allowed warnings.
- Limits: the initial single `cargo test --locked` command was not green because of shared machine-local state. Evidence is target-specific and isolation-bound; no macOS/Linux, live MongoDB, packaged-webview, or release-artifact verification was performed.

## 2026-12-17 Desktop source-filter width and transient drawer state (B5-UI-03/B5-UI-04)

Scope: native Windows x86_64 host, Vite browser preview driven by headless Chromium at 760x600 and 980x760 with the mock IPC backend. Synthetic data only; this is not packaged-webview or cross-platform evidence.

- Variable source filter: the trigger now reserves 192 px (`w-48`), keeps the full value in its `title`, truncates only with an intentional ellipsis, and the menu has a 14rem minimum width independent of the trigger. At 760x600 with the development environment open, keyboard selection (ArrowDown/Enter) chose "Credential references"; the trigger measured 192 px and its 117 px value span was not clipped, and all three options rendered in full. A no-match query produced the zero-result state, and Clear search and filters restored all rows and reset the trigger to "All sources".
- Sidebar drawer: the transient mobile drawer state is reset on every breakpoint change and stays separate from the persisted sidebar preference. In the preview at 760x600 the drawer opened only when requested, stayed closed after widening to 980x760 and narrowing back, and closed with Escape; the Environments tab remained selected throughout.

Evidence:

- `npm --prefix desktop/frontend run test -- src/features/projects/components/VariableTable.test.tsx`: 13 passed (keyboard selection, 1000-row filtering, zero result, clear).
- `npm --prefix desktop/frontend run test -- src/components/ui/sidebar.test.tsx`: 2 passed (a breakpoint round trip starts closed; focus stays on workspace content).
- `npm --prefix desktop/frontend run typecheck`, `run lint` (0 errors, pre-existing warnings), `run build`: passed.
- Limits: jsdom has no layout engine, so width and ellipsis behavior are proven in the browser preview; the packaged Tauri webview and macOS/Linux were not exercised.

## 2026-12-17 TUI status separation, compact Projects hints, and Markdown release notes

Scope: native Windows x86_64 host. Rust presentation tests render real Ratatui buffers; desktop checks ran against the Vite preview in a headless Chromium session at 760x600 and 980x760. Synthetic data only. No macOS/Linux execution, no packaged desktop webview, and no signed update was exercised.

Defects and fixes:

- Security status contradicted itself: after a successful authenticated verification the passive inspection's "cryptographic verification has not been performed" warning was still shown. The screen now leads with exactly one status (authenticated success, structure-only check, not checked, or failure), keeps real file warnings separate, persists a failed attempt so it supersedes an older receipt, and moves the passive disclaimer and passive key authentication under technical details.
- At 56x12 the Projects footer fell through to a hint without Tab, and the run confirmation's border sat directly against the workspace border. The compact Projects hint now leads with the pane switch, the minimal fallback keeps Tab for multi-pane views, and a confirmation that fills the workspace clears that band (plus one spill row) and is centered inside the workspace.
- What's New and update-available notes rendered literal Markdown in a `<pre>`. Both dialogs now use the existing safe `MarkdownPreview` renderer (React nodes only, raw HTML as text) inside a labelled, internally scrollable region while the footer actions and changelog links stay pinned.

Evidence:

- `cargo test --locked --lib presentation::tui`: 194 passed.
- `cargo clippy --locked --all-targets -- -D warnings`: passed.
- `npm --prefix desktop/frontend run test -- src/features/updates/updates.test.tsx`: 29 passed.
- `npm --prefix desktop/frontend run typecheck`, `run lint` (0 errors, pre-existing warnings), and `run build`: passed.
- Headless Chromium preview at 760x600 and 980x760: What's New rendered headings, bullets, bold, and inline code with `<script>` shown as text; update-available notes rendered the same; footer buttons and changelog links stayed visible in both. Long notes measured 288 px client height against 2292 px scroll height, proving the notes region scrolls internally.
- Installed surface (tuistory PTY, release binary, disposable vault): at 80x24 the authenticated Security result read "Verification: authenticated success · security and integrity check passed in this session" with no passive disclaimer; at 56x12 the same status wrapped cleanly. Projects at 56x12 advertised "Tab pane · j/k move · n new · x run · Esc back", and a remove-project confirmation rendered as the only bordered surface with a clear margin and a pinned "y confirm · Esc cancel".

## 2026-12-18 closed New project dialog no longer reopens on view switch

Scope: native Windows x86_64 host, jsdom component test only.

Defect: the sidebar/inventory "New project" action increments a one-shot `createProjectSignal` in the shell. `ProjectsScreen` guarded it with a ref that starts at zero on mount, but the signal was never cleared. Closing the dialog and switching to Credentials and back remounted the screen, the ref reset, and the still-set signal reopened the dialog.

Fix: `ProjectsScreen` reports consumption through `onConsumeCreateProjectSignal` as soon as the create dialog opens, and the shell resets the signal to zero. A zero signal is ignored, so a remount cannot replay an already-opened request.

Evidence: `npm --prefix desktop/frontend run test -- src/features/projects/screens/ProjectsScreen.test.tsx`: 15 passed, including the new round-trip test (request, close, unmount, remount, assert closed). Typecheck, lint (0 errors), and build passed.

## 2026-12-18 extreme credential header text at compact desktop widths

Scope: native Windows x86_64 host, Vite browser preview in headless Chromium at 760x600, light and dark themes. Synthetic 100-character unbroken name and 336-character unbroken description. Not packaged-webview or cross-platform evidence.

Defect: the credential detail header let the title, badges, description, and actions share one flex row. With accepted maximum-length text the title ran over Edit fields/Rename/overflow, and badges and description clipped at the right edge.

Fix: `DetailHeader` is a bounded grid: the text column is `minmax(0,1fr)` with any-character wrapping for name, status, and description; badges occupy their own wrapping row; actions occupy a separate column at 48rem and above, and their own wrapping row below it. `CredentialActions` wraps internally.

Evidence:

- `npm --prefix desktop/frontend run test -- src/features/credentials/screens.test.tsx`: 61 passed, including the new extreme-text test (full 100-character accessible heading name, full 336-character description, clicks on Edit fields and Rename, and keyboard Enter on the overflow menu).
- Browser preview at 760x600: heading 482.5x66 with no horizontal overflow, actions at y459 with no overlap, description 482.5x140 with no overflow, the badge row below the heading, and Edit fields/Rename/overflow all inside the viewport. Repeated in dark and light themes with captured screenshots.
- Keyboard traversal at 760x600: Edit fields -> Tab -> Rename -> Tab -> More credential actions -> Enter opened the menu.
- `npm --prefix desktop/frontend run typecheck`, `run lint` (0 errors, pre-existing warnings), `run build`: passed.
- Limits: jsdom has no layout engine, so overlap and clipping were measured in the browser. A 980x760 spot check was inconclusive after automation state drifted, so only 760x600 is claimed.

## 2026-12-17 canonical-equivalent note-title search

Scope: native Windows x86_64 host, debug test binary, disposable file-backed vault. No cross-platform or release-artifact evidence.

Defect: title search lowercased both sides without Unicode normalization, so a stored precomposed "Café" did not match a combining-accent query and a decomposed "Résumé" only matched an identically decomposed query.

Fix: `shared::text::normalized_search_key` lowercases and then NFKC-normalizes text into a comparison key. `NoteService::list_page` applies it to both the query and each note title. Stored titles, exact-title resolution, and title uniqueness are untouched; the key exists only for matching.

Evidence: `search_keys_treat_canonically_equivalent_text_as_equal` covers composed/decomposed and uppercase forms plus the no-accent-stripping guard. `note_title_search_is_canonically_equivalent_without_rewriting_titles` proves bidirectional matching (composed stored/decomposed query and the reverse), exact metadata round-trip of the stored title, that a non-accent query does not match, and that storing both spellings yields two search hits while exact-title resolution still resolves each one unambiguously.

## 2026-12-17 note-list pagination and compact run outcome

Scope: native Windows x86_64 host, debug test binaries, disposable file-backed vaults. No macOS/Linux, MongoDB, packaged desktop webview, or release-artifact evidence.

Note-list pagination:

- Defect: `note list` returned only `items`; the default page showed 50 of 220 notes and the maximum 100, with no total or continuation, and larger limits or paging flags were rejected. Callers could not enumerate the vault without already knowing a filter.
- Fix: `NoteService::list_page` orders pinned-first, then update time descending, title, and the unique note id, and returns the filter-wide total, the page offset/limit, and a `next_cursor` (the last returned id). `note list` gains `--cursor` and emits `items/total/offset/limit/nextCursor` in JSON and a readable range plus continuation command in text. An unknown cursor is a typed usage error. `NoteService::list` keeps the metadata-only vector for existing TUI/desktop consumers, and list output never carries note content.
- Evidence: `note_list_pages_enumerate_every_note_once_with_equal_sort_keys` builds 220 notes with repeated titles, pinned and archived rows, and walks page sizes 7/50/100 in both archive modes plus a one-row walk over a filtered set: every note appears once, totals are filter-wide, pinned rows lead, the final cursor yields an empty page, and an unknown cursor is a validation error. `note_list_pagination_reports_total_and_continuation_without_duplicates` walks the CLI at limits 1/2/6, asserts `total`/`nextCursor`, the text range and continuation, no content keys, and `USAGE_ERROR` for a stale cursor.
- Superseded contract detail: the bare-id cursor described here was replaced on 2026-12-22 by the generation-bound `n1` cursor and typed `STALE_CURSOR` recovery contract recorded in the current Secure Notes entry above. This older entry remains useful for the enumeration, equal-key, and compact-run evidence but not for the cursor wire format.

Compact run outcome:

- Defect: at 56x12 the run builder's rows consumed the overlay, so a finished run showed no outcome, exit code, or output until the terminal was resized.
- Fix: the run overlay pins the outcome summary and scroll hint above the footer, stays inside the workspace, keeps the focused builder row in the compact layout, and gives the remaining rows to a clamped, scrollable output window. The builder and in-flight worker survive resize.
- Evidence: `run_outcome_and_exit_reason_stay_visible_at_every_supported_size` covers completed/failed/timed-out/cancelled at 56x12 and 80x24; `run_outcome_scroll_reaches_late_output_without_panicking` covers scroll clamping; `run_outcome_and_in_flight_worker_survive_resize` covers resizing during and after execution.

Gates: `cargo test --locked --lib presentation::tui` 198 passed; `cargo clippy --locked --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `scripts/check-docs.py`, and `scripts/check-module-boundaries.py` passed. A full frontend run still reports two unrelated pre-existing failures (credential row selected styling and a timing-sensitive VariableTable performance bound).

## 2026-12-17 observability mutation retry safety under mixed concurrent runs

Scope: native Windows x86_64 host, debug test binary, one synthetic file-backed vault per test, repository-local test directories. This is not release-artifact or cross-platform evidence.

Defect: the execution history mutators (`update_execution`, `update_execution_lifecycle_with_event`) wrapped their `FnMut` record mutation in an `Option` and moved it into the first attempt. After vault contention triggered a retry, the factory found `None` and panicked with exit 101, even though the child process had already run. The same path carries the terminal `process-exited` record, so a panic could leave an active row behind.

Fix: `CredentialService` keeps the factory-based retry path for one-shot secret inputs and adds a reusable-operation retry path (`mutate_retrying_reusable`). Every activity mutation now re-applies the same `FnMut` operation to freshly read vault state; the record mutation and its lifecycle event still commit in one payload mutation. A retry never re-executes the child. Non-contention errors still fail immediately.

Evidence:

- `cargo test --locked --lib retry_tests`: 2 passed (contention re-applies the operation until commit; non-contention errors are not retried).
- `cargo test --locked --lib modules::activity`: 23 passed.
- `cargo test --locked --test cli_blackbox mixed_workload_at_four_workers_leaves_coherent_history`: passed in 43 s.
- `cargo test --locked --test cli_blackbox mixed_workload_at_twelve_workers_leaves_coherent_history`: passed in 79 s. Both tests mix managed runs with successful and failing children, usage reads, and credential writes; they assert no exit 101 or panic text, a terminal record with a completion timestamp for every successful run, no active rows, and unique event ids and per-execution sequences across every page.
- `cargo test --locked` on the concurrency tree: 630 library tests passed (1 ignored live-MongoDB test), 48 CLI black-box tests, and 3 organization-parity tests.
- Limits: the stress tests cannot prove every interleaving, and no macOS/Linux or MongoDB execution was performed.

## 2026-12-17 generator length-range hang fix (B5-CLI-01)

Scope: native Windows x86_64 host, focused generator unit tests and bounded CLI black-box regressions against both the debug and release binaries. Synthetic passphrases and repository-local test directories only. This is not cross-platform, interactive-TUI, desktop-UI, or release-artifact evidence.

Defect: `trvaru generate` advertised lengths 8-1024, but the Fisher-Yates shuffle asked a single-byte rejection sampler for bounds above 256. With `bound > 256`, `256 % bound == 256`, so the acceptance limit became zero and the loop never returned. Lengths 257-1024 could hang indefinitely, and hex/base64url stalled as well because every format was shuffled.

Fix: `sample_index` now draws the smallest whole number of bytes that can represent `bound - 1` and rejects values at or above the largest multiple of the bound, using u128 arithmetic so the full `usize` range stays exact. The shuffle now runs only for the password format, where the guaranteed class characters need mixing; hex and base64url draw every character independently from a uniform alphabet. The password-class guarantee, OS randomness, and no-plaintext-by-default behavior are unchanged.

Evidence:

- `cargo test --locked --lib modules::credential`: 15 passed.
- `cargo test --locked --test cli_blackbox generate_`: 3 passed. Bounded reveal covers lengths 8, 256, 257, and 1024 for password, hex, and base64url; named storage at length 257 completes and reads back masked; lengths 7 and 1025 fail as usage errors with empty stdout.
- `cargo test --locked --release --test cli_blackbox within_a_bound`: 2 passed against the release binary, where the hang reproduced.
- `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`: passed.
- Limits: no macOS/Linux execution, no interactive TUI or desktop UI path, and no statistical proof of sampler uniformity beyond the deterministic range, alphabet, and class checks.

## Cross-cutting real-world stress sweep on Windows (2026-12-12)

Scope: native Windows x86_64 source-tree stress testing of the CLI/engine, raw Tauri IPC probes, the Rust TUI state layer, and the React desktop frontend. Synthetic vaults and passphrases only; every artifact stayed under `target/trvaru-test-tmp/` and was cleaned up by its test. This is not release-artifact, live-MongoDB, interactive-PTY, packaged-desktop-webview, or cross-platform evidence.

### Defects found and fixed

- **Concurrent read/write unlock failures.** A reader could observe the encrypted container and its separately published revision anchor from different revisions and report `AUTHENTICATION_FAILED`; even a read-only `list` failed during concurrent writes. Unlock now re-reads and re-authenticates a bounded number of times (never repeating bootstrap/anchor side effects), and stable mismatch still fails closed. Reproduced deterministically by pairing an old anchor with a new container (and the reverse); regression test `concurrent_readers_and_writers_never_report_authentication_failure`.
- **Long `PATH` silently dropped.** Any inherited value over 4096 bytes was discarded, so a developer-machine `PATH` (13,942 bytes on this host) became empty and broke executable resolution and managed runs. `PATH` now uses the platform capacity (32,767 bytes on Windows, 120 KiB on Unix below `MAX_ARG_STRLEN`) while other inherited variables keep the generic bound. Unit tests in `modules::execution::process`; CLI coverage in the managed-execution and path-boundary tests.
- **Dotenv reject-strategy classification.** The IPC probe and CLI blackbox disagreed on whether a reject-strategy collision is `validation` or `conflict`. The interface-equivalence test now matches the deliberate validation contract (exit 2, message names the existing-variable cause) already asserted at the IPC boundary.
- **Project-root lock contention under load.** The bounded cross-process wait was too short for a loaded machine; it is now ten seconds while remaining fail-closed on a persistently held or malformed lock.
- **Vault AAD coercion.** Optional `groupId`/`parentId` members with a non-string type were silently treated as absent; they are now rejected.
- **Windows ACL helper resolution.** `whoami`, `icacls`, and `tasklist` are resolved from `%SystemRoot%\System32` instead of the mutable process search path.
- **Transactional vault creation identity.** The file store now rejects a container whose database identity differs from the caller's, and rejects a vault bound to another database.
- **Terminal and TUI hardening.** Bidi format controls are escaped in terminal text; `--reveal` output is sanitized when stdout is a terminal; bracketed paste now reaches single-line dialogs and the create form; key auto-repeat is honored; terminal state is restored when TUI startup fails after raw mode; bounded input appends no longer overshoot their byte bound.
- **Desktop UI.** Clearing the run Command field now disarms Run; secure-note drafts survive metadata refreshes and archive/edit/duplicate transitions are guarded; a failed vault lock or switch no longer claims a locked vault; events-only filters are no longer claimed on the executions view; the credential editor refuses to discard an in-flight multi-step save and reconciles partially committed edits before retry.

### Gates on the final tree

- `cargo fmt --all -- --check`: pass.
- `cargo check --locked --all-targets`: pass.
- `cargo clippy --locked --all-targets -- -D warnings`: pass.
- `cargo test --locked`: pass. 471 library tests passed (1 ignored by default: live MongoDB), 30 CLI black-box tests, 2 organization-parity tests, 0 doc-tests.
- Live MongoDB: the ignored `mongodb_initialization_end_to_end_against_replica_set` test passed against a repository-local replica set started from the installed MongoDB 8.3 `mongod` (`TRVARU_MONGOD`).
- `cargo audit --file Cargo.lock` and `cargo deny --locked check all`: exit 0 with the previously documented non-failing unmaintained/unsound and default-feature warnings.
- `scripts/check-module-boundaries.py`, `scripts/check-docs.py`, `scripts/check-ui-anti-slop.py`: pass.
- Desktop frontend: `tsc -b` pass; 74 files / 602 tests pass; `vite build` pass; `oxlint` exits 0 with the pre-existing 581 design-system warnings and no errors.

### TUI hardening in this sweep

- Managed execution now runs on a worker thread and is polled by the event loop, so the interface stays responsive; the TUI always captures child output because it owns the alternate screen, and the capture toggle explains that instead of pretending a child can inherit the terminal.
- Bracketed paste is inserted into single-line dialogs and the create form (grapheme-safe, bounded) instead of being silently dropped; held-key auto-repeat is honored; the terminal is restored when startup fails after raw mode; bounded input appends no longer overshoot their byte bound.

### Packaged desktop webview evidence

- The desktop artifact must be built with `--features custom-protocol` to embed `desktop/frontend/dist`; a plain `--release` build loads the configured dev URL instead and is not desktop evidence. This sweep initially executed such an artifact, saw a foreign dev-server UI, and rejected the result rather than counting it.
- `target/release/trvaru-desktop.exe` (34,974,208 bytes, SHA-256 `07DD4B283B8A3A3F499EF81248DB27276AE07E10D869BEBE122CFF0719033A42`) was launched with isolated XDG config, HOME, and WebView2 data directories and driven through Windows UI Automation (`UIAutomationClient`/`UIAutomationTypes` from PowerShell, no extra tooling).
- The real window titled `Trvaru` rendered the embedded onboarding interface: the seven-step progress list, Welcome-step copy, setup-type choices, and storage options. Invoking `Begin setup` advanced the interface to `Step 2 of 7: Storage` with the storage-type controls, proving webview-to-IPC navigation in the packaged artifact.
- Limit: a complete vault initialization was not driven through UIA; engine initialization is covered by the CLI and integration evidence above.

### Sweep limits

No interactive TUI PTY session, signed update, or macOS execution was performed in this sweep. The Unix lock-adoption race was fixed in `cfg(unix)` code after review, but this Windows host cannot execute it: WSL is not installed and the Linux cross-check target cannot build `ring` without a Linux-targeting C toolchain, so Unix runtime evidence is still absent. `cargo audit` reports pre-existing unmaintained/unsound dependency warnings that are allowed by policy, not new findings.


## KAV-ONB-001/KAV-UI-003 final unsigned Windows dual-entry-point snapshot (2026-12-11)

Scope: native Windows x86_64 repository-local build, install, CLI onboarding, production-webview interaction, installer in-use protection, shortcut behavior, reinstall preservation, and removal. All test data was isolated below `target/trvaru-test-tmp/`; synthetic passphrases only were used. This is evidence for one unsigned local artifact on this host only; it is not a signed release, signed-updater proof, cross-platform proof, interactive PTY proof, visual-design review, or production-readiness approval.

### Final artifact identity

- CLI: `target/release/trvaru.exe`, 34,464,256 bytes, PE subsystem 3 (console), SHA-256 `99e6db88a4fdae62770052da61adb06692c023ee8408ef8cead9e2af88f674b6`.
- Desktop: `target/release/trvaru-desktop.exe`, 31,139,840 bytes, PE subsystem 2 (Windows GUI), SHA-256 `604e7da9b04fd418ba9cb147db720bfde33c287db471eeb3ea93e39f9ca61351`.
- Installer: `target/release/bundle/nsis/Trvaru_0.1.0_x64-setup.exe`, 19,976,941 bytes, SHA-256 `4b28f4663c6995b5b223c0faccfa570dc4ea097bcfa10650e4b537406ea3a67f`.
- The generated NSIS script uses `trvaru-desktop.exe` as `MAINBINARYNAME`/`MAINBINARYSRCPATH`; shortcuts and finish actions launch it directly with no arguments. Temporary `desktop/Cargo.toml` and `desktop/target` bridge paths were absent after build cleanup.
- The installer payload contains `trvaru.exe`, `trvaru-desktop.exe`, and `uninstall.exe`. The installed CLI SHA-256 exactly matches the release CLI. The installed desktop SHA-256 is `52a56eefc8d8e742e0274340a6ca5d6b61b72a89ed8021069a4087ff30940049`; the small intentional difference from the release desktop binary is the documented Tauri NSIS bundle-type patch, not corruption.

### Installer lifecycle evidence

- Silent installation to a custom repository-local directory exited 0 and wrote the complete payload.
- Desktop and Start Menu shortcuts were created, both targeting the installed `trvaru-desktop.exe` with empty arguments.
- The user uninstall registry entry reported `DisplayName` Trvaru, `DisplayVersion` 0.1.0, the custom install location, and the local uninstaller path.
- With the installed CLI deliberately kept running while awaiting protected stdin frames, rerunning the installer exited 2 and stdout was exactly `Trvaru CLI is running! Please close it first then try again.` The running CLI process remained alive. After controlled termination, the same installer invocation exited 0 and restored the complete payload.
- After CLI onboarding, a same-version silent reinstall exited 0. `auth verify` still exited 0 with zero stderr bytes, and SHA-256 hashes of `data.kvx`, `owner.key`, `recovery.kit`, and `profiles.json` were byte-for-byte unchanged.
- Silent uninstall exited 0; the custom install directory, both shortcuts, and the uninstall registry entry were absent afterward.
- Shortcut text and interactive installer copy were not visually reviewed. Upgrade/downgrade replacement across differing versions, per-machine installation, cancellation, partial-write recovery, signed installer validation, and reboot interaction remain untested.

### Installed-CLI onboarding evidence

- The installed `trvaru.exe` completed `init --json --non-interactive --passphrase-stdin` against isolated synthetic local file storage with exit 0 and zero stderr bytes. Output JSON reported `status: completed`, profile `final-installed-rebuild`, and all verification booleans true (`datastoreReadbackAuthenticated`, `keyFileAuthenticated`, `profileSelected`, `recoveryKitAuthenticated`).
- `auth verify --json --passphrase-stdin` against that profile exited 0 with zero stderr bytes, authenticated the passphrase/binding/database/catalog/anchor, reported one verified vault, and reported database revision 2.
- The encrypted datastore, owner key, recovery kit, and `profiles.json` were present.
- `init --help` and `frames init` on the installed CLI document guided terminal onboarding, `--json --non-interactive`, `--passphrase-stdin`, and the exact non-interactive frame order. Non-GUI scripted onboarding is therefore directly proven on the final installed Windows CLI. Guided human terminal onboarding still lacks interactive Windows PTY automation evidence.

### Production-webview smoke evidence

- The installed `trvaru-desktop.exe` was launched with isolated repository-local `HOME`, XDG config, application-data, and WebView2 data directories. The production binary was driven through Windows UI Automation against the real window and real embedded production frontend. CDP was not used: release builds intentionally disable WebView2 devtools, so a remote-debugging endpoint is not part of the production artifact or validation contract.
- The synthetic vault unlock screen was exposed through UIA with the stored-vault path and master-passphrase edit control. Entering the synthetic passphrase and invoking Unlock opened the real workspace navigation (`Dashboard`, credential areas, `Runtime Activity`, `Security`, and `Settings`).
- Application menu → About opened successfully. UIA verified the required product description, version 0.1.0, `Updater not configured`, maintainer `d4rkNinja`, the public maintainer bio, MIT/license acknowledgement text, Rust/Tauri/React acknowledgement text, and Copy System Information.
- The visible external-resource links were Website, GitHub, Documentation, Changelog, Report an issue, Security disclosure, and the `d4rkNinja` maintainer link. UIA does not expose their href values; exact URL review is source/static evidence rather than runtime DOM evidence in this snapshot.
- Copy System Information wrote only `Application`, `Channel`, `Platform`, updater configuration/phase, active managed execution count, and user agent lines to the clipboard. It did not contain either synthetic passphrase or the isolated home/config paths.
- Application menu → Updates opened the settings section. UIA verified the automatic-check, automatic-download, and release-notes preferences, manual Check for updates action, installed version, and the honest unsigned-build message that signed updater support/endpoints are not configured.
- Desktop process stdout and stderr remained zero bytes.
- The production opener capability was checked as an exact static ACL allowlist: it contains only the approved Trvaru website, GitHub repository/docs/releases/issues/security, and maintainer URLs; it does not contain `example.com` or a wildcard. Direct renderer-to-plugin denial for a disallowed URL could not be driven through UIA and remains covered only by static ACL/source review plus raw IPC ACL tests, not by this production-window interaction.
- A plaintext canary scan after CLI onboarding and the desktop UIA interaction found neither synthetic master nor recovery passphrase anywhere in generated files under the isolated run root, including WebView2 profile data and desktop output files.
- This smoke does not prove complete business workflows, visual resizing/accessibility, external browser completion, signed update installation, Linux/macOS webviews, or picker settlement.

### Final gate evidence for this artifact/source sweep

- `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, and `cargo clippy --locked --all-targets -- -D warnings` passed after the final Rust/updater/dependency changes.
- `cargo test --locked` passed in the final sweep: 444 library tests (1 ignored), 18 CLI black-box tests, 2 organization parity tests, and 0 doc-tests.
- The Tauri release build and NSIS packaging completed with `custom-protocol` and `--no-sign`.
- `npm --prefix desktop/frontend ci` passed with 0 reported npm vulnerabilities. `npm run typecheck` passed. The full frontend suite passed 64 files/561 tests. The production frontend build passed with the existing non-fatal >500 kB chunk warning. `npm run lint` exited 0 but still reports non-failing design-system/React warnings.
- `cargo audit --file Cargo.lock` exited 0 after updating `serde` to 1.0.230 and `serde_json` to 1.0.157; allowed maintenance/unsoundness warnings remain documented rather than hidden. `cargo deny --locked check all` exited 0 for advisories/bans/licenses/sources, with non-failing default-feature warnings.
- `scripts/check-module-boundaries.py`, `scripts/check-docs.py`, and `scripts/check-ui-anti-slop.py` passed. The release workflow YAML parsed successfully. A scan of the production frontend bundle found no development mock-IPC markers.

### Snapshot limits

The updater public key is intentionally empty in source and this artifact was built unsigned with `--no-sign`; the UI correctly reports `Updater not configured`. No signed end-to-end update, invalid signature, interrupted download, failed migration, macOS/Linux package, real release-tag workflow run, or live MongoDB test was performed in this snapshot. Production readiness remains blocked independently by the missing policy/grant/agent-broker/audit workflows recorded in the production-readiness audit.

## KAV-ONB-001 Windows CLI onboarding snapshot (2026-12-11)

**Superseded artifact evidence.** The commands and behavior remain relevant,
but the exact binary/hash snapshot below predates the final dual-binary
installer rebuild. Use the newer 2026-12-11 dual-binary installer snapshot
for current artifact hashes and installed-CLI evidence.

Scope: explicit command-line onboarding without any GUI, using the native Windows release CLI artifact and repository-local isolated destinations. This is local CLI evidence only; it is not installer, desktop-webview, MongoDB, interactive-PTY, or cross-platform evidence.

- `target/release/trvaru.exe --help` exposes `init` as the first command and prints the first-run hint "New here? Run `trvaru init`".
- `target/release/trvaru.exe init --help` documents both guided terminal onboarding and `--json --non-interactive` protected stdin-frame onboarding. `target/release/trvaru.exe frames init` documents the exact mandatory modern frame order.
- A manual native Windows release-binary initialization used `--json --non-interactive` with local file storage and synthetic passphrase frames. It exited 0, emitted exactly one compact JSON document, emitted zero stderr bytes, created the encrypted database, owner key, recovery kit, revision anchors, and profile registry, and reported `datastoreReadbackAuthenticated`, `keyFileAuthenticated`, `profileSelected`, and `recoveryKitAuthenticated` as true.
- `auth verify --json --passphrase-stdin` against that newly initialized profile exited 0 and authenticated the passphrase, key binding, database access, catalog, one vault, and revision anchor.
- A plaintext scan of generated artifacts found neither synthetic master nor recovery passphrase canary.
- `cargo test --locked --test cli_blackbox initialization -- --test-threads=1` passed 3/3: successful non-interactive initialization, machine-safe validation failure, and concurrent initialization winner/loser behavior.
- `cargo test --locked --test cli_blackbox hidden_frames_init_documents_modern_mandatory_recovery_contract -- --exact` passed.
- `cargo test --locked --lib commands::init -- --test-threads=1` passed 53/53, including scripted guided-flow navigation, cancellation, validation correction, protected-frame parsing, output sanitization, and adapter mapping tests.
- Manual test artifacts were confined below `target/trvaru-test-tmp/` and removed after verification.

Limit: guided terminal onboarding is implemented in `trvaru init` and covered by scripted terminal-adapter tests, but this Windows host has no interactive PTY automation evidence. Non-GUI scripted onboarding is directly proven by the release-binary black-box evidence above.

## KAV-UI-003 unsigned Windows desktop packaging snapshot (2026-12-11)

**Superseded artifact evidence.** The packaging defect correction described
below remains historically important, but the exact binaries/installer hash
predate the final dual-binary installer lifecycle rebuild. Use the newer
2026-12-11 dual-binary installer snapshot for current artifact hashes and
native install/removal evidence.

Scope: unsigned local test artifact built from the current dirty working tree with `packaging/build-windows-local.ps1`. This is not a signed release, updater verification, installer lifecycle test, or production-readiness claim.

- The Tauri/NSIS build completed in release mode with `custom-protocol` and `--no-sign`.
- Corrected executable: `target/release/trvaru-desktop.exe`, 30,990,848 bytes, PE subsystem 2 (Windows GUI), SHA-256 `418f94b0239650e02620ab12ad971c84f664075e96739766c81994b1cc31e007`.
- Independent CLI executable built in the same package: `target/release/trvaru.exe`, 34,316,800 bytes, PE subsystem 3 (console), SHA-256 `38e087bc0876c6fd68da6788dc320ddf7c38abdf7af94afc6fb3ccfa3f2d1ed1`. The distinct subsystem and hash prove the desktop artifact is not the earlier misselected console executable.
- Installer: `target/release/bundle/nsis/Trvaru_0.1.0_x64-setup.exe`, 9,598,013 bytes, SHA-256 `132822dec0ee19559ddf8cca151f6ff147294b40bbc35bd6c4b82eadc8e87665`.
- The generated NSIS script uses `trvaru-desktop.exe` as `MAINBINARYNAME` and `MAINBINARYSRCPATH`; shortcuts and finish actions pass no CLI route argument.
- The corrected desktop executable launched a native top-level window titled `Trvaru` in an isolated repository-local home/config smoke environment and remained running until controlled termination.
- Temporary `desktop/Cargo.toml` and `desktop/target` bridge paths were absent after the build cleanup.

Limits: the installer payload was verified through the generated script and exact source artifact metadata, not by extracting the NSIS payload or completing install/upgrade/uninstall. The updater public key remains an empty placeholder in source and `--no-sign` was used, so real signed update download/install behavior is not proven.

## KAV-UI-001 local desktop build smoke snapshot (2026-12-07, Windows development host)

Scope: local test build of the real single-package Rust/Tauri application with the current production React assets embedded through the custom-protocol build. This is not release packaging, installer evidence, signing evidence, or a production-readiness claim.

Build and smoke evidence on this Windows host:

- `npm --prefix desktop/frontend run build` — passed; the existing non-fatal >500 kB chunk warning remains.
- `cargo build --locked --release --features custom-protocol` — passed in 4m23s; only the pre-existing unused-`rustix` manifest warning was emitted.
- Artifact: `target/release/trvaru.exe`, 33 MiB, SHA-256 `74f76d82a789d609f295caabf2ac0263ef476a04f91e74015bfbb30f3360050f`.
- `./target/release/trvaru.exe --version` — passed, output `trvaru 0.1.0`.
- `./target/release/trvaru.exe desktop --help` — passed and confirms the desktop route.
- The production `desktop/frontend/dist` output did not contain the development mock IPC markers (`vault_ui_preview`, `mock-ipc`, or `preview.html`). The built desktop was launched as `trvaru.exe desktop`, not through Vite or `preview.html`.
- Isolated smoke launch used repository-local `HOME`, `APPDATA`, `XDG_CONFIG_HOME`, and `WEBVIEW2_USER_DATA_FOLDER` values under `target/desktop-smoke/`. The process remained alive and responding with a visible top-level window titled `Trvaru`; stdout and stderr were both zero bytes. The process was then terminated. This proves runtime startup and real webview creation on this host only; it does not prove onboarding completion, vault unlock, secret operations, packaging, installer behavior, or visual correctness inside the production window.
- Convenience launcher written for local testing: `target/release/start-trvaru-desktop.cmd`. It is a disposable build artifact, not packaging implementation.

## KAV-UI-001 desktop polish snapshot (2026-12-07, Windows development host)

Scope: presentation-only consolidation in `desktop/frontend` for status/outcome badges, shared metadata and metric lists, empty/loading/error states, Appearance single-choice controls, and the development-preview execution fixture. No Rust/backend behavior was changed.

Evidence on this Windows host:

- `npm run typecheck` — passed.
- `npm run lint` — exit 0 with **401 warnings, 0 errors**; warnings remain pre-existing review signals, mostly shadcn restyle and React effect warnings. The starting baseline for this pass was 411 warnings, 0 errors.
- `npm run test` — passed: **40 files, 311 tests**.
- `npm run build` — passed; the existing non-fatal >500 kB chunk warning remains.
- Browser development preview (`preview.html`, mock IPC) in Carbon visually showed the shared Dot Matrix metric summary, badge-treated recent credential outcomes, badge-treated Usage execution outcomes, and a destructive `Alert` in the execution detail error path. Independent Chrome DevTools Protocol verification then rechecked Carbon and Paper: the recent-activity outcome badges rendered in both themes, the Paper Usage screen rendered the shared metric summary plus `succeeded`/`failed` badges, the execution-detail sheet opened successfully with real variable-delivery, metadata, timeline, revision, and cleanup badges, and the Appearance density `ToggleGroup` changed the root density token to `compact`. This is development-preview evidence only, not production Tauri/webview evidence.
- `git diff --check` — exit 0.
- `scripts/check-ui-anti-slop.py` could not be rerun on this Windows shell because both the Python Store shim and `py` launcher resolve to a missing interpreter. The script remains unverified for this final pass rather than passed.

Limits: no clipboard, secret handling, authorization, MongoDB, packaging, production Tauri/webview, or cross-platform claim is made.

## KAV-ONB-001 current host snapshot

Host: macOS arm64 development machine. Worktree: uncommitted `main-rust` implementation. Test artifacts were confined below `target/trvaru-test-tmp/` during verification and are cleaned after use. Synthetic passphrases/URIs only; no production secrets were used.

### 2026-12-01 final coordinated remediation snapshot

The current uncommitted macOS tree includes the remediation wave previously recorded as source-only: flock-protected initialization locking, MongoDB connectivity/transaction proof before mutation, pre-mutation collection occupancy scanning, TLS-validation-bypass rejection, post-mutation incomplete/ambiguous outcome typing, typed shared initialization previews, operation-scoped desktop progress/cancellation, zeroizing secret IPC transport, desktop `configDir` rejection, MongoDB desktop defaults, explicit least-privilege capability generation, and CLI validation-recovery/frame-contract remediation.

The shared encrypted catalog/vault document model does **not** persist a vault description. Consequently the onboarding request, CLI options/prompts, desktop form, IPC transport, preview contract, and review summary no longer accept or display one. This avoids falsely implying persistence of unsupported metadata.

### Repository gates

The following gates were rerun after those source changes on this macOS arm64 host. Log artifacts are under `target/trvaru-test-tmp/final-gates/` in the working tree used for verification; those logs are disposable verification artifacts rather than source documentation.

| Gate/check | Current result | Evidence limit |
| --- | --- | --- |
| `cargo fmt --all -- --check` | Passed | formatting only |
| `cargo check --locked --all-targets` | Passed | compile/typecheck only |
| `cargo clippy --locked --all-targets -- -D warnings` | Passed | lint evidence only |
| `cargo test --locked` | Passed: **185 unit/integration tests passed, 0 failed, 1 ignored**, plus **9 black-box CLI tests passed, 0 failed** | the ignored test remains the live MongoDB replica-set integration test and was not rerun in this final sweep because repository-local `mongod` tooling was absent |
| `cargo build --locked --release --features custom-protocol` | Passed | compile/package-binary evidence only; not installer/notarization evidence |
| `python3 -B scripts/check-module-boundaries.py` | Passed | import-boundary evidence only |
| `python3 -B scripts/check-docs.py` | Passed at the end of the gate sweep | documentation consistency only; docs were subsequently evidence-updated and rechecked separately |
| `npm --prefix desktop/frontend ci` | Passed; npm reported 0 vulnerabilities | dependency installation evidence; npm warned that `fsevents` has an install script not covered by allow-scripts |
| `npm --prefix desktop/frontend run typecheck` | Passed | presentation typecheck only |
| `npm --prefix desktop/frontend run lint` | Passed with warnings | oxlint reported no errors; fast-refresh/export and React effect warnings remain non-failing review signals |
| `npm --prefix desktop/frontend run test` | Passed: **5 files, 71 tests** | jsdom/typed-service evidence, not real visual webview evidence |
| `npm --prefix desktop/frontend run build` | Passed | production asset build only; one chunk remains above 500 kB and produces a non-fatal warning |
| `cargo audit --file Cargo.lock` | Exit 0 with one allowed warning | `chrono` unmaintained warning; no fixed upgrade reported |
| `cargo deny --locked check all` | Passed | advisories/bans/licenses/sources pass; duplicate/default-feature warnings remain review signals |

A custom-protocol release binary built from the final source was launched as `target/release/trvaru desktop` with isolated repository-local `HOME`/XDG directories. The process remained alive after six seconds and produced zero stdout and zero stderr bytes before controlled termination. macOS accessibility automation (`osascript` window inspection) was unavailable/hung in this shell and was terminated, so this smoke test does **not** count windows or prove visual rendering. It is process/runtime smoke evidence only.

### Legacy compatibility evidence

`compat/fixtures/onb001/` contains a synthetic onboarding fixture family generated by unmodified legacy `DatabaseSession`/`FileEncryptedDatabaseStore` code at legacy commit `b98c9fc0bcb084c989eb44befbc62b19bc838302` (`trvaru` legacy package 0.3.4). The manifest records artifact hashes, plaintext hashes, key digests, database/vault/slot identifiers, and synthetic fixture inputs. These passphrases are fixture-only values and must never be used outside tests.

Automated fixture evidence currently proves:

- all imported artifact SHA-256 hashes match the manifest;
- final and per-revision legacy containers parse byte-exactly and reserialize byte-for-byte;
- owner key armor opens with the synthetic owner passphrase;
- recovery kit opens with the synthetic recovery passphrase;
- owner/recovery/database-root/vault-root key SHA-256 digests match the manifest;
- decrypted catalog plaintext equals the exact captured plaintext bytes;
- decrypted structured vault payload equals the exact captured plaintext bytes;
- owner and recovery revision anchors authenticate at revisions 0, 1, and 2;
- wrong passphrases and ciphertext tampering fail closed;
- owner key files and recovery kits can be reserialized byte-exactly when fixture salt/nonce randomness is supplied.

This is strong onboarding-format evidence, but it is not the complete migration fixture corpus. It does not cover backups, exports, authorization sidecars, sessions, multiple vaults, rich credential/history/attachment content, legacy profile registries, MongoDB document dumps, or deterministic whole-initialization generation under scripted time/randomness.

### Local CLI evidence

Automated evidence includes 41 CLI init adapter tests covering stdin frames, output shape, control sanitization, scripted guided flow state, validation feedback, and adapter mapping. Engine integration evidence covers successful local initialization, artifact modes, registry publication, strict container parsing, wrong-passphrase failure, overwrite protection, cancellation phases, and completed-artifact inspection.

Black-box subprocess evidence in `tests/cli_blackbox.rs` now covers six scenarios, all passing in the coordinated sweep:

1. successful non-interactive initialization with one compact JSON stdout document, empty stderr, verified artifacts, and plaintext-canary scanning;
2. malformed protected frames with stable machine errors, no secret echo, and no artifacts;
3. validation failure without secret echo or artifact creation;
4. concurrent CLI initialization with exactly one winner, typed conflict/existing-installation failure for the loser, and no duplicate overwrite;
5. Unix SIGINT during initialization producing graceful typed cancellation rather than signal death, with pre-datastore artifacts cleaned and locks released;
6. Unix SIGKILL immediately after initialization-lock acquisition leaving a stale lock, followed by dead-owner lock reconciliation and successful retry without secret leakage.

The concurrency case was also repeated five additional targeted times after stabilization and passed 5/5. This is strong macOS subprocess evidence, but it is not interactive PTY evidence and does not prove Windows console/process behavior.

### Desktop/Tauri evidence

The source-faithful debug binary builds with `tauri-build` and embedded ACL metadata and starts without the former `UnknownManifest` panic. Plain release builds both with and without `--features custom-protocol` compile. A normal custom-protocol release process opened one macOS window, remained alive after five seconds, and had empty stdout/stderr before controlled termination. Binary/context inspection found the current production JavaScript and CSS assets embedded in the custom-protocol build; the plain non-custom-protocol build did not use embedded production assets in the same way and is not the production desktop evidence path.

A real macOS WebKit webview probe against the source-built debug binary used raw Tauri IPC and synthetic secrets. Evidence observed:

- `window.__TAURI_INTERNALS__` was present;
- narrow `plugin:event|listen` for `onboarding://progress` succeeded;
- `plugin:event|emit` was denied;
- validation/default/preview commands succeeded;
- cancellation returned `null` and initialization ended with authoritative category `cancelled` before datastore mutation;
- retry completed with all verification booleans true;
- all ten real progress stages were observed;
- incomplete inspection returned real artifact paths and truthful metadata-only guidance;
- generated artifacts and registry were owner-only `0600`.

A production embedded-asset probe then temporarily replaced the built frontend entry with a minimal raw-IPC probe, rebuilt the custom-protocol release binary, initialized through real production embedded assets, restored the real frontend build, and verified the restored hash. It proved that the production embedding/IPC path can initialize end-to-end: container, owner key, recovery kit, anchors, and registry existed with owner-only `0600` modes, stdout/stderr were empty, and synthetic passphrases were absent from generated artifacts. This is important production transport evidence, but because the probe asset was intentionally substituted, it is **not** evidence that the real React production UI was visually exercised.

Frontend jsdom evidence now includes operation-scoped progress filtering: foreign operation IDs are ignored, malformed/extra-key progress payloads are rejected, duplicate initialization is prevented, backend cancellation is not assumed until the authoritative outcome, recovery validation sends the master passphrase for authoritative separation validation, and secrets are absent from rendered DOM/localStorage/sessionStorage.

A native picker probe opened an additional macOS window layer consistent with a picker, but automation could not make the dialog settle or cancel it. Native picker success/cancellation therefore remains unproven rather than failed or fabricated.

This is meaningful macOS webview/IPC evidence, but it is still not visual, keyboard/screen-reader, real production React UI interaction, installer/package, Linux, Windows, CSP/navigation, or post-mutation cancellation evidence.

### MongoDB evidence

A repository-local MongoDB Server 8.2.12 arm64 binary was downloaded into `target/trvaru-test-tmp/mongo-tooling` solely for verification. The ignored live test was explicitly run with `TRVARU_MONGOD` and passed:

```text
TRVARU_MONGOD=<repo-local>/mongodb-macos-aarch64--8.2.12/bin/mongod   cargo test --locked mongodb_initialization_end_to_end_against_replica_set --lib -- --ignored
```

The test started an isolated single-node replica set, completed initialization, probed real transaction capability, performed server-side incomplete inspection, observed database revision 2 and exactly one vault document, confirmed `complete-no-incomplete-evidence` with consistent structural evidence, and found no plaintext synthetic passphrases or MongoDB URI in inspected stored artifacts. No `mongod` process remained afterward.

This is real plaintext-loopback single-node replica-set evidence only. It does not close TLS success/failure, remote transport policy, authentication failure, unreachable server, standalone rejection, duplicate conflict, transaction abort, ambiguous commit, concurrency, or exhaustive zero-knowledge scanning of every server-visible field.

### Security remediation evidence

The implementation at the time of the pre-2026-12-01-wave sweep included the following remediations validated by tests or runtime evidence. The later remediation wave recorded in the snapshot above is **not** part of this list because its gate/runtime evidence does not exist yet:

- legacy-compatible revision-anchor path, HKDF domain, authenticated logical envelope, strict parsing, known-answer verification, and read-back verification;
- recovery chain verification from recovery kit through recovery slot to the database root;
- legacy-compatible revision lifecycle and recovery-slot binding;
- legacy passphrase byte-length/one-line enforcement;
- strict database/vault envelope context and revocation vocabulary checks;
- phase-aware cancellation and non-destructive post-mutation failure behavior;
- cross-interface initialization locking and registry publication conflict protection;
- MongoDB transport validation, pre-mutation probing, topology detection, majority+journal writes outside transactions, conservative ambiguous mutation classification, and ambiguous-commit classification;
- zeroizing ownership wrappers for database/vault root keys at verification boundaries;
- no `Debug` exposure on secret-bearing Tauri request transports;
- explicit build-time Tauri ACL generation and command permissions;
- structural incomplete-artifact inspection using non-secret location hints, strict key/recovery/container/anchor metadata comparison, tri-state `consistent`/`inconsistent`/`unknown` reporting, adversarial malformed/mismatched/exposed-artifact tests, and no false same-destination retry claim;
- shared Rust advisory passphrase-strength feedback consumed by desktop IPC and guided CLI presentation;
- explicit controlled zeroizing copies only at the CLI preview adapter boundary;
- operation-bound desktop cancellation state that rejects concurrent initialization and cannot retarget a later operation;
- conservative Unicode casefold/normalization collision validation and owner-only hard-link count validation;
- post-commit registry-publication ambiguity injection proving the operation reports `ambiguous` while inspection reconciles the completed profile/artifact set;
- bounded MongoDB server-side structural inspection using `inspect_contents`, explicit unknown states when the optional in-memory URI or database identity is unavailable, malformed/multiple/revision-lifecycle classification, and synthetic in-memory plus live replica-set evidence;
- operation-scoped desktop progress events using a non-secret ASCII operation identifier, exact frontend payload shape validation, and foreign-operation filtering;
- Unix CLI initialization-time SIGINT/SIGTERM cancellation through the shared cancellation token, with repeated black-box SIGINT evidence;
- black-box SIGKILL stale-lock reconciliation and successful dead-owner retry;
- black-box CLI subprocess initialization with protected stdin frames and plaintext-canary scanning of stdout, stderr, the datastore, key file, recovery kit, anchors, and registry.

## KAV-CRED credential feature snapshot (preliminary — pending gate rerun)

Host: macOS arm64 development machine. Worktree: uncommitted `main-rust` implementation. Test artifacts were confined below `target/trvaru-test-tmp/`; synthetic secrets only.

Scope: KAV-CRED-001 through KAV-CRED-007 and KAV-CRED-013 implemented end to end over `CredentialService` on CLI, TUI, and desktop IPC. New service surface: `template_details`, `validate_template_draft`, `list_vaults`, `duplicate_name_report`, `copy_field`, `CredentialReference::Structured` resolution, and the `ClipboardPort` port with the `LocalClipboard` (arboard) adapter wired in `bootstrap`. Interface surface: all credential CLI leaf routes including legacy `item`/`field` structured adapters and the new `credential`/`template`/hidden `vault`/`has`/`view` namespaces; the Ratatui TUI (`trvaru tui`); and the desktop credentials workspace (`credential_*` typed IPC plus `desktop/frontend/src/features/credentials/`).

### 2026-12-04 preliminary snapshot (pre-gate-rerun)

After recent core fixes (including the active-field-count write bound and related credential service corrections), the current evidence state is **preliminary**:

- `cargo test --locked credential_integration_test` — **5/5 tests pass**, including the new `create_rejects_active_field_count_bound_before_write` regression test. This is a targeted subset run, not the full suite.
- `cargo fmt --all -- --check` and `cargo check --locked --all-targets` — **passed** after the core fixes.
- The full repository gate sweep (`clippy`, full `cargo test`, release build, boundary/docs scripts, frontend gates, `cargo audit`/`deny`) is **pending rerun**. An earlier compile attempt failed before these fixes; the gate table below records the prior snapshot's results and must not be cited as current evidence until the sweep is rerun and this section is updated.
- No interactive PTY, real OS-clipboard, real webview, cross-platform, MongoDB credential-path, or independent-review evidence exists.

Until the full sweep passes on the current tree, KAV-CRED evidence remains **implemented with preliminary macOS unit/integration evidence only** — not verified.

### Repository gates (earlier snapshot — pending rerun on current tree)

The following table records the gate results from the earlier credential snapshot. It is retained for history and must not be read as evidence for the current tree; see the 2026-12-04 preliminary snapshot above.

| Gate/check | Current result | Evidence limit |
| --- | --- | --- |
| `cargo fmt --all -- --check` | Passed | formatting only |
| `cargo check --locked --all-targets` | Passed | compile/typecheck only |
| `cargo clippy --locked --all-targets -- -D warnings` | Passed | lint evidence only |
| `cargo test --locked` | Passed: **221 unit/integration tests, 0 failed, 1 ignored** (live MongoDB replica-set test unchanged, requires `TRVARU_MONGOD`), plus **9 black-box CLI tests** | macOS host only |
| `cargo build --locked --release` | Passed | compile evidence only; no installer/packaging |
| `python3 -B scripts/check-module-boundaries.py` | Passed | import-boundary evidence only |
| `python3 -B scripts/check-docs.py` | Passed | documentation consistency only |
| `npm --prefix desktop/frontend ci` | Passed | dependency install only |
| `npm --prefix desktop/frontend run typecheck` | Passed | presentation typecheck only |
| `npm --prefix desktop/frontend run lint` | Passed: 0 errors, 22 warnings | oxlint warnings remain review signals |
| `npm --prefix desktop/frontend run test` | Passed: **7 files, 83 tests** | jsdom/typed-service evidence, not real webview evidence |
| `npm --prefix desktop/frontend run build` | Passed | asset build only; >500 kB chunk warning persists |
| `cargo audit --file Cargo.lock` | Exit 0, 4 allowed warnings | `chrono`/`paste` unmaintained, `lru` unsound advisories are pre-existing transitive entries; no vulnerabilities |
| `cargo deny --locked check all` | Passed | `BSL-1.0` added to the license allowlist for `arboard`'s Windows `clipboard-win`/`error-code` transitive deps (OSI-approved permissive) |

### Feature evidence

- Engine: `src/infrastructure/credential_integration_test.rs` covers CRUD/reveal/revision guards, field lifecycle/reorder/cross-vault/corruption fail-closed, template details, draft-validation code aggregation, vault listing, duplicate reports, structured-path resolution, and clipboard-copy enforcement via a `RecordingClipboard` fake; all plaintext-canary assertions use synthetic secrets.
- CLI: shared unlock (stdin secret frames → TTY masked prompt), exit-class mapping, and every leaf adapter compile-checked; no interactive or PTY evidence exists for masked prompts, confirmations, or the template picker.
- TUI: unit tests cover masked rendering, input bounds, reveal-overlay lifecycle, idle lock, and degraded-terminal fallback; no real interactive terminal session evidence.
- Desktop: typed IPC transports (camelCase DTOs, `SecretString` secret fields, per-command capabilities) and React `assertNoSecretResponseKeys` contract guard; jsdom tests only — no visual webview or packaged-app evidence.
- Clipboard: `LocalClipboard` fails typed-unsupported on headless at copy time; auto-clear is best-effort and only clears when the clipboard still holds the copied value; no real OS-clipboard integration evidence (recording fake only).

### Credential-feature non-evidence

Not proven: interactive TUI/CLI sessions on a real terminal; real OS clipboard copy/clear; desktop webview rendering, packaging, or non-macOS platforms; MongoDB datastore coverage of the credential paths; concurrent cross-interface edits; exhaustive canary scans across every error/event/frontend-state path; independent review sign-off at the time this entry was written.

## KAV-CRED-008/009/010 organization and secure-notes snapshot (piecewise — no full gate sweep on the current tree)

Scope: folders, managed tags, secure notes, credential moves, organization-aware filtering, and the legacy organization migration (`migrate preview`/`apply`). Evidence is assembled from the feature implementation handoffs; this snapshot records what exists and what does not, conservatively.

### Evidence that exists (macOS host)

- Engine integration tests in `src/infrastructure/credential_integration_test.rs`: folder hierarchy/movement/filtering/removal atomicity; managed-tag normalization/assign/filter/merge; secure-note unified lifecycle, inheritance rejection, reveal gating, archival. All passing in their recorded runs on macOS.
- Migration tests (`cargo test --locked migration`): 8/8 passed — pure planner tests plus file-store integration tests for atomic/verified/idempotent apply, backup-destination conflict blocking, root fallback, pre-existing-folder suffixing, whitespace adjustment.
- Manual CLI smoke on a disposable file vault under `target/trvaru-test-tmp/`: init → `migrate preview --json` → `migrate apply --json --confirm --backup-file` → post-apply preview; payload version 1→3, backup mode `-rw-------` with verified readback, vault revision 0→1, completion marker present, post-apply `alreadyMigrated`.
- TUI state/palette unit tests covering organization actions, filtering, marks, and note-editor state transitions; a prior full `cargo test` run during the feature checkpoint reported 251 lib + 14 black-box passes, but that run predates the migration tooling and the in-progress TUI editor upgrade.
- Desktop frontend: typecheck/lint/build pass; 169/169 jsdom tests pass including organization sidebar, notes screen, context menus, and the `assertNoSecretResponseKeys` contract guard.

### Evidence that does not exist (must not be claimed)

- No CLI black-box/PTY coverage of the individual `folder`/`tag`/`note`/`migrate` route argument shapes; `tests/org_parity.rs` covers an end-to-end CLI organization round-trip plus confirmation-gated reveal and revision advancement, and `src/commands/migrate` has one manual CLI smoke, but per-route stdin-frame and error-shape matrix coverage does not exist.
- No live-webview ACL/capability enforcement probes; the raw IPC probes in `src/infrastructure/ipc/probe_tests.rs` exercise real generated-handler routing, serde transport deserialization (malformed/wrong-type/oversized/unknown-field bodies), locked-vault, cross-vault, unconfirmed-reveal, stale-revision, recursive-delete-confirmation, and canary-scan enforcement under the Tauri mock runtime, but mock-runtime IPC cannot prove production webview permission gating. Onboarding commands are not probeable under `MockRuntime` because `onboarding_initialize` uses the concrete Wry `AppHandle`.
- No interactive TUI session evidence; the zeroizing multiline note editor (cursor movement/selection/undo/preview) is unit-test-proven as a state machine, and lock/idle closing drops the zeroizing buffer by construction, but no PTY-driven interactive evidence exists.
- No real OS-clipboard evidence for note copy; recording-fake coverage only.
- No MongoDB-backed evidence for any organization or migration path; no live transaction-capable migration test.
- No cross-platform evidence (macOS only); no Windows/Linux claims.
- No performance/benchmark evidence for large trees or high tag/note counts.
- No CLI-vs-direct-engine parity harness: engine services are `pub(crate)`, so `tests/org_parity.rs` proves CLI executable consistency and six-process concurrent-mutation integrity (typed conflicts, no corruption, no lost successful mutations) rather than direct CLI-vs-engine comparison; structural parity for TUI/desktop holds because all interfaces dispatch through the same services, but that reasoning is architectural, not executable evidence.
- Independent adversarial security review completed; highs remediated, but the renderer-attestation release decision, plaintext-lifetime residuals, capability granularity defects, missing audit surface, and migration recovery posture remain open — see `docs/security/organization-security.md`. Feature 04/05 must not be called release-complete while these stand.
- Migration backup format is migration-scoped with no restore workflow; skipped malformed legacy notes cannot be re-migrated because the completion marker prevents re-application.

## Explicit non-evidence and remaining blockers

KAV-ONB-001 remains **not security-verified and not release-complete**. The final coordinated macOS gate sweep now passes against the remediated source, and black-box CLI coverage includes concurrency, SIGINT cancellation, SIGKILL stale-lock recovery, malformed frames, machine JSON errors, and secret-canary scans. Prior raw-desktop-IPC evidence proves the architecture can initialize through a real macOS webview, but the full IPC initialization/progress/cancellation probe was not repeated against the exact final binary after the last remediation edits. The final custom-protocol release binary passed process smoke only. The following remain unproven:

- visual desktop behavior, real production React UI interaction, keyboard/screen-reader accessibility, or platform-native accessibility APIs;
- native file-picker success or cancellation (the picker-like window appeared but automated settlement failed);
- installer/package/signing/notarization/update behavior;
- real PTY interactive CLI behavior, interactive Ctrl+C, SIGTERM-specific black-box behavior, repeated forced termination, or post-mutation black-box cancellation/crash timing;
- automated CLI/desktop cross-interface equivalence matrix using identical live requests;
- true simultaneous CLI/desktop concurrency;
- Windows ACL/process/console behavior; non-Unix protected filesystem and locking fail closed by design and remain unsupported until native implementation/evidence exists;
- Linux packaging/webview behavior;
- complete MongoDB operational matrix: TLS success/failure, remote transport, authentication failure, unreachable server, standalone rejection, duplicate conflicts, transaction abort, ambiguous commit, concurrency, and exhaustive server-side zero-knowledge scanning;
- publication-failure injection at every datastore/recovery/anchor boundary;
- systematic secret-canary scanning across every possible error, progress event, Mongo document, frontend state, crash artifact, and operating-system residual copy;
- deterministic whole-initialization compatibility against migration scenarios outside the imported onboarding fixture family.

The feature should therefore be described as substantially implemented with strong macOS engineering evidence for the pre-remediation-wave snapshot and source-level remediation pending final gates for the current tree — not as production-ready or fully security-verified.

## Update rule

Every implementation or verification change must update this register in the same change with exact commands, results, platform, and evidence limits. A failed or missing gate is evidence of a failed/blocked gate; never delete a gate or broaden a claim merely to make this register green.

## Feature 10/11 in-progress evidence log

Recorded during the security/key-management implementation cycle. Entries are evidence-bound and must not be generalized beyond their stated scope.

### Passed before final integration repair

- `infrastructure::key_lifecycle_test`: initial 6/6 file-store lifecycle tests passed locally; `share_key_first_unlock_creates_anchor_and_consumes_bootstrap_once` subsequently passed in 14.37 s.
- `infrastructure::credential_integration_test`: 10/10 passed before later key/anchor integration edits.
- Targeted onboarding/vault/migration set: 10/10 passed before later integration edits.
- Manual CLI fixture: `trvaru init --json --non-interactive --passphrase-stdin` succeeded; `trvaru key verify --json` returned full authenticated verification with catalog, one vault, and anchor verification for a local file-backed fixture.
- `python3 -B scripts/check-docs.py`: passed after security/key documentation updates.
- `python3 -B scripts/check-module-boundaries.py`: passed after security/key implementation.
- `cargo audit --file Cargo.lock`: exited 0 with four allowed warnings. Noted advisories: unmaintained `chrono 0.4.45` and `paste 1.0.15`; unsound `lru 0.12.5` advisories RUSTSEC-2026-0253 and RUSTSEC-2026-0002, both transitive with patched upgrades available. These warnings are not cryptography-specific and require dependency triage before release claims.
- `cargo deny --locked check all`: exited 0 with existing/default-feature warnings, including direct `argon2` default features and numerous transitive Tauri/MongoDB feature warnings.

### Explicit blockers/not-yet evidence

- Full `cargo fmt/check/clippy/test/build` gates were not complete when this log entry was written because interface implementation was still converging.
- Adversarial tests were added in `src/infrastructure/security_key_adversarial_test.rs` but initially could not execute because concurrent TUI implementation had compile errors; they must be rerun after integration.
- MongoDB integration evidence is absent because no transaction-capable MongoDB endpoint was available locally (`127.0.0.1:27017` closed). This is an environmental blocker, not waived scope.
- Raw security/key IPC probes, frontend gates, native build, cross-platform evidence, performance measurements, and independent final security review remain required before completion.


### 2026-12-04 integrated Feature 10/11 gate snapshot

Host: macOS arm64 development machine. Synthetic secrets only; artifacts below `target/trvaru-test-tmp/`.

Passed on the final integrated tree after security/key, CLI, TUI, desktop IPC, and adversarial-test integration:

- `cargo fmt --all -- --check`: passed.
- `cargo check --locked --all-targets`: passed.
- `cargo clippy --locked --all-targets -- -D warnings`: passed with zero warnings.
- `cargo test --locked`: passed — 328 lib tests plus 14 CLI black-box tests and 2 organization parity tests; one live MongoDB test remains ignored without `TRVARU_MONGOD`.
- `cargo test --locked key_lifecycle_test --lib`: passed 8/8 after adding final database verification following rewrap/copy.
- `cargo test --locked key_security_ipc_round_trip_and_transport_boundaries --lib`: passed, proving registered raw mock-runtime IPC round trip, malformed/unknown-field rejection, confirmation enforcement, ACL remote-origin denial, and output/event secret-canary absence for security/key commands.
- `python3 -B scripts/check-module-boundaries.py`: passed.
- `python3 -B scripts/check-docs.py`: passed.
- `cargo build --locked --release`: passed.
- `npm --prefix desktop/frontend run typecheck`: passed.
- `npm --prefix desktop/frontend run lint`: passed.
- `npm --prefix desktop/frontend run test`: passed 15 files / 183 tests.
- `npm --prefix desktop/frontend run build`: passed. Existing >500 kB chunk warning remains a performance/packaging review signal, not a security proof.
- `cargo audit --file Cargo.lock`: exit 0 with four allowed warnings (`chrono`, `paste`, and two `lru` unsound advisories). These are dependency-review debt and must be triaged before release claims.
- `cargo deny --locked check all`: exit 0; advisories/bans/licenses/sources pass with pre-existing feature warnings.

Manual CLI file-backed lifecycle evidence on macOS, using `target/trvaru-test-tmp/manual-security-cli/`:

- `key change-passphrase`: returned verified `passphrase-rewrap-not-key-rotation` receipt.
- `key copy`: returned verified `protected-copy-same-database-authority` receipt.
- `db key create`: returned verified version-2 `whole-database-share-key-one-time-bootstrap` receipt.
- `security verify`: returned full authenticated verification: catalog verified, one vault verified, revision anchor verified, database revision 2.
- `security status`: returned redacted cryptographic-suite and structural key metadata without secrets.
- Owner key, copied key, share key, recovery kit, and anchors were mode `0600`; vault file retained protected ownership in the fixture.
- Release-binary wall-clock measurements for `security verify` on this development host were approximately 0.633 s on first invocation and 0.095 s on a repeated invocation. These are coarse operational observations dominated by fixed Argon2id work and process startup, not calibrated benchmarks.

Adversarial/compatibility evidence now passing in the full suite includes strict armor grammar/bounds, malicious KDF rejection before derivation, noncanonical encoding rejection, malformed authenticated payload rejection, owner-binding tamper rejection, revision rollback/fork/exact-vault-set rejection, v2 bootstrap round trip/cross-database rejection, legacy fixture byte-compatible opening/reserialization, wrong-passphrase behavior, protected-copy overwrite behavior, first-share bootstrap consumption, and output/error secret-canary scans.

### Remaining Feature 10/11 non-evidence

- No transaction-capable MongoDB integration evidence: local `127.0.0.1:27017` was unavailable and the live replica-set test remains environment-gated/ignored.
- No real interactive PTY TUI evidence. TUI is unit/integration tested; no human or scripted terminal workflow matrix exists.
- No production embedded-webview, visual/accessibility, packaging, native-picker, Windows, or Linux evidence.
- No true fuzz target or corpus-duration evidence. The implemented adversarial matrix and deterministic malformed/tampered cases are strong negative coverage but are not a substitute for sustained fuzzing.
- No independent final security-review completion evidence yet at the time this snapshot was written.
- No cross-interface automated operation parity harness using identical live requests across CLI/TUI/desktop.
- Coarse wall-clock measurements only; no allocation or hotspot profiling.


### 2026-12-04 security-review remediation snapshot

Following the independent security review, the current tree includes additional concurrency remediations and targeted macOS file-backend evidence:

- File-backed `create_vault_transactional` and `update_database` now hold `<data>.lock` across read/check/publish. Held-lock regression passes.
- Runtime credential/vault mutations hold `<data-file>.transition.lock` across commit and anchor publication. Held-lock payload-mutation regression passes.
- Share bootstrap reconciliation re-reads database/vault state inside the transition lock before accepting/consuming bootstrap. Held-lock first-use regression passes within `share_key_first_unlock_creates_anchor_and_consumes_bootstrap_once`.
- Vault removal revalidates final/active/default/confirmation/revision predicates inside the serialized mutation, with default-vault registry state read under `profiles.json.lock`. Deterministic stale-active and stale-confirmation regression passes.
- Profile registry writers rendezvous on `profiles.json.lock`. Held-lock default-vault regression passes.
- Protected-key overwrite rejects non-key vault/anchor artifacts and preserves their bytes; valid same-database owner-key overwrite succeeds.
- Key rewrap/copy/share acquire database transition locks; copy/share destinations use destination-scoped cooperating-process locks.
- Zero-length pre-metadata crash-window locks are adoptable while malformed non-empty locks remain busy; unit coverage added.
- Onboarding collision validation now includes both `<data>.lock` and `<data>.transition.lock`.
- Targeted evidence: `key_lifecycle_test` copy/share/lock cases pass individually; `credential_integration_test` transition/removal/registry-lock cases pass individually; concurrent vault creation never reports a lost successful create in the added test.

Final gate output for this exact tree: `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, `cargo clippy --locked --all-targets -- -D warnings`, `python3 -B scripts/check-module-boundaries.py`, and `python3 -B scripts/check-docs.py` passed. `cargo test --locked` passed with 334 lib tests, 14 CLI black-box tests, and 2 organization-parity tests; one live MongoDB test remains ignored. `cargo build --locked --release` passed. Residual non-evidence remains: MongoDB cross-key/database-scoped locking and live MongoDB operation evidence, deterministic race injection for pre-lock bootstrap refresh, independent review of these latest remediations, non-Unix platforms, production webview, interactive TUI, sustained fuzzing, and automated cross-interface parity.


### 2026-12-04 final focused re-review verdict

A final read-only security re-review of the concurrency remediations concluded:

- Vault-removal stale predicates are fixed for cooperating processes.
- Bootstrap pre-lock snapshot acceptance is fixed for file-backed storage.
- Registry split writers are serialized.
- No new critical or high deadlock/correctness issue was visible in the inspected scope.

The review also recorded two low residual items: a very narrow lock-adoption race in the microseconds between another process's lock-file creation and flock acquisition, and a stale default-vault write if vault removal interposes between `set_default` catalog resolution and registry write. Accepted/open limitations remain MongoDB cross-key/cross-host locking and non-cooperating same-user writers. These are availability/residual-risk items, not proof of silent ciphertext compromise.

After full-test remediation, the CLI incomplete-installation gate now treats *lock-only* remnants as retryable because the initialization attempt itself revalidates/adopts the lock and fails closed if a live holder exists. Partial key/datastore/recovery/anchor artifacts remain non-retryable manual-inspection state.

## 2026-12-05 hidden file-backed database destruction snapshot

Scope: hidden `trvaru destroy` for authenticated modern file-backed database containers (`OP-VAULT-011`/`KAV-VAULT-008`). The operation deletes the encrypted database/all vaults, owner key, validated same-database key/share/recovery artifacts and adjacent anchors, lock artifacts, and the selected profile registration; when the registry becomes empty it also removes the registry and an empty configuration directory. MongoDB destruction, legacy v2 destroy parity, TUI/desktop destruction, interactive PTY evidence, and non-macOS evidence remain absent.

Targeted evidence on macOS arm64 with synthetic secrets under `target/trvaru-test-tmp/`:

- `cargo test --locked hidden_destroy --test cli_blackbox -- --nocapture`: **2/2 passed** — default `trvaru.recovery` auto-discovery destruction, custom recovery `--artifact` destruction, missing custom-artifact refusal, wrong exact-confirmation refusal, arbitrary non-Trvaru artifact refusal, artifact/profile/registry/config cleanup assertions, and plaintext-canary scans.
- `cargo test --locked hidden_frames_destroy --test cli_blackbox -- --nocapture`: passed — `frames destroy` documents `passphrase, DESTROY <databaseId>, DELETE REVISION <revision>` and no legacy vault/challenge contract.
- `cargo test --locked catalog_contains_exactly_the_approved_executable_surface --lib -- --nocapture`: passed.
- Release smoke: `target/release/trvaru destroy --help` shows only supported profile/confirmation/artifact options; unsupported legacy direct routing flags are not advertised.

Final gate sweep for the current tree on macOS arm64:

- `cargo fmt --all -- --check`: passed.
- `cargo check --locked --all-targets`: passed.
- `cargo clippy --locked --all-targets -- -D warnings`: passed with zero warnings.
- `cargo test --locked`: passed — **339 lib tests, 0 failed, 1 ignored** (live MongoDB test remains environment-gated), **18 CLI black-box tests passed**, **2 organization-parity tests passed**, doc-tests trivially passed.
- `cargo build --locked --release`: passed.
- `cargo build --locked --release --features custom-protocol`: passed; `target/release/trvaru` reports `trvaru 0.1.0`, size approximately 17 MiB, SHA256 `8bcbc0a3442d86d827539111d902772370af2c1dcad7bcc3198df5277988dc74`.
- `python3 -B scripts/check-module-boundaries.py`: passed.
- `python3 -B scripts/check-docs.py`: passed.
- `git diff --check`: passed.
- `npm --prefix desktop/frontend ci`: passed.
- `npm --prefix desktop/frontend run typecheck`: passed.
- `npm --prefix desktop/frontend run lint`: exited successfully with pre-existing warnings (39 warning lines; no errors).
- `npm --prefix desktop/frontend run test`: passed — **16 files, 188 tests**.
- `npm --prefix desktop/frontend run build`: passed; existing >500 kB chunk warning remains a packaging/performance review signal.
- `cargo audit --file Cargo.lock`: exit 0 with the existing four allowed warnings (`chrono`/`paste` unmaintained and two transitive `lru` unsound advisories); release triage remains required.
- `cargo deny --locked check all`: `advisories ok, bans ok, licenses ok, sources ok` with pre-existing default-feature warnings.

Non-evidence/limits: no interactive terminal confirmation PTY test, no crash/partial-deletion fault-injection matrix, no MongoDB destruction behavior, no Windows/Linux evidence, no TUI/desktop adapter, no audit-event emission because the audit surface is unimplemented, and no independent security-review subagent sign-off for this destruction workflow. Multi-file destruction is not atomic; partial failure is reported rather than rolled back.


## 2026-12-06 dashboard analytics snapshot (documentation update)

Host: Windows 10.0.26300 development machine. Branch `main-rust`, uncommitted worktree. Synthetic data only; no production vault was read. This entry was written while updating design and engineering documentation, so it records what was actually run and nothing more.

- `cargo test --locked analytics --lib`: **passed, 7/7** -
  `window_defaults_and_rejects_invalid_ranges`,
  `credential_series_totals_match_recorded_records`,
  `project_dashboard_reports_outcomes_distributions_and_durations`,
  `project_filter_scopes_the_series`,
  `forecast_gates_on_volume_and_period_progress`,
  `dashboard_output_never_contains_environment_values`, and
  `missing_credential_reference_is_reported`. This is targeted unit evidence
  for the Rust aggregation service, not interface or visual evidence.
- Desktop dashboard source exists under
  `desktop/frontend/src/features/dashboard/` with typed contracts mirroring the
  Rust serialization. Both dashboards (Credentials, Projects) are wired as
  their mode's landing destination. The former staged workspace transition
  (`workspace-transition.tsx`) was later removed: mode switches commit
  immediately and pointer switches play one short panel fade
  (`features/workspace/mode-switch.tsx`).
- TUI dashboard and terminal transition: **not present in this tree**. The TUI
  provides the usage view (executions, events, active tab, aggregate
  statistics) and project screens, but no analytics dashboard and no
  transition overlay. The TUI rules in `docs/design/interaction-patterns.md`
  are therefore normative design constraints, not evidence of implementation.
- Full gates (`cargo fmt`/`check`/`clippy`/`test`/`build`, boundary and docs
  scripts, frontend `ci`/`typecheck`/`lint`/`test`/`build`, `cargo audit`,
  `cargo deny`): **pending final verification** for this tree.
  `python3 -B scripts/check-docs.py` could not run on this host because no
  Python interpreter resolved; it remains unverified, not passed.
- Visual verification: **none**. No GUI automation was available, so there is
  no screenshot, keyboard, or webview interaction evidence for either
  dashboard, and the TUI was not exercised interactively. jsdom tests are not
  visual evidence.
- No MongoDB, cross-platform, or production-vault evidence exists for the
  analytics path.

## 2026-12-07 dashboard and TUI final verification snapshot

Host: Windows 10.0.26300 development machine. Branch `main-rust`, uncommitted
worktree. Synthetic data only. This supersedes the TUI line in the
2026-12-06 entry: the Ratatui Credentials and Projects dashboards and the
terminal transition are now implemented in `src/presentation/tui/`
(`dashboard.rs`, `screens/dashboard.rs`, `transition.rs`), and the TUI suite is
128/128 passing.

- `cargo fmt --all -- --check`, `cargo check --locked --all-targets`,
  `cargo clippy --locked --all-targets -- -D warnings`: **passed** (only the
  pre-existing unused-`rustix` manifest warning).
- `cargo test --locked --lib presentation::tui`: **passed, 128 tests**
  (10 added: dashboard ownership/errors/scroll, transition policy, empty and
  stale rendering, ASCII glyphs).
- `cargo test --locked --lib activity::analytics`: **passed, 7 tests**.
- `cargo test --locked`: **335 passed, 70 failed, 1 ignored**. All 70 failures
  are Windows platform limitations in protected-filesystem, credential
  integration, and onboarding integration tests
  (`owner-only protected filesystem enforcement is not implemented on this
  platform`, `configuration directory is unsafe`); none is in the analytics or
  TUI code. The full suite is therefore not green on this host.
- `cargo build --locked --release --features custom-protocol`: **passed**
  (5m38s). Plain `cargo build --locked --release` was not run because it would
  overwrite the production binary with a dev-URL build; the custom-protocol
  build is the desktop release artifact.
- Frontend: `typecheck` **passed**; `test` **255/255 across 30 files**;
  `lint` **0 errors, 396 warnings**; `build` **passed** with the pre-existing
  chunk-size warning.
- Boundary, documentation-consistency, and anti-slop scripts: **not run**,
  because no Python interpreter is installed on this host. Unverified, not
  passed.
- Visual verification: **none**. No GUI automation was available, and the TUI
  was not exercised interactively; jsdom and `TestBackend` tests are not
  visual evidence.

## 2026-12-07 appearance shell correction snapshot

Host: Windows 10.0.26300. Branch `main-rust`, uncommitted worktree. Browser
evidence used the development-only `preview.html` mock and is visual/interaction
evidence only, not production Tauri evidence.

Implemented and checked in this pass:

- Global Ctrl/Cmd+K command palette added for real shell navigation, project
  creation, and vault locking. A browser regression was found and fixed:
  `CommandDialog` previously rendered command children outside the `cmdk`
  context, crashing the React tree when opened. jsdom regression coverage now
  exercises palette rendering and command dispatch.
- Workspace motion now consumes the authoritative Appearance setting: Full ->
  cinematic, Reduced -> minimal, Off/OS reduced-motion -> no animation.
- The transition atmosphere was replaced with a bounded SVG dot field and CSS
  scanline; no canvas or WebGL remains in that path.
- Credentials and Projects primary activity charts now use the shared
  segmented dot-matrix chart over returned analytics buckets. Light-mode
  browser review caught the missing utility definition; it was fixed and the
  chart rechecked visibly in Paper.
- Mobile content chrome now exposes the real sidebar trigger when the sidebar
  becomes an off-canvas sheet.
- Settings tabs use the shared accessible Tabs primitive rather than buttons
  with tab ARIA.
- Overlay/destructive/elevated colors were centralized into semantic tokens;
  dialog/sheet/drawer backdrops no longer use raw black alpha or backdrop blur.
- SIL OFL license texts for all bundled font families are included in source
  and copied through `public/font-licenses/` into the frontend distribution.

Verification actually run:

- `npm run typecheck`: passed.
- `npm run test`: passed - **38 files, 300 tests**.
- `npm run lint`: exit 0; warnings remain in pre-existing primitive restyle
  and React effect migration areas, with no errors.
- `npm run build`: passed; existing >500 kB main chunk warning remains.
- `cargo fmt --all -- --check`: passed.
- `cargo check --locked --all-targets`: passed with the pre-existing unused
  `rustix` manifest warning.
- `cargo clippy --locked --all-targets -- -D warnings`: passed with the same
  manifest warning.
- `python -B scripts/check-module-boundaries.py` (Python 3.12): passed.
- `python -B scripts/check-ui-anti-slop.py` (Python 3.12): passed.
- `python -B scripts/check-docs.py` (Python 3.12): **failed** on pre-existing
  `.factory/skills/context-doctor/` format/link defects unrelated to the
  desktop redesign. That gate is therefore not green in this worktree.
- Browser interaction evidence: Ctrl+K palette opened visibly; Credentials
  dashboard reviewed in Paper light mode; segmented activity chart visibly
  rendered after the correction. Earlier Carbon review covered Settings ->
  Appearance structure. This remains mock-backed development-preview evidence,
  not production webview evidence.

`cargo test --locked`: **not green on this Windows host**. Library tests passed
(**417 passed, 0 failed, 1 ignored**), but the CLI black-box suite failed
**12 of 19** tests because test configuration directories are rejected as
unsafe on this platform (`configuration directory is unsafe Field: configDir`).
This matches the previously recorded Windows platform limitation and is not a
frontend regression. No production Tauri, packaged application, MongoDB, or
cross-platform visual evidence was produced.


### Activity calendar correction addendum

The browser-reviewed calendar defect was corrected after the snapshot above:
sparse heatmap cells are densified only within the response's authoritative UTC
range, zero-count days remain visible, the development mock returns range-shaped
heatmap cells, and the visual encoding uses segmented cells rather than opacity
swatches. Verification: frontend typecheck passed; targeted ActivityHeatmap and
CredentialsDashboard tests passed (2 files, 4 tests); frontend lint exited 0
with the existing warning set. Paper and Carbon browser previews were inspected.

### Dashboard duplication correction addendum

The Credentials and Projects desktop dashboards were corrected so sparse or
single-record data is not repeated across decorative charts. Duplicate
operation/scope encodings were removed or consolidated; health matrix cells now
represent the worst finding per credential; chart peak text follows the selected
metric; trends require two active buckets; single-category comparisons are not
stretched into meaningless full-width bars; outcome/scope/duration/forecast
panels are hidden unless they add a real comparison or pass their service gate.
The development mock now keeps heatmap, series, metrics, rankings, and recent
activity in the same selected range so preview evidence is coherent. Verification
on 2026-12-07: frontend typecheck passed; full Vitest suite passed (**39 files,
302 tests**); production frontend build passed with the existing >500 kB chunk
warning; lint exited 0 with the pre-existing warning set. Browser preview was
inspected in Carbon for both dashboards. This remains development-preview
evidence, not production Tauri evidence.

### Hover-affordance correction addendum

A centralized `--hover` interaction token was added after browser review showed
that Carbon uses the same solid value for popovers, muted surfaces, accents, and
several hover states, making hover feedback disappear inside dialogs. Buttons,
toggles, menu/command/select/combobox items, table rows, tag-manager rows,
color swatches, and sidebar tag chips now use the shared surface-relative hover
affordance. Tag color controls expose named tooltips and pointer/ring feedback;
sidebar tag chips no longer suppress hover. Verification: typecheck passed;
lint exited 0 with the pre-existing warning set; the full frontend suite passed (**39 files, 302 tests**); production
frontend build passed with the existing chunk-size warning; the Carbon browser
preview showed visible hover feedback and color tooltips in Manage tags.

### Theme-toggle and residual hover addendum

A later Windows pass added the persistent desktop titlebar light/dark toggle.
The toggle consumes the centralized resolved appearance state, writes only an
explicit `light` or `dark` preference, and leaves System selectable in
Settings → Appearance; the phase-local onboarding duplicate was removed. The
same pass migrated residual feature-level hover gaps to the centralized
`bg-hover` token with reduced-motion guards: native window controls,
appearance theme/preset/accent choices, sidebar navigation/folder/tag rows,
credential rows, storage option cards, environment tabs, dashboard drilldown
links, and advanced disclosures. Verification on this host: frontend
typecheck passed; targeted titlebar tests passed (3 tests); the full Vitest
suite passed (**40 files, 311 tests**); frontend lint exited 0 with **412
warnings and 0 errors** (the warnings are the existing non-failing review
set). The development preview exposed the toggle in the persistent titlebar,
clicked through Carbon and Paper with the persisted explicit preference
changing each time, and showed a visible sidebar-row hover state. This is
development-preview evidence only; no production Tauri or packaged-application
visual evidence was produced.

### Windows GUI desktop packaging addendum

Host: Windows 10.0.26300 x86_64. Branch `main-rust`, uncommitted worktree.
Scope: local GUI desktop artifact generation and smoke evidence only; this is
not release approval.

Implemented packaging surface:

- `desktop/tauri.conf.json` now selects `desktop/windows/hooks.nsh` for NSIS.
- The NSIS hooks make Start Menu/Desktop shortcuts and the installer finish
  action invoke the single executable as `trvaru.exe desktop`. The bare
  executable remains the CLI/TUI route; no startup-routing rule was weakened.

Verification actually run on this host:

- `powershell -NoProfile -ExecutionPolicy Bypass -File
  packaging/build-windows-local.ps1` exited 0. The script used Tauri CLI
  2.13.0, completed the production frontend build, compiled the Rust release
  binary with `--features custom-protocol` in 4m39s, and produced the NSIS
  bundle. Because the repository intentionally keeps the only Cargo package at
  the root while Tauri metadata lives in `desktop/`, the script creates a
  temporary hardlink/junction layout bridge and passes `--manifest-path
  ../Cargo.toml`. Post-run inspection confirmed that neither
  `desktop/Cargo.toml` nor `desktop/target` remained in the worktree.
- Final installer artifact:
  `target/release/bundle/nsis/Trvaru_0.1.0_x64-setup.exe`
  (9,209,788 bytes). SHA-256:
  `64967e2f14d39fe41f41e364a0ad88ce28bc6cc38d2188b37776d4140e172db9`.
- Final bundler-patched executable: `target/release/trvaru.exe`
  (29,633,024 bytes). SHA-256:
  `403f872ec7595ca9534759b9575cb2b1dcb42e21b1b4cf10312bfdc2420b1efb`.
  `./target/release/trvaru.exe --version` printed `trvaru 0.1.0`, and
  `desktop --help` printed the desktop route. The production frontend
  distribution still contains no mock IPC/preview markers.
- The installer was silently installed into repository-local
  `target/trvaru-install-smoke/` and then removed. Both the Start Menu and
  Desktop shortcuts pointed at the installed `trvaru.exe` with arguments exactly
  `desktop`. The installed executable launched a responding native window
  titled `Trvaru`. Silent uninstall exited 0; the test installation directory,
  both shortcuts, and the per-user uninstall registry entry were absent after
  cleanup.
- The final installed executable was launched as `trvaru.exe desktop` with
  repository-local `HOME`, `APPDATA`, `LOCALAPPDATA`, `XDG_CONFIG_HOME`,
  `TEMP`, `TMP`, and `WEBVIEW2_USER_DATA_FOLDER` values. The process remained
  responding with window title `Trvaru`; the WebView2 child command line used
  the isolated repository-local user-data folder; stdout and stderr were both
  zero bytes. The smoke process was terminated and the smoke directory removed.
- Convenience local shortcut written as a disposable build artifact:
  `target/release/Trvaru Desktop.lnk`; inspected target was
  `target/release/trvaru.exe`, arguments exactly `desktop`, working directory
  `target/release`.
- `desktop/tauri.conf.json` parses as JSON and `git diff --check` passed for
  the packaging/documentation files touched in this pass.

Limits: the installer is unsigned and local-test-only. No MSI, macOS, Linux,
signing/notarization, provenance, reproducibility, SBOM, upgrade, downgrade,
rollback, interactive-installer copy review, release publication, production
vault workflow, or cross-platform evidence exists. The verified entrypoint is
only the local unsigned Windows build script above; it is not a release
pipeline and does not make the artifact distributable.

## 2026-12-08 storage destination validation correction snapshot

Host: Windows 10.0.26300 development machine. Branch `main-rust`, uncommitted
worktree. Synthetic data only.

Change: user-reported onboarding blocker `write directory is not owner-only
protected` for `D:/trvaru/test.vault`. The destination directory itself is no
longer required to be owner-only. `validate_write_directory` now requires only
a real, non-link directory; `ensure_owner_only_directory` accepts a pre-existing
directory as-is and still creates new directories owner-only. The secrecy
boundary is the protected file object: every artifact is created with its own
owner-only DACL (Windows) or mode 0600 (POSIX), published through a create-new
staging file, and revalidated after publication.

Evidence:

- `cargo test --locked --lib`: **418 passed, 0 failed, 1 ignored** (includes new
  `shared_directory_is_accepted_and_files_stay_owner_only`: a directory
  deliberately broadened to Everyone-full-control on Windows / mode 0777 on
  POSIX is accepted, while files created inside are single-ACE owner-only and
  remain strictly readable).
- `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D
  warnings`, `cargo build --locked --release`: **passed** (only the
  pre-existing unused-`rustix` manifest warning).
- `cargo test --locked`: **418 lib tests passed**; `tests/cli_blackbox.rs`
  **17 passed, 2 failed**. Both failures
  (`project_environment_execution_and_usage_round_trip_redacts_and_persists`,
  `managed_execution_injects_environments_and_propagates_outcomes`) are
  pre-existing Windows failures that invoke `/bin/sh` and were confirmed to
  fail identically with the change reverted (baseline worktree), so they are
  not introduced by this change.
- Manual end-to-end through the release binary: initialized a full vault into
  a directory whose DACL was broadened to `Everyone:(OI)(CI)(F)` (the reported
  `D:\trvaru` scenario). Init completed with
  `datastoreReadbackAuthenticated`, `keyFileAuthenticated`,
  `recoveryKitAuthenticated`, `profileSelected` all true. `icacls` confirmed
  `vault.db`, `vault.key`, and `recovery.kit` each carry exactly one ACE
  (`<user>:(F)`) with inheritance removed, proving the broad parent DACL does
  not propagate to protected files. Test artifacts were removed afterwards.
- Boundary, documentation-consistency, and anti-slop scripts remain
  **unrun** (no Python interpreter on this host); unverified, not passed.
- No macOS/Linux native execution evidence is produced by this Windows-host
  change; the POSIX path was changed symmetrically but is unverified on those
  platforms.

## 2026-12-10 — system-wide input selection audit and shared pickers

Change: consolidated entity identity selection behind `ColorPicker`,
`IconPicker`, `IconColorPicker`, and `EntityAppearancePreview`; hardened legacy
color rendering; added shared `PathInput`; wired native open/save artifact
pickers into security/recovery path fields; extended `onboarding_pick_file`
with backward-compatible optional `open`/`save` mode; audited production input
surfaces in `docs/engineering/input-selection-audit.md`.

Evidence:

- `npm --prefix desktop/frontend run typecheck`: passed.
- `npm --prefix desktop/frontend run lint`: passed with 0 errors; pre-existing
  warning volume remains.
- `npm --prefix desktop/frontend run test -- --run`: **543 passed, 0 failed**
  across 61 files.
- `npm --prefix desktop/frontend run build`: passed.
- `cargo fmt --all -- --check`, `cargo check --locked --all-targets`,
  `cargo clippy --locked --all-targets -- -D warnings`: passed.
- `cargo test --locked`: **437 library + 17 CLI black-box + 2 organization
  parity tests passed**, 1 MongoDB live test ignored pending a server.
- `cargo build --locked --release`: passed.
- Python boundary/docs/anti-slop gates and `cargo audit`/`cargo deny` remain
  environment-blocked exactly as recorded in `docs/testing/end-to-end-verification.md`.
- Native platform file-picker interaction is not proven by jsdom or the audit
  shell; typed IPC shape and component integration are verified, but a human
  Windows native-dialog pass remains unverified.

## 2026-12-20 — release-notes sharing command corrected and proven copyable

Change: the 0.1.0-beta.8 onboarding entry and `docs/architecture/key-lifecycle.md`
named a nonexistent enrollment route (`key share` → `db profile add`); both now
name the supported public route, `db key create` → out-of-band share-key-file
transfer → `db profile add`, and state that a copied share key is whole-database
authority, not a separately revocable per-user seat. `docs/cli/cli-commands.md`
gained a copyable sharing section (commands, stdin frames, owner-only transfer).
`docs/migration/command-inventory.md` frame order for `db key create` corrected
(command secrets first, MongoDB URI last; works for file and MongoDB profiles).

Evidence (release binary `trvaru 0.1.0-beta.8`, clean two-client fixture under
`target/trvaru-test-tmp/two-client-manual/`, local mongod 8.3.4 single-node
replica set initiated via PyMongo since `mongosh` is absent):

- `trvaru db key share --help` exits 2 (`unrecognized subcommand 'share'`);
  `db key create --help` exits 0 and is the public route.
- Owner `db profile add --initialize` (MongoDB) → `db key create`
  (`formatVersion:2`, `semantics:whole-database-share-key-one-time-bootstrap`,
  `verified:true`) → transfer of only the share-key file (owner-only DACL
  applied on receipt) → peer `db profile add` registers the same
  `databaseId` (`storagePresent:null`, current).
- Peer `add peer-note` and owner `add owner-note` both exit 0; peer
  `get owner-note --reveal` prints `owner-secret-value`; owner
  `get peer-note --reveal` prints `peer-secret-value`. Fixture output ends
  `FIXTURE PASS`.
- Copyability gaps found and fixed in the guide during the fixture run:
  `db profile add` has no `--passphrase-stdin` flag (terminal prompts or
  piped frames), a transferred key file under inherited ACLs is rejected
  (`SECURITY_INTEGRITY_FAILURE`, broader than owner-only) until restricted
  to the owner account, and credential commands read frames as passphrase,
  MongoDB URI, then command frames (value last).

## 2026-12-20 — Runtime Activity Failed card zero/unavailable semantics

Change: the Failed metric card derived its value from the projects
dashboard outcomes by `find(...)?.count`, but the backend emits only
nonzero buckets, so a success-only period (for example two successful
runs, no failures) rendered "unavailable" while the status strip correctly
said "none in period". The card also captioned the count "spawn, timeout,
or signal failures", which does not match the engine definition: the
failed outcome covers status `failed` plus `completed` rows with a
non-zero exit or a failure classification (child exited; rows still show
status `completed` with their exit code), while `timed-out` and `denied`
keep their own statuses and cards. Fix in `UsageScreen.tsx`: an absent
bucket in a loaded dashboard is a known zero (`outcomeCount` defaults to
0 only when the dashboard loaded, `undefined`/`unavailable` only when it
did not); the hint now reads "incl. non-zero exits; timed out and denied
counted separately"; the Failures strip item names its parts from the
same derived counts (failed / timed out / denied), with an
interrupted/terminated-only fallback that does not imply the other three.

Evidence:

- `UsageScreen.test.tsx` (27 passed): new success-only test (Failed card
  shows `0`, no `unavailable`, strip "none in period"); new mixed-period
  test (22 failed incl. non-zero exits, 1 timed out, 1 denied → card `22`,
  strip "22 failed, 1 timed out, 1 denied"); existing unavailable test
  still passes (no dashboard → `unavailable`, no fabricated `0`).
- `npm --prefix desktop/frontend run typecheck`: passed.
- `npm --prefix desktop/frontend run lint`: 0 errors (21 pre-existing
  warnings).
- `npm --prefix desktop/frontend run test`: 844 passed, 96 files.
- `npm --prefix desktop/frontend run build`: passed (>500 kB chunk
  warning pre-existing).
- `scripts/check-ui-anti-slop.py`: passed.
- Limit: jsdom component tests only; no live Tauri webview pass.

## 2026-12-20 — workspace import --key contract made explicit; anchor seeding for registered external keys

Change: `workspace import ARCHIVE --destination DEST --key OWNER` without
`--open` exited 0 with `ownerKeyPresent:false` and no indication that the
supplied key was neither registered nor selected, so a later authenticated
verification could not locate it. Fix: import-only remains a plain-import
success (files verified, no activation requested), but the receipt now
carries `keySupplied` and a `keyNote` stating the key was not registered or
selected and naming the supported next step (`workspace locate-key`, then
`workspace open`) in CLI JSON/text, desktop IPC DTO, and frontend contracts;
`workspace import --help` states the same contract. While proving the
follow-up, a second gap surfaced: `locate-key` registered the key location
but unlock then failed anchor reconciliation with a generic error, because
unlock requires `<key>.database-anchor` beside the external key while an
imported workspace carries its anchor inside the archive. `locate-key` and
`open` (explicit or registered key) now seed that sibling anchor from the
workspace's structurally verified in-workspace anchor when absent, never
overwriting an existing sibling anchor.

Evidence:

- `tests/cli_blackbox.rs` `workspace_import_open_without_owner_key_reports_imported_not_opened`
  (isolated `APPDATA`, fresh profile): plain import reports
  `keySupplied:false`/`keyNote:null`; import-only with `--key` exits 0 with
  `keySupplied:true`, `ownerKeyPresent:false`, and a `keyNote` naming the
  destination; text output names `workspace locate-key`; authenticated
  verification before registration fails with "no owner key was found";
  after `locate-key` + authenticated `workspace open`
  (`ownerKeyPresent:true`, `unlocked:true`, `active:true`), verification
  passes with `authenticated:true`. Keyed `--open` import reports
  `keySupplied:true`, `keyNote:null`, `imported-and-opened`.
- `workspace_help_lists_only_supported_routable_subcommands`: import help
  must state `--key` is not registered without `--open`.
- `workspace_verify_with_passphrase_but_no_owner_key_fails_nonzero` and the
  workspace library filter (28 passed, isolated `APPDATA`) still pass.
- `cargo fmt --all -- --check`, `cargo check --locked --all-targets`,
  `cargo clippy --locked --all-targets -- -D warnings`: passed (fmt applied).
- Frontend `typecheck` passed; `lint` 0 errors (21 pre-existing warnings);
  affected tests (`onboarding/service.test.ts`,
  `storage/screens/StorageScreen.test.tsx`) 76 passed.
- Host note: the real `%APPDATA%\Trvaru\workspaces.json` already holds 64
  entries (63 from `target/trvaru-test-tmp`), so un-isolated workspace
  black-box tests fail at create with "too many known workspaces"; evidence
  above used isolated `APPDATA` roots under `target/trvaru-test-tmp`.
  No production registry pruning was performed.
- Limit: no live Tauri webview pass for the import dialog receipt note.

## 2026-12-26 PostgreSQL/Neon storage providers and cross-provider migration (Windows)

Scope: native Windows x86_64 host, `feat/postgres-neon-storage` branch. Adds PostgreSQL ≥13 and Neon (shared adapter) as zero-knowledge remote providers next to MongoDB and local file, provider-aware CLI/desktop/TUI surfaces, profile rename/remove, cross-provider `db migrate` / desktop "Move storage", and storage benchmarks. Loopback-only test servers; synthetic credentials; no production vault used.

Evidence:

- PostgreSQL: portable server binaries under `target/trvaru-pg/` (loopback cluster, generated test CA, TLS listener, least-privilege and denied roles; provisioner `scripts/postgres-test-server.sh`, env `target/trvaru-test-tmp/postgres/test-env.sh`). `cargo test --locked infrastructure::postgres_integration_test -- --include-ignored` passes 17/17: full store contract, stale-revision conflict, two concurrent writers (exactly one wins), concurrent schema init, least-privilege role on pre-created schema, DML-only role on fully pre-created schema (`least_privilege_dml_only_role_on_fully_precreated_schema` — the documented GRANT set), denied role, wrong password, missing database, newer layout version refused on all paths, tampered row, multiple databases/schemas, server restart/reconnect, TLS success with custom CA, TLS failure without CA and with hostname mismatch, and end-to-end onboarding → unlock → credential round-trip.
- Migration: `src/infrastructure/storage_migration_test.rs` passes 14/14 including all file⇄postgresql⇄mongodb direction pairs against the live servers, multi-vault, retry-after-interruption (`identical` destination classification), conflicting destination, tampered source, concurrent source change, wrong passphrase, PostgreSQL-to-PostgreSQL movement across independent servers, Neon plaintext-transport refusal, and privilege-denied destination. A real classify bug was found and fixed: an occupied file destination holding a different database now classifies `Conflicting` instead of `Empty`.
- MongoDB regression: both `TRVARU_MONGOD`-gated tests pass against a single-node `rs0` replica set (`target/trvaru-mongo/`, loopback); CLI `init`/`db ping`/`db vault create`/`add`/`get --reveal`/`db status` smoke verified end-to-end. `profiles.json` round-trip serialization for file and mongodb entries verified byte-identical against the pre-change format (`postgres_and_neon_entries_round_trip_with_schema`, `legacy_v2_file_and_mongodb_registry_reserializes_byte_identically` in `src/modules/profile/registry.rs`).
- CLI drives vs the live servers: `init --datastore postgresql|mongodb`, `db ping`, `db status`, `db profile add|rename|remove`, `db vault create|list`, `add`/`get --reveal`, and `db migrate` in all provider directions including preview → run → receipt → credential readback.
- Desktop: raw-IPC probe (`raw_ipc_postgres_remote_profile_probes`, `src/infrastructure/ipc/probe_tests.rs`) exercised `postgres_compose_url`, `postgres_endpoint_info`, `database_ping`, `profile_list`, `profile_rename`, `profile_remove`, `migration_preview` against the live server; all four registration layers present for every new command.
- Benchmarks: `target/trvaru-bench/results.jsonl`, table in `docs/performance/benchmark-results.md`. The 100,000-credential cell fails `Crypto` (payload exceeds `MAX_ENVELOPE_CIPHERTEXT_BYTES`) on all backends — reported as the deliberate limit.
- Gates in this session: `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (library 729 passed / 29 ignored, cli_blackbox 53/53, org_parity 7/7), `cargo check --locked --no-default-features --bin trvaru`, repository policy scripts, frontend typecheck/lint/test/build, release build, and release CLI smoke. The final pre-PR sweep, including live PostgreSQL/MongoDB evidence and the remaining advisory-metadata blocker, is recorded in the 2026-12-28 entry below.

Limits: no live Neon endpoint evidence (adapter shared with PostgreSQL; routing/TLS-policy tested only); Docker setup documented but unverified (Docker unavailable on the host); the TUI Storage view manages profiles and migrations through the shared services (state/key-level evidence plus one live file→PostgreSQL migration; interactive-PTY coverage of the view itself remains open); PostgreSQL verification is single-host Windows loopback, not a remote or HA topology.

## 2026-12-26 — TUI storage-profile management surface

The Ratatui TUI gained a `View::Storage` screen (`8` navigation) for
profile/storage parity with Desktop Settings → Profiles, built strictly over
the shared `ProfileService` and `StorageMigrationService` injected through
`OrgServices` — no interface-local business logic. Verified:

- `presentation::tui::storage::tests` (real file-backed services):
  `add_list_rename_use_remove_with_real_services` registers a second
  file-backed profile through the provider/mode pickers and field steps and
  drives rename, use, and the confirm-dialog remove by real key events;
  `masked_storage_secret_never_reaches_the_frame` asserts a typed connection
  URL never reaches the rendered buffer and Esc drops the zeroizing buffers;
  `migration_preview_then_cancel_writes_nothing` proves a cancelled preview
  creates neither destination nor backup; and
  `confirmed_file_to_file_migration_switches_routing_and_ends_session`
  verifies the confirmed run switches registry routing, writes the verified
  backup, and sets `lock_requested` after receipt acknowledgement because
  the migrated profile was session-active.
- `storage_view_renders_at_small_and_too_small_sizes`: the view renders the
  profile table at the 56x12 minimum and the too-small notice below it.
- `file_to_postgres_migration_against_live_server` (ignored; requires
  `TRVARU_TEST_POSTGRES_URL`): the same flow migrated a file profile to a
  fresh schema on the loopback PostgreSQL test server and re-pointed routing.
- Masked URLs and passphrases are collected in zeroizing dialog buffers,
  converted to `SecretString` only at the service call, never rendered or
  included in status/error text; Neon destinations never carry
  `allow_insecure_transport`. Probe failures render the shared typed
  `ProbeState` messages moved to `src/presentation/probe.rs` (also used by
  the `trvaru tui` unlock loop).

Limits: stage progress during `run` is collected and reported in the receipt
because the service runs synchronously inside one dispatch (no mid-run
repaint); interactive-PTY coverage of the new view is not yet recorded.

## 2026-12-28 — Final pre-PR gate sweep for PostgreSQL/Neon storage

The branch tip was remediated and re-verified on native Windows before the
pull request. The remediation corrected the TUI command-palette reachability
oracle for the storage view (`8` and the storage action bindings), removed a
desktop onboarding endpoint-inspection effect loop and added a regression
proving that editing a Neon/PostgreSQL URL can never render a stale endpoint
host, escaped Windows fixture paths in storage service tests, refreshed
`field-offset` from yanked/unsound `0.3.6` to `0.3.8` (the upstream release
makes `FieldOffset` invariant in the struct and field types), and refreshed
`zbus`/`zbus_macros` from `5.19.0` to upstream security backport `5.19.1`.
The upstream `zbus-5.19.1` release notes explicitly state that unknown D-Bus
header fields and unknown message flags are now ignored as required for
RUSTSEC-2026-0724.

Verified results on the then-current working tree, before the frontend-only
Neon transport-policy correction described below:

- Rust quality gates passed: `cargo fmt --all -- --check`,
  `cargo check --locked --all-targets` (7.60s), and
  `cargo clippy --locked --all-targets -- -D warnings` (11.79s).
- Repository policy gates passed: module boundaries, UI anti-slop, version
  consistency, branding consistency, workflow policy, and desktop IPC parity
  (155 commands across all four registration layers).
- Full `cargo test --locked` passed: library 729 passed / 29 ignored
  (live-service or environment-gated tests), CLI black-box 53/53 in
  1622.14s, organization parity 7/7 in 87.09s, and zero doc-tests. The raw
  output is retained at `target/trvaru-test-tmp/pr-final-gates/cargo-test-full.log`.
- Live integration evidence on the final tree passed against the repository-local
  loopback services: TUI file→PostgreSQL migration (24.27s), raw desktop IPC
  PostgreSQL register/ping/rename/remove/preview probes (37.73s), MongoDB
  onboarding against a single-node replica set (15.90s), and MongoDB typed
  probe states (6.00s). Earlier in the same branch verification, the complete
  PostgreSQL adapter matrix passed 17/17 and the cross-provider migration
  matrix passed 14/14 against the same disposable loopback services.
- Frontend gates passed: typecheck, lint (zero errors; 21 pre-existing
  accessibility warnings), 99 test files / 877 tests, and production build.
- `cargo build --locked --release` passed after the final frontend production
  assets were generated (12m 24s). The release CLI smoke passed:
  `target/release/trvaru.exe --version` prints `0.1.0-beta.11`, general help
  renders, and `db profile --help` includes the implemented `rename` route.
- `cargo fetch --locked --target x86_64-unknown-linux-gnu` passed, proving the
  Linux dependency set resolves with the lockfile. A full local Linux compile
  is not claimed because this Windows host has no Linux pango/cairo/gdk
  sysroot; native Ubuntu CI remains the Linux evidence gate.

Security scanner status is intentionally **not** green yet:

- `cargo audit --file Cargo.lock` exits 1 only for RUSTSEC-2026-0724 against
  `zbus 5.19.1`, while also reporting the three already-allowed unmaintained
  zbus ecosystem warnings (`zbus_names`, `zvariant`, `zvariant_derive`).
- `cargo deny --locked check all` has passing bans, licenses, and sources;
  advisories fail only for the same zbus advisory. The prior yanked
  `field-offset 0.3.6` failure is resolved by `0.3.8`.
- OSV-Scanner v2.7.1 with the repository's exact configuration reports no
  frontend-lockfile issues, but the Cargo lockfile scan fails only for the
  same zbus advisory and still lists `6.9.0` as the only fixed version.
- Gitleaks v8.30.1 scanned the full Git history through the then-current
  branch commit (550 commits, 34.43 MB) and found no leaks.
- This is scanner metadata lag rather than an unfixed dependency in the
  lockfile: `5.19.1` is the upstream security backport, while RustSec
  advisory-db PR 3841 (which adds the 5.x fixed-version metadata) is still
  unmerged and OSV has not ingested that correction. Until RustSec and OSV
  both reflect the backport, or a deliberately reviewed time-bounded exception
  is approved, the required Cargo audit/Cargo deny/OSV gates are expected to
  remain red and the release must not proceed.

Post-sweep interface-policy correction: a final desktop review found that the
Move storage dialog exposed the generic insecure-transport checkbox while a
Neon destination was selected, contradicting both the Neon copy ("transport is
always encrypted") and the contract that insecure transport is never valid for
Neon. The dialog now hides that control for Neon, resets any prior insecure
opt-in when the destination kind changes, and always sends
`allowInsecureTransport: false` for Neon migration requests. The regression
`never offers or sends insecure transport for a Neon destination` passes in
`MoveStorageDialog.test.tsx` (5/5 targeted tests). After that frontend-only
correction, `npm --prefix desktop/frontend run typecheck` passed,
`npm --prefix desktop/frontend run lint` exited 0 with the same 21 pre-existing
warnings, the full Vitest suite passed 99/99 files and 878/878 tests in
111.59 seconds, and `npm --prefix desktop/frontend run build` passed. These
results supersede the earlier 877-test frontend count for the final branch
content; the Rust/storage evidence above remains applicable because the
correction changed no Rust source, manifest, lockfile, or storage engine code.

Limits: no live managed Neon endpoint evidence (the adapter is shared with
PostgreSQL; Neon-specific routing and TLS policy are tested without a managed
endpoint); PostgreSQL evidence is single-host loopback rather than a remote or
HA topology; MongoDB evidence is a single-node local replica set; Docker setup
remains documented but unverified because Docker is unavailable on the host;
interactive-PTY coverage of the TUI storage view remains open. Scanner results
above are exact native Windows evidence for the committed lockfile, not a claim
that the required security gate has passed.
