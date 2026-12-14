import { Button as ButtonPrimitive } from "@base-ui/react/button"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "@/lib/utils"

import { Spinner } from "@/components/ui/spinner"

const buttonVariants = cva(
  // No aria-invalid red here: buttons are not validatable controls, so an
  // invalid marker must never paint a red ring on an action. Validation
  // red lives only on input-bearing primitives and the destructive variant.
  "group/button inline-flex shrink-0 cursor-pointer items-center justify-center rounded-control border border-transparent bg-clip-padding text-sm font-medium whitespace-nowrap transition-[color,background-color,border-color,box-shadow,opacity] duration-(--motion-instant) ease-(--ease-enter) outline-none select-none focus-visible:ring-2 focus-visible:ring-ring/50 motion-reduce:transition-none disabled:cursor-not-allowed disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 data-[loading=true]:pointer-events-none",
  {
    variants: {
      variant: {
        default:
          "bg-primary text-primary-foreground hover:bg-primary-hover active:bg-primary-pressed aria-expanded:bg-primary-pressed",
        outline:
          "border-border bg-input-surface hover:bg-input-surface-hover hover:text-foreground active:bg-pressed aria-expanded:bg-highlight aria-expanded:text-foreground dark:border-input",
        secondary:
          "bg-secondary text-secondary-foreground hover:bg-hover active:bg-pressed aria-expanded:bg-highlight aria-expanded:text-secondary-foreground",
        ghost:
          "hover:bg-hover hover:text-foreground active:bg-pressed aria-expanded:bg-highlight aria-expanded:text-foreground",
        destructive:
          "bg-destructive/10 text-destructive hover:bg-destructive-hover active:bg-destructive-pressed focus-visible:border-destructive/40 focus-visible:ring-destructive/20 dark:bg-destructive/20 dark:focus-visible:ring-destructive/40 aria-expanded:bg-destructive-pressed",
        link: "text-primary underline-offset-4 hover:underline",
      },
      size: {
        // Regular controls are 36px (h-9, text-control 13px); the compact
        // toolbar variant is 32px (sm, 12px). Icon-only controls match the
        // row height they sit in: icon follows default, icon-sm follows sm.
        default:
          "h-9 gap-2 px-3 text-control has-data-[icon=inline-end]:pr-2.5 has-data-[icon=inline-start]:pl-2.5 [&_svg:not([class*='size-'])]:size-4",
        xs: "h-7 gap-1 rounded-control px-2.5 text-xs in-data-[slot=button-group]:rounded-control has-data-[icon=inline-end]:pr-2 has-data-[icon=inline-start]:pl-2 [&_svg:not([class*='size-'])]:size-3.5",
        sm: "h-8 gap-1.5 rounded-control px-3 text-xs in-data-[slot=button-group]:rounded-control has-data-[icon=inline-end]:pr-2.5 has-data-[icon=inline-start]:pl-2.5 [&_svg:not([class*='size-'])]:size-3.5",
        lg: "h-10 gap-2 px-4 text-sm has-data-[icon=inline-end]:pr-3 has-data-[icon=inline-start]:pl-3 [&_svg:not([class*='size-'])]:size-4",
        // Chrome-free geometries: `bare` is a text-only action embedded in a
        // row that owns its own padding/fill; `bare-inline` keeps one step
        // of inline padding for prose-embedded actions; `row` is a
        // full-width list row (parent-free, own padding); `mini` is the
        // compact inline action (24px); `search` is the command-palette
        // trigger styled as a muted search field; `identity` is the
        // sidebar vault-identity row.
        bare: "h-auto p-0",
        "bare-inline": "h-auto px-1 py-0",
        // Text-row disclosure trigger (technical-details toggles): content
        // height, one step of inline padding, 12px label.
        "bare-text": "h-auto gap-1 px-1.5 text-xs",
        row: "h-auto gap-2 px-2 py-2",
        mini: "h-6 gap-1 px-1 text-xs [&_svg:not([class*='size-'])]:size-3.5",
        search: "h-7 gap-2 pr-2.5 pl-3 text-muted-foreground [&_svg:not([class*='size-'])]:size-3.5",
        identity: "h-auto px-2 py-1.5",
        icon: "size-9",
        "icon-xs":
          "size-7 rounded-control in-data-[slot=button-group]:rounded-control [&_svg:not([class*='size-'])]:size-3.5",
        "icon-sm":
          "size-8 rounded-control in-data-[slot=button-group]:rounded-control [&_svg:not([class*='size-'])]:size-4",
        "icon-lg": "size-10",
      },
    },
    compoundVariants: [
      // Link carries no button chrome: compound classes append after the
      // size variant, and cn() (tailwind-merge semantics) keeps the last
      // h-*/px-*/py-* in each group.
      { variant: "link", class: "h-auto px-0 py-0" },
    ],
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

/**
 * Collapsed-rail geometry for controls that also have an expanded form
 * (vault identity, mode segments, collapse trigger): in the icon rail
 * (`group-data-[collapsible=icon]`) the control becomes the shared 36px
 * centered square with the rail button recipe, so expanded and collapsed
 * forms are the same element. Owned here so every consumer (Button,
 * TabsTrigger) applies the identical recipe instead of inlining it.
 */
export const SIDEBAR_RAIL_GEOMETRY =
  "group-data-[collapsible=icon]:flex group-data-[collapsible=icon]:size-(--shell-nav-icon-size) group-data-[collapsible=icon]:shrink-0 group-data-[collapsible=icon]:items-center group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:gap-0 group-data-[collapsible=icon]:rounded-control group-data-[collapsible=icon]:p-0 group-data-[collapsible=icon]:text-sidebar-foreground group-data-[collapsible=icon]:ring-sidebar-ring group-data-[collapsible=icon]:outline-hidden group-data-[collapsible=icon]:transition-colors group-data-[collapsible=icon]:duration-(--motion-instant) group-data-[collapsible=icon]:ease-(--ease-enter) group-data-[collapsible=icon]:motion-reduce:transition-none group-data-[collapsible=icon]:hover:bg-hover group-data-[collapsible=icon]:hover:text-selected-foreground group-data-[collapsible=icon]:focus-visible:ring-2 group-data-[collapsible=icon]:focus-visible:ring-offset-0 group-data-[collapsible=icon]:focus-visible:ring-inset group-data-[collapsible=icon]:active:bg-pressed group-data-[collapsible=icon]:active:text-selected-foreground group-data-[collapsible=icon]:disabled:pointer-events-none group-data-[collapsible=icon]:disabled:opacity-50 group-data-[collapsible=icon]:aria-disabled:pointer-events-none group-data-[collapsible=icon]:aria-disabled:opacity-50 group-data-[collapsible=icon]:data-active:bg-selected group-data-[collapsible=icon]:data-active:text-selected-foreground group-data-[collapsible=icon]:[&_svg]:size-[18px] group-data-[collapsible=icon]:[&_svg]:shrink-0 group-data-[collapsible=icon]:[&_svg]:pointer-events-none"

function Button({
  className,
  variant = "default",
  size = "default",
  loading = false,
  technical = false,
  selected = false,
  current = false,
  plain = false,
  muted = false,
  rail = false,
  primary = false,
  flush = false,
  quiet = false,
  spaced = false,
  faint = false,
  ringed = false,
  round = false,
  children,
  ...props
}: ButtonPrimitive.Props &
  VariantProps<typeof buttonVariants> & {
    loading?: boolean
    /** Monospace 12px treatment for identifiers/commands rendered as actions. */
    technical?: boolean
    /** Selected fill (`bg-selected`), hover-stable. */
    selected?: boolean
    /** Current-value accent fill (`bg-accent`) for option rows. */
    current?: boolean
    /** Regular-weight label instead of the medium button weight. */
    plain?: boolean
    /** Muted-foreground label (de-emphasized text actions). */
    muted?: boolean
    /** Collapsed-sidebar rail geometry (see `SIDEBAR_RAIL_GEOMETRY`). */
    rail?: boolean
    /** Primary-colored label at base weight (inline text actions). */
    primary?: boolean
    /** Row-embedded ghost: own hit padding is the parent row's, fill and ring suppressed. */
    flush?: boolean
    /** List-row inner button: transparent hover/press, no focus ring paint. */
    quiet?: boolean
    /** Relaxed 8px icon/text gap (list rows, option rows). */
    spaced?: boolean
    /** Faint until hovered (chip remove affordances). */
    faint?: boolean
    /** Prominent selection ring with popover offset (swatch pickers). */
    ringed?: boolean
    /** Fully rounded swatch geometry. */
    round?: boolean
  }) {
  return (
    <ButtonPrimitive
      data-slot="button"
      data-loading={loading || undefined}
      aria-busy={loading || undefined}
      disabled={loading || props.disabled}
      className={cn(
        buttonVariants({ variant, size }),
        technical && "font-mono text-xs",
        selected && "bg-selected text-selected-foreground hover:bg-selected",
        current && "bg-accent text-accent-foreground",
        plain && "font-normal",
        muted && "text-muted-foreground",
        primary && "text-primary",
        flush && "gap-1.5 hover:bg-transparent focus-visible:ring-0",
        quiet && "hover:bg-transparent active:bg-transparent focus-visible:ring-0",
        spaced && "gap-2",
        faint && "opacity-70 hover:bg-transparent hover:opacity-100",
        ringed && "ring-2 ring-ring/50 ring-offset-2 ring-offset-popover",
        round && "rounded-full",
        rail && SIDEBAR_RAIL_GEOMETRY,
        className,
      )}
      {...props}
    >
      {loading ? <Spinner aria-hidden="true" /> : null}
      {children}
    </ButtonPrimitive>
  )
}

export { Button, buttonVariants }
