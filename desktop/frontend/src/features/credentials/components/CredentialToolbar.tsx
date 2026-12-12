import {
  ArrowUpDown,
  Check,
  List,
  ListChecks,
  MoreHorizontal,
  Plus,
  RefreshCw,
  Rows3,
} from "lucide-react"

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
    <PageHeader title={title}>
      <SearchInput
        ariaLabel="Search credentials"
        placeholder="Search credentials"
        value={query}
        onValueChange={onQueryChange}
        className="basis-48 sm:max-w-64"
      />
      <div className="flex items-center gap-2">
        <DropdownMenu>
          <DropdownMenuTrigger
            render={<Button type="button" variant="outline" aria-label="Sort credentials" />}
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
            render={<Button type="button" variant="outline" size="icon" aria-label="More credential actions" />}
          >
            <MoreHorizontal aria-hidden="true" />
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
        <Button type="button" onClick={onCreate}>
          <Plus aria-hidden="true" />
          New credential
        </Button>
      </div>
    </PageHeader>
  )
}
