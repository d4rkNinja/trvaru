# Changelog

All notable Trvaru release changes are documented here. Versions use semantic versioning and entries are written for users, not as internal commit summaries.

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
