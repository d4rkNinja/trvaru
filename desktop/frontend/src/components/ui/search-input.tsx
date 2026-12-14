import { Search, X } from "lucide-react"

import { Button } from "@/components/ui/button"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group"
import { cn } from "@/lib/utils"

/**
 * The one search-field recipe for every surface: regular height (h-9, 36px)
 * with `size-4` search icon in the inline-start addon, control typography
 * (13px), and an inline-end clear button while a query is active.
 * Escape clears the query, matching the sidebar list pattern. The wrapper
 * is `min-w-0 flex-1` by default so a toolbar controls the width; pass
 * `className` to cap it (for example `sm:max-w-64`). Toolbars use the
 * 32px compact height through `compact` so the field aligns with `sm`
 * buttons and selects.
 */
function SearchInput({
  value,
  onValueChange,
  onClear,
  placeholder,
  ariaLabel,
  className,
  inputClassName,
  autoFocus,
  compact = false,
}: {
  value: string
  onValueChange: (value: string) => void
  /** Called on clear (button or Escape); defaults to clearing the value. */
  onClear?: () => void
  placeholder?: string
  ariaLabel: string
  className?: string
  inputClassName?: string
  autoFocus?: boolean
  /** 32px toolbar height (matches `sm` buttons/selects); default is 36px. */
  compact?: boolean
}) {
  const clear = () => {
    onValueChange("")
    onClear?.()
  }
  return (
    <InputGroup className={cn("h-9 min-w-0 shrink-0 flex-1 bg-input-surface hover:bg-input-surface-hover", compact && "h-8 [&_input]:text-xs", className)}>
      <InputGroupAddon>
        <Search aria-hidden="true" className="size-4" />
      </InputGroupAddon>
      <InputGroupInput
        type="text"
        aria-label={ariaLabel}
        placeholder={placeholder}
        value={value}
        autoFocus={autoFocus}
        className={inputClassName}
        onChange={(event) => onValueChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape" && value) {
            event.preventDefault()
            clear()
          }
        }}
      />
      {value ? (
        <InputGroupAddon align="inline-end">
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label="Clear search"
            onClick={clear}
          >
            <X aria-hidden="true" />
          </Button>
        </InputGroupAddon>
      ) : null}
    </InputGroup>
  )
}

export { SearchInput }
