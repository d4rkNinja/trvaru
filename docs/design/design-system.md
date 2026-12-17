# Trvaru design system

Trvaru has two presentation surfaces over one Rust engine: the Tauri/React
desktop and the Ratatui terminal. Both must feel like the same product:
quiet, dense, precise, and security-first. Neither surface may invent data,
security claims, or navigation that the engine cannot back.

## Principles

1. **One job per surface.** Desktop optimizes for rich editing and comparison;
   TUI optimizes for speed, keyboard flow, and low-bandwidth terminals.
2. **The engine is the truth.** Counts, statuses, revisions, and security
   states come from typed engine responses. Never render a plausible number.
3. **Quiet by default.** Neutral surfaces, one accent, no decorative color.
   Color communicates state only when paired with text or an icon.
4. **Density with air.** Tables and lists are compact; surrounding space
   establishes hierarchy instead of cards and borders.
5. **Reversible first.** Destructive actions confirm with the exact name,
   explain the consequence, and default to cancel.
6. **Motion is feedback.** 120-240 ms, ease-out, and disabled under
   `prefers-reduced-motion`. No ambient animation.

## Tokens

Desktop tokens live in `desktop/frontend/src/index.css` as CSS variables
consumed through Tailwind v4 `@theme inline`. Use semantic utilities only:

| Purpose | Token | Never |
| --- | --- | --- |
| Page | `bg-background text-foreground` | raw hex or `oklch(...)` |
| Panel | `bg-card text-card-foreground` | ad-hoc gray values |
| Secondary | `bg-muted text-muted-foreground` | opacity-only contrast |
| Action | `bg-primary text-primary-foreground` | colored buttons for decoration |
| Danger | `text-destructive` / `border-destructive` | red for non-destructive emphasis |
| Focus | `ring-ring`, `focus-visible:ring-2` | border+ring stacked frames; removing focus outlines |
| Structure | `border-border` | shadows as the only separation |
| Hover | `bg-hover` | `bg-muted` on elevated surfaces where it disappears |
| Pressed | `bg-pressed` / `active:bg-pressed` | hover fill reused as the press state |
| Highlight | `bg-highlight` | `bg-accent`/`bg-muted` forks per component |
| Selected | `bg-selected text-selected-foreground` | per-screen accent/sidebar/secondary fills |
| Input rest/hover | `bg-input-surface` / `bg-input-surface-hover` | `dark:bg-input/30` forks per component |
| Primary hover/press | `bg-primary-hover` / `bg-primary-pressed` | retyped `/80` `/70` opacities |
| Destructive hover/press | `bg-destructive-hover` / `bg-destructive-pressed` | focus-only red with neutral hover |

The base palette is the shadcn preset `b5oIaLgdrE` (base-nova, zinc) in two
appearances, light and dark, selected by `data-theme` plus the `dark` class;
the preset is recorded in `desktop/frontend/components.json`
(`style: base-nova`, `baseColor: zinc`). Accent is orthogonal to meaning:
`data-accent` changes selected navigation, focus, and primary actions, while
security statuses keep their own `--status-*` tokens in both appearances.
Chart tokens are reserved for real data. `--hover` is a surface-relative
overlay rather than another solid surface: it remains visible on cards,
popovers, sidebar rows, and menu items in both appearances. Interactive
rows and controls must expose this hover affordance together with focus-visible
styling; pointer cursor alone is not sufficient.

### Interaction states (centralized, 2026-12-12)

One ramp serves every interactive element in both appearances. Hover is the
pointer-affordance step, highlight the keyboard-position/open step, pressed
the `:active` step, and selected the chosen-row step. All four are
surface-relative overlays (except selected, a solid accent step) defined in
`index.css` as `--hover`, `--highlight`, `--pressed`, `--selected` with
`--selected-foreground`. Components consume the utilities (`bg-hover`,
`bg-highlight`, `bg-pressed`, `bg-selected`); they never retype opacities
or fork `dark:` variants. Input-bearing controls read `--input-surface`
(transparent in light, 30% `--input` mix in dark) and
`--input-surface-hover` (hover overlay / 50% mix) instead of per-file dark
forks. Primary and destructive buttons use `--primary-hover/-pressed`
(80%/70% mixes, accent-following) and `--destructive-hover/-pressed`
(20%/30%, 25%/35% in dark). Transitions are tokenised
(`duration-(--motion-instant) ease-(--ease-enter)`); hover/press never
change geometry (no scale outside `Button`, no radius change, no border
appearance) so adjacent controls cannot shift or flicker.

Focus is one recipe: `outline-none focus-visible:ring-2
focus-visible:ring-ring/50` (sidebar rows keep the documented
`ring-sidebar-ring` exception). Red is reserved for destructive actions,
validation errors (`aria-invalid` on input-bearing primitives only —
never on Button/Badge bases), and security warnings; it must never
appear as a resting border, ring, or focus indicator on a normal control.
The signal-red accent therefore does not redefine `--ring`/`--sidebar-ring`
(its hues are destructive-identical): focus stays neutral gray under every
accent, and only primary fills take the accent hue. A colorless `ring-*`
utility inherits `--default-ring-color: var(--ring)`, never
`currentColor`. Menu/select/combobox items carry no bare `focus:` fills —
pointer state is `hover:`, keyboard position is `data-highlighted:` — so
mouse clicks never leave a persistent highlighted fill or ring; rings
appear under `:focus-visible` (keyboard modality) only. Flush-edge controls whose outer ring would
clip at the window boundary (window captions) use `focus-visible:ring-inset`
on a `relative` element so the ring paints above neighbouring captions.
List rows own their fill at the row element: the row carries hover/selected
and a `has-focus-visible:` ring while inner ghost buttons suppress their
own fill (`hover:bg-transparent focus-visible:ring-0`) — exactly one
element paints each state, so hover never washes out the selected fill.

### Collapsed rail (one button, one geometry)

The collapsed icon rail is a dedicated icon layout, never the expanded
tree with labels hidden. Every icon-only control in the rail — workspace
destinations, mode segments, vault identity, collapse trigger, footer
actions — renders through `SidebarRailButton`
(`components/ui/sidebar.tsx`, recipe `SIDEBAR_RAIL_BUTTON`): a fixed 36px
square (`--shell-nav-icon-size`, equal to the expanded row height) with
`rounded-control`, an 18px Lucide glyph centered by flex in both axes
(9px breathing room per side), borderless resting state, `bg-hover`
hover, `bg-pressed` active/press, `bg-selected` active fill, and an
inset keyboard focus ring. No state resizes or shifts the button.
`SidebarMenuButton` collapses to the same square (`size-(--shell-nav-icon-size)`,
`mx-auto`, label hidden, 18px glyphs), and `SidebarMenu` switches to
`gap-1` with centered items in the rail, so Projects, Management, and
footer rows land on the same centered column as the Credential rail.
Rail tooltips render at `sideOffset=12` (one shared offset in the two
sidebar tooltip paths) so they clear the rail edge and never cover the
button. Controls that exist in both layouts (vault button, mode tabs,
collapse trigger) inline the same literal rail classes behind
`group-data-[collapsible=icon]:` — the design lint requires static,
checkable class strings. The 54px rail track (`--shell-sidebar-width-icon`
3.375rem) holds the 36px buttons with 9px per side; the header content
stack stays inside it (ModeSwitcher rail track is 36px, not 40).

### Sidebar sections and tree rows (one recipe, both modes)

Credential Mode and Project Mode are one application: the Folders section
is the reference, and the Projects section, sidebar tree rows, search
fields, and section headings reuse its exact recipes rather than parallel
implementations. Section headings are sentence-case 12px medium muted
labels (`SidebarGroupLabel` in `components/ui/sidebar.tsx`) with the
create/more actions in flow at the trailing edge — never uppercase,
tracked-out, or absolutely positioned. Tree rows (folders, projects,
environments) share `SidebarTreeRow`: 36px (`--shell-nav-height`) at every
depth, 16px indent step with no rail line, row-owns-fill hover/selected/
focus, `SidebarTreeDisclosure` (`size-5` hit area, `size-3` chevron, leaf
placeholder keeps labels aligned), and `SidebarTreeCount` right-aligned at
the shared `pr-1` inset — counts never sit directly after a name. Search
fields share `SearchInput` (`components/ui/search-input.tsx`): one recipe
(density-control height, `size-4` icon, inline-end clear, Escape clears)
for sidebar and toolbar search alike. Page titles come from `PageHeader`
(one `h1` per screen, including the credentials list); editors compose
`FieldGroup`/`Field` so form rhythm follows `--density-form-gap` in every
dialog, and framed dialogs pin header/footer with a scrolling body
(`DialogScroll`) uniformly.

Window captions (minimize/maximize/restore/close) are flush native-caption
geometry from the shared `WindowCaptionButton` in `app-titlebar.tsx`: full
`--shell-titlebar-height`, `--shell-caption-width` wide, square corners, no
border, reaching the top/right/bottom window edges. Minimize and maximize
share the neutral hover with a pressed step; close alone takes solid
`bg-destructive` with white foreground (Windows convention). Restore is a
two-rectangle glyph, never the maximize square rotated (rotation of a
square outline is invisible). Evidence: `app-titlebar.test.tsx` pins the
caption classes and glyph; geometry in the native WebView2 surface still
needs a native probe per INT-010 (screen capture on the development machine
was blocked by a cross-application surface conflict, recorded honestly
rather than claimed).

One appearance configuration drives the document through `data-*` attributes;
no screen owns its own theme logic:

| Attribute | Values | Effect |
| --- | --- | --- |
| `data-theme` | `light`, `dark` | Resolved appearance (System follows the OS) |
| `data-preset` | `dot-matrix`, `minimal`, `terminal` | Display emphasis, radius, dot geometry |
| `data-accent` | `mono`, `signal-red`, `phosphor-green`, `amber`, `electric-blue` | Selection, focus, primary action |
| `data-interface-font` | `geist-sans`, `inter`, `ibm-plex-sans` | Interface family |
| `data-display-font` | `standard` | Display family (resolves to the interface face) |
| `data-technical-font` | `jetbrains-mono`, `geist-mono`, `ibm-plex-mono` | Technical family |
| `data-font-size` | `small`, `default`, `large` | Root type scale |
| `data-density` | `compact`, `comfortable`, `spacious` | Row, navigation, form, and control dimensions |
| `data-motion` | `full`, `reduced`, `off` | Feedback motion; OS reduced-motion always wins |

Dot-matrix geometry and density are tokens too (`--matrix-*`, `--density-*`),
so presets and density change shared components instead of forking them.
Spacing is a tokenized 4px system assigned by Gestalt relationship
(proximity, grouping, nesting, section separation); see
`docs/design/spacing-and-sizing.md`.
Appearance preferences persist in vault-independent local storage and never
require unlocking a vault.

TUI tokens come from `src/presentation/tui/theme`: `accent`, `text`, `dim`,
`danger`, plus `ascii` and `color` accessibility flags. Screens must use these
fields, never literal `Color::` values, so every theme and the no-color mode
stay consistent.

## Shape and elevation

- Radius derives from one preset-owned base (`--radius`) through a single
  factor scale. Components consume semantic tokens only — raw steps are a
  gate error (`scripts/check-design-consistency.py`):
  - `--radius-structural` (0px in every preset): shell frames, section
    boundaries, dividers, architectural layout.
  - `--radius-control` (buttons, inputs, dropdowns, nav items, badges,
    menu items): 2–4px by preset — dot-matrix ~3.8px, minimal ~4.3px
    (within the control band at the default font size), terminal ~2.1px.
  - `--radius-surface` / `--radius-overlay` (cards, dialogs, popovers,
    containers): 4–6px by preset — dot-matrix ~4.5/5.2px, minimal
    ~5/5.8px, terminal ~2.5/2.9px. Overlay equals surface visually;
    elevation comes from the shadow tokens, not radius.
  - `--radius-pill` (9999px) is the sole exemption, reserved for genuinely
    circular geometry: dots, avatars, switch/slider thumbs, tracks,
    color swatches. Pill-shaped buttons and chips are banned.
  - `--radius-control-inset` is the concentric child of `control`-radius
    containers (input-group addons, nested code blocks); never retype it.
  - The 2xl/3xl/4xl steps are capped at the overlay value so no step can
    exceed the surface band. Presets retune the base only (control =
    base × 0.85, surface = base, overlay = base × 1.15): dot-matrix
    base 0.28125rem, minimal base 0.3125rem, terminal base 0.15625rem.
    No preset exceeds the 6px surface cap at the default font size;
    terminal stays near-square. Parent and child corners agree (children
    use the surface/control token or `rounded-[inherit]`), and
    hover/active/selected/focused/disabled states never change radius.
- Elevation is expressed with borders and one subtle shadow on overlays,
  sized only by `--shadow-popover` / `--shadow-overlay`. No stacked
  shadows, glow, or gradient chrome.
- User-chosen tag colors render through the shared `tag-badge-surface`
  utility (6% tint fill, 28% hairline border, text blended 65% theme
  foreground + 35% tag hue in OKLab), so the tag palette never becomes a
  saturated solid pill and tag text stays above AA contrast on its tint
  in both themes.
- The mode switcher is a density-driven segmented tablist: icon + label
  segments, roughly 36px tall at the comfortable density, equal focus
  treatment, and real tablist semantics. It is the only top-level
  Credentials/Projects control.

## Application shell (integrated sidebar, floating workspace)

The unlocked workspace is one shared shell; no page defines its own outer
wrapper, gutter, or header chrome. The window is one continuous outer
background (`bg-background`) under the custom titlebar; the sidebar is
integrated flush into that background (no card, border, radius, or outer
padding) and only the main workspace floats as a single surface.
`SidebarProvider` + `Sidebar variant="flush"` own the sidebar geometry;
the workspace panel in `App.tsx` owns the float:

| Token | Value | Owner |
| --- | --- | --- |
| `--shell-gap` | 12px | Gap between the integrated sidebar and the floating workspace; also the workspace's top/bottom inset |
| `--shell-gutter` | 12px | Right-edge inset of the floating workspace |
| `--shell-workspace-radius` | `var(--radius-surface)` | Floating workspace corner radius (preset-shaped; folds into the surface token) |
| `--shadow-workspace` | subtle 8-24px blur | Floating workspace elevation (the one shell shadow) |
| `--shell-nav-height` | 36px | Navigation row height (all densities) |
| `--density-control` | 36px (comfortable), 32px compact, 40px spacious | Density-driven height for the mode switcher and appearance-preview chips only; button/input/select heights are fixed (see `spacing-and-sizing.md`) |
| `--shell-titlebar-height` | 36px | Custom window title bar height |
| `--shell-caption-width` | 44px | Window caption button width (full bar height, flush to window edges) |
| `--sidebar-width` | 16rem default, drag-resizable 13-26rem | Expanded integrated sidebar width (inline style from persisted drag state) |
| `--sidebar-width-icon` | 64px | Collapsed rail width |

- Expanded width: the sidebar track is exactly `--sidebar-width` (16rem
  default); the workspace floats 12px from it and keeps 12px from the
  right, top, and bottom window edges. Collapsed rail: 64px. The
  workspace separates by surface (`bg-card` on `bg-background`, `--sidebar`
  equals `--background` so the sidebar field is continuous) plus a
  restrained shadow and hairline ring — never a muddy gray panel.
- Internal composition, top to bottom: product identity (Trvaru mark +
  wordmark + collapse control), workspace controls (vault selector, then
  mode tabs — both flat rows, no bordered boxes; a hairline separates these
  scope controls from page navigation below, so switching vault or
  workspace never reads as another page link), scrolling navigation
  (mode-specific groups + Management), footer (Management actions, then
  Lock vault). Only the central explorer region scrolls; the footer stays
  anchored. The sidebar owns the wordmark; the titlebar carries the mark
  alone (locked/onboarding states have no sidebar), so identity never
  renders twice.
- Collapsed: labels hide (`sr-only`), tooltips carry the names, vault and
  mode controls render centered icon-only, and a shield glyph plus the
  trigger's title/aria-label ("unlocked") mark the vault button — state is
  never carried by color alone. Every destination stays reachable.
- Exactly one route is selected at a time: when a Management destination
  (Storage, Security, Appearance, Settings) is open, the workspace-mode
  navigation carries no selected state (`routeSuppressed`), and vice
  versa. Folder/tag rows keep their filter highlight only; filter state
  is not route state.
- The selected navigation row carries a slim accent indicator at the row's
  leading edge (`h-4 w-0.5`, `bg-primary`, `aria-hidden`) plus a quiet
  `bg-selected` tinted fill — never a large pill or button-shaped fill.
  The indicator is decorative; the row already announces
  `aria-current="page"`. The same recipe serves the Settings section rail.
- The collapse preference persists in vault-independent localStorage under
  `Trvaru.sidebar.v1` and the drag width under `Trvaru.sidebar-width.v1`,
  both read before first paint (no cookie — unreadable in the Tauri
  origin). Toggling keeps `Ctrl/Cmd+B`.
- Below 768px the docked sidebar hands off to the mobile sheet
  (`useIsMobile` and the `min-[48rem]` display gates move together); the
  Tauri minimum window is 760x600, so 760-767px windows run in sheet mode
  with a full-width workspace.
- The workspace header is a compact h-9 breadcrumb location label plus the
  command palette control; each page owns its single `h1` inside
  `PageHeader`. The title block is two rows (heading + description on one
  baseline, meta/action row below) so actions never paint over the h1 at
  narrow widths; page gutters step down below the 28rem container band
  before secondary controls stack, keeping the current workspace/vault
  identity visible. All page responsiveness keys off the workspace panel
  width (container queries), never the window width. Onboarding, unlock,
  and error layouts stay separate but share tokens.

## Iconography

- Desktop: Lucide only, 16px inline and 20px in prominent controls, stroke 2.
- TUI: text glyphs and ASCII (`[x]`, `>`, `!`, `?`, `-`) with an ASCII fallback;
  Nerd Font glyphs are optional decoration, never required to understand.
- Never use emoji as UI iconography. User-authored content is exempt.

## State vocabulary

Every interactive element defines: default, hover, active, focus-visible,
disabled, loading, error, and empty. Loading uses `Spinner` with a text label;
empty uses `Empty` with a next action; errors state what failed and what the
user can do. Skeletons only where content is genuinely pending.


## Analytics truthfulness

Dashboard charts answer different questions. Do not render the same record as
several decorations:

- A trend appears only when the selected measure has activity in at least two
  returned buckets. One isolated record belongs in the recent-activity table,
  not in a falsely precise chart.
- Distribution and comparison charts require at least two non-zero categories.
  A single category is stated as a fact or omitted from the chart area rather
  than stretched into a 100% bar.
- Execution outcomes, scope, duration, and forecast panels appear only when
  their comparison or service gate is meaningful. Sparse periods use an honest
  limited-data state and retain exact records in the appropriate table.
- Projection is visually and verbally separate from measurement. Thresholds
  are monitoring preferences and never authorization state.

## Motion

- 120 ms for hover/press, 180 ms for overlays, 240 ms for layout transitions.
- Animate opacity/transform only; never width/height of data tables.
- Respect `prefers-reduced-motion: reduce` by removing non-essential motion.

## Lint enforcement

The desktop workspace uses `@shadcn/lint` through Oxlint
(`desktop/frontend/.oxlintrc.json`). The rules `no-arbitrary-values`,
`no-raw-colors`, `no-inline-styles`, `no-unknown-classes`, and
`require-static-classes` are errors; `no-restyle` is a warning while the
existing component overrides are migrated. Screen and feature code must
resolve every error before a change is complete. The vendored primitives under
`src/components/ui/` are the design-system layer itself, so the structural
rules that would report their internals are disabled there.


## 2026-12-07 implementation correction: lightweight transition atmosphere

The workspace transition atmosphere is no longer WebGL/canvas. It is a bounded
SVG dot field plus one hairline scanline, mounted only during a
Credentials/Projects switch and absent under reduced/off motion. This keeps the
dot-matrix identity while satisfying the performance rule that simple matrix
surfaces prefer CSS/SVG over GPU work. The global command palette uses the
shared `CommandDialog`/`cmdk` primitives; the dialog owns the command context
so palette content cannot render outside a functioning command tree.


## Brand identity

The Trvaru mark is a geometry-first SVG system owned by `desktop/frontend/src/components/brand-geometry.ts` (13x11 pixel grid, dot field, wordmark letters) and rendered by `brand.tsx` (`BrandIcon` / `BrandWordmark` / `BrandLockup`) in `currentColor` — dark on light themes, light on dark, inherited foreground on custom themes, transparent ground, no gradients or effects. Compact surfaces use the icon-only variant; the wordmark appears only where horizontal space exists and never beside a separate icon. Raster assets (favicon, PNG/ICO/ICNS) are generated by `scripts/generate-brand-assets.mjs` — never hand-edit them. The TUI mirror lives in `src/presentation/tui/brand.rs`.

