import { ArrowUpDown, Check, List, ListChecks, Plus, RefreshCw, Rows3 } from "lucide-react"

import { PageHeader } from "@/components/layout/page"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { SearchInput } from "@/components/ui/search-input"
import type {
  CredentialSortDirection,
  CredentialSortKey,
} from "../contracts"
import type { CredentialListDensity } from "../workspace-layout"

const SORT_OPTIONS: ReadonlyArray<{
  label: string
  sort: CredentialSortKey
  direction: CredentialSortDirection
}> = [
  { label: "Name A–Z", sort: "name", direction: "ascending" },
  { label: "Name Z–A", sort: "name", direction: "descending" },
  { label: "Template", sort: "template", direction: "ascending" },
  { label: "Recently updated", sort: "updatedAt", direction: "descending" },
  { label: "Recently created", sort: "createdAt", direction: "descending" },
]

/**
 * Compact credentials toolbar: one primary action, a wide search field, and
 * sort/overflow controls. Vault identity lives in the application sidebar
 * because it is a security boundary, not a list filter.
 */
export function CredentialToolbar({
  title,
  query,
  sort,
  direction,
  refreshing,
  selectionMode,
  density,
  onQueryChange,
  onSortChange,
  onRefresh,
  onCreate,
  onToggleSelectionMode,
  onDensityChange,
}: {
  title: string
  query: string
  sort: CredentialSortKey
  direction: CredentialSortDirection
  refreshing: boolean
  selectionMode: boolean
  density?: CredentialListDensity
  onQueryChange: (value: string) => void
  onSortChange: (sort: CredentialSortKey, direction: CredentialSortDirection) => void
  onRefresh: () => void
  onCreate: () => void
  onToggleSelectionMode: () => void
  onDensityChange?: (density: CredentialListDensity) => void
}) {
  return (
    // Same page inset at every width: the shared PageHeader owns the
    // gutter, so this toolbar never adds its own margin. Narrow widths
    // stack secondary controls under the title row; the vault identity
    // stays in the sidebar and is never repeated here.
    <PageHeader title={title} className="@max-[28rem]:px-2">
      <SearchInput
        ariaLabel="Search credentials"
        placeholder="Search credentials"
        value={query}
        onValueChange={onQueryChange}
        compact
        className="min-w-40 flex-1 basis-48"
      />
      <div className="flex flex-wrap items-center gap-2">
        <DropdownMenu>
          <DropdownMenuTrigger
            render={
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label="Sort credentials"
              />
            }
          >
            <ArrowUpDown aria-hidden="true" />
            <span className="hidden sm:inline">Sort</span>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-48">
            {SORT_OPTIONS.map((option) => {
              const active = option.sort === sort && option.direction === direction
              return (
                <DropdownMenuItem
                  key={`${option.sort}:${option.direction}`}
                  onClick={() => onSortChange(option.sort, option.direction)}
                >
                  {option.label}
                  {active ? <Check className="ml-auto" aria-hidden="true" /> : null}
                </DropdownMenuItem>
              )
            })}
          </DropdownMenuContent>
        </DropdownMenu>
        <DropdownMenu>
          <DropdownMenuTrigger
            render={
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label="More credential actions"
              />
            }
          >
            <ListChecks aria-hidden="true" />
            <span className="hidden sm:inline">Bulk actions</span>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-52">
            <DropdownMenuItem onClick={onRefresh} disabled={refreshing}>
              <RefreshCw
                className={refreshing ? "animate-spin motion-reduce:animate-none" : undefined}
                aria-hidden="true"
              />
              Refresh
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem onClick={onToggleSelectionMode}>
              <ListChecks aria-hidden="true" />
              {selectionMode ? "Exit selection" : "Select multiple"}
            </DropdownMenuItem>
            {density && onDensityChange ? (
              <>
                <DropdownMenuSeparator />
                <DropdownMenuItem onClick={() => onDensityChange("comfortable")}>
                  {density === "comfortable" ? (
                    <Check aria-hidden="true" />
                  ) : (
                    <Rows3 aria-hidden="true" />
                  )}
                  Comfortable rows
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => onDensityChange("compact")}>
                  {density === "compact" ? <Check aria-hidden="true" /> : <List aria-hidden="true" />}
                  Compact rows
                </DropdownMenuItem>
              </>
            ) : null}
          </DropdownMenuContent>
        </DropdownMenu>
        <Button type="button" size="sm" onClick={onCreate}>
          <Plus aria-hidden="true" />
          New credential
        </Button>
      </div>
    </PageHeader>
  )
}
