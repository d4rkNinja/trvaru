# Changelog

All notable Trvaru release changes are documented here. Versions use semantic versioning and entries are written for users, not as internal commit summaries.

## [Unreleased]

## [0.1.0-beta.12] - 2026-12-28

### Added

- **PostgreSQL and Neon zero-knowledge remote storage.** PostgreSQL 13 or later and Neon can now back the encrypted datastore alongside local files and MongoDB. The shared PostgreSQL adapter uses an authenticated three-table schema, compare-and-swap revision writes, transactional snapshot reads, lazy schema initialization, explicit TLS policy, strict schema-name validation, and least-privilege operation. Neon connection strings are classified as direct or pooled endpoints for operator guidance, and plaintext Neon transport is refused.
- **Cross-provider storage migration.** `trvaru db migrate`, Desktop **Move storage**, and the TUI Move storage flow can move an encrypted datastore between file, MongoDB, PostgreSQL, and Neon profiles. Migration authenticates the source snapshot, classifies an empty/identical/conflicting destination, writes and reads back a verified backup before import, copies encrypted envelopes verbatim without exposing plaintext, verifies the destination, detects concurrent source changes, and only then switches profile routing.
- **Storage-profile management across interfaces.** CLI, desktop, and TUI surfaces now support provider-aware profile registration and initialization, list/status/use/remove/rename, connection probes with typed availability/authentication/authorization states, and migration preview/confirmation/receipt flows. Desktop onboarding can compose PostgreSQL/Neon connection strings and show non-secret endpoint details without retaining or rendering the secret URL.

### Fixed

- **Concurrent Windows vault mutations no longer strand the transition lock.** Windows lock handles now permit deletion while still denying read/write sharing, and lock cleanup unlinks before closing the handle. A contender can no longer open the old lock during the close/delete gap, make removal fail, and leave a live-owner stale lock that forces unrelated mutations to exhaust the 180-second contention budget with `REVISION_CONFLICT`.
- **Desktop endpoint inspection cannot show a stale host.** Editing a PostgreSQL/Neon connection string invalidates the previous endpoint readout while the replacement probe is debounced and in flight.

### Known limitations

- No managed Neon service endpoint was used in validation. Neon shares the verified PostgreSQL adapter; Neon-specific routing, endpoint classification, and TLS policy are covered without live managed-endpoint evidence.
- PostgreSQL validation used a single loopback server rather than a remote or high-availability topology, and MongoDB validation used a single-node local replica set.
- TUI storage management is covered by real-service state/key tests and a live file-to-PostgreSQL migration, but not by an interactive pseudo-terminal recording.

## [0.1.0-beta.11] - 2026-12-23

### Fixed

- **Concurrent Windows vault mutations no longer race ACL validation staging.** Owner-only ACL inspection uses unpredictable collision-proof temporary export names; concurrent operations can no longer remove or overwrite each other's `icacls` export and surface a spurious storage failure.
- **macOS x86_64 CI and release builds now use the documented Intel runner pool.** The x86_64 desktop/CLI build matrix uses `macos-15-intel` instead of queuing a second arm64 `macos-15` job and cross-compiling there. This matches the target architecture, reduces contention for scarce arm64 runners during three-platform validation and signed releases, and leaves aarch64 builds/tests on `macos-15` unchanged. The pinned actionlint release was updated to a version that recognizes the standard Intel label; its download remains checksum-verified.
- **Secure Notes pagination now rejects stale continuations instead of mixing orderings.** Continuation cursors are bound to the authenticated vault generation, and every page carries `vaultRevision`; pin, unpin, edit, rename, create, archive, restore, or filter-membership changes committed by another client make a continuation fail as typed `STALE_CURSOR` (CLI exit 19, desktop IPC category `stale-cursor`) rather than resuming after a moved row. CLI automation must discard the partial list and restart from page one. Desktop and the TUI rebuild the visible page set from page one with unchanged filters and sort, reject mixed generations, deduplicate repeated stable ids only as a defensive malformed-response guard, reconcile loaded counts, preserve a valid selection, and surface an accessible refresh or recovery message.

## [0.1.0-beta.10] - 2026-12-22

### Fixed

- **Concurrent vault operations no longer turn ordinary contention into datastore failure.** Parallel writers now retry transient lock and publication contention across the shared vault-mutation path, and POSIX readers no longer mistake an already-opened file unlinked by a peer's atomic replacement for hard-link exposure. Raw operating-system error classification now uses platform-correct constants, so loaded macOS/Linux runners do not misreport transient contention as `DATASTORE_FAILURE`; durable revision conflicts still fail closed.
- **MongoDB sharing examples now include the required URI flag.** `docs/cli/cli-commands.md` previously told MongoDB users to provide a URI frame for the owner read/write examples without passing `--database-url-stdin`, so those commands exited 2. The sharing guide now has separate file-backed and MongoDB-backed commands, explicit owner initialization and registration frames, and MongoDB read/write examples with passphrase → MongoDB URI → value for writes and passphrase → MongoDB URI for reads. Both sets were executed against synthetic disposable fixtures, including a local single-node MongoDB replica set.
- **Credential help no longer advertises routing flags that always fail.** `get --help` and `project list --help` listed `--session`, `--data-file`, `--key-file`, `--database`, and `--collection`, but the credential engine rejects them and routes through the datastore profile instead. Those compatibility flags are now hidden from help while remaining parseable, so existing scripts still get the same fail-closed diagnostic and profile-flow guidance instead of a clap unknown-argument error. Other credential-engine routes, including `run`, `generate`, `db vault *`, hidden `vault list|status`, and structured credential/project commands, receive the same help cleanup. On `db vault *`, the key-service `--secrets-stdin` alias is also hidden and now points to `--passphrase-stdin`, which is the frame that route actually reads. `--datastore` remains visible with accurate `file`/`local` wording; `init`, `db profile add`, and key/recovery workflows that legitimately take direct paths keep their options.
- **`get --json --reveal` no longer prints raw text.** JSON credential reads are redacted-only, so `get`, `credential show`, `credential field get`, and `field get` now reject `--json` combined with a reveal flag as a machine-readable `USAGE_ERROR` (exit 2) before unlocking or printing content. Masked JSON is unchanged, and explicit plaintext reveal still works through the normal text-output path without `--json`. The related `credential field get --copy --json` path now emits a redacted `{"copied":true}` receipt (or a typed JSON failure) instead of a text confirmation.
- **Secure Notes no longer stops at the first 100 entries.** Desktop live and archived lists and the TUI notes list now request 100-row cursor pages from the engine, show loaded/total counts, and offer continuation (`Load more` on Desktop, `j`/Down and `G` in the TUI) without dropping or duplicating rows. Filtering and sorting run over the full matching set before paging, stable id tie-breakers keep equal sort keys in one order, and changing a filter or sort starts a fresh page instead of appending to a stale one. Archived requests carry search, folder, tags, pinned, and sort, and archived-only restore resolves by id or archived title so a live note with the same title does not block restoration. The development-preview mock now resolves tag filters by stable id, exact display name, or normalized name like the engine; production engine and UI filtering already used that contract.
- **Large environment searches stay responsive.** The desktop variable table already deferred filtering and paged row mounting, but each keystroke still supplied fresh inline callbacks and a fresh empty-issue array to memoized rows, forcing every mounted interactive row to render again. Those props are now stable, so unchanged rows are skipped while the search input and filtered count update; the 1,000-row regression test continues to bound the end-to-end typing path.
- **The animated brand and lock marks no longer render duplicate pixels.** The full brand glyph already generated its chamfered crossbar corners in the row loops, so adding them again produced duplicate React keys and unstable pixel output. The redundant cells are removed and the lock matrix uses namespaced keys; a geometry regression test now rejects duplicate pixels.

## [0.1.0-beta.9] - 2026-12-20

### Fixed

- **Profiles without a default vault can now list and select one.** A profile with no default vault (every newly enrolled profile starts this way) previously failed every command with an "ambiguous credential reference" error as soon as the database held a second vault, including `db vault list` and `db vault use` itself, which made recovery impossible. Authentication now distinguishes "unlock, then choose a vault" from a full vault unlock: `db vault list` and its label view work before selection, plain commands exit with guidance naming `db vault list` followed by `db vault use <vault-id>`, the TUI and desktop unlock flow offer a vault picker, and selecting a vault fully authenticates it and stores it as the profile default. Credential reads and writes still fail closed until a vault is selected.
- **`db ping` with a MongoDB URI now probes that URI.** Supplying `--database-url-stdin` no longer resolves a profile first, so a dead or invalid URI is reported as `disconnected`/`invalid` against the `mongodb` backend instead of "profile selection is ambiguous" from an empty registry, or a false `available` read from an unrelated local file profile. An explicit `--profile` only scopes the probe: it must exist and be a MongoDB profile, and a file profile is named rather than silently substituted. Results now carry a typed `backend` (`mongodb` or `file`) in CLI JSON/text and on the desktop ping result. The CLI also rejects contradictory targets up front (file datastore with a URI, `--data-file` with a MongoDB probe, MongoDB datastore without a URI, and ping with no target at all).
- **Resizing the terminal no longer drops an unsaved New Project draft (or any dialog draft).** Resizing while a dialog was open discarded every dialog except credential-create forms, dirty note editors, and confirmations; a typed project name vanished with no keypress. Resize now preserves every dialog and its draft exactly as authored, including text inputs, pickers, and confirmation dialogs, and the dialog re-renders clamped at the new size, waiting behind the existing minimum-size notice below 56×12.
- **Release notes and the CLI guide now name the supported sharing route.** Onboarding copy told users to follow a key share with `db profile add`, but the released CLI has no public `db key share` subcommand. The documented route is `db key create`, out-of-band transfer of the share-key file, then `db profile add` on the other device. The notes now also state plainly that a copied share key grants authority over the entire encrypted database, not a separately revocable per-user seat.
- **Runtime Activity counts failures honestly.** With successful runs and no failures, the Failed card showed "unavailable" instead of `0`, and the failures strip said "none in period" while the card said "unavailable". After non-zero-exit finishes, the card was captioned "spawn, timeout, or signal failures", hiding that ordinary non-zero exits count as failures. Known-zero buckets now read `0`, the caption reads "incl. non-zero exits; timed out and denied counted separately", and the strip names the parts (for example "22 failed, 1 timed out, 1 denied"). Absence of a bucket in the loaded dashboard is a known zero; only a missing dashboard reads "unavailable".
- **`workspace import --key` now says what it does with the key.** Importing with `--key <file>` but without `--open` exited successfully while silently not registering the supplied owner key, so later authenticated verification could not find it. Import-only receipts (JSON `keySupplied`/`keyNote` and text output) now state that the key was not consulted, registered, or selected, and name the next step: `workspace locate-key <file> --workspace <dest>` followed by `workspace open <dest>`. The `--key` help carries the same contract. As part of this, `workspace open` and `locate-key` now seed the key's database anchor from the imported workspace when the sibling anchor is missing, so an imported archive can actually authenticate after registration instead of failing verification.
- **Archived notes are labelled in inclusive listings.** `note list --include-archived` showed archived and live rows identically in text and JSON. Both formats now mark archived rows: text appends ` [archived]` beside the title, and JSON adds `archived` (boolean) and `archivedAt` (timestamp or null). Default filtering, ordering, paging, and masking are unchanged.
- **Secure Notes: the tag filter no longer runs under the sort selector.** At wider windows with the sidebar expanded, the right edge of `Add tags…` overlapped `Last modified` by roughly 44px because the chips surface and its input used automatic minimum sizes wider than their bounded wrapper. The surface, its input, and each chip now shrink to the wrapper (long tags truncate) and the picker root permits shrinkage, so toolbar children wrap instead of hit areas colliding. Verified at 1210–1440px widths in light and dark, including larger fonts.
- **Selecting the final Runtime Activity interval no longer leaks past a paused period.** With Today paused partway through its final hour bucket, selecting that bucket queried All activity with the full bucket bounds, so a run recorded after the pause appeared inside the paused period while the summary still showed only pre-pause runs; removing the interval chip hid it again. The selected bucket is now intersected with the applied period on both ends for the first page and load-more alike, so a frozen period caps the final bucket until the period itself advances. Pause and filter behavior are unchanged, and changing the period still clears any carried-over interval selection.
- **Confirmation diagnostics recommend only flags the route accepts.** `note restore <title>` without confirmation advised "pass --yes or --confirm", but the route accepts only `--confirm`, so following the advice failed with a usage error. The shared diagnostic now lists exactly the flags each route registers: `--confirm`-only routes (note restore/archive/history restore, note/tag/folder removals, note reveal/copy/duplicate, `migrate apply`) say `--confirm`; credential history restore says `--yes`; credential remove, field copy, and field remove accept both and keep both. The confirmation requirement and exit code are unchanged.
- **Chart ticks, interval labels, and tooltips now render in the reader's local time zone.** Bucket labels from the engine are UTC text, so on an Asia/Kolkata machine the Today chart began at `19:30` with no date or zone although the period starts at local midnight, and the interval picker showed `07:30` while history rows showed about 1:17 PM. Ticks are now rendered from each bucket's start in the local zone (local clock for hourly buckets, local month/day for daily ones), tooltips and the interval selector name the bucket with date and clock, and each chart frame states its zone (for example "Times in IST"). Selecting an interval still queries the exact bucket bounds; only the displayed text changes.

## [0.1.0-beta.8] - 2026-12-19

### Fixed

- **Execution filters no longer claim to narrow All activity.** In Runtime Activity, a Search that matched zero executions stayed visibly active after switching to All activity, even though the event stream ignored it, so the tab showed events under a stale execution filter. Search, Status, Executable, and Duration already hid their controls on All activity; their chips and the Clear filters claim now hide there too, along with the header Run configuration and Agent dropdowns. Filter values are preserved across the switch: returning to Executions restores the search and its result, and clearing filters on one tab only clears that tab's own filters (plus the shared period, project, environment, and interval scope).
- **Clearing the Project filter now clears its run configuration too.** In Runtime Activity, removing the Project chip (or clearing the Project dropdown) reset the project and environment but left the previous project's run-configuration filter active invisibly: its dropdown was disabled with no project selected, yet rows from other projects still had to match the old configuration id, so runs vanished while the header claimed "All projects". Changing or clearing the Project now resets the run-configuration selection in the same step, switches never carry one project's configuration into another, and the run-configuration dropdown returns to "Any configuration".
- **Desktop MongoDB unlock now identifies the backend and requires its URI.** Locking a MongoDB-backed session previously dropped the resolved profile/storage identity, so the next unlock fell back to local wording ("On this device") and hid the connection URI behind an Advanced expander whose placeholder said "Optional"; a blank URI appeared retryable even though unlocking could not succeed without it. The locked phase now carries the current profile, storage kind, and non-secret storage location through lock, vault-switch, and first-unlock-after-setup transitions (re-resolved from the engine after profile switches, and never seeded from a non-current profile added beside an existing installation). MongoDB unlock shows a required masked connection-URI field in the main flow, names the profile it belongs to, disables Unlock until a URI is entered, and explains beside the field that the URI is used once for the session and never saved. Local unlock is unchanged and asks for no URI.
- **Desktop setup no longer lets a standalone MongoDB advance as a usable backend.** After **Test connection** reported that a deployment was not transaction-capable, Continue remained enabled and the invalid configuration could be carried toward setup. Continue is now disabled for that tested configuration; the failure states that Trvaru requires a replica set with transaction support (a standalone `mongod` is unsupported, while a single-member replica set is different) and offers **Edit connection** and **Use Local file instead**. Editing the connection URI or any MongoDB storage setting clears the stale failure, and transaction capability is rechecked immediately before vault creation or existing-vault registration, so a deployment that becomes standalone after an earlier validation cannot be submitted. A successful replica-set test or the local-file fallback unblocks setup.
- **Independent clients on a shared replica set can now see each other's writes.** Two independently enrolled profiles (owner key and an issued share key, each device with its own revision anchor) previously diverged permanently: once either client wrote — or created a vault — the other failed unlock with a generic authentication error after about a minute, and the only workaround was manually copying anchor state between devices. Enrollment and synchronization now use the supported `db key create` → out-of-band transfer of the share-key file → `db profile add` flow with monotonic anchor advancement: a share client enrolling after the issuer kept writing (including creating vaults) heals from its bootstrap snapshot to the current authenticated state, and a synced client trailing a peer's commits — writes or vault creation, in either direction — advances its anchor under the transition lock only when the monotonic transition check passes. Rollback, same-revision forks, vault regressions, and tampered anchors still fail closed, and post-unlock reads/writes refuse any revision decrease or same-revision digest change instead of silently adopting diverged history. Revision-verification failures are now reported distinctly from a wrong passphrase: the CLI returns `SECURITY_INTEGRITY_FAILURE` (exit 16) stating the passphrase was accepted but current state could not be verified against the trusted anchor, desktop IPC returns an `integrity` error, and the TUI stops instead of re-prompting a correct passphrase. Verified live in both directions on one- and three-member replica sets. Share keys remain whole-database authority: a copied share key is full access to the entire encrypted database, not a separately revocable per-user seat; concurrent edits to the same fields resolve by commit order.

### Changed

- **Adding a datastore profile no longer switches the current profile.** `db profile add` now registers the new profile without changing which profile is current (a first-ever profile, or a registry with no current pointer, still becomes current). Released adapters selected the added route unconditionally, so registering a remote profile silently rerouted the next operation — including the TUI — to the new backend. Registration output now says the current profile is unchanged and names the `db profile use` switch command; an explicit `db profile use` reports both the previous and new profile in text and JSON (`previous`/`selected`).
- **MongoDB profile status no longer claims unchecked storage is present.** `db profile status`, `db profile list`, and `db status` now report `storagePresent: null` for MongoDB profiles: the profile is registered, but remote storage was not inspected, so presence or reachability must never be inferred. Earlier builds hardcoded `true` for registered MongoDB profiles, which read as liveness even with the server stopped; consumers treating that flag as confirmed presence must switch to the live check. `db ping` now accepts `--json` and always returns a typed `state` — `available`, `disconnected`, `not-authorized`, or `invalid` — alongside `ok` and `transactionCapable`. `db profile status` also accepts `--profile <id>` like the other profile commands. Offline lookups stay metadata-only and fast; they simply stop claiming more than registration.

## [0.1.0-beta.7] - 2026-12-19

### Changed

- **Credentials dashboard rebuilt around one question.** Current inventory (credentials, secure notes, project-linked, no recorded usage) is a separate metric group from selected-period activity (accessed, injections, events, denied attempts, reveals, copies), so changing the date range never appears to change inventory. Access activity gains metric selection, a comparison switch limited to the totals the engine actually reports, and an explicit "not enough activity for a trend" state.
- **Actionable credential security overview.** Expired, expiring, rotation-overdue, denied, and finding-level conditions appear only when recorded, each with a direct action; per-credential findings open the credential. No risk score, weakness claim, or duplication claim is synthesized.
- **Projects dashboard leads with execution analytics.** Mutually exclusive outcome series, success rate with its finished-execution denominator, median/p95/longest duration with average-ranked slowest projects, project and environment drill-downs, and the project health table with per-project detail rows.
- **Runtime Activity is an operations console.** A command center reports auto-refresh state, pause/resume, the newest recorded event, unfinished records, failures, and retention coverage. Selecting a bar in the outcome timeline narrows the explorer to that interval, and a keyboard-accessible interval selector offers the same path. Execution column choices persist, and durations share one formatter.
- **Execution inspector expanded.** A trace waterfall derived only from consecutive stored timestamps, failure diagnostics driven by recorded status, classification, exit, and termination fields, and an honest statement that captured process output is not stored.
- **Shared dashboard primitives.** Grouped metric strips with real sparklines and drill-downs, comparison and filter controls, status and live indicators, a responsive data table with persisted optional columns and a card fallback, a detail drawer, shared loading and error states, an hourly activity heatmap, and interval selection on time-series charts.
- **Desktop workflow refinements.** Credential list, secure notes, project screens, variable table, and storage settings received accompanying layout and state refinements; feature docs and the skills lockfile were updated with them.

### Fixed

- **Dashboard refresh is honest.** Auto-refresh is a single poll of persisted records: pausing stops every automatic read, hidden windows skip ticks and catch up on return, and a fixed past window is labelled historical instead of live.

## [0.1.0-beta.6] - 2026-12-18

### Added

- **Secure-note pagination.** `trvaru note list` now reports `total`, `offset`, `limit`, and `nextCursor` in JSON and prints a readable range plus the continuation command in text. A new `--cursor` flag resumes after the previous page, so every note can be enumerated without knowing a filter in advance. Ordering is pinned-first, then update time, title, and the unique note id, so equal sort keys cannot duplicate or skip rows.

### Fixed

- **`trvaru generate` no longer hangs at long lengths.** The shuffle asked a single-byte sampler for bounds above 256, where its acceptance window became empty. Sampling now draws as many bytes as the bound needs, and hex/base64url skip the shuffle entirely because every character is already drawn independently.
- **The Security TUI shows one verification status.** Authenticated success, structure-only check, not checked, and failure are now mutually exclusive; the passive inspection's "cryptographic verification has not been performed" disclaimer moved under technical details, and a failed attempt supersedes an older success receipt.
- **Compact TUI layouts keep their actions.** At 56x12 Projects advertises Tab pane switching, and a confirmation that fills the workspace no longer has its border touching the pane border.
- **A finished run stays visible at 56x12.** The run builder pins its outcome and exit reason above the footer and gives the remaining rows to scrollable output without losing the builder or an in-flight run across resizes.
- **Observability writes retry safely under concurrency.** Execution record mutations are re-applied to fresh vault state on each attempt instead of consuming a single-use callback, so mixed concurrent runs, usage reads, and credential writes no longer panic (exit 101) and leave no duplicate events or stale active rows.
- **Note-title search is canonically equivalent.** Composed and decomposed accents now match in both directions and remain case-insensitive, while stored titles and exact-title resolution are unchanged.
- **Release notes render as Markdown.** What's New and update-available notes show real headings, lists, and inline code (raw HTML stays text) inside an internally scrollable region with the changelog link and actions pinned.
- **Credential detail headers survive extreme text.** Long unbroken names and descriptions wrap inside a bounded column, badges take their own row, and actions stay separate and reachable at 760x600.
- **The variable source filter keeps its longest label readable.** The trigger is wide enough for "Credential references", truncates intentionally with the full value in its title, and the menu is independent of the trigger width.
- **Closed project dialogs stay closed.** A one-shot New project request is now consumed when it opens, so switching between Projects and Credentials no longer reopens a dialog the operator dismissed.
- **The compact navigation drawer is transient.** Resizing across the mobile breakpoint starts it closed instead of restoring a stale open state over the workspace.

## [0.1.0-beta.5] - 2026-12-17

### Added

- **`trvaru generate` is implemented.** `generate --reveal` prints an unbiased OS-random secret (password/hex/base64url formats, 8–1024 characters, per-class exclusions, ambiguity filtering) without opening a vault. `generate <name>` stores it as a credential's primary secret field — never printed — and `--overwrite` replaces an existing credential's value. Length, format, and class validation fail closed with usage errors.

### Fixed

- **Tag text is readable again in dark mode.** Tag pills paint only a faint 6% tint, but the label color was still chosen against the solid tag color, so a bright green tag got near-black text on the dark surface (1.1:1) and effectively disappeared. The shared tag surface now derives its text as a theme-aware OKLab blend (65% theme foreground + 35% tag hue); every curated palette color stays above AA contrast on its tint in both light and dark themes, locked in by a contrast regression test.
- **Small-screen responsiveness: environment header and tables no longer overlap or crush.** The environment header drops its tab strip to a full-width second row below 36rem of pane width instead of colliding with the title, "+ Environment", "Add variable", and the overflow menu. The variable table keys staged column hiding to its own container (`Updated` below 48rem, `Flags` below 40rem, `Value state` below 36rem) and surfaces the hidden flags/value-state as a secondary line inside the name cell, so variable names truncate on request instead of breaking letter-by-letter. Execution history hides its secondary columns at narrow widths, and the compare/import-preview/usage explorer tables that previously crushed now use the opt-in wide-table horizontal scroll contract; the variable filter toolbar's search field flexes and its source filter goes full-width below 28rem.
- **Desktop sweep: heading hierarchy, preview bundle, and fixture counts.** Settings → Appearance groups (Theme, Visual style, Accent color, Typography, Size and density, Motion, Reset) now demote to `h3` under the `h2` Appearance region instead of repeating `h2`; the shared `Section` primitive gained a `headingLevel` prop for nested use. The dev-only web preview and component showcase no longer throw `Invalid hook call` from a duplicated React copy in the Vite optimizer graph (single-React alias plus dedupe; production build unaffected). Preview fixtures now agree with their own data: the development environment reports its 3 variables (2 sensitive), and the credentials dashboard derives its totals from the 3-credential fixture instead of claiming 8.
- **TUI folder tree is visible at every terminal width.** Below 140 columns, pressing `5` (Folders) focused a tree pane that was never drawn, so navigation moved an invisible selection. The focused tree now replaces the credential list pane at narrow widths and shows alongside list and details at 140+. Organization-filtered empty lists now say a filter is active and name the clear remedy instead of claiming the vault is empty; failed credential rename/description/relabel submissions keep the dialog open with the entered text and the service error; the dashboard period heading no longer clips mid-timestamp; and the run builder hint row now advertises `w` (working directory).
- **Advertised-but-dead CLI commands no longer promise functionality they do not have.** `policy`, `grant`, `session`, `agent`, `context`, `service`, `update`, `db doctor health`, `db init`, `db migrate`, and `db recovery` were listed in `--help` but every invocation failed with a generic Phase 1 error. They are now hidden from help listings and fail closed with exit 2 and guidance to the supported equivalent (for example `trvaru run` for brokered execution, `trvaru workspace verify` for health checks). The already-hidden `status`, `doctor`, `stats`, `backup`, `export`, and `recovery` routes received the same honest guidance instead of the generic stub message.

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
