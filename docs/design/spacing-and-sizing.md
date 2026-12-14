# Spacing and sizing

## Scale

All spacing uses the 4px base scale (Tailwind units): 4, 8, 12, 16, 24, 32,
48, 64. Nothing uses arbitrary pixel values except fixed control heights and
the mode switcher segments.

| Context | Value |
| --- | --- |
| Inline icon gap | 8px |
| Field internal padding | 8-12px |
| Form field vertical gap | `--density-form-gap` (6/10/12px by density) |
| Related control group | 8px |
| Section padding | 12px (`--spacing-panel`) |
| Screen gutter | 16px via `--spacing-page-x` / `--spacing-page-x-lg` (single owner: layout primitives) |
| Dialog padding | 16px |
| Table row height | 40px comfortable / 36px compact via `--density-row`; table cell inline padding is `--density-pad` on both axes |

Half-steps (2/6/10px) are a sanctioned **control-internal sub-scale** for
dense primitives (menu item gaps, badge internals, table metadata) — never
for layout separation, which stays on the 4px scale above. The unified
menu item recipe is `min-h-9 gap-2 px-3 py-2` with group labels at
`px-3 py-2` and menu content `min-w-36`.

Every layout boundary has exactly one spacing owner. The effective
sidebar-to-content distance is the 12px shell gap plus the 16px page inset
(28px total) — pages never add their own margins on top.

## Density tokens

Interface density changes data rhythm (row heights, form gaps, table
padding), never control geometry. Control heights are fixed so toolbars
align on shared baselines: regular controls are always 36px (`h-9`),
compact toolbar controls are always 32px (`h-8`, `size="sm"` on
Button/Select,
`compact` on SearchInput), `xs` is 28px, `lg` is 40px, and icon-only
controls match the row they sit in (`size="icon"` 36px, `size="icon-sm"`
32px). The `default` size never follows the density preference; only
the tokens below do.

| Token | Compact | Comfortable | Spacious | Consumed by |
| --- | --- | --- | --- | --- |
| `--density-pad` | 8px | 12px | 16px | Standard and advanced table cells |
| `--density-row` | 36px | 40px | 48px | Table head/`density-cell` row height |
| `--density-form-gap` | 6px | 10px | 12px | Field and field-group spacing |

`--density-control` is retired: earlier revisions drove button/input/
select heights from it, which meant the same toolbar row could render
at 32/36/40px depending on preference. Grep must find no
`density-control` consumer in `components/ui`.

Sidebar navigation rows deliberately do not follow density
(`--shell-nav-height`, 36px at every density) so collapsed/expanded
geometry never shifts when density changes.

Density is a user preference in Settings → Appearance. It must not reorder
navigation, hide content, or change which actions exist.

## Controls

- Button/input/select height: fixed 36px regular, 32px compact toolbar
  variant (`size="sm"` on Button/Select/NativeSelect, `compact` on
  SearchInput), 40px `lg`. `xs` (28px) and the chrome-free geometries
  (`bare`, `mini`, `search`, icon-only) are intentionally below the
  regular height — they mark secondary inline actions, not primary
  targets. Toolbars pick one row height and use it for every control in
  the row: either all regular (36px search + default button + default
  select) or all compact (compact search + `sm` buttons/selects).
- Icons: regular controls use `size-4` icons and `text-control` (13px)
  labels; compact controls use `size-3.5` icons and `text-xs` labels.
  Corner radius is `rounded-control` on every control; gap is 8px
  regular (`gap-2`) and 6px compact (`gap-1.5`).
- Primary action: solid `default` variant (one per row). Secondary:
  quiet `outline`. `ghost` is reserved for in-row navigation and
  dismissals, `destructive` for confirmations. Icon-only buttons are
  restricted to familiar actions (sort, search, overflow, clear,
  close) and always carry an `aria-label`; descriptive icon-only
  buttons get a visible label or a Tooltip instead of a bare icon.
- Class merging: every primitive imports `cn` from `@/lib/utils`, never
  from the `cn` package directly. The project wrapper registers the
  design-system `text-*` font-size tokens (`control`, `micro`,
  `page-title`, `section-title`, `panel-title`, `metric`) under the
  `text` theme scale, so they merge as font-size: a foreground color
  (`text-primary-foreground`, `text-muted-foreground`) always survives
  alongside `text-control`, and `text-sm`/`text-control` resolve to one
  size. Importing the package `cn` skips that registration and silently
  drops the color (white-on-white primary buttons).
- Hover never moves or resizes: state changes are color fills
  (`hover`/`pressed`/`highlight` tokens) plus the focus treatment
  below. Disabled is `opacity-50` with `cursor-not-allowed` (never a
  color-only change). Focus is the single `ring-2 ring-ring/50`
  treatment owned by the primitive — screens never add their own
  focus classes.
- Minimum pointer target: 40x40px, or 44x44 on touch layouts.
- Icon-only buttons always have `aria-label` and a tooltip.
- The mode switcher is a density-driven segmented tablist (36px at the
  comfortable default) with equal-height segments; it is a tablist, not a
  switch.

## Motion and layering

- Durations consume `--motion-instant` (100ms), `--motion-fast` (150ms),
  `--motion-exit` (140ms), `--motion-normal` (200ms), `--motion-layout`
  (240ms); easings consume `--ease-enter`, `--ease-exit`, `--ease-standard`,
  `--ease-in-out`. No component retypes a duration or curve.
- Open/close motion is opacity-only: `fade-in-0`/`fade-out-0` with the
  instant/exit durations above. No slide, no zoom, no press scale —
  hover and press change surface fills, never position or size. Motion
  longer than 200ms is reserved for sheet/drawer travel and the
  workspace switch fade.
- Overlay stacking consumes `--layer-popover` and `--layer-modal` (both 50;
  portal/DOM order decides above/below, as before). Add a layer token only
  together with its first consumer.

## Layout

- Desktop shell: integrated flush sidebar 256px expanded / 64px collapsed
  (drag-resizable 208-416px expanded), one floating workspace with a 12px
  gap to the sidebar and 12px outer insets (tokens in
  `docs/design/design-system.md` § Application shell), content fluid.
  Page-level breakpoints key off the floating workspace panel with
  Tailwind container queries (`@container` on the workspace root,
  `@min-[…]:`), never off the window width: sidebar collapse/drag changes
  available width at a fixed window size. The sidebar becomes an
  off-canvas sheet below the 768px mobile breakpoint; the Tauri window
  minimum is 760x600, so 760-767px windows run in sheet mode with a
  full-width workspace and no app-wide horizontal scroll at any size.
- Scrolling ownership: the shell and titlebar are stationary; only the
  sidebar explorer region and the workspace content scroll. Every scroll
  container declares its horizontal axis explicitly (`overflow-x-clip`
  alongside `overflow-y-auto`) so no stray horizontal scrollbar appears.
  Dense technical tables opt into internal horizontal scroll via the
  `Table wide` prop; all other tables fill their container and truncate.
- Breakpoints: container bands are declared per component in rem
  (`@min-[28rem]`, `@min-[36rem]`, `@min-[45rem]`, `@min-[52rem]`,
  `@min-[62rem]`, `@min-[75rem]`); viewport breakpoints `sm` 640, `md`
  768, `lg` 1024, `xl` 1280 remain only for surfaces outside the workspace
  container (onboarding, the mobile sheet).
- Tables scroll horizontally inside their container; the page never scrolls
  horizontally.
- Dialogs: max-width sm 420, md 520, lg 640; never full-bleed on desktop.
  Sheets slide from the right for details; dialogs for short decisions.
- Dialog bodies that can overflow use the shared `.dialog-body` utility
  (85vh cap + scroll) instead of per-file viewport magic values. Embedded
  scroll panels use a scale value such as `max-h-96`.

## TUI

- Minimum supported terminal: 80x24. Comfortable: 120x30.
- Reserve one row for the mode bar, one for status/errors, one for key hints.
- Panes are separated by a single column or row; no nested borders.
- Truncate with `...` only after width measurement; prefer wrapping.
