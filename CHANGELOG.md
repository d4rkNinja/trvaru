# Changelog

All notable Trvaru release changes are documented here. Versions use semantic versioning and entries are written for users, not as internal commit summaries.

## [0.1.0-beta.4] - 2026-12-14

### Added

- **Animated share bars on dashboards and Usage.** Execution outcomes, project success rate, credential access sources, expiry and rotation buckets, and per-project outcomes now render as one segmented composition bar: a Total row, proportional segments that widen or shrink when the period changes, and a legend with the exact count and share per row. Shares always divide the stated total, and lists longer than six segments group the tail into `Other (n)`.
- **Detail-view redesign.** Credential details and the project overview share one composition layer (`DetailHeader`, `DetailColumns`, `DetailBlock`, `DetailMetaRow`, `DetailTechnical`): one name, one status line, main + secondary columns that collapse to a single reading order on narrow panels, and technical identifiers disclosed on request. Copy flows go through one shared `CopyValue`.
- **Desktop shell polish.** One sidebar recipe in both modes (36px rail button, tooltip labels, lock row in the footer), one environment header redesign, an Updates panel that leads with installed version/channel/check action, and long-form Settings as a single scrolling page with a sticky section rail.
- **Vault switcher retest.** The switcher is covered by search/keyboard regression tests (case-insensitive partial match, clear-to-show-both, arrow-key selection, filtered-empty state).
- **Workspace & Storage panel polish.** Shared secret-free receipts for import, relocation, and migration (paths, counts, what changed), and a storage screen covered by honest state/confirmation/error tests.
- **Credentials and Projects list polish.** Shared `cn` foreground fix so design-system `text-*` size tokens no longer swallow foreground colors, plus updated row/context-menu coverage.

### Fixed

- Distribution widgets where the engine returns shares of one total no longer show donut charts or row lists for the same question; the bar is the one representation.
- Selected navigation no longer paints a large pill fill: a slim accent indicator plus a quiet selected tint.
- Page headers keep a two-row title block so actions never paint over the heading at narrow widths; responsiveness keys off the workspace panel, not the window.
- The shared component registry gained an analytics-visualization rule (share bar vs ranked chart vs trend) so the one-bar representation cannot silently regress.

### Changed

- `docs/design/component-usage.md` and `docs/engineering/ui-component-consolidation.md` record the new `DistributionBar` usage rule.

### Known limitations

- Native signed A→B updater install, restart, version readback, and vault reopen have not yet been verified on any platform: the release signing keys live only in CI. See `docs/testing/updater-verification-matrix.md`.
- MongoDB-backed workspace operations require a live transaction-capable server.
- One Beta build has been published on this tag family only after the PR merged to `main`; the rolling beta updater feed advances from the signed publish job, not from this changelog.

## [0.1.0-beta.3] - 2026-12-14

### Added

- **Portable workspaces.** A workspace owns its manifest, profile registry, encrypted data file, optional owner key, recovery material, audits, and backups so it can move between machines and drives. Manage it with `trvaru workspace create|open|list|info|verify|switch|move|export|import|locate-key|migrate`, the Desktop **Settings → Workspace & Storage** panel, or the TUI palette (status, verify, export).
- **Workspace export and import.** Exports are ZIP archives indexed by `trvaru-export.json` with a SHA-256 digest per file. Import is hostile-input safe: it accepts only portable relative paths and manifest-listed entries, rejects links, duplicates, and oversized entries, verifies every digest, stages on the destination volume, and never overwrites an existing workspace.
- **Workspace migration.** Resumable staged migration from the existing storage layout with a verified pre-migration backup, preserved originals, and idempotent re-runs.
- **Vault transfer.** `trvaru vault export|import|verify` seals a vault package under a dedicated transfer passphrase; import preserves the vault identity and re-seals it under the destination database.
- **Channel-aware desktop updates.** Beta and Stable builds read separate signed feeds. Manifests list bundle-qualified artifacts (AppImage, deb, rpm, NSIS, MSI, macOS app), and the desktop refuses a package whose installer format differs from the running build, offering a manual download instead.
- **Workspace & Storage settings** in the desktop app: list, active workspace, inspect, verify, switch, export, import, move, locate key, and migrate.
- **Reorganized Security Control Center.** The authenticated result, when it ran, and **Verify integrity** lead the page; structural validity is a separate unauthenticated claim; identifiers, paths, KDF parameters, and the cryptographic suite sit behind one **Technical details** disclosure with copy controls.
- **Compact Updates settings panel.** Installed version, channel badge, and check action share one row; the result (with Retry) sits directly beneath; last successful check and the three preferences follow without per-field cards.
- **Structured run confirmation.** Executable, argv, working directory, and environments render as separate rows, with one wrapping token per argument.
- **Responsive Project overview.** Narrow windows keep Project, Environments, Variables, and Last execution visible and move the remaining metrics into keyboard-operable row details; wide windows keep the full table.

### Changed

- Settings → Updates is now a compact panel rather than a tall metadata page, and the updater exposes one derived check state with the last attempt kept separate from the last successful check.
- The Environment view shows one primary **Add variable** and one secondary **Import .env** action in a compact empty state, and renders the add/filter toolbar only once variables exist.
- The Security Control Center never presents structural inspection as vault proof: "Structure looks valid" is labelled unauthenticated, while "Vault integrity verified" requires the owner-passphrase result.
- The run confirmation pins Cancel and Confirm & Run in the footer and scrolls only the body.

### Fixed

- Beta update checks no longer fail with 404: the compiled `/releases/latest` endpoint, which ignores prereleases, was replaced by channel-specific feeds resolved from the installed version.
- Unsafe artifact-directory failures now name the exact path and offer a manual correction, and never chmod, replace, or delete the existing object.
- Secret-bearing command arguments are no longer routed into a logging or panic path (CodeQL cleartext-logging alerts).
- The TUI run confirmation shows the resolved working directory and its source, and refuses to start a process when no directory resolves.
- The Project overview no longer scrolls horizontally at narrow widths or clips the rightmost execution details.
- Long run arguments no longer wrap into their neighbours.

### Known limitations

- Native signed A→B updater install, restart, version readback, and vault reopen have not yet been verified on any platform: the release signing key exists only in CI, and this work was validated on Windows. See `docs/testing/updater-verification-matrix.md`.
- MongoDB-backed workspace operations require a live transaction-capable server.
- Workspace management parity remains partial: the TUI exposes status, verify, and export, while the desktop exposes the full command set through Settings.
- External-drive disconnection, very long or Unicode archive paths, and multi-interface concurrency beyond the lock-conflict test remain unverified.

## [0.1.0-beta.2] - 2026-12-14

### Fixed

Every confirmed defect from the comprehensive QA audit (27 in the Bug Register):

- **D01** Sidebar, command-palette and mode navigation no longer discard unsaved secure-note edits. Leaving a dirty editor offers Keep editing, Discard draft, or Save and switch, and navigates only after a confirmed save.
- **D02** The execution confirmation fits 980×760 and 760×600 windows: the heading, labels, full command and working directory wrap and stay readable, the body scrolls, and Confirm & Run / Cancel remain reachable.
- **D03** A new secure note reports "Not saved" instead of "Saved"; "Saved" appears only after the current content was persisted, and a failed save never claims success.
- **D04** Project headers show environment and variable counts once.
- **D05** A duplicate credential name is reported inline beside the Name field, scrolls into view, keeps the draft (including masked values), and clears when corrected.
- **D06** Enter submits the integrity-verification form exactly once, through the same handler as the Verify button.
- **D07** Vault-switch dialogs state exactly when the persisted default changes (immediately for the settings switch, not at all for the session switch), and the locked screen shows a neutral short identifier instead of the full opaque vault ID.
- **C01** Fresh `init` creates missing configuration and data directories with owner-only permissions instead of failing with "configuration directory is unsafe"; genuinely unsafe existing paths are still rejected with the exact path.
- **C02** Backup commands are unavailable in this beta and hidden from help instead of being advertised; backup is not a substitute for password recovery.
- **C03** The Linux CLI no longer depends on GTK, WebKitGTK or JavaScriptCore: desktop integration is behind a default `desktop` Cargo feature, and the release CLI archive is built without it. A headless Linux CI job builds and exercises the CLI without desktop libraries.
- **C04** Unsupported diagnostics (`status`, `doctor`, `doctor health`) and the unsupported `run --secret/--policy/--grant/--agent` flags are hidden from help; help points users to `auth status`, `security verify`, and project environment bindings.
- **C05** Dotenv dry-run previews reflect the selected reject/skip/replace strategy and selection, and an all-skipped or comment-only import writes no new vault revision.
- **C06** Documented glob search works: `ls 'Burst-*'` matches the same records as `ls Burst`, with `*` and `?` support and unchanged substring matching for plain patterns.
- **C07** Running `init` against a healthy installation reports it as already initialized (with its datastore location) instead of an incomplete installation; a registered file that is actually missing is named explicitly.
- **C08** `project show` and `env list` agree on the default environment, and an ad-hoc run uses the stored default (or the only environment) or explains why an explicit `--environment` is required.
- **C09** Credential archive `export`/`import archive` are unavailable in this beta and hidden from help; the working project-level `import env` stays available.
- **C10** Contradictory run-configuration set/clear flags (`--arg`/`--clear-args`, timeout, working directory, conflict mode, `--default`/`--no-default`) are rejected before any mutation.
- **C11** A duplicate variable name across merged environments is reported as a typed environment conflict naming the variable and environments (never values) instead of a retryable credential revision conflict; last-wins is unchanged.
- **T01** Resizing the terminal preserves the credential-create form, its values, focus and mode, and restores it when the terminal grows back.
- **T02** An applied search filter is cleared by Esc or All Credentials, and the empty result screen shows the query and "Esc: clear filter".
- **T03** The minimum-size warning (56×12) wraps instead of clipping, and note-editor shortcuts and the discard warning stay complete at 80×24.
- **T04** Environment variable names are validated before the value is requested, with the complete message and the editable name preserved.
- **T05** Project and environment counts refresh from persisted rows after variable create/remove/import instead of staying stale.
- **T06** Project create/rename keeps the input open with project-specific errors (duplicate, empty, whitespace, long, Unicode) so the name can be corrected in place.
- **T07** Enter now confirms the managed-execution dialog exactly once (and Esc cancels); destructive confirmations still require the explicit `y`.
- **T08** The run builder describes the working-directory precedence the runner actually enforces, validates explicit paths before confirmation, and no longer promises a process-directory fallback.
- **X01** Removing a project or environment that execution history references reports a durable history/dependency refusal instead of a retryable revision or name conflict; unused entities still remove normally.

### Added

- Windows shell compatibility evidence (PowerShell 5.1 and CMD): protected stdin now accepts a leading UTF-8 byte-order mark, so default PowerShell pipelines can initialize and unlock.

### Known limitations

- This is a beta. Backup, credential archive transfer, stored policies/grants, brokered agent sessions and full audit surfaces remain incomplete and fail closed where exposed.
- Native Linux/macOS runtime validation, signed updater installation, real HiDPI/multi-monitor testing, MongoDB deployment parity and PTY-level TUI automation remain unverified; CI adds a headless Linux CLI job.
- Trvaru managed execution is controlled credential delivery, not a sandbox.

## [0.1.0-beta.1] - 2026-12-12

### Added

- Full product rename from the legacy working name to Trvaru across the crate, CLI and desktop binaries, bundle identifier (`app.trvaru.desktop`), environment variables, config paths, and user-facing surfaces. Persisted vault formats and cryptographic domain strings intentionally keep their legacy spellings so existing encrypted vaults remain readable.
- Automated CI/CD pipeline on GitHub Actions with reusable quality, test, security, fuzz, build, and release workflows: pinned actions, least-privilege permissions, cross-platform test matrix, coverage gate with critical-module thresholds, CodeQL, OSV, Gitleaks, dependency review, SBOM generation, checksums, build attestations, and signed Tauri updater artifacts with a draft-then-publish release flow.
- Beta and stable update channels: prerelease tags publish to the beta channel as GitHub prereleases; stable tags publish to the stable channel. The updater refuses unsigned or downgraded installs.

### Changed

- Updater endpoint now resolves releases from `d4rkNinja/trvaru`.
- Frontend package scope renamed to `@trvaru/desktop-frontend`.

### Known limitations

- This is a beta. Signed update verification requires release signing secrets configured by the maintainer; unsigned CI artifacts are for validation only and must not be distributed as updates.
- Stored execution policies, grants, brokered agent sessions, backup workflows, and full audit-service surfaces remain incomplete and fail closed where exposed.
- Trvaru managed execution is controlled credential delivery, not a sandbox.

## [0.1.0] - 2026-12-11

### Added

- Local-first encrypted vault and credential management with protected file storage, recovery material, profiles, projects, dynamic environments, secure notes, folders, tags, and usage observability.
- Command-line, terminal, and desktop interfaces over one shared Rust engine, including non-interactive CLI onboarding for environments without a GUI.
- Managed project execution with scoped environment delivery, parent-environment isolation, output redaction, timeout and exit-state recording, and durable execution history.
- Desktop update preferences, update availability dialog, signed download progress, release notes, one-time What's New presentation, and a dedicated About Trvaru page with sanitized diagnostics.
- Tag-driven Windows, macOS, and Linux desktop release automation with signed updater artifacts when release signing secrets are configured.
- Windows desktop installer packaging that places the windowed `trvaru-desktop.exe` and synchronized console `trvaru.exe` beside each other.

### Security

- Signed update verification is enforced by the official Tauri updater before installation; downgrade installation is disabled.
- Update installation is refused while desktop-launched managed credential executions are active, and the Windows installer refuses to overwrite an in-use installed CLI executable.
- Desktop external links are limited to explicit project, documentation, maintainer, issue, release, security, and website HTTPS URLs through the least-privilege opener capability.
- Secrets are never placed in update requests, release metadata, diagnostics, or Copy System Information output.

### Fixed

- Corrected Windows desktop packaging so the installer uses the windowed desktop executable rather than the console CLI executable.
- Preserved denied managed-execution records after validated post-selection authorization refusals.
- Improved concurrent execution/usage persistence and CLI/desktop execution-detail parity.
- Updated vulnerable or yanked serialization dependencies reported by RustSec.

### Known limitations

- Stored execution policies, grants, brokered agent sessions, agent inventory, revocation workflows, backup workflows, and full audit-service surfaces are still incomplete and fail closed where exposed.
- Trvaru managed execution is controlled credential delivery, not a sandbox; an authorized child process can disclose secrets delivered to it.
- Cross-platform runtime validation, live MongoDB validation, signed end-to-end update verification, and the external AI-agent production acceptance workflow remain incomplete.
