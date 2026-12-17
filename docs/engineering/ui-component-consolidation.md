# UI component consolidation

Audit date: 2026-12-05. Scope: `desktop/frontend/src` and `src/presentation/tui`.

Update 2026-12-16 (onboarding workspace-archive import):

- New third onboarding mode, "Import a workspace archive", fixes the
  fresh-machine catch-22 where the Settings import was unreachable without
  an unlocked vault. Welcome gained a third option (`FileArchive`);
  Storage renders archive + destination fields (file picker in open mode,
  folder picker appending the vacant `Trvaru-workspace` child) and an
  explicit Import action. The onboarding service maps `workspace_import`
  with `openAfter: false` and parses the receipt strictly; workspace
  failure categories map onto onboarding categories (`unsafe` →
  `unsafe-destination`, `corrupted`/`inaccessible` → `storage`,
  `missing-owner-key` → `not-found`, …). On success the draft flips to
  `existing` with canonical layout paths prefilled
  (`storage/data.db`, `keys/owner.key`, `recovery/recovery-kit.json`) and
  advances to the Security proof step, mirroring "Use detected vault".
  On failure the user stays on Storage with the engine message; editing
  the archive/destination voids the receipt. Rust picker allow-list
  gained `workspace-archive-file` with a `.zip` filter. Tests: service
  transport/category/receipt cases plus two flow cases (full import →
  registration path prefill; conflict stays put). Live preview
  confirmation was limited (pane kept the unlocked SPA instance; no page
  errors observed).

Update 2026-12-16 (pixelcn upstream refresh to 27cd3a8):

- Skills: installed upstream `pixel-ui` and `pixelcn-overlays` with the
  skills CLI (`d4rkNinja/ui` @ `27cd3a8`, recorded in `skills-lock.json`).
  Canonical copies live in `.factory/skills/pixel-ui/` (upstream skill plus
  `references/components.md` and `references/tokens.md`) and
  `.factory/skills/pixelcn-overlays/` (Trvaru-adapted; upstream now scopes
  that skill to the three registry ports). The CLI sandboxes `.agents/` and
  `.claude/` are gitignored.
- Vendored slice refreshed against upstream `main`: `controls.tsx` gained
  the upstream `Passcode` `size` prop; `metrics.ts` is identical.
  `motion.ts` keeps the deliberate AS-017 divergence (button labels stay
  still on press; upstream now animates them via `bindActionText`).
- Registry overlays: `expandable-sheet` / `expandable-drawer` adopted the
  upstream 28px grid close buttons (muted hover, press scale) while keeping
  Trvaru `z-(--layer-modal)`, `rounded-*-overlay`, and tokenized durations.
  `expandable-sidebar` remains uninstalled (the app shell sidebar is the
  vault-aware component). No custom `registries` entry is kept in
  `components.json`: the shadcn CLI resolves `d4rkNinja/ui` natively and
  custom entries fail its schema validation (verified by dry-run).
- CSS stays the bridged subset (`src/pixelcn/button.css` + `tokens.css`
  under the `index.css` bridge); the full upstream vendor chain is not
  imported. Base UI semantics for all `ui/` primitives are unchanged.

Update 2026-12-15 (pixelcn completion pass):

- The full vendored pixelcn CSS chain is now imported by `index.css`
  (base, forms, documents, layers, scrollbars, motion, control-motion,
  navigation-motion, surface-motion, data-motion, responsive,
  workspace, advanced-data, advanced-forms, interactions, insights,
  tokens) so portaled pixelcn content renders correctly; the upstream
  `print/studio/collection/showcase/press/editions/schedule/dispatch`
  sheets were never vendored and are not imported. The bridge now also
  maps chart tokens, highlight, input/popover/background/card/muted,
  radius aliases, shadows, and pixelcn layer numbers onto the Trvaru
  tokens, and fixes control heights to the fixed 36/32/40px scale
  (the retired `--density-control` height driver is no longer read).
- Every portaled overlay surface (Dialog, AlertDialog, Popover,
  Select, Combobox, DropdownMenu + submenu, ContextMenu, Menubar,
  NavigationMenu, HoverCard, Tooltip, Toast) carries the `.am` scope
  and the overlay radius token; placement defaults follow pixelcn
  `metrics.ts` (6px side gap, 8px collision padding); Dialog and
  AlertDialog open at the pixelcn 200ms panel time. Base UI semantics
  (focus trap, Escape, collision) are unchanged.
- Coverage audit fix (AS-025): credential rows now show the real
  template-family glyph (database/cloud/terminal/key-file/note/
  identity/JSON), key only for unknown templates.
- Evidence: tsc clean, oxlint 0/0 on 393 files, vitest 92 files /
  779 tests passed, vite build ok (index CSS 542KB; chunk-size warning
  pre-existing), cargo check/clippy ok, design + anti-slop + docs +
  boundaries gates ok. Browser preview (headless Chromium, synthetic
  mock data only): dark `--ink #F0F0F0 / --paper #1B1D21`, light
  `--ink #171717 / --paper #FFFFFF` verified via computed styles;
  command palette opens; zero page errors. Screenshot capture was
  blocked by tab visibility (pane not shown) and native Tauri capture
  remains owed per INT-010; `cargo fmt --check` fails on HEAD
  line endings (pre-existing, whitespace-only).

Update 2026-12-15 (pixelcn full-library migration, completion):

- The vendored pixelcn library under `src/components/pixelcn/` was
  trimmed to the consumed slice (`controls.tsx`, `metrics.ts`,
  `motion.ts`); the remaining upstream files (print-shop showcases,
  scheduling, dispatch, editions) had zero app consumers and were
  removed rather than shipped as dead surface. Their stylesheets stay
  on disk under `src/pixelcn/` for future feature adoption.
- `components/ui/button.tsx` renders through the pixelcn `am-btn`
  (solid/quiet/danger/icon/text kinds) while preserving the full
  Trvaru contract: every variant/size/treatment (`technical`,
  `selected`, `current`, `plain`, `muted`, `rail`, `primary`, `flush`,
  `quiet`, `spaced`, `faint`, `ringed`, `round`), `loading`,
  `render`, and `SIDEBAR_RAIL_GEOMETRY`. All other `ui/` primitives
  keep their Base UI behavior and pixelcn visuals arrive through the
  token bridge: the app root carries `.am` + `data-dark`, and
  `index.css` re-points every pixelcn token at the Trvaru appearance
  variables (Paper/Carbon, accents, presets, density, fonts, motion)
  with `--trvaru-*` aliases protecting the shared token names.
- Sheet/Drawer gained the pixelcn trigger-morph open over Base UI
  semantics (one `useExpandableSheet` instance per overlay, reduced
  motion and keyboard focus keep the plain slide). The demo
  `expandable-sidebar` was removed; the app shell keeps the full
  `sidebar.tsx` per AS-022/AS-023.
- `check-design-consistency.py` now fences the vendored pixelcn
  library (its literals are safe only through the index.css bridge)
  and reads settings anchors from `settings-sections.ts`. Gate is
  green; the three pre-existing HEAD errors (button comment,
  ProjectsInventory gutter, settings anchor drift) are fixed.
- Evidence: tsc clean, oxlint 0/0 on 394 files, vitest 92 files /
  779 tests passed, vite build ok, cargo check/clippy/test/release
  ok, design + anti-slop + docs + boundaries gates ok, cargo audit
  and deny ok. Browser preview verified in both appearances via
  computed styles; screenshot capture was pane-bound (tab visibility)
  and desktop native capture remains owed per INT-010.

Update 2026-12-15 (pixelcn expandable overlays):

- Installed three pixelcn registry items via the shadcn CLI (pinned to
  `d4rkNinja/ui#droid/pixelcn-current-work`):
  `components/ui/expandable-sheet.tsx`, `expandable-drawer.tsx`, and
  `expandable-sidebar.tsx`. New runtime deps: `radix-ui` (sheet morph
  hook types only), `vaul` (drawer morph hook types only);
  `lucide-react` was already present. The two expandable CSS rules
  (`.am-expandable`, `[data-expandable-panel]` edge tokens) are merged
  into `src/index.css` under the Trvaru token system.
- `components/ui/sheet.tsx` and `drawer.tsx` (Base UI) keep their exact
  export names and Trvaru props (`SheetBody`, `ruled`, `icon`/`mono`/
  `clip`); each root is wrapped with the pixelcn `useExpandableSheet`
  morph capture and the panel carries `data-expandable-panel`. All four
  Sheet screens (ExecutionDetail, RunEnvironment, CompareEnvironment,
  NoteHistory) gain the trigger-morph open with zero call-site changes.
  Reduced motion, keyboard focus, and every bail path keep the plain
  slide — the morph is progressive enhancement only.
- `expandable-sidebar.tsx` (pixelcn demo rail: string items + counts) is
  installed library surface only; the app shell keeps the full
  `sidebar.tsx` (vault switcher, rails, tooltips, mobile sheet) per
  AS-022/AS-023. Do not replace the app sidebar with the demo rail.
- pixelcn Card/records (`cards.tsx` print-shop showcase: contour plates,
  halftone artwork, orbit graphics) intentionally not ported: no Trvaru
  screen maps to them without violating AS-002/AS-004/AS-005, and
  `card.tsx` has zero app imports. `card.tsx` remains the canonical
  token-correct Card; revisit only when a registry Card item lands with
  a concrete screen need (decision 2: no speculative imports).
- Evidence: `tsc -b` clean, oxlint 0 warnings / 0 errors on 391 files,
  vitest 92 files / 779 tests passed, `vite build` ok (pre-existing
  chunk-size warning only). Design gate: 3 pre-existing errors only
  (button.tsx radius, ProjectsInventory inset, settings rail drift);
  the 14 pixelcn token errors (z-index, radius, durations, dead
  `--ease-edge`) were fixed by aligning the registry files to Trvaru
  layer/radius/motion tokens and wiring `--edge-time` to
  `--motion-normal`.

Update 2026-12-14 (animated distribution bars):

- New shared `DistributionBar`
  (`features/dashboard/shared/DistributionBar.tsx` +
  `distribution-bar.module.css`): one composition strip for part-to-whole
  questions with a Total header and a legend carrying the exact count and
  share per row. Wired into the projects dashboard (execution outcomes,
  success rate), the credentials dashboard (access sources, expiry and
  rotation buckets), and the Usage screen (execution outcomes). Shares
  always divide the stated `total` (success rate divides finished
  executions, not all executions; sources divide recorded executions);
  category lists longer than six segments group the tail into
  `Other (n)`. Segment widths animate on the layout token when the
  underlying records change (e.g. a range switch); reduced/off motion
  snaps via the global data-motion rules plus the strip's
  `motion-reduce` guard. In-bar labels are enhancement-only — the legend
  always carries label, count, and share at full contrast (AS-009).
- Replaces `DonutChart` for outcomes/success-rate and
  `DistributionRowsChart` for sources/expiry/rotation where the question
  is shares of one total. `DonutChart` remains for small part-to-whole
  panels elsewhere; ranked comparisons with different bases stay on
  `DistributionChart`/`DistributionRowsChart`/`GroupedDistributionChart`,
  and tables/heatmaps are untouched.

Update 2026-12-14 (detail-view redesign, beta 3):

- One detail composition layer (`components/layout/detail.tsx`):
  `DetailHeader` (one name, one status line, primary action), `DetailColumns`
  (main ~2/3 + secondary ~1/3, full-width bottom panel; single column in DOM
  reading order below the 40rem container band), `DetailBlock` (heading, no
  card), `DetailMetaRow` (muted label, readable value, wrap + copy for long
  technical values), `DetailTechnical` (ids/paths disclosed on request),
  `DetailStatusBadge`. Credential detail pane and project Overview share it;
  the bottom panel renders only when there is content (usage/history), never
  an empty card. Mask/reveal/copy, reorder, relabel, rotation, and usage
  behavior are unchanged.
- `CopyValue` moved from feature-local copies (storage SettingsSections,
  security screen) to `components/ui/copy-value.tsx`; remaining imports
  updated, no behavior change. Metadata lists keep reusing
  `DetailList`/`DetailItem` outside detail views.
- Evidence: `tsc -b` clean, oxlint 0 warnings / 0 errors on 386 files,
  vitest 91 files / 772 tests passed, `vite build` ok. Preview probes:
  no page-level horizontal overflow at desktop pane width; served CSS
  confirms the 40rem container query gates the two-column tracks.

Update 2026-12-13 (oxlint no-restyle migration, 671 → 0 warnings):

- The `shadcn/no-restyle` rule is now satisfied at every call site (the
  rule remains `warn` with only `layout` allowed; no allowlist widening,
  no suppressed warnings). The treatments that only existed as
  per-screen class strings now live as named variants/props in
  `src/components/ui/*`; call sites keep layout classes only. Visuals
  are unchanged except the two recorded micro-deltas under TableCell.
- TableCell (`components/ui/table.tsx`): body size is now `text-xs` in
  the base (the 2026-12-12 audit's open "table body `text-xs` vs
  primitive `text-sm`" decision is closed in favour of the 46 of ~59
  call sites that already overrode to `text-xs`; `size="control"` keeps
  the larger treatment). Axes: `tone` (muted), `family`
  (mono/technical), `numeric` (tabular), `strong`, `clip`.
- Button (`components/ui/button.tsx`): sizes `bare`, `bare-inline`,
  `bare-text`, `row`, `mini`, `search`, `identity`; boolean treatments
  `technical`, `selected`, `current`, `plain`, `muted`, `primary`,
  `rail` (exports `SIDEBAR_RAIL_GEOMETRY`, shared with TabsTrigger),
  `flush`, `quiet`, `spaced`, `faint`, `ringed`, `round`.
- Input/Textarea (`components/ui/input.tsx`, `textarea.tsx`):
  `technical`, `mono`, `compact`, `sm`, `iconStart` (Input);
  `bare`, `relaxed`, `editor`, `masked` (Textarea). `technical` keeps
  the 12px sizing; `mono` is family-only — secret multiline fields use
  `mono` so they keep their previous size.
- Structural primitives gained their spacing/shape axes: PopoverContent
  `padding`, DialogScroll/DialogTitle `gap`/`icon`, Sheet
  `ruled`/`icon`/`mono`/`clip`/`gap`, Collapsible
  `framed`/`ruled` + trigger variants + content `inset`/`stack`/
  `framed`/`animate`, TooltipTrigger `icon`, Tabs `gap`, TabsList
  `inset`, TabsTrigger `segment`/`strip`/`rail`, TabsContent
  `stack`/`muted`, AlertDescription `row`/`stack`, RadioGroup `gap`,
  ToggleGroupItem `compact`, Combobox chips `dimmed`/`tagged`/`bare`,
  Accordion `framed`, CodeBlockHeader `compact`, DropdownMenuLabel
  `clip`, FieldDescription `inline`, Badge `warning` variant +
  `mono`/`capitalize`/`ringed`/`compact`, Label
  `size`/`plain`/`relaxed`/`tight`, TableHeader `tone`.
- Sidebar family (`components/ui/sidebar.tsx`): SidebarHeader/Footer
  `compact`, SidebarContent `inset`, SidebarGroup
  `flush`/`raised`/`tight`, SidebarGroupLabel `roomy`, SidebarInset
  `flat`. Skeletons needed no variant: their base already carries
  `rounded-control`, so call-site radii were pure duplicates.
- Recorded micro-deltas (≤4px, deliberate): search inputs with a
  leading icon use `iconStart` (`pl-8`); the TagManager and UsageScreen
  search fields move from `pl-7` to `pl-8`. IconPicker's selected cell
  gains a hover fill via Button `selected`.
- Evidence: oxlint 0 warnings / 0 errors on 374 files, `tsc -b` clean,
  vitest 86 files / 680 tests passed, `vite build` ok, design +
  anti-slop + docs + branding + versions + IPC-parity gates ok.

Update 2026-12-12 (collapsed-rail navigation):

- One rail button recipe (`SidebarRailButton`, `SIDEBAR_RAIL_BUTTON` in
  `components/ui/sidebar.tsx`): fixed 36px square, `rounded-control`,
  18px glyph centered by flex, borderless rest, `bg-hover`/`bg-pressed`
  hover-press steps, `bg-selected` active fill, inset focus ring, and no
  size change on any state (no layout shift). Both mode rails, the
  footer Lock row (via `SidebarMenuButton` collapse), Management rows,
  and Projects' expanded-only buttons now share it; Credential mode's
  raw-button rail recipe and Projects' 32px "New project" button are
  gone.
- `SidebarMenuButton` in the rail is the same 36px centered square
  (`mx-auto`, label hidden, `size-[18px]` glyphs) instead of a
  left-aligned forced-size box, and its `!` size overrides are removed
  (the menu centers items instead). `SidebarMenu` is `gap-1` with
  `items-center` in the rail. Expanded nav glyphs also standardized to
  18px (`[&_svg]:size-[18px]`) so rail/expanded share one visual weight
  at the default 2px stroke.
- Removed the overlapping corner shield badge on the collapsed vault
  button (vault identity stays in the trigger's `aria-label`/`title`);
  ModeSwitcher rail track corrected 40px → 36px so it fits inside the
  38px header box; sidebar header/footer gaps unified to `gap-1`.
- Rail tooltips use one shared `sideOffset=12` in both sidebar tooltip
  paths (`SidebarMenuButton`, `SidebarRailButton`) so labels clear the
  rail edge instead of covering the hovered button.
- Evidence: `tsc -b` clean, oxlint 0 errors, vitest 77 files / 611 tests
  passed, design + anti-slop + docs gates ok. Browser-preview
  screenshots (light/dark, expanded + collapsed, both modes) inspected;
  native launch smoke-checked. Native-pixel capture remains blocked by
  the known surface conflict (INT-010 probe still owed).

Update 2026-12-12 (spacing/alignment audit):

- Credential list rows: the icon aligns with the title line (20px box),
  the meta line keeps a constant 20px height in both densities (folder
  always present; tags only in comfortable density), the inner button no
  longer stacks its own padding on the row's (single spacing owner), list
  row gaps are on-scale 4px, skeletons match the 52px/48px row heights,
  and the tags cluster yields (`min-w-0`) instead of clipping at narrow
  widths. Pressed state uses `active:bg-pressed`.
- Primitives: menu item gap unified to `gap-2` (dropdown/context items
  were `gap-2.5` against their own sub-triggers), menu labels unified to
  `px-3 py-2`, dropdown content `min-w-36`; `SheetContent` no longer
  double-counts section padding (32/48px effective gaps → padding-owned
  16px) and its close button matches Dialog's anchor; `AlertDialogContent`
  gap aligned to Dialog's `gap-3`; table head/cell inline padding consumes
  `--density-pad`; `FieldSet` and nested `FieldGroup` consume
  `--density-form-gap` instead of fixed 16px.
- Screens: dashboards dropped their `PageBody gap-3` overrides (primitive
  `gap-4` is the single owner); settings rail rows use the sidebar's
  `px-3 py-2` recipe; rail flyouts unified to `p-1` + `py-1` headers;
  legend rows `gap-2`; project settings rhythm `gap-3` (was 20px stack +
  16px pt = 36px below dividers); editor advanced/batch grids consume
  `--density-form-gap`; credential toolbar controls share one height
  (search and buttons at `--density-control`, items-end raggedness gone);
  bulk bar uses the page inset; breadcrumb segments use
  `rounded-control-inset`.
- Evidence: `tsc -b` clean, oxlint 0 errors, vitest 77 files / 611 tests
  passed, `vite build` ok, design + anti-slop + docs gates ok. Release
  binary rebuilt and launched; preview screenshots (light + dark,
  collapsed-rail narrow width) show aligned rows with no clipping.
  Native-window pixel capture remains blocked by the known surface
  conflict (INT-010 probe still owed). Recorded but not executed:
  per-template credential icons (AS-025 — generic key icon everywhere),
  table body `text-xs` vs primitive `text-sm` decision, migrating the
  remaining hand-rolled dialog stacks (RunConfigurationDialog,
  RunEnvironmentSheet, SecurityDialogs) onto `Field`.

Update 2026-12-12 (Credential/Project mode parity):

- Sidebar sections now share one recipe in both modes. `SidebarGroupLabel`
  (`components/ui/sidebar.tsx`) is the sentence-case 12px medium muted
  label with in-flow trailing actions — the previous uppercase/tracking
  treatment (the oversized "PROJECTS" look) is gone, and the dead
  `SidebarGroupAction` absolute-positioned button was deleted. Folders,
  Tags, Workspace, Projects, and Management all render through it.
- New shared tree-row primitives: `SidebarTreeRow` (36px at every depth,
  16px indent step, row-owns-fill states, associated ring),
  `SidebarTreeDisclosure` (`size-5`, `size-3` chevron, leaf placeholder),
  `SidebarTreeCount` (right-aligned `pr-1`). Folder rows and project/
  environment rows sit on them; environment rows are 36px `text-sm` like
  folder children (were 28px `text-xs` with a rail line). Counts are
  right-aligned at the shared inset — the project count's mid-row float
  (compensating `pr-8`) is gone. Roving keyboard focus still lives on the
  label button; the associated ring moved to the row.
- New `SearchInput` (`components/ui/search-input.tsx`, on `InputGroup`):
  sidebar project search, credentials toolbar, and variable-table search
  share it (icon `size-4`, control typography, inline-end clear,
  Escape-to-clear). Variable-table search no longer overrides to
  `text-xs`.
- App-wide: the credentials list gained the missing page `h1`
  (`CredentialToolbar` now composes `PageHeader`); Project/Environment
  dialogs gained `framed` + `DialogScroll` chrome parity with the two
  large editors; all four editors compose `FieldGroup`/`Field` so form
  rhythm follows `--density-form-gap`; table row-selected uses
  `bg-selected`; variable flags use `Badge variant="outline"`; overview
  environment rows are flat `border-t` rows under a `Section` title;
  environment-tab create is primary like its empty-state twin. Secure
  Notes list headings dropped the uppercase recipe. Accepted parity
  losses recorded by the audit: tree rows have no pressed step or 2x2
  active dot-mark (Folders rows never had them either).
- Evidence: `tsc -b` clean, oxlint 0 errors, vitest 77 files / 611 tests
  passed, `vite build` ok, design + anti-slop + docs gates ok. Browser
  preview screenshots (light + dark, both modes, expanded project) show
  identical heading/row/search geometry; native WebView2 pixel capture
  remains blocked by the known cross-application surface conflict
  (INT-010 probe still owed) — the release binary rebuilds and launches.

Update 2026-12-07 (Dot Matrix appearance system):

- New `src/features/appearance/`: versioned appearance config
  (`config.ts`), context + provider, locally bundled fonts (`fonts.css`),
  and the Settings → Appearance screen. Appearance persists to
  vault-independent `localStorage` only and applies through `data-*`
  attributes on `<html>`.
- New `src/components/matrix/`: dot-matrix visualization primitives
  (`MatrixNumber`, `SegmentedProgress`, `PixelHistogram`, `HealthMatrix`,
  `DotGridLoader`, `OutcomeStrip`). Geometry is declared as `@utility`
  classes in `index.css`; these are the sanctioned dot-matrix/pixel
  visualizations — do not hand-roll new dot rendering per screen.
- Fonts are no longer Geist-only: Doto, Pixelify Sans, Inter, IBM Plex
  Sans, JetBrains Mono, Geist Mono, IBM Plex Mono are bundled locally via
  Fontsource (SIL OFL each); selection is centralized in the appearance
  config, never per-screen font classes.
- Settings is now a shell (`features/storage/screens/SettingsScreen.tsx`)
  with Vault storage and Appearance tabs; the former `StorageScreen`
  content lives in `StoragePanels.tsx` behind a kept re-export.

Update 2026-12-12 (long-form Settings page):

- Settings is now one long scrollable page instead of horizontal tabs.
  The shell (`SettingsScreen.tsx`) owns a single scroll region with six
  stacked sections in fixed order (Storage & Database, Profiles, Vault
  Management, Appearance, Updates, About), each a `Section` with title,
  helper description, and `divided` separators between them. A sticky
  right rail (`@min-[62rem]`) mirrors the section list and highlights the
  section under the reading line; narrower widths get a compact jump
  `Select` in the header instead. All sections mount together — navigation
  is scroll only, never tab switching or unmounting.
- Deep links (`features/settings-navigation.ts`) carry a
  `SettingsSectionId` (database keeps its historic id) and scroll the
  target section into view via the shell's `settingsSectionRequest`; the
  titlebar menu and version surfaces keep working unchanged.
- Per-section polish: the storage summary card stays the one status
  surface above a flat definition list with technical details behind a
  collapsible; profiles gain a filter (shown only above three profiles)
  and the current profile row is emphasized; the active vault row is
  emphasized; Updates leads with a definition list (installed version,
  channel, last checked, availability) above the preference rows; About
  replaces its bordered info box with the same definition list. The
  design gate pins the structure (no `Tabs` in the settings shell, section
  ids match the shell anchors) so the tabbed layout cannot silently return.
- The shell titlebar owns the quick light/dark toggle. It uses
  `useColorTheme()` and the shared ghost icon `Button`; onboarding no longer
  carries a separate phase-local theme control.
- Theme tokens are Carbon/Paper hex values with accent variants and
  independent security-status tokens (`--status-*`); accent changes never
  recolor security statuses.

Update 2026-12-12 (interaction-state centralization):

- New tokens in `index.css`: `--pressed`, `--highlight`, `--selected`
  (+foreground), `--input-surface`/`--input-surface-hover`,
  `--primary-hover`/`--primary-pressed`, `--destructive-hover`/
  `--destructive-pressed`, `--shell-caption-width`. Every primitive in
  `components/ui/` (button, input, textarea, select, checkbox, radio,
  switch, toggle, tabs, sidebar, accordion, collapsible, breadcrumb,
  slider, resizable, attachment, badge, calendar, dropdown/context/
  menubar, popover, hover-card, combobox, command, tooltip) consumes
  them; raw `shadow-sm/md/lg`, `bg-accent` open fills, `bg-destructive/`
  state fills, and `dark:bg-input/*` forks are retired from those files.
  See `docs/design/design-system.md` "Interaction states".
- Screen-level rows now use the one selected recipe
  (`bg-selected text-selected-foreground`) and the row-owns-fill pattern
  (`has-focus-visible:` ring on the row, inner ghost buttons transparent);
  missing focus-visible rings were added to FolderPicker options, Settings
  nav, UsageScreen chip/sort controls, and inline credential/copy links.
  No `bg-accent` selected fills remain under `src/features/`.
- Titlebar captions: shared `WindowCaptionButton` (full-height, flush to
  the window edges, inset focus ring, pressed states, two-rectangle
  restore glyph). Regression tests in `app-titlebar.test.tsx`.
- Evidence: `tsc -b` clean, oxlint 0 errors (621 pre-existing warnings),
  full vitest suite green in `desktop/frontend` (595+ tests; the
  contrast suite must run from the frontend root), `vite build` ok,
  `check-design-consistency.py` ok, `check-ui-anti-slop.py` ok.
  Native WebView2 geometry (caption fill reaching the window edges)
  is NOT yet probed — development-machine screen capture was blocked by
  a cross-application surface conflict (INT-010 probe still owed).

Update 2026-12-12 (red-outline removal):

- Root cause was token coupling, not screens: the `signal-red` accent
  redefined `--ring`/`--sidebar-ring` to destructive-identical reds
  (`#C81E1E`/`#E5484D`), so every `focus-visible:ring-ring/50` and sidebar
  ring painted red on normal controls for any profile with that accent
  persisted. Fixed in `index.css`: signal-red blocks no longer override
  the ring tokens (primary fills stay red; focus is neutral gray under
  every accent), and `--default-ring-color: var(--ring)` guards colorless
  ring utilities from falling back to `currentColor`.
- Primitives: `aria-invalid` red removed from Button/Badge bases
  (non-validatable; destructive variant and input-bearing primitives keep
  legitimate error red); bare `focus:` fills removed from dropdown/
  context/menubar/select/combobox items (keyboard position is
  `data-highlighted:`; mouse interaction leaves no persistent fill);
  calendar focused-day double ring removed (Button `focus-visible` covers
  keyboard navigation); `sheet.tsx` gained the missing `outline-none`;
  `field.tsx` invalid selector corrected to presence matching; FieldLabel/
  Questionnaire double-frame (border+ring) reduced to the single ring;
  native-select/questionnaire migrated to `--input-surface` tokens.
- Screens: persistent `ring-primary/60` associated-row cues →
  `ring-ring/60`; TagBadge/ColorPicker full-opacity `ring-ring` → `/50`;
  AppearanceScreen hover ring → hover background, focus opacities
  canonicalised; onboarding/import selected borders → `border-ring` +
  `bg-selected`. Legitimate red untouched: destructive variants/items,
  `aria-invalid` validation fields, security alerts, Denied chart series,
  user tag colors, swatch previews.
- Evidence: `tsc -b` clean, oxlint 0 errors, vitest 77 files / 611 tests
  passed, `vite build` ok, design + anti-slop gates ok. Shipped bundle
  verified: no red `--ring` value under any accent. Live preview
  (dark + signal-red forced): `--ring` resolves `#A3A3A3` neutral while
  `--primary`/`--destructive` stay `#E5484D`; mouse click leaves no ring,
  keyboard Tab engages `:focus-visible`; screenshots show red only on
  the destructive menu item and Denied data. Native-window capture on
  the development machine remains blocked by overlapping application
  surfaces (INT-010 probe still owed).

Update 2026-12-12 (protected authentication surface):

- New `src/components/matrix/protected-surface.tsx` (+ CSS module):
  the shared feathered reading surface for authentication content over the
  animated dot field. It owns one near-opaque `--card`-based backdrop with a
  gradient-mask feather, 28px internal padding, and no border, shadow, or
  rounding. `UnlockScreen` and `OnboardingScreen` (all setup, recovery, and
  vault steps) consume it; screens keep their own scroll container and place
  the surface above the `z-0` matrix canvas on `z-10` content. Do not
  re-create the fill/feather per screen or turn it into a bordered card.

Update 2026-12-12 (shared empty state):

- New `src/components/ui/empty-state.tsx` (+ CSS module): the morphing
  empty/unavailable surface, adapted from the uiarc EmptyState registry
  component to Trvaru tokens and `lib/motion-tokens`. It renders a labelled
  section with a decorative icon chip, an h3 title, a balanced description,
  and an optional action; copy and icon swap in place and the height frame
  follows content. `features/dashboard/shared/EmptyAnalytics.tsx` is the
  dashboard adapter, so every dashboard chart, list, and inventory empty
  state shares one presentation. Keep it mounted and change props to morph
  states; do not fork a per-screen empty box.

## Desktop inventory

- One library: shadcn/ui (base-nova) in `src/components/ui/`, 63 generated
  components. No second UI library, no CSS framework beyond Tailwind v4.
- Icons: `lucide-react` only. Fonts: three layers (display/interface/
  technical) bundled locally via Fontsource; see the 2026-12-07 update.
- Feature components (69) live under `features/*/components` and screens
  under `features/*/screens`; shared primitives stay in `components/ui`.

## Import audit (used by app code)

Frequently used: button (45 files), input (29), alert (29), label (28),
badge (27), dialog (17), alert-dialog (13), skeleton (10), checkbox (10),
textarea (7), scroll-area (6), collapsible (6), select (15), field (5),
empty (5), card (5), tooltip (4), context-menu (4), popover (3),
table (2), sheet (2), separator (2), dropdown-menu (2),
tabs (1), switch (1), radio-group (1), progress (1), input-group (1),
command (1), spinner (1), pagination (1).

Installed but not imported by app code: accordion, aspect-ratio, attachment,
avatar, breadcrumb, bubble, button-group, calendar, carousel, chart,
code-block, combobox, direction, drawer, hover-card, input-otp, item, kbd,
marker, menubar, message, message-scroller, native-select, navigation-menu,
pagination, questionnaire, resizable, sidebar, slider, toast, toggle,
toggle-group, trace.

Update 2026-12-07 (select consolidation): every application dropdown now
uses the styled `select` primitive. The folder pickers, folder create/move
and removal dialogs, tag merge target, note format, custom-field type,
boolean replacement, and the data-table rows-per-page control migrated off
`native-select` and the one raw `<select>`. Empty-string engine values
(vault root, unset merge target) cannot be item values in the Base UI
select — a value serializing to `""` is treated as "no selection" — so the
vault root uses the stable `FOLDER_ROOT_VALUE` sentinel exported from
`FolderPicker`, mapped back to `""` at the presentation boundary, and the
merge target uses placeholder semantics with no empty item. Because
`<SelectValue>` prints the raw value unless the root receives `items`,
every migrated trigger renders its label explicitly, following the
`DashboardFilterSelect` pattern. `native-select` remains installed library
surface under decision 2; do not import it for new work.

## Decisions

1. **No new UI library.** Sonner is not installed; the existing `toast`
   primitive is the sanctioned transient feedback if toasts are needed.
   Do not add a data-table package; `Table` + cursor pagination is enough.
2. **Unused library files are not dead app code.** They are generated
   library surface. Do not import one without a concrete screen need; do not
   delete them merely to reduce count.
3. **One primitive per job.** See `docs/design/component-usage.md`. New
   feature wrappers must express product behavior, not restyle a primitive.
4. **Dialogs:** `AlertDialog` only for destructive confirmation, `Dialog` for
   focused forms/decisions, `Sheet` for entity details and long context.
5. **Tables:** one table pattern (toolbar + Table + row context menu +
   explicit empty/error). Usage and credentials must not diverge in density.
6. **TUI:** no component library; the shared vocabulary is `Theme`,
   layout/status/hint helpers, and dialog shells in `presentation/tui`.
   Screens must not hardcode `Color::` or border styles.

## Known gaps to close in the polish pass

- `spinner` and `pagination` are now adopted for genuine loading and paging
  states; do not hand-roll those states again.
- `toast` is unused; either adopt it for transient success or keep inline
  alerts consistently. Do not mix both for the same event.
- `hover-card`/`kbd` are unused; use `kbd` for shortcut hints if shortcuts
  are rendered, `hover-card` only for rich help.
- The TUI theme now exposes semantic styles and ASCII glyphs centrally;
  screens must not add literal colors or emoji markers.
- `TagPicker` still composes its own chip input around `Input`; it carries
  the full combobox ARIA relationship but its suggestion list is not portaled,
  so a picker opened near the bottom edge of a scrollable dialog can clip.
  Revisit with `Combobox` when its multi-select chip contract fits.

## Second pass (2026-12-05)

- **App shell:** the six top-bar destinations moved into the installed
  `Sidebar` (`collapsible="icon"`, `SidebarRail`, tooltips when collapsed,
  mobile `Sheet`, `Ctrl/Cmd+B`). One sidebar, one content area; the vault id
  is shown in the footer and header, and `Lock` lives once in the footer.
- **Mode switcher:** unchanged; it remains the only Credentials/Projects
  control.
- **Variable editor:** the Direct value / Credential reference switch was a
  `TabsList` with no `TabsContent` (dangling `aria-controls`). It is now a
  single-select `ToggleGroup` with `aria-pressed` and a labelled group.
- **Run builder:** hand-rolled environment chips were replaced with a
  multiple `ToggleGroup`; press order is preserved and shown as an index
  because the engine receives environments in order.
- **Templates:** the New/Edit/Remove buttons only ever produced an
  "unsupported" error. They are removed; the screen states that built-in
  templates are read-only instead of shipping dead actions.
- **TUI:** `window_start`/`pane_block` consolidated into
  `presentation/tui/components`; screens import them instead of forking.
- **Motion:** added `components/view-transition.tsx`, a reduced-motion-aware
  200 ms opacity entrance for unlock/onboarding phase swaps and workspace view
  changes. Credential rows gained active-press feedback; the unlock busy state
  and startup screen now use `Spinner`; the unlock disclosure lost its
  placeholder-style dashed border and the startup tile lost its decorative
  shadow.
- **Enforcement:** `scripts/check-ui-anti-slop.py` mechanically rejects
  emoji, raw palette utilities, `transition-all`/`backdrop-blur`/gradients,
  arbitrary type sizes, and literal `Color::` outside the TUI theme.

## Third pass (2026-12-06)

- **Stepper:** the onboarding card list was replaced by a shared `Stepper`
  in `components/ui/stepper.tsx`, adapted from the uiarc registry component
  with Trvaru theme tokens and `motion` (the only new runtime dependency).
  Position (`aria-current`) and outcome status stay separate, so an invalid
  or in-progress step is never shown as finished. `OnboardingStepper` is a
  thin adapter; new steppers must reuse the shared component.
- **Scrollbars:** `index.css` themes native overflow scrollbars (rounded
  token-colored thumb, transparent track, no arrow buttons) for WebView2 and
  provides the Firefox `scrollbar-color` fallback; the Base UI `ScrollArea`
  thumb now uses the same muted-foreground treatment.
- **Workspace mode swap (superseded, see sixth pass):** Credentials/Projects
  switches once ran through the View Transitions API with a directional
  slide. That mechanism, the staged overlay, and the dot-matrix atmosphere
  were removed together; the switch is now an immediate commit plus one
  short panel fade (`features/workspace/mode-switch.tsx`).

## Fourth pass (2026-12-06): dashboards

Implemented in `desktop/frontend/src/features/dashboard/` over the shared Rust
analytics service (`src/modules/activity/analytics.rs`) exposed as two typed
IPC commands. `Recharts` (through the existing `components/ui/chart`) is now
imported by dashboard charts only; there is still one charting library.

Shared dashboard inventory (implemented):

- `DashboardHeader` - title, purpose, vault context, real last-updated time,
  refresh, and the filter row.
- `DashboardFilters` - `DashboardRangeFilter` (Today/24h/7d/30d/90d/Custom),
  `DashboardFilterSelect`, `RANGE_PRESETS`, `rangeRequest`, and
  `useDashboardRange`.
- `MetricSummary` - one definition list of recorded counts with unit hints,
  not a card wall.
- `ChartFrame` - one panel shell with title, description, actions, footer,
  and explicit empty handling.
- `TimeSeriesChart`, `Sparkline`, `DistributionChart`, `CategoryBreakdown`,
  `ActivityHeatmap`, `ForecastChart`, `StackedOutcomeChart`, `DonutChart` -
  analytics visualizations driven by returned records. Dashboard screens choose
  the narrowest truthful representation; duplicate encodings of the same rows
  are not rendered.
- `RecentActivity` - `CredentialActivityTable` and `ExecutionTable`.
- `EmptyAnalytics` - explicit empty state with a reason.
- `useAnalyticsResource` - the single load/reload/error resource hook.
- `chart-config.ts` - `SEMANTIC_COLORS`, `OUTCOME_COLORS`,
  `OPERATION_COLORS`, `chartConfig`, `AXIS_PROPS`, `GRID_PROPS`.
- `format.ts` - `formatCount`, `formatDay`, `formatDuration`,
  `formatTimestamp`, `percentChange` (null when there is no comparison).

Transition components (historical; superseded by the sixth pass below):

- `WorkspaceTransitionOverlay` was a decorative, `aria-hidden` staged wipe
  (disengagement, scan, reconstruction, complete). Removed.
- `WorkspaceTransitionControl` and `useWorkspaceTransition` choreographed
  the commit behind timers. Removed: every switch now commits immediately,
  so there is no preference to choreograph and no timer to clear.

TUI (implemented in `src/presentation/tui/`):

- `dashboard.rs` - dashboard presentation state, key handling, error
  projection, and the scroll model. Aggregation stays in `UsageService`.
- `screens/dashboard.rs` - Credentials and Projects dashboard rendering:
  metrics, text sparklines/bars, distribution, rankings, findings, heatmap,
  recent tables, active executions with explicit stale labels, and forecast
  gating.
- `transition.rs` - bounded 160 ms wipe with a leading scanline, driven from the
  existing poll timeout and disabled by reduced motion or no-color.
- Both dashboards reuse `Theme`, `pane_block`, and the status/hint helpers;
  they never hardcode colors, draw a fake chart, or add a blocking overlay.

## Fifth pass (2026-12-07): premium onboarding

Implemented in `desktop/frontend/src/features/onboarding/`:

- `screens/OnboardingScreen.tsx` - two-column setup shell (stepper rail plus
  content column), scrolling root, one page heading, a 200 ms step transition,
  and the shared footer. Steps are no longer wrapped in a Card.
- `screens/onboarding-copy.ts` - the only long-form step headings and
  summaries; stepper labels stay short so one title never repeats three times.
- `components/OnboardingStepHeader.tsx` - step number as secondary metadata,
  one `text-3xl` heading, and a 14px summary.
- `components/OnboardingHeader.tsx` - compact action row (theme, help, and a
  connection indicator only when the engine is not available). Branding and
  window controls stay in `AppTitleBar`.
- `components/OnboardingFooter.tsx` - Back and the step counter on the left,
  one stable-width primary action on the right, contextual labels, and the
  preliminary-check note above them.
- `components/VaultIllustration.tsx` and `vault-illustration.module.css` -
  monochrome SVG vault geometry with one slow scan line that stops under
  reduced motion.
- `components/OnboardingStepper.tsx` - reuses the shared `Stepper`; vertical
  on desktop and descriptions limited to the active step.
- `TrvaruMark` (`src/components/trvaru-mark.tsx`) - the supplied shield-vault
  PNG painted as a mask over `currentColor`, so one asset is dark on light and
  white on dark.
- Steps (`WelcomeStep`, `StorageStep`, `SecurityStep`, `VaultStep`,
  `RecoveryStep`, `ReviewStep`, `CompletionStep`) - section headings instead
  of duplicated page titles, inline validation, and verified completion
  destinations. Completion offers Credentials or Projects, and the chosen
  mode is applied to the workspace after unlock.

Enforcement: no fabricated progress, no green/neon/Matrix styling, and no
second animation library. The scan is CSS-only and reduced-motion aware.

## Sixth pass (2026-12-07): Dot Matrix completion

- **Appearance pipeline:** `features/appearance/config.ts` performs explicit
  versioned migration (unversioned v0 records migrate forward; records from a
  newer app version keep validated fields and fall back per field).
  `index.html` applies theme, preset, accent, font, size, density, and motion
  attributes before first paint. A contrast regression test reads
  `index.css` and checks text, status, and accent pairs against WCAG AA in
  both appearances.
- **Presets:** `data-preset` now changes display emphasis, radius, and
  dot-matrix geometry through `--matrix-*` tokens; Minimal resolves display
  type to the interface face, Terminal to the technical face with square
  corners. Presets never change layout or semantics.
- **Density:** `--density-control` and `--density-form-gap` joined the
  row/nav/pad tokens; inputs, default select triggers, textareas, field
  groups, and table rows consume them. Measured in the
  running preview: nav 28/32/40px, input 28/32/36px, data row 49/57/65px.
- **Matrix primitives used with real data:** `HealthMatrix` on the
  credentials dashboard (engine health findings plus healthy credentials) and
  Security (owner-key inspection checks); `PixelHistogram` for normalized
  activity density; `SegmentedProgress` for delivered/authorized execution
  variables; `LockMatrix` for the unlock mark. `OutcomeStrip` and
  `DotGridLoader` remain the shared activity/loading primitives.
- **SecurityStatus:** one shared component maps allowed/denied/warning/error/
  locked/expired/active to icon + text + semantic token, used by the
  Appearance preview and Security.
- **Accessibility fixes:** labeled the three font selects; added roles where
  `aria-label` was previously invalid (preview region, preview navigation,
  matrix number); removed opacity from tag counts; corrected unselected tab
  contrast; removed the destructive badge tint that failed AA; made
  scrollable table containers keyboard focusable; changed chart axis ink from
  border to muted foreground; fixed a nested metric definition list.
- **Responsive/layout fixes:** dashboard metrics use 3 columns until `xl`;
  the donut panel stacks below its legend when its container is narrow
  (`@container`); workspace gutters standardized to 20px mobile / 24px
  desktop; the typography preview wraps with real line height; size and
  density button groups wrap at large type.
- **Verification:** frontend typecheck, lint (0 errors), and tests pass; axe
  audits report 0 violations on Appearance, Credentials dashboard, All
  Credentials, Secure Notes, Security, Settings, Usage, and Projects dashboard
  in Carbon, with Appearance and the Credentials dashboard rechecked at 0
  violations in Paper. Remaining incomplete contrast items are SVG/oklch cases
  axe cannot compute; axis tick ink was measured at #A3A3A3 on #090909
  (7.89:1).
- **Follow-up polish:** collapsed sidebar labels use screen-reader-only text
  instead of `display:none` (navigation keeps its accessible names), the
  folders/tags list is hidden in icon mode, select/menu/sidebar items gained
  explicit mouse-hover states, and the Usage filter row aligns controls on
  their top edge so the environment hint cannot shift them. The collapse
  control now lives in the sidebar header: the icon rail shows it in the top
  slot and yields the vault switcher until expanded, and the content header no
  longer duplicates the toggle. The sidebar footer stacks Lock vault on its
  own full-width row, and the workspace transition preference control was
  retired: Appearance → Motion and the OS reduced-motion preference are the
  single motion authority. Collapsed navigation audits at 0 axe violations.
- **Mode-switch atmosphere (removed in the sixth pass):** the full-window
  dot-matrix overlay that mounted during a Credentials/Projects switch was
  decorative only and made the most frequent navigation in the app feel
  heavy. It, its SVG component, and its linger timer were deleted along
  with the staged wipe/scanline overlay and the directional View
  Transition slide. No security action depended on any of them.
- **Command palette:** the shell exposes a real Ctrl/Cmd+K palette for actual
  navigation, project creation, and vault locking. `CommandDialog` now owns
  the required `cmdk` context internally; palette entries are not decorative.
- **Primary activity visualization:** both analytics dashboards use the shared
  `SegmentedActivityChart` for real returned buckets. It uses flexible segmented
  dot columns, exposes exact bucket values in tooltips, has an accessible
  aggregate summary, and inserts no interpolated or synthetic activity.
- **Activity calendar:** the shared heatmap now densifies sparse response cells
  only inside the authoritative returned analytics range, so zero-activity days
  are visible without inventing activity. It uses a seven-column UTC calendar of
  compact segmented cells rather than nearly invisible opacity swatches; exact
  per-day counts remain available through accessible names and tooltips.

- **Sparse-analytics handling:** trend charts require activity in at least two
  returned buckets; distributions require at least two non-zero categories;
  outcome, scope, duration, and forecast panels render only when they provide a
  real comparison or pass their service gate. Sparse periods explain the limit
  once and leave exact rows to the recent-activity tables. Operation breakdowns
  are compact category totals rather than a second chart duplicating the
  activity series.

## Seventh pass (2026-12-07): state and metadata consolidation

- **Status/outcome badges:** recorded credential outcomes, execution statuses,
  per-credential usage outcomes, and execution-timeline outcomes now use the
  shared `Badge` primitive. The execution-status mapping moved to
  `src/lib/execution-status.ts` and gained a restrained recorded-outcome
  mapping; unknown outcomes stay outline and only explicit failure vocabulary is
  destructive. No new status vocabulary is invented in presentation.
- **Metric summary:** `MetricSummary` moved from dashboard-local shared code to
  `components/layout/metric-summary.tsx`. It supports 2/3/4/6-column layouts
  and a compact technical-value treatment for timestamps, letting Usage reuse
  the same Dot Matrix metric treatment as the analytics dashboards without
  copying its stat grid.
- **Metadata lists:** credential details, project details, execution detail,
  duration/forecast summaries, and onboarding completion metadata now reuse
  `DetailList`/`DetailItem`; `DetailList` supports a four-column layout where
  four recorded values are genuinely parallel. The horizontal review rows in
  execution confirmation and onboarding review intentionally remain compact
  confirmation rows rather than technical metadata.

## Sixth pass: mode-switch animation redo

- **One mechanism, immediate commit:** every Credentials/Projects switch
  commits at once (`use-vault-mode.ts` is plain state again). The staged
  wipe/scanline overlay, the full-window dot-matrix atmosphere, and the
  directional View Transitions slide were all removed; they stacked four
  animations on the most frequent navigation in the app and hid the commit
  behind timers.
- **The fresh animation:** pointer switches play a single 150ms opacity
  fade on the incoming panel (`ModeSwitchPanel` in
  `features/workspace/mode-switch.tsx`, keyed by mode in `App.tsx`, tokens
  `--motion-fast`/`--ease-enter`). A second switch mid-fade remounts and
  replays cleanly; nothing can be dropped or stuck.
- **Keyboard gets no animation:** arrow/Home/End switches skip the fade so
  focus and content land together. Reduced/off motion removes the fade via
  the `data-motion` kill rules and the OS reduced-motion media query.
- **Empty and loading states:** credential details, secure-note detail and
  hidden content, template selection/filtered-empty, storage profile/vault
  empty states, and template preview selection use `Empty`. Template
  filtered-empty includes a real Clear search action. The Settings lazy
  fallback uses `Spinner` rather than plain loading text.
- **Operation errors:** form-level backend/mutation failures in credential,
  note, organization, project, import, compare, variable, run, and execution
  flows use destructive `Alert` consistently. Field-local validation messages
  and deliberate destructive-warning prose remain inline rather than becoming
  nested alert boxes.
- **Single-choice controls:** Appearance font size, density, and motion use
  the installed single-select `ToggleGroup`. Theme/accent swatches remain
  semantic custom buttons because their visual preview is the control itself;
  they already expose pressed state, hover, and focus.
- **Preview fixture correction:** the development-only IPC mock now returns
  the complete execution-detail shape (`runnerProcessId` and typed timeline
  events), so the detail sheet can be exercised honestly in `preview.html`.
  This is mock evidence only, not production Tauri evidence.

## Input selection consolidation (2026-12-10)

- **Entity identity pickers:** `ColorPicker`, `IconPicker`, `IconColorPicker`,
  and `EntityAppearancePreview` are the single system-wide implementations
  for project/folder/tag appearance. `EntityAppearanceEditor` remains only a
  compatibility wrapper over `IconColorPicker`; feature code must not create
  private palettes, icon catalogs, or free-text icon/color fields.
- **Path input:** `components/ui/path-input.tsx` is the shared assisted path
  field used where native file/directory selection is appropriate. Manual
  entry remains available, but picker invocation is injected by the feature
  shell so the control stays presentation-only.
- **Color safety:** tag badges/chips and picker swatches sanitize stored
  legacy color strings through the shared palette helpers before using them
  in CSS custom properties. Unsafe legacy text is preserved in the vault but
  rendered through safe fallbacks.

## Pixel UI skinning pass 2 (2026-12-16)

Every remaining live `components/ui` primitive now carries its Pixel UI
skin on its existing Base UI DOM (no Radix swaps; see R1-R4 in the
migration report). `src/pixelcn/controls.css` ports the consumed
upstream control families (lever, tick, radio, entry, directory/find,
popup/option, hint, segments, scale/track/thumb, otp, panel/menu)
adapted to Trvaru tokens; `tokens.css` grew the geometry the rules
reference, and `--unit` now also lives on `:root` so skinned
primitives resolve outside the `.am` shell (showcase, unscoped
portals).

- Controls: `switch` (Lever ON/OFF), `checkbox` (Tick cutout check),
  `radio-group` (Radios central mark), `input`/`textarea`/`input-group`/
  `native-select` (Entry bottom bar / Paper left rule), `combobox`
  (Finder), `select` (Directory), `progress` (Meter track), `slider`
  (Scale thumb), `input-otp` (Passcode), `spinner` (8-dot stepped,
  static per AS-017).
- Surfaces: `dialog`/`popover`/`alert-dialog`/`command`/`dropdown-menu`/
  `context-menu`/`menubar`/`hover-card`/`toast` gained the
  `am-panel`/`am-popup`/`am-option`/`am-menu`/`am-confirm`/
  `am-palette`/`am-profile` scope classes over their existing `am`
  portaled roots; `alert` is Notice-skinned (keyed leading edge),
  `badge`/`kbd` Stamp-skinned, `table` Ledger, `code-block` Code,
  `avatar` Portrait, `calendar` Cal, `card` panel plate, `pagination`
  Pages, `chart` Analytics container, `accordion` Chapters,
  `collapsible` Disclosure, `empty` Blank, `field` Field, `label`
  Label, `separator` Divider, `resizable` Split, `scroll-area` Scroll,
  `skeleton` static plate, `toggle`/`toggle-group`/`tabs` segment
  treatment. `stepper` keeps its module-CSS motion implementation.
- Removed 14 zero-consumer modules (no feature, test, or showcase
  importer): `aspect-ratio`, `attachment`, `breadcrumb`, `bubble`,
  `button-group`, `carousel`, `direction`, `item`, `marker`, `message`,
  `message-scroller`, `navigation-menu`, `questionnaire`, `trace`.
  Re-adding one requires a real consumer and the pixelcn skin.
- Preview fidelity: `src/dev/mock-ipc.ts` gained handlers for
  `onboarding_test_connection`, `onboarding_generate_passphrase`,
  `onboarding_pick_file`, `onboarding_cancel_initialization`,
  `onboarding_inspect_incomplete`, `profile_status`, and
  `workspace_locate_key`, which previously threw
  `PREVIEW_UNIMPLEMENTED` in `preview.html`.

## Lever (Switch) fix and caption type role (2026-12-16)

User screenshot showed the Lever rendering the ON/OFF seam (clipped
`ON` over `OFF`) on the Settings/Appearance switches. Root causes,
all fixed:

- `switch.tsx` root was `inline-flex items-center justify-center`:
  the 200%-height thumb column was centered, so the seam sat in the
  window. Upstream is `display:block` with the column starting at the
  top edge. Root is now `inline-block` block layout, and the thumb
  carries no Tailwind translate (controls.css owns the slide).
- `controls.css` keyed only Radix `data-state` spellings; Base UI
  sets `data-checked`/`data-unchecked`. Both spellings are now keyed
  for lever, tick, and radio, including `data-disabled`.
- The showcase renders primitives outside `.am`, so `.am`-scoped
  rules never matched there (same class of bug as the slider thumb).
  Lever/tick/radio rules now also match `[data-slot=...]` roots.

Verified live: showcase checked thumbTop 0 (ON), unchecked -20px
(sm) / -36px (Settings default 59x36 tile) showing OFF; clicking
toggles `aria-checked` and slides. No component swap needed: the
Lever skin now works; a stock shadcn pill switch would have lost the
Pixel UI treatment.

Typography: added the `text-caption` role (13px/20px, alias of the
control size) and adopted it for muted secondary prose (page/section
descriptions, field descriptions, detail status, onboarding/security
captions), replacing ad-hoc `text-xs/text-sm leading-5` pairs so
wrapped captions sit at 1.55 leading. Page descriptions are capped
at `max-w-xl` (~65ch measure). The app's compact 13-15px desktop
scale stays per docs/design/typography.md; the cheatsheet's 16px
body minimum was not applied (would break the dense shell and the
design gate's role tokens).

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
