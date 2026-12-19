import { useState, type ReactNode } from "react"
import { CalendarRange } from "lucide-react"

import type { DateRange } from "react-day-picker"

import { cn } from "@/lib/utils"

import { Button } from "@/components/ui/button"
import { Calendar } from "@/components/ui/calendar"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"

import {
  customRangeIssue,
  dateInputValue,
  parseLocalDate,
  RANGE_PRESETS,
  rangeLabel,
  type RangePreset,
} from "./dashboard-range"

/** One aligned row for a dashboard's range, filters, and actions. */
export function DashboardToolbar({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    <div className={cn("flex flex-wrap items-end gap-(--spacing-group)", className)}>
      {children}
    </div>
  )
}

/** Date-range control; changing it only refetches data, never reloads the app. */
export function DashboardRangeFilter({
  preset,
  onPresetChange,
  custom,
  onCustomChange,
}: {
  preset: RangePreset
  onPresetChange: (next: RangePreset) => void
  custom: { since: string; until: string } | null
  onCustomChange: (next: { since: string; until: string } | null) => void
}) {
  const [draft, setDraft] = useState(custom ?? { since: "", until: "" })
  const [calendarOpen, setCalendarOpen] = useState(false)
  // Captured once per mount for the calendar's initial month; a fresh
  // `new Date()` during render would be an impure render value.
  const [initialMonth] = useState(() => new Date())

  // The draft follows the applied custom range when the parent replaces
  // it (render-adjust; the initializer above already covers mount).
  const [prevCustom, setPrevCustom] = useState(custom)
  if (prevCustom !== custom) {
    setPrevCustom(custom)
    setDraft(custom ?? { since: "", until: "" })
  }
  const draftIssue = customRangeIssue(draft)
  const invalid = preset === "custom" && draftIssue !== null

  return (
    <div className="flex flex-wrap items-end gap-2">
      <div className="grid gap-1">
        <span className="text-xs text-muted-foreground">Period</span>
        <Select value={preset} onValueChange={(value) => onPresetChange(value as RangePreset)}>
          <SelectTrigger size="sm" className="w-40 max-w-full min-w-0" aria-label="Dashboard period">
            <CalendarRange className="size-3.5 text-muted-foreground" aria-hidden="true" />
            <SelectValue>{RANGE_PRESETS.find((item) => item.id === preset)?.label ?? "Period"}</SelectValue>
          </SelectTrigger>
          <SelectContent>
            {RANGE_PRESETS.map((item) => (
              <SelectItem key={item.id} value={item.id}>
                {item.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
      {preset === "custom" ? (
        <div className="flex flex-wrap items-end gap-2">
          <div className="grid gap-1">
            <span className="text-xs text-muted-foreground">Dates</span>
            <Popover open={calendarOpen} onOpenChange={setCalendarOpen}>
              <PopoverTrigger
                render={
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    plain
                    className="w-56 max-w-full min-w-0 justify-start"
                    aria-label="Choose custom date range"
                  />
                }
              >
                <CalendarRange className="size-3.5 text-muted-foreground" aria-hidden="true" />
                <span className="truncate">{rangeLabel(draft)}</span>
              </PopoverTrigger>
              <PopoverContent align="start" padding="sm" className="w-auto max-w-[calc(100vw-2rem)]">
                <Calendar
                  mode="range"
                  // Two months only where the viewport can hold them; at the
                  // smallest supported windows one month avoids the popover
                  // colliding across the workspace. Matching the window is
                  // deliberate here: popovers position against the viewport.
                  numberOfMonths={typeof window !== "undefined" && window.innerWidth >= 760 ? 2 : 1}
                  selected={{
                    from: parseLocalDate(draft.since),
                    to: parseLocalDate(draft.until),
                  }}
                  defaultMonth={parseLocalDate(draft.since) ?? initialMonth}
                  onSelect={(range: DateRange | undefined) => {
                    setDraft({
                      since: range?.from ? dateInputValue(range.from) : "",
                      until: range?.to ? dateInputValue(range.to) : "",
                    })
                  }}
                />
              </PopoverContent>
            </Popover>
          </div>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={invalid}
            onClick={() => {
              if (customRangeIssue(draft) !== null) return
              onCustomChange(draft)
              setCalendarOpen(false)
            }}
          >
            Apply
          </Button>
          {invalid ? (
            <p className="text-xs text-destructive" role="alert">
              {draftIssue === "oversized"
                ? "Choose a range of 90 days or less."
                : "Choose a start and end date within 90 days, start first."}
            </p>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}

/** One labelled select for dashboard filters backed by real records. */
export function DashboardFilterSelect({
  label,
  value,
  onChange,
  options,
  allLabel,
  disabled,
}: {
  label: string
  value: string
  onChange: (next: string) => void
  options: Array<{ value: string; label: string }>
  allLabel: string
  disabled?: boolean
}) {
  return (
    <div className="grid gap-1">
      <span className="text-xs text-muted-foreground">{label}</span>
      <Select value={value || "all"} onValueChange={(next) => onChange(!next || next === "all" ? "" : next)}>
        <SelectTrigger size="sm" className="w-44 max-w-full min-w-0" aria-label={label} disabled={disabled}>
          <SelectValue>
            {value ? (options.find((option) => option.value === value)?.label ?? allLabel) : allLabel}
          </SelectValue>
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="all">{allLabel}</SelectItem>
          {options.map((option) => (
            <SelectItem key={option.value} value={option.value}>
              {option.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  )
}
