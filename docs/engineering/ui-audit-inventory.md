# UI audit inventory

Scope: every implemented desktop screen and TUI view in this branch.
Audit date: 2026-12-05 (follow-up passes 2026-12-09, 2026-12-14). Rules: `docs/design/`, AS-001..AS-020 in
`docs/engineering/ui-anti-slop-rules.md`.

Status vocabulary: **fixed** (changed and covered by the listed check),
**verified** (inspected, no defect found), **limited** (documented limitation).

## Desktop (`desktop/frontend/src`)

| Screen / component | Problems found | Changes | Verification |
| --- | --- | --- | --- |
| App shell (`App.tsx`) | Top button bar wrapped at narrow widths; backend failure was rendered as onboarding | shadcn `Sidebar` shell with icon collapse, tooltips, mobile sheet, vault identity, single Lock action; explicit error phase with Retry | typecheck, lint, frontend suite |
| Shell titlebar + interactive surfaces | No persistent light/dark control; several custom rows/cards/disclosures had invisible, inconsistent, or text-only hover feedback | Titlebar theme toggle through the centralized appearance hook; `bg-hover` plus reduced-motion guards on window controls, sidebar rows/chips, appearance cards/swatches, tabs, storage cards, dashboard drilldowns, and advanced disclosures | `app-titlebar.test.tsx`; typecheck, lint, frontend suite |
| Vault workspace + `ModeSwitcher` | None | Kept tablist semantics, roving focus, 60/68px segments, dirty-switch confirmation | `mode-switcher.test.tsx` |
| Credentials list | Arrow keys moved selection without moving focus; no roving tab stop | Selection moves focus and uses one tabbable row | frontend suite |
| Credentials paging | Bulk selection survived page changes invisibly | Selections are pruned to the visible page | frontend suite |
| Organization sidebar | Folder/tag management unavailable below `lg`; row actions hover-only | Sheet trigger below `lg` with filter summary; context menu is the single row-action surface | frontend suite |
| Credential details | Four badges per field; no empty fields state | Type badge plus one metadata line; explicit empty state | frontend suite |
| Credential editor / action / organize dialogs | None | Kept shared dialogs and exact-name destructive confirmation | frontend suite |
| Templates screen | New/Edit/Remove were enabled but always failed | Read-only statement; actions removed | updated screen test |
| Notes list / details | Pin icon had no accessible text | Visible icon plus `sr-only` label | frontend suite |
| Note editor | 85vh body cap stacked under header/footer | `dialog-body` moved to `DialogContent` | frontend suite |
| Attached notes | Count shown before load | Loading indicator; count only after load | frontend suite |
| Tag manager | Row overflowed at 320px; 16px color targets | Wrapping row, truncating badge, 24px swatch targets | frontend suite |
| Tag picker | Combobox missing `aria-controls`/`aria-activedescendant` | Full ARIA relationship and option ids | typecheck; clipping recorded as a limitation |
| Sensitive value | Reveal confirmation depended on copy policy (and vice versa) | Confirmation computed per action | frontend suite |
| Projects workspace | Environment chips duplicated `ToggleGroup`; stdout/stderr unsanitized | `ToggleGroup` with ordered selection; captured output sanitized | frontend suite |
| Variable editor | `Tabs` without tabpanels | `ToggleGroup` with labelled pressed state | updated screen test |
| Import environment | Cancel bypassed the busy guard and reset | All closes go through one guarded handler | frontend suite |
| Compare environments | Sheet could overflow with a large report | Sheet owns scrolling; no nested 85vh cap | frontend suite |
| Execution detail / usage | Arbitrary 11px type | `text-xs` micro-label | frontend suite |
| Usage screen | None beyond the type size | Kept real records, filters, drawer, timeline | frontend suite |
| Security screen + dialogs | Tall dialogs could exceed short windows; picker rejection unhandled | Bounded scrolling bodies; picker errors surfaced | frontend suite |
| Storage screen | False "No profiles/vaults" while loading; mismatched control heights | Loading states; 28px rename field | `StorageScreen.test.tsx` |
| Settings → Updates | Check action buried in a tall metadata page; status, attempt, and channel spread across rows; every preference boxed | Compact action-first panel: installed version, channel badge, and check button in one header row; result with Retry directly below; last successful check and three unbordered preference rows beneath | `updates.test.tsx`; browser measurement at 760x600 (370px section, button/status within 111px) |
| Onboarding shell and steps | Completion rows showed a success icon for unverified checks; stale "no desktop screens" copy; overlay had no focus ownership; raw popover trigger; misleading "Automatic" badge | Per-state icons, current copy, focus trap for the non-dismissable overlay, `Button` trigger, badge removed | onboarding flow tests |
| Unlock screen | None | Verified: masked input, advanced section, real loading/error states | frontend suite |

## TUI (`src/presentation/tui`)

| View / component | Problems found | Changes | Verification |
| --- | --- | --- | --- |
| Credential table, details fields, folder tree, note list | Selection could scroll out of a long list | Fixed-height windows keep the selection visible | TUI unit tests |
| Single-line text dialogs | Append/backspace only; no cursor | Grapheme-safe cursor, Left/Right/Home/End/Delete, horizontal window | new state tests |
| Reveal overlay | Capped at 30 lines with no scrolling; closing a note reveal landed in credential Details | Scrollable window with range hint; the opening mode is restored | new state test, TUI suite |
| Projects / Usage screens | Forked `window_start` and `pane_block` | Consolidated into `components` | TUI suite |
| Credential list focus | List border could show focus while the tree was focused | Focus follows the active pane | TUI suite |
| Palette | Hint advertised `j/k` while those keys type into the filter | Hint says `Up/Down` | TUI suite |
| Keymap hint bar | Compact tier clipped between 56-77 columns | Third minimal tier | TUI suite |
| Theme / glyphs | Dirty marker was a literal glyph outside the theme | `Glyphs::dirty` with ASCII fallback | theme tests |
| Event loop | Full redraw every 500 ms while idle | Redraw only after input or resize | TUI suite; no timing benchmark |
| Note editor | None | Verified: grapheme-safe editing, word movement, undo/redo, wrap, preview | `note_editor` tests |
| Security / help / palette overlays | None beyond short-terminal clipping | Clipping at heights below the documented 80x24 minimum recorded as a limitation | TUI suite |

## Follow-up audit pass

A second full pass re-reviewed every desktop screen and TUI view against the
quality references (Linear, Raycast, 1Password, GitHub Desktop) while keeping
the Trvaru identity. Entries below record this pass; earlier rows are kept as
history.

### Desktop

| Screen / component | Source | Problem | Correction | Verification |
| --- | --- | --- | --- | --- |
| Usage | `features/projects/screens/UsageScreen.tsx` | Sorting a table header reordered only the ten rows already on the page, and the table rendered its own pager inside a second external pager | The table receives the whole filtered set, sorts and pages it once, and the external pager was removed | `UsageScreen.test.tsx` (8 tests, including full-set sorting over 12 rows); typecheck |
| Shared data table | `components/ui/advanced-data-table.tsx` | A filter or page-size change could leave the current page past the end and render an empty page; viewport-keyed breakpoints and a second table system | **Deleted** (2026 floating-shell pass): the component had zero feature imports and duplicated the `Table`/`DataTable` primitives, which now own fill-vs-wide scrolling | frontend suite; typecheck |
| Project navigation | `features/workspace/ProjectNavigation.tsx` | Bypassed the sidebar primitives, hid all projects when collapsed, repeated count/star decoration, and used `aria-current="true"` | Rebuilt on `SidebarGroup`/`SidebarMenuButton` with tooltips and `aria-current="page"`; counts and star removed | typecheck |
| Project details | `features/projects/screens/ProjectsScreen.tsx` | Raw project, vault, and default-environment ids were the primary content | Operator-facing facts first; ids moved behind a "Technical details" disclosure, default environment shown by name | typecheck |
| Credential reference picker | `features/projects/components/CredentialReferencePicker.tsx` | Silently searched only the first 100 credentials | The truncation is disclosed with the returned and total counts | typecheck |
| Credential list | `features/credentials/components/CredentialList.tsx` | A filtered-empty list claimed "No credentials yet" and offered creation; rows had no fixed rhythm, actions were hover-only, selected/hover/focus shared one fill | Fixed h-14 (comfortable) / h-12 (compact) rows; name + expiry state first, folder/tags second, updated stamp `hidden sm:block`; always-visible per-row menu button sharing the right-click `CredentialRowMenuItems` set (Tab/Enter/Escape, arrow-key roving tab stop follows selection); selected is `bg-selected` (hover-stable), hover `bg-hover`, focus the `has-focus-visible` ring; filtered-empty vs empty stay distinguished with Clear filters | `screens.test.tsx` (57 tests), `context-menu.test.tsx` (21 tests); preview probes (rows h56 x3, `pageOverflow` 0) |
| Credential usage | `features/credentials/components/CredentialUsageSection.tsx` | Nested card, count badge, and status badges | Flat section with a divider, no badges; states that usage metadata is unavailable when no reader is wired | `credential-usage.test.tsx` |
| Donut chart | `features/dashboard/shared/DonutChart.tsx` | Unbounded slices repeated the muted fallback color | Ranks, caps at 8 slices, groups the rest as Other, and says so | typecheck |
| Project overview table | `features/dashboard/projects/ProjectsDashboardScreen.tsx` | At narrow widths the wide table scrolled horizontally and clipped the rightmost execution details | Project, Environments, Variables, and Last execution stay visible; one keyboard-operable detail row per project (aria-expanded/aria-controls) carries Linked credentials, Executions, Findings, and Open below 62rem; the full eight-column table returns at wide sizes; long project names truncate to 176px with a title and the full name in the toggle label | `ProjectsDashboardScreen.test.tsx` (6 tests); browser measurements at 747px and 1100px |
| Environment view | `features/projects/screens/ProjectsScreen.tsx`, `components/VariableTable.tsx`, `components/EnvironmentTabs.tsx` | Tabs lived on their own bordered row under the environment title, and the toolbar and the empty state repeated + Variable and Import .env; tab pills (36px) and filter controls (32px) mismatched in height | One aligned h-8 header row: readable title, environment tab-strip selector (bare mode, per-environment menus kept), Add variable, More actions; VariableTable keeps secondary filters only; the empty state keeps only Import .env so Add variable appears exactly once | `VariableTable.test.tsx`, `EnvironmentTabs.test.tsx`, `ProjectsScreen.test.tsx` (25 tests); browser probes (h2/pills/Add/More/actions all h-32, filters h-32, narrow-panel stacking) |
| Run confirmation | `features/projects/components/ExecutionReviewDialog.tsx` | The command was one reconstructed line, so a long argument wrapped into its neighbour | Executable, Arguments (one wrapping token per argument), Working directory, and Environments as separate rows fed by the engine preflight; pinned footer; names and counts only, never values | `ExecutionReviewDialog.test.tsx` (8 tests); browser check at 600px height with 125% text |
| Security Control Center | `features/security/screens/SecurityScreen.tsx` | Authenticated verification was one metric among protection details, key paths, and KDF settings; the engine's structural "integrityVerification" could be read as vault proof | Authenticated result block first with its run time and `Verify integrity`; "Structure looks valid" separated as unauthenticated; identifiers, paths, KDF parameters, and the suite behind one Technical details disclosure with copy controls; explicit Unverified/Failed/Verified labels with icons | `security-screen.test.tsx` (10 tests); browser preview at the minimum window width |

### TUI

| View / component | Source | Problem | Correction | Verification |
| --- | --- | --- | --- | --- |
| Frame layout | `presentation/tui/screens/mod.rs` | Content, status, and hint rows indexed a stale five-row layout after the navigation row was consolidated; one index was out of bounds | Content `rows[1]`, status `rows[2]`, hint `rows[3]` | TUI suite |
| Navigation row | `presentation/tui/screens/mod.rs` | At 80 columns the vault indicator competed with destinations and Security was truncated to `S Se...` | The session indicator moved to the status row; the narrow tier uses shorter labels and tighter separators, keeping every destination whole | `minimum_terminal_navigation_keeps_every_destination` |
| Help overlay | `presentation/tui/screens/mod.rs`, `app.rs` | Taller than 80x24 with no scroll path, so the close hint could be clipped | Scrolls with `j/k`, `PageUp/PageDown`, `Home/End`; the close hint and position are pinned in a footer | `help_scrolls_at_the_minimum_terminal_and_keeps_close_visible` |
| Security return key | `presentation/tui/app.rs` | Global `S` intercepted the security view's advertised return key | Security owns `S` while it is open; a focused helper preserves every other global destination | `security_view_owns_the_s_key_as_its_return_binding` |
| Security screen | `presentation/tui/screens/security.rs` | Cryptographic identifiers and KDF bounds dominated the page | Protection status and next actions first; suite, key-file, and model details behind the `d` disclosure | `security_disclosure_hides_crypto_until_requested` |
| Help text | `presentation/tui/keymap.rs` | Help key spellings carried macro quoting (`'R'`) and were duplicated per binding | Keys are derived from the physical key code; help groups are built from the same descriptors that route input | `keymap` tests |
| Theme | `presentation/tui/theme/mod.rs` | Body and hint text forced white/dark-gray, unreadable on light terminals | Reset foreground preserved, hints use the dim modifier, and the unused rule glyph was removed | theme tests |

## Final independent review pass

Two read-only reviewers re-read the complete desktop and TUI diffs after the
first pass. Findings fixed in this pass:

- Desktop managed execution: consent is bound to the exact command inputs
  (environments, executable, argv, timeout) and cleared after every run, so an
  edited command needs fresh authorization before values are injected again.
- Desktop argv parsing keeps intentional leading/trailing spaces and drops
  only empty lines.
- Desktop variable removal: a failure renders inside the confirmation dialog
  instead of the page alert hidden behind the modal.
- Desktop `ModeSwitcher`: roving focus moves only when the switch is applied;
  a guarded switch keeps focus on the selected tab.
- Desktop sidebar brand is no longer a focusable control without an action,
  and the fields empty state sits outside the `role="list"` container.
- TUI reveal copy: a note reveal copies the note through the authorized note
  service instead of falling through to credential details and copying an
  unrelated credential field.
- TUI palette hints now match the `E`/`B` folder bindings, and the palette
  invariant test checks single-character hints against real bindings.
- TUI folder tree and secure-note list use the same fixed-height window as the
  credential list, so `g`/`G` selection stays visible.
- TUI reveal scrolling clamps to the last visible window, and the multiline
  dialog keeps its cursor visible while rendering only the visible rows.

## Automated enforcement

`python3 -B scripts/check-ui-anti-slop.py` rejects decorative emoji in UI
source, raw Tailwind palette utilities, `transition-all`, `backdrop-blur`,
gradients, arbitrary pixel type sizes, and literal `Color::` outside the TUI
theme. It supplements, and does not replace, the manual checklist.

## Token consolidation + density pass (2026-12-09)

A six-auditor investigation (CSS architecture, measured layout, token
architecture, component consistency, route layout, Unslop visual) found the
UI still carrying accumulated spacing: sidebar panel → page title measured
40px (16px shell gutter + 24px page inset), a 139px header block, triple
detail-pane geometries, dead tokens, and density wired to only some
controls. Consolidation decisions (code truth wins over stale docs):

| Area | Change | Verification |
| --- | --- | --- |
| Spacing tokens | `--spacing-page-x` 12px / `-lg` 16px flat (no lg step), `--spacing-section*`, `--spacing-panel*`; shell gutter 16px → 8px. Layout primitives are the single owner; feature `px-5`/`lg:px-6` literals removed | `scripts/check-design-consistency.py`; measured sidebar→title 24px @≥1024 (was 40), 20px @800 (was 36) |
| Typography roles | `--text-page-title`/`--text-section-title`/`--text-metric`; dashboards raised 18px → shared 24px `text-page-title`; metric figures `font-bold` → `font-medium`; `text-[0.8rem]`/`text-[0.625rem]` literals removed | design-consistency gate; screenshots |
| Motion/layer primitives | `--motion-*` (100/140/150/200/240ms), `--ease-*`, `--layer-popover/modal` in a plain `:root` block; drawer/toast/navigation-menu/message-scroller outliers tokenized; OTP caret blink reduced-motion guarded | design-consistency gate (dead-token check included) |
| Radius | Semantic tokens only (`rounded-structural/control/surface/overlay`, `rounded-[inherit]` for nesting); raw steps, bare `rounded`, and arbitrary radius literals are gate errors; `rounded-full` reserved for circular geometry | design-consistency gate |
| Density | Default Button/Toggle/Input/Select/NativeSelect/InputGroup heights consume `--density-control`; textarea `min-height` collapse bug fixed; `--density-nav`/`--density-gap` dead tokens deleted; dialog padding stays 16px (docs corrected) | screenshots at both densities via final review |
| Shell | Sidebar surface stepped one step (`--sidebar` #E3E3E0 light / #151515 dark) so the float reads on dark; container/gap track widths = panel + gaps so `--sidebar-width` means the panel (256px); workspace header folded to a compact centered `h-9` strip; collapsed vault state = shield glyph + title/aria-label, never color alone | measured audit; screenshots |
| Dialogs | `DialogContent` `size` prop (sm/default/md/lg/xl/2xl/3xl/full); all ad-hoc `sm:max-w-*` width overrides in features replaced 1:1 | design-consistency gate; final review opens representative dialogs |
| Pages | Detail panes uncapped (`max-w-3xl mx-auto` removed); Security/Storage `max-w-6xl` caps removed; Storage Refresh moved into PageHeader actions (dead band deleted); Usage/Projects/Inventory tables get `overflow-x-auto` wrappers; alert gutters unified to page tokens; LoadingScreen delegates to SplashScreen (drift removed) | measured audit (no overflow 760–1920); screenshots |
| Checkbox | Indeterminate state renders a dash; VariableTable select-all passes `indeterminate` on partial selection (`aria-checked="mixed"`, dash visible — verified at runtime) | frontend suite; final review + runtime probe |
| Gates | New `scripts/check-design-consistency.py` (gutter literals, arbitrary type, `ring-[3px]`, raw radius steps/bare `rounded`/arbitrary radius literals, pill controls, `transition-all`, off-scale durations, `font-bold` figures, dead motion/layer/radius tokens) | exits 0 |

Known remaining items (unchanged by this pass, tracked for a follow-up):
duplicate Trvaru wordmark (titlebar + sidebar), saturated tag-pill brightness
(`network 1`), dashboard symmetric card grid, Projects empty-state voids.
(The rogue `advanced-data-table` was deleted in the floating-shell pass.)

## Floating-shell + Unslop pass (2026-12-09)

Baseline screenshots were captured from the dev-only web preview
(`preview.html` + `src/dev/mock-ipc.ts`, safe synthetic data) at 1920, 1440,
1280, 1024, 800, and the 760px window minimum, in both modes, expanded and
collapsed. The Tauri window itself was not launched; see limitations.

| Area | Problem found | Change | Verification |
| --- | --- | --- | --- |
| Shell (`App.tsx`, `sidebar.tsx`) | Floating-card sidebar on a separate gray panel; collapse preference in `document.cookie` (unreadable in the Tauri origin, so never actually persisted) | Integrated flush sidebar on the continuous outer background with one floating workspace surface (12px gap/insets, surface-token radius, `--shadow-workspace`); preference in vault-independent localStorage (`trvaru.sidebar.v1`, drag width `trvaru.sidebar-width.v1`), read before first paint | Preview screenshots expanded/collapsed; frontend suite |
| Shell header | No product identity row; vault plane occupied the top slot and vanished in the icon rail | Trvaru mark + wordmark + collapse control row; vault selector and mode tabs below as full controls that render centered icon-only when collapsed | Screenshots expanded/collapsed (vault dot marks unlocked state) |
| Navigation rows | `data-active:font-medium` bold-shift; no signature | 34px rows at the `--shell-nav-height` token in all densities, 10px icon gap, hover/active surface steps, focus ring; 2x2 Dot Matrix accent mark on the active row only | Screenshots both modes; `mode-switcher.test.tsx` |
| Workspace header | Full-bleed bordered bar duplicating page chrome | Quiet breadcrumb strip (location context, not a second `h1`) over the floating shell background | Screenshots |
| Credentials-mode nav | Buttons at 28px (`size="sm"`) vs 32px sidebar rows; labels had no tooltip path when collapsed | Shared `--shell-nav-height` rows with `title` tooltips when collapsed; folder rows unchanged | Screenshots collapsed/expanded |
| Foundation primitives | `transition-all` on toggle/switch/navigation-menu/input-otp; arbitrary switch track sizes (`18.4px`/`24px`); `animate-pulse` skeleton without reduced-motion guard | Named transitions (`colors`/`transform` only); switch track on scale (`h-5 w-9`, thumb travel preserved); skeleton keeps pulse with `motion-reduce:animate-none` | `check-ui-anti-slop.py` passes (exit 0); typecheck; lint 0 errors |
| Type/copy (Unslop) | Uppercase tracked section labels; `tracking-widest` on masked secret value; page title line-height off-scale | Sentence-case labels (`Protection matrix`, `Active` chip, appearance preview); masked value untracked; `PageHeader` title on the 24/32 scale | Grep-verified; screenshots |
| Motion CSS | `!important` motion overrides in `index.css` | Overrides removed; media/`data-motion` rules now rely on normal specificity | Anti-slop gate; suite |
| Mode tabs | Labels truncated ("Creden…") at 15.5rem sidebar width | Sidebar widened to the 256px ceiling; segmented padding/gap trimmed to the token rhythm; `whitespace-nowrap` instead of exact-fit truncation; measured fit 64/64px via computed styles | CDP probe + screenshots |

## Vault switcher Beta 3 fix + shell polish pass (2026-12-14)

Verified in the dev-only web preview (`preview.html` + `src/dev/mock-ipc.ts`)
with container-width simulation at 1086/700/480px shell widths (the window
could not be resized to true OS sizes, so these stand in for 1366x900,
980x760, and 760x600). The Tauri window itself was not launched.

| Area | Problem found | Change | Verification |
| --- | --- | --- | --- |
| Vault switcher (`VaultSelector.tsx`) | `CommandItem value` carried raw vault ids, so typing a display name matched nothing ("No vault found" with matches visible); mojibake in trigger/title tooltips; raw ids shown as labels | Case-insensitive partial match on `label + id` via `keywords`; `aria-current="page"` on the active row; real em dash / ellipsis glyphs; display names only in rows | `VaultSelector.test.tsx` (6 tests); live preview probes (partial, uppercase, clear restores, arrow+Enter, empty state) |
| Page headers (`page.tsx`, `section.tsx`) | Titled header could paint actions over the `h1` at narrow widths; gutters did not step down before controls stacked | Two-row title block (heading row, then wrapping meta/action row); `py-2` compact rhythm; `@max-[28rem]:px-2` gutter step on `PageHeader`/`PageBody`/`Toolbar` | Typecheck; probes at three widths (`maxOv` 0, gutter 16px -> 8px below the 28rem band) |
| Active nav (`sidebar.tsx`, `OrganizationSidebar.tsx`, `SettingsScreen.tsx`, `CredentialList.tsx`) | Missing or `aria-current="true"` markers; dot-matrix active mark diverged from the steering slim indicator | `aria-current="page"` everywhere; quiet tinted row plus slim `h-4 w-0.5` indicator (steering direction; `design-system.md` still documents the 2x2 mark) | Typecheck; Settings rail probe (`aria-current=page`, mark class present) |
| All Projects inventory (`ProjectsInventory.tsx`) | Bespoke `h2` header outside the shared primitives, and the table overflowed its card at narrow widths (stale probe also caught a `//` comment rendering as page text mid-fix, since corrected) | Rebuilt on `PageHeader` (title, description, New project action); plain `Table` (no `wide`: no horizontal scroll at any width) with fixed-rhythm rows (one `--density-row` + hairline border), name + description-or-counts first with truncation + title, counts right-aligned tabular numerals, Updated `hidden @min-[48rem]:table-cell`; honest empty state with Create project | `ProjectsInventory.test.tsx` (4 tests); probes (rows h61 incl. border, `pageOverflow` 0; Updated `display:none` below the container breakpoint as designed) |
| Project workspace header (`ProjectsScreen.tsx`) | Custom header block beside the shared `PageHeader` | Structured `PageHeader` title/description/actions; counts, directory, and description joined into one description line | `ProjectsScreen.test.tsx` (14 tests); probes (h1 24px, `maxOv` 0 at all widths) |
| Unsaved-changes guard footer (`alert-dialog.tsx`, `dialog.tsx`) | Footer was single-row `nowrap` at viewport `sm+`, so at a narrow window (760x600) the Save and switch action wrapped outside the footer's fixed height and painted over the editor behind the dialog | Footer wraps (`flex-wrap`, `min-w-fit` buttons) so Keep editing, Discard draft, and Save and switch wrap inside the footer instead of clipping; same contract applied to `DialogFooter` | Typecheck, lint; live preview probes (all three actions inside footer and dialog, no footer overflow); notes suite (49 tests); Escape keeps the draft, Discard navigates with the note unchanged per unit tests (`context-menu`, `security-regression`), live Save-and-switch navigated to Settings without an inert dialog — full persistence read-back is mock-limited (see limitations) |

Limitations carried forward (shell polish): `design-system.md` previously
documented the 2x2 Dot Matrix active mark and `bg-sidebar-accent`; the
shipped code and the doc now follow the steering slim indicator on
`bg-selected`. Container-width simulation stands in for true OS window
resizes (the browser window could not be resized to exact OS sizes);
`python3` check scripts could not run on this Windows host (no working
interpreter).

## Compact Updates panel at the top of Settings (2026-12-14)

| Area | Problem found | Change | Verification |
| --- | --- | --- | --- |
| Updates panel (`updates.tsx`, `SettingsScreen.tsx`) | Version, channel, status, and the check action lived only in the mid-page Updates section; the manual link read "Download the matching package"; the failure line of the request ("Up to date" after a failed check) was already guarded by the engine `checkState` but had no panel-level contract | New `UpdatesSummaryPanel` mounted first in the Settings scroll content (not a scroll-spy target): version, channel, one `checkState`-derived status line, Check for updates / Retry beside it, separate Last successful check vs Last attempt, unconfigured reason with a "Download installer" link; section slimmed to failure detail + format notice + preferences so status/action/timestamps appear exactly once; "Download the matching package" renamed to "Download installer" everywhere | `updates.test.tsx` 28/28 (6 new panel tests: order contract, checking, failure+retry, retry-to-current, available, manual-link label); full frontend suite 90 files / 749 tests pass; typecheck, oxlint, `tsc -b` + vite build clean; live preview probes (panel geometry, no overflow at wide and 480px container widths, h1 + panel + Database order in screenshots) |
| Spec (`system-management.md`) | Described only "last-check state and a manual check" | Documents the top panel contract (single `checkState`-derived status, Check/Retry beside it, separated timestamps, "Download installer" label, no duplication with the section) | Same gates as above |

## Standardized shared-control row (2026-12-14)

The Credentials toolbar had mixed row heights (36px search, 36px overflow,
default-height primary beside sm list buttons) and a picture-only overflow
glyph; Projects' env header row and Settings' compact selects were already
32px. Shared primitives diverged too: regular buttons sized from
`--density-control`, search had no compact height, icon-only had no
size-4 rule. Verified through DOM probes plus typecheck/lint/tests/build
(no OS window resize; heights confirmed from the running DOM).

| Area | Problem found | Change | Verification |
| --- | --- | --- | --- |
| Shared variants (`button.tsx`, `select.tsx`, `native-select.tsx`, `input.tsx`, `input-group.tsx`, `search-input.tsx`, `toggle.tsx`, `tabs.tsx`, `menubar.tsx`, `sidebar.tsx`, `date-time-picker.tsx`, `questionnaire.tsx`, `combobox.tsx`) | Regular sizes tracked `--density-control` (32/36/40px by preference) while `sm` was pinned at 32px, so one toolbar row could render at two heights; `SearchInput` had no 32px height; icons/baselines drifted between sizes | Regular controls are always 36px (`h-9`, `text-control` 13px, `size-4` icons, `gap-2`), compact toolbar controls always 32px (`size="sm"` on Button/Select/NativeSelect, `compact` on SearchInput, `size-3.5` icons, `text-xs`, `gap-1.5`); icon-only matches its row (`icon` 36px, `icon-sm` 32px); `InputGroup` owns no height (caller fixes it); `--density-control` fully retired with no consumer left in `components/ui`; `component-usage` + spacing docs record the contract | 35 targeted tests (CredentialToolbar/VariableTable/ProjectsScreen/EnvironmentTabs); full suite 749 pass; `tsc`, `oxlint`, vite build clean |
| Per-screen toolbars (`CredentialToolbar.tsx`, `VariableTable.tsx`, `EnvironmentTabs.tsx`) | Mixed heights per row; overflow shown as a bare icon; env-default star painted its own muted color over the inherited state color | One height per row (Credentials: compact search + `sm` sort/bulk actions + `sm` primary; Variables: `compact` search + `sm` filter; env header stays `h-8`); bare-icon overflow replaced with a labelled `sm` "Bulk actions" control; default star inherits row color, `size-3.5`, and overflow rows mark the current value with `aria-current="page"` | Same test suites as above; no per-screen height overrides left |
| Motion (`button.tsx`, `select/popover/dropdown/menu/context/hover-card/tooltip/dialog/alert-dialog/navigation-menu/command/message-scroller/switch`) | Press zoom (`active:scale-[0.97]`), open/close slide+zoom, and scale/translate travel on the message scroll pill and navigation popups | Opacity-only open/close (`fade-in-0`/`fade-out-0`, `--motion-instant` in, `--motion-exit` out); hover/press change fills only, never position or size; switch thumb keeps its small `translate` on `--motion-fast`; global `data-motion`/OS reduced-motion rules in `index.css` unchanged and still authoritative | Typecheck, lint, build; suite |

Limitations carried forward (Updates panel): the checking-state test mocks
an in-flight engine state rather than driving a live check round-trip, and
the "never Up to date after failure" guarantee rests on the backend
`check_state` precedence (failure wins over stale success) plus the panel
deriving its label only from `checkState`; no signed end-to-end update was
run (see `docs/testing/updater-verification-matrix.md`).

## Workspace & Storage polish + shared-`cn` foreground fix (2026-12-14)

The section led with a flat action list; Import/Move/Migrate had engine
IPC but no UI or service adapters, so only Open/Verify/Export/Switch were
reachable. Verified against disposable CLI workspaces (long paths, cancel,
existing destination, success) plus the dev-only web preview and unit
tests. The Tauri window itself was not launched.

| Area | Problem found | Change | Verification |
| --- | --- | --- | --- |
| Workspace header (`WorkspaceSection.tsx`) | Flat Open/Refresh/Verify list with no active-workspace lead | Header leads with the active workspace name + location (`CopyValue`), then Verify active workspace with its report | `StorageScreen.test.tsx` (18 tests); preview probes (header alignment, `pageOverflow` 0) |
| Grouped actions (`WorkspaceSection.tsx`) | Switch/Verify/Transfer/Advanced ungrouped; scope unclear | Switch + Verify near the active workspace; Import + Export under Transfer with explicit active-scope copy; Move + Migrate under Advanced | Same suites; live probes of group order and copy |
| Move/Import dialogs (`WorkspaceSection.tsx`) | No source/destination preview; failures could lose inputs | Editable source (defaults to the active path) + required vacant destination with a From/To preview; recoverable errors stay open with paths intact; cancel is a no-op; success replaces the form with a From/To, files/bytes, verified, original-kept/removed receipt | Unit tests (existing-destination stays open, removal needs both checkboxes, cancel clean); preview probes (conflict text, success receipt, `pageOverflow` 0) |
| Move scope | Move success relocked the whole shell via `onWorkspaceChanged` | Move refreshes the section only; Open/Switch/Import(open-after)/Migrate(open-after) still relock, Export never does; receipt copy says the active pointer only changes on Switch | `StorageScreen.test.tsx`; preview (section persists after success) |
| Shared `cn` (`lib/utils.ts`, 63 `components/ui` imports) | Project `text-*` font-size tokens were unknown to the default merge tables, so `text-control` filed under `text-color` and dropped the real foreground color — every primary button with the default 36px size rendered white-on-white | Project `cn` built with `createCn` registering `control/micro/page-title/section-title/panel-title/metric` under the `text` theme scale; all primitives import it from `@/lib/utils` | `utils.test.ts` (3 new regression tests); `tsc -b` + vite build clean; preview probes (primary button `has-fg=true`, dark label on light fill); conflict receipt + success receipt screenshots |
| Strict build (`tsc -b`) | `DetailItem` children misuse in the section; untyped `service.get` mock | `value=` props; `vi.mocked(service.get).mockClear()` | `tsc -b` clean; full `tsc --noEmit` clean |

Limitations carried forward (workspace): engine CLI probes used
disposable workspaces on this Windows host; no Tauri IPC round-trip was
run for Move/Import/Migrate, and no pixel-level review beyond the two
dialog screenshots.

## Remaining limitations

- Shared-control row (2026-12-14): verified through DOM probes plus gates,
  not an OS window resize; remaining `transition-[width]`/`translate`
  consumers are layout- or positioning-owned (sidebar resize, overlay
  centering arrows, switch thumb, sheet edge travel, navigation-viewport
  geometry), not feedback motion.
- The desktop was verified through typecheck, lint, tests and build, not a
  live Tauri window; no pixel-level visual review was performed.
- The TUI was verified through `TestBackend` unit tests, not an interactive
  PTY session.
- No Windows or Linux UI evidence was produced on this macOS host.
- `TagPicker` suggestions can still clip inside an overflowing dialog body.
- Overlays can clip below the documented 80x24 TUI minimum.
- On this Windows host the Python documentation, module-boundary, and
  anti-slop scripts could not run because no working Python interpreter is
  installed.
- `cargo test --locked` on this Windows host has 70 failures, all in
  `infrastructure::onboarding_integration_test`. Owner-only initialization
  locking is implemented only for Unix, so onboarding initialization fails
  closed on Windows. This is a platform limitation unrelated to presentation
  work and was not worked around.
