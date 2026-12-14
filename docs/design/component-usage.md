# Component usage

One UI library: shadcn/ui (base-nova) generated into `src/components/ui/`.
No second component library, no parallel wrapper around a primitive that
already exists, no local reimplementation of a library component.

## Canonical component per job

| Job | Canonical | Do not use |
| --- | --- | --- |
| Primary/secondary action | `Button` (+ `button-group` for segmentation) | styled divs, links as buttons |
| Text entry | `Input`, `Textarea`, `InputGroup` | raw input with ad-hoc classes |
| Selection from short list | `Select` / `Combobox` (searchable) | custom dropdown |
| Multi-option filter | `ToggleGroup`, `Tabs` | badge rows |
| Boolean setting | `Switch`, `Checkbox` | two buttons |
| Confirmation | `AlertDialog` | Dialog with red text |
| Focused form / short decision | `Dialog` | inline expanding panel |
| Entity details | `Sheet` / `Drawer` composed from `layout/detail` (`DetailHeader`, `DetailColumns`, `DetailBlock`, `DetailMetaRow`, `DetailTechnical`) | full-page navigation for one row |
| Row actions | `ContextMenu` + `DropdownMenu` | hidden hover-only icons |
| Data table | `Table` + `Pagination` | grid of cards |
| Long list / log | `ScrollArea` + `Item` | nested scroll divs |
| Metadata pairs | `Field` / label-value rows (`DetailMetaRow` inside detail views; ids/paths copyable via shared `CopyValue`, disclosed under `DetailTechnical`) | definition lists styled as cards |
| Status | `Badge` (text + variant), `Alert` | color-only dots |
| Empty | `Empty` | blank space |
| Loading | `Spinner`, `Skeleton` (list placeholders only) | fake rows |
| Progress | `Progress` for real bounded work | indeterminate animation for known totals |
| Feedback | `toast` for transient, `Alert` for persistent | alert()/confirm() |
| Help | `Tooltip` (icon buttons), `HoverCard` (rich) | title attributes only |
| Command access | `Command` palette | duplicated menus |

## Analytics visualizations

| Question | Canonical | Do not use |
| --- | --- | --- |
| Shares of one total (execution outcomes, success rate, access sources, expiry/rotation buckets) | `DistributionBar` (segmented strip + Total + legend with exact count and share) | donut or row chart for the same question |
| Ranked comparison with different bases | `DistributionChart`, `DistributionRowsChart`, `GroupedDistributionChart` | a share bar (shares would not divide one total) |
| Activity over time | `TimeSeriesChart`, `Sparkline`, `StackedOutcomeChart` | a second breakdown duplicating the same series |

`DistributionBar` rules: shares always divide the stated `total`; lists
longer than six segments group the tail into `Other (n)`; segment widths
animate on the layout token when the records change and snap under reduced
motion; in-bar labels are enhancement-only — the legend always carries
label, count, and share at full contrast.

## Composition rules

- Button/search/select heights: regular row 36px (`SearchInput` default,
  `Button`/`SelectTrigger`/`NativeSelect` default, `icon`), compact
  toolbar row 32px (`SearchInput compact`, `size="sm"`, `icon-sm`).
  One row uses one height. Full contract (icon sizes, label scale,
  primary/secondary rules, motion budget) lives in
  `docs/design/spacing-and-sizing.md` § Controls.
- Prefer composition over new variants: `Button` + icon + tooltip instead of
  `IconButton`; `Field` + `Input` instead of `LabeledInput`.
- A feature component must express product behavior, not restyle a primitive.
- Do not fork a `components/ui` file for one screen; extend via props/classes.
- Do not install a component until a screen needs it; unused library files
  remain library code and are not imported speculatively.
- Shared patterns used by 3+ features move to `features/<area>/components`
  or a shared component, never copy-pasted.

## TUI equivalents

Ratatui has no component library; the equivalent is the centralized
`presentation/tui` vocabulary: `Theme`, `Block`/`Paragraph` layout helpers,
status/hint lines, and dialog shells. Screens must reuse those helpers rather
than constructing styles inline.
