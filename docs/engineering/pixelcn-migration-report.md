# PixelCN migration report

Date: 2026-12-15. Branch: fix/beta-3-enahcemenet (uncommitted working tree).
Scope: `desktop/frontend/` presentation layer only. No Rust engine, IPC,
vault, or CLI behavior changed.

> **Superseded (2026-12-17):** the Pixel UI / pixelcn component system this
> report describes was removed entirely in favor of the pure shadcn preset
> (`b5oIaLgdrE`, base-nova). This file is retained only as migration
> history; the live design record is `docs/design/design-system.md` and
> `docs/engineering/ui-component-consolidation.md`.

## Onboarding archive import (2026-12-16)

Follow-up feature (beyond the migration scope above; recorded here because
it reuses the workspace transfer surface):

- "Import a workspace archive" third onboarding mode: Storage collects the
  export archive + vacant destination, calls `workspace_import`
  (`openAfter: false`, no secret), then hands over to existing-vault
  registration with canonical layout paths prefilled. Workspace failure
  categories map onto onboarding categories in the service layer.
- Rust: picker purpose `workspace-archive-file` added with a `.zip`
  dialog filter (no new command; capability/manifest unchanged).
- Validation: typecheck/lint clean, 784 frontend tests pass (5 new),
  cargo check/clippy clean, all four Python gates pass. One
  parallel-load timing flake observed once in the missing-vault banner
  test; passes in isolation and on re-runs. Live preview check limited
  (pane kept the unlocked SPA instance; zero page errors).
- Details: `docs/contracts/onboarding.md` ("Archive import" section) and
  `docs/engineering/ui-component-consolidation.md` (2026-12-16 entry).

## Upstream refresh (2026-12-16)

- Installed upstream skills `pixel-ui` and `pixelcn-overlays` from
  `d4rkNinja/ui` @ `27cd3a8` via the skills CLI; `skills-lock.json` updated.
  Canonical skill copies: `.factory/skills/pixel-ui/` (new) and
  `.factory/skills/pixelcn-overlays/` (Trvaru-adapted, front matter and
  pin guidance synced to upstream). `.agents/` and `.claude/` sandboxes
  gitignored.
- Diffed the vendored slice against upstream `main`: `controls.tsx` was
  5 lines behind (applied the `Passcode` `size` prop); `metrics.ts`
  identical; `motion.ts` 53 lines behind in `bindActionText` (kept the
  deliberate AS-017 still-label divergence); registry sheet/drawer differed
  only in generic `z-50`/duration/radius values (kept Trvaru tokens) plus
  the upstream close-button improvement (applied to both).
- `components.json` registries left empty: the shadcn CLI resolves
  `d4rkNinja/ui` natively (dry-run verified); custom `ui` /
  `@d4rkNinja/ui` entries fail CLI schema validation.
- `expandable-sidebar` not installed; full vendor CSS chain not imported.
  No call-site, IPC, or engine changes.

## Unslop pass (2026-12-15, third session)

Direction (unslop skill, `light` classification — fix audit findings only,
keep brand/palette/type/layout):

- Product: local-first secrets firewall for developers and AI agents.
- Character: exact, quiet, technical.
- World: print-shop ink and paper (PixelCN).
- Moments: the dot-matrix vault mark and data charts.
- Signature: stepped pixel marks and tabular mono meta.
- Chrome stays quiet; richness lives in content.

Audit was already disciplined (no gradients/glows/blur, no exclamation
copy, no hype words, Lucide throughout). Three parallel lanes fixed the
remaining template tells; no lane touched another lane's files, and no
behavior, contracts, or security states changed.

- Primitives (Lane A): `Skeleton` lost its `animate-pulse` (now a static
  muted plate); `CommandShortcut`, `ContextMenuShortcut`,
  `DropdownMenuShortcut`, and `MenubarShortcut` lost `tracking-widest`;
  the splash `speck-breathe` infinite loop and its `.breathe` rule were
  deleted. Central cleanup removed the dead `styles.breathe` reference,
  the `--splash-delay` custom property, and the speck delay generator
  in `splash-screen.tsx`. The one-shot pixel assembly and exit fade are
  untouched and still disabled under reduced motion.
- Credentials/projects/notes/organization (Lane B): ten decorative
  badges became quiet muted text where they only restated a count or
  revision already shown nearby (`ExecutionDetailSheet` exit/duration/
  termination/cleanup/rev, `RunEnvironmentSheet` exit/duration,
  `ImportEnvironmentDialog` parsed/new/existing/empty and zero
  conflicts, `UsageScreen` operation column). Security-state badges
  were kept: execution outcomes, failure classification, import
  Valid/Invalid and conflicts above zero, usage freshness caveats,
  timeout/output-limit, expired credential states. Three
  `size-[18px]` glyphs in `OrganizationSidebar` popover headers became
  `size-4` (16px, matching the `icon-sm` button default; collapsed-rail
  18px geometry untouched). Note editor placeholders shortened to
  "Write Markdown" / "Write plain text"; `min-h-[180px]` became
  `min-h-44`. Zero 700+ weights existed in scope; markdown italics are
  user content and stay.
- Dashboard/onboarding/settings/workspace (Lane C): `tracking-widest`
  removed from the Appearance preview wordmark row; the onboarding
  vault illustration scan now runs once instead of looping forever
  (still static under reduced motion). Charts verified token-only with
  honest empty states; `Sparkline` and `DonutChart` were unreferenced
  dead exports and were deleted centrally rather than kept as
  decorative template stock. Metric `tracking-wide` on tabular Doto
  numerals was kept as brand voice (numbers, not tracked prose), as
  were collapsed-rail 18px glyphs and documented 600-weight titles.
  The state-driven matrix-lock loop (idle/processing/success/error)
  stays: it reports live vault state, not decoration. The project
  anti-slop gate already enforces these rules mechanically.

Validation after integration (direct node paths, cwd
`desktop/frontend` unless noted):

- tsc clean; oxlint 0 warnings / 0 errors (393 files).
- vitest: 92 files / 779 tests passed.
- vite build ok (pre-existing chunk-size warning; index CSS remains
  ~542KB from the full vendored chain).
- Python gates (uv CPython 3.13): design consistency, UI anti-slop,
  docs, and module boundaries all pass.
- Cargo from repo root with `CARGO_TARGET_DIR=target\pixelcn-test`:
  `cargo check` and `cargo clippy -D warnings` ok; `cargo test` now
  completes green: 573 unit + 33 blackbox + 2 integration tests, 1
  ignored, 0 failed. (The earlier 2 blackbox failures did not
  reproduce once stale processes from the locked default target dir
  were cleared and tests ran isolated; they are recorded as
  contention flakes, not fixed code.) `cargo fmt --check` still fails
  on HEAD line endings (pre-existing, zero changes made here to Rust).
- Browser recheck (headless, preview.html + mock IPC, synthetic data):
  light `--ink #171717`, `--paper #FFFFFF`, `--border #D9DCE1`,
  `--control-medium 2.25rem`; dark `--ink #F0F0F0`, `--paper #1B1D21`,
  `--border #2B2E34`. Command palette opens via its trigger with the
  `.am` dialog scope; zero page errors. Axe: 50 passes; the 2
  violations are the pre-existing preview-harness/dialog-guard items
  (audit ran with the palette still open). Screenshots were again
  blocked by tab visibility; the 90/100 visual gate is still not
  awarded, and native Tauri/WebView2 capture remains owed (INT-010).
- The isolated test target (`target/pixelcn-test`, ~8.5GB of `target`'s
  ~22GB) was left in place; the drive has ample free space.

## Completion pass (2026-12-15, second session)

- Full vendored pixelcn CSS chain imported in `index.css` (16 sheets;
  the 5 upstream-only sheets — print/studio/collection/showcase/press/
  editions/schedule/dispatch — were never vendored). Bridge extended:
  chart/highlight/input/popover/background/card/muted tokens, radius
  aliases, `--shadow-popover/overlay`, pixelcn layers mapped to
  Trvaru layer tokens, fixed control heights 36/32/40px (retired
  `--density-control` height driver removed from the bridge).
- All portaled overlay surfaces carry `.am` + `rounded-overlay`:
  Dialog, AlertDialog (gained overlay shadow), Popover, Select,
  Combobox, DropdownMenu + submenu, ContextMenu, Menubar + submenu,
  NavigationMenu (gained semantic shadow token), HoverCard, Tooltip
  (pixelcn Hint treatment), Command (via Dialog), Toast. Placement
  defaults aligned to pixelcn `metrics.ts` (6px side gap, 8px
  collision padding). Dialog/AlertDialog open at 200ms panel time.
- Sidebar active mark is now a stepped pixel segment (square, not pill).
- Tabs/ModeSwitcher keep tablist semantics; segmented active state is
  the pixelcn ink/paper treatment over the existing selected fill.
- AS-025 fix: credential rows show real template-family icons
  (Database/Cloud/Terminal/FileKey2/NotebookPen/ScanFace/Braces),
  key glyph only for unknown templates.
- Gates: tsc clean; oxlint 0/0 (393 files); vitest 92 files / 779
  tests passed; vite build ok (index CSS 542.3KB, pre-existing chunk
  warning); cargo check + clippy (`-D warnings`) ok; design
  consistency, anti-slop, docs, module boundaries ok. `cargo fmt
  --check` still fails on HEAD line endings (pre-existing).
- Browser evidence (headless Chromium, dev-only mock IPC, synthetic
  data): dark `--ink #F0F0F0`, `--paper #1B1D21`, `--primary #F0F0F0`,
  `--border #2B2E34`, `--control-medium 2.25rem`, radius calc from
  preset; light theme `--ink #171717`, `--paper #FFFFFF`,
  `--border #D9DCE1`; command palette opens via its trigger; zero
  page errors. Axe: 36 passes, 2 violations predating the migration
  (aria-hidden-focus inside the open palette, page-has-heading-one in
  the preview harness). Screenshots blocked by tab visibility; native
  Tauri capture still owed per INT-010.
- Subagent note: the nine requested agents could not launch this
  session (`desktop-agent` model `swe-2-flash-medium` unavailable);
  the same disjoint scopes were executed in the main thread and
  verified centrally. No push/tag/release was made.

## Skills discovered and used

- `.factory/skills/pixelcn-overlays/SKILL.md` (invoked by the request):
  154-component catalog, shadcn registry install path
  (`d4rkNinja/ui/<component>`, branch-pinned), morph rules
  (`.am-expandable`, `data-expandable-panel`, `--edge-time`/`--ease-edge`
  retheme only), and the Trvaru adaptation constraints.
- `.factory/skills/react-development/SKILL.md`: presentation-only scope,
  UX validation vs Rust authority, anti-slop rules AS-001..AS-041.

## Component discovery

Catalogued from the skill and the vendored registry source before
implementation: actions, overlays (Sheet/Drawer/Dialog/Confirm/Palette/
Popover/Menus/Toasts), forms (Entry/Lever/Tick/Radios/Segments/MultiSelect/
TagInput/PasswordInput/ColorPicker/DateTimeRangePicker/FileUpload/
Stepper/DynamicFormBuilder), data display (Ledger/DataTable/TreeView/
VirtualizedList/Timeline/Heatmap/Sparkline/MetricCard), navigation
(ApplicationShell/Sidebar/StatusBar/SettingsLayout/Breadcrumb), records
(CodeBlock/Attachment/Collection), print graphics (Halftone/Dither/
DotMatrix/MicrographicStatus), interactions (EmptyState/Gauge/CopyButton/
HoldToConfirm/ExpandableSearch/OnboardingChecklist), charts (Donut/Waffle/
Slope/Brush/ChannelBreakdown), print shop, scheduling, and dispatch.

## Installed and implemented

- Registry items via shadcn CLI (pinned `d4rkNinja/ui#droid/pixelcn-current-work`):
  `expandable-sheet`, `expandable-drawer` (`components/ui/`). The demo
  `expandable-sidebar` was installed then removed: the app shell keeps
  the full Trvaru `sidebar.tsx` (vault switcher, rails, tooltips, mobile
  sheet) per AS-022/AS-023.
- Vendored library slice kept under `components/pixelcn/`:
  `controls.tsx` (Button kinds, Spinner, Lever, Scale, Tick, Radios,
  Segments, Entry variants, Hint, Meter), `metrics.ts` (placement
  constants), `motion.ts` (ActionText binding, expandable helpers).
  All other upstream files had zero app consumers and were removed;
  stylesheets remain under `src/pixelcn/` for future adoption.
- Runtime deps added: `radix-ui`, `vaul` (morph hook types +
  vendored controls internals only). `sonner` was added by the earlier
  pass and removed again; no production behavior depends on it.

## Existing components replaced or re-skinned

- `components/ui/button.tsx`: full original contract (variants, sizes,
  treatments, loading, render, SIDEBAR_RAIL_GEOMETRY) rendered through
  pixelcn `am-btn` kinds. The earlier hollow adapter voided every
  treatment prop; the rebuild restores real effects for each.
- `components/ui/sheet.tsx` / `drawer.tsx`: pixelcn trigger-morph open
  (`useExpandableSheet`, one instance per overlay) over Base UI
  semantics; `data-expandable-panel` on the panel. All Sheet screens
  (execution detail, run environment, compare, note history) inherit
  the morph with zero call-site changes.
- All other `ui/` primitives restored to their Base UI implementations
  after the earlier pass swapped engines wholesale (Radix `asChild`
  dropped `render`-prop children, breaking 138 tests). Pixelcn visuals
  for these arrive through the token bridge, not an engine swap.

## Centralized theme architecture

One bridge in `src/index.css` after the pixelcn imports:

- App root carries `.am` and `data-dark="true"|"false"` (App.tsx),
  driven by the appearance provider's resolved theme.
- Pixelcn-only tokens (`--ink`, `--paper`, `--fog`, `--coral`, `--red`,
  `--green`, `--warning`, `--focus`, `--line`, `--quiet`, `--lilac`,
  `--rose`, `--mint`, `--acid`, `--gray`, `--scrim`, type, control
  sizes, radius, motion durations) are re-pointed at Trvaru variables
  on `:root` (covers portaled overlays) and repeated under mirrored
  `:root:has(.am[data-dark=...]) .am` selectors (specificity parity
  with pixelcn's own dark sheet).
- Shared token names (`--primary`, `--secondary`, `--accent`,
  `--border`, `--hover`, `--pressed`, `--selected`, `--ease-enter`,
  `--ease-exit`) are snapshotted into `--trvaru-*` aliases on `:root`
  and restored inside `.am`, so pixelcn's `.am` declarations cannot
  override inherited Trvaru values for descendant utilities.
- Accents, presets, density, font choices, and motion preferences flow
  through the existing `data-*` attributes; no component hardcodes a
  pixelcn palette. Security status tokens stay independent of accent.

Verified computed styles in the browser preview: Carbon `--ink`
`#F0F0F0`, `--paper` `#1B1D21`, `--primary` `#F0F0F0`, `--border`
`#2B2E34`; Paper `--ink` `#171717`, `--paper` `#FFFFFF`. Input borders
inside `.am` resolve to the Trvaru `--input` token in both.

## Screen migration status

All screens consume the bridged primitives; none were rewritten
feature-by-feature where the Trvaru composition already satisfies the
anti-slop rules:

- Shell/sidebar/toolbar/status/mode switch: unchanged compositions,
  pixelcn ink/quiet/danger button kinds, bridged tokens, morph-free
  (sidebar resizes are layout transitions on Trvaru motion tokens).
- Credentials (list/detail/editor), projects/env/execution: verified
  in preview (detail tabs, masked fields, editor dialog, Run sheet
  with configuration/command/environment controls). Execution
  enforcement untouched.
- Overlays: Dialog/AlertDialog/Sheet/Drawer/Popover/Select/Dropdown/
  ContextMenu/Command/Tooltip/Toast all Base UI + bridged tokens;
  Sheet/Drawer carry the pixelcn morph. Collision padding and focus
  behavior are Base UI's; z-order uses Trvaru `--layer-*` tokens.
- Onboarding/vault: stepper + protected surface unchanged, bridged
  tokens; recovery/storage checkbox typing fixed for Base UI.
- Settings/Appearance: single-scroll layout retained; theme/preset/
  accent/font/density/motion controls drive the same `data-*`
  pipeline the bridge consumes. Theme previews remain the existing
  token swatches (real rendered tokens, not mock components).
- Analytics/charts/history: Recharts + matrix primitives unchanged;
  chart colors remain Trvaru semantic tokens (AS-031). No fabricated
  data introduced.
- Splash/About/updates: brand geometry + dot field retained (already
  pixel-native); no artificial delay added.

## Legacy removal

- Removed: hollow Radix adapters (41 files), demo expandable sidebar,
  `sonner` dependency, 19 unconsumed vendored component files.
- Fixed pre-existing gate debt: `ProjectsInventory` page gutter now
  uses `PageBody` non-flush; settings anchor check reads
  `settings-sections.ts`; button comment false positive resolved.
- `check-design-consistency.py` fences the vendored pixelcn library
  (literals safe only through the bridge) and keeps app code gated.

## Motion summary

Pixelcn durations bridged onto Trvaru motion scale (`--press`,
`--fast`, `--menu`, `--motion`, `--panel-time`, `--edge-time` →
`--motion-*`). Expandable morph: WAAPI one-shot above the CSS slide,
bails silently on reduced motion, keyboard focus, resize, unmounted
trigger, zero-size rects. Workspace mode switch remains one 150ms
opacity fade. No ambient loops added.

## Testing results

Commands run from `desktop/frontend` (npm `.bin` shims are broken in
this shell; tools invoked by direct node path):

- `tsc -b`: clean.
- `oxlint`: 0 warnings / 0 errors on 394 files.
- `vitest run`: 92 files, 779 tests passed.
- `vite build`: ok (chunk-size warning only, pre-existing).
- `cargo fmt --check`: fails on HEAD line endings (90 files,
  whitespace-only; verified zero semantic diff, reverted to avoid
  collateral churn).
- `cargo check --locked --all-targets`: ok.
- `cargo clippy --locked --all-targets -- -D warnings`: ok.
- `cargo test --locked`: ok.
- `cargo build --locked --release`: ok.
- `cargo audit --file Cargo.lock`: ok (4 allowed warnings).
- `cargo deny --locked check all`: ok.
- Python gates: `check-ui-anti-slop.py`, `check-docs.py`,
  `check-module-boundaries.py`, `check-design-consistency.py`: ok.

## Browser and desktop testing

- Browser preview (`preview.html`, dev-only mock IPC): dashboard,
  credentials list/detail/editor, projects list/detail/environments,
  Run sheet, command palette, application menu, Settings/Appearance
  exercised; zero console errors; axe: 42 passes, 2 moderate
  violations (heading-order on dashboard h3 panels, landmark on
  dialog header) that predate this migration.
- Screenshots: blocked repeatedly (desktop pane tab visibility and
  zero-size pane); DOM/computed-style evidence used instead. Native
  Tauri capture was not performed and remains owed per INT-010.
  Responsive resize checks (800x600 etc.) could not run against a
  zero-size pane; container-query breakpoints are covered by the
  existing test suite.
- Synthetic preview data only; no real vault, passphrase, or secret
  was used or exposed in any capture or log.

## Remaining limitations

- `.gitattributes`/line-ending debt makes `cargo fmt --check` fail on
  HEAD; fixing it rewrites 90 files and was left out of this change.
- Vendored pixelcn stylesheets for unconsumed components remain on
  disk (not imported); future adoption must add the import and keep
  the bridge as the single theme owner.
- Native desktop visual QA (WebView2 geometry, window scaling,
  Retina) still owed; browser preview is not native evidence.
- The design-consistency fence for `src/pixelcn/` means vendored CSS
  literals are reviewed through the bridge, not per-line.

## Production build results

Frontend `vite build` ok; Rust release build ok (10m10s). No tag,
push, or release was made.

## Pixel UI application pass 2 (2026-12-16)

Follow-up to the upstream refresh: the user asked for Pixel UI applied
properly across every component and page. Two audits (all primitives,
all pages) plus skinning on the existing Base UI DOM:

- `src/pixelcn/controls.css` (new) ports the consumed upstream
  `base.css`/`control-motion.css`/`layers.css` control families,
  re-pointed through the index.css token bridge (no gradients, no
  uppercase, no ambient loops; spinner static per AS-017; segment
  reveal only under `prefers-reduced-motion: no-preference`).
- 30+ live primitives skinned (see
  `docs/engineering/ui-component-consolidation.md`, "Pixel UI skinning
  pass 2"). Contracts unchanged: Base UI `render=` props, data
  attributes, and Trvaru value APIs (toggle-group `string[]`) kept;
  vendored upstream subset components (Entry/Paper/Directory items[])
  were not swapped in.
- 14 zero-consumer primitives deleted; preview mock gaps closed.
- Validation on the final state: typecheck ok, oxlint 0/0 (377
  files), vitest 92 files / 779 tests passed, vite build ok (known
  >500kB chunk warning only), `check-ui-anti-slop.py`,
  `check-design-consistency.py`, `check-docs.py`,
  `check-module-boundaries.py` all ok. Live browser checks against
  `preview.html`/`showcase.html` (agent-browser CDP): Credentials
  dashboard, Settings, Security render; lever 4, tick 1+, hint 1 on
  Settings; showcase lever/tick/radio/otp/slider/thumb/spinner/
  segments present, select popup opens with `am-popup`/`am-option`,
  zero page errors. Screenshots failed twice (CDP connection reset)
  and were not retried; DOM/computed-style evidence used instead.
  Two pre-existing console warnings remain (duplicate React keys
  `2-0`/`10-0`/`1-1`/`11-1` on the credentials dashboard, present on
  the base tree; not introduced by this pass). Native Tauri/WebView2
  visual QA still owed per INT-010.

## Lever switch fix + caption role (2026-12-16)

- Switch (Lever) was broken after the skinning pass: centered
  200% thumb column + Radix-only `data-state` selectors (Base UI
  emits `data-checked`/`data-unchecked`) + `.am`-only scoping that
  missed unscoped renders. Fixed in switch.tsx/controls.css; tick
  and radio got the same dual-spelling + data-slot treatment.
  Verified in browser (showcase and preview Settings): ON at rest
  when checked, OFF slid in when unchecked, click toggles state.
- Typography: `text-caption` role added (13px/1.55) and adopted for
  secondary prose; page descriptions capped at ~65ch. Compact
  desktop scale kept per design docs (see consolidation entry).
- An encoding incident during the bulk class edit (PowerShell
  UTF-8 mojibake in 14 files) was detected by 3 failing tests,
  repaired byte-safely, and re-verified: mojibake scan clean.
- Final gates: typecheck ok, oxlint 0/0 (377 files), vitest
  92 files / 779 tests passed, vite build ok, all four python
  gates ok. Live: preview Credentials dashboard, Projects
  dashboard, Runtime Activity, Security, Settings render;
  showcase switch toggles. Sidebar nav clicks in the long-lived
  preview pane did not change screens in this session (no page
  errors; double-createRoot console warnings from repeated pane
  reloads) — flagged, not reproduced in a fresh pane; native Tauri
  visual QA still owed per INT-010.

## Pixel UI removal — pure shadcn (2026-12-17)

Pixel UI (pixelcn) is removed entirely. The vendored pixelcn slice
(src/pixelcn/, src/components/pixelcn/), every m-* skin class, the
pixelcn token bridge in index.css, the expandable trigger-morph sheets,
the Doto/Pixelify Sans display fonts, and the pixel-ui / pixelcn-overlays
skills are deleted. Primitives under src/components/ui/ are now real
shadcn (preset b5oIaLgdrE, base-nova over Base UI) implementations that
keep Trvaru'''s extended call-site APIs; the preset'''s zinc tokens and
0.45rem radius are the default light/dark theme under the existing
appearance system. This section is retained as history.
