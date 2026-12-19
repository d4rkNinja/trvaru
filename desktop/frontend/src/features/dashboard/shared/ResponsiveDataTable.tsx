import { useMemo, useState, type ReactNode } from "react"
import { ArrowDown, ArrowUp, ArrowUpDown, Columns3 } from "lucide-react"

import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import { cn } from "@/lib/utils"

export interface DataTableColumn<Row> {
  id: string
  header: string
  cell: (row: Row) => ReactNode
  sortValue?: (row: Row) => string | number
  align?: "start" | "end"
  /** Offered in the column menu; primary columns stay fixed. */
  optional?: boolean
  /** Drop the column on narrow containers instead of scrolling it. */
  hideBelow?: "md" | "lg"
  headerClassName?: string
  cellClassName?: string
}

export interface DataTableSort {
  id: string
  direction: "asc" | "desc"
}

function readHiddenColumns(key: string | undefined): ReadonlySet<string> {
  if (!key) return new Set()
  try {
    const raw = localStorage.getItem(key)
    if (!raw) return new Set()
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return new Set()
    return new Set(parsed.filter((entry): entry is string => typeof entry === "string"))
  } catch {
    return new Set()
  }
}

function writeHiddenColumns(key: string | undefined, hidden: ReadonlySet<string>) {
  if (!key) return
  try {
    localStorage.setItem(key, JSON.stringify([...hidden]))
  } catch {
    // A storage failure only loses the preference for the next session.
  }
}

/**
 * Operational data table with the controls a console needs.
 *
 * Sorting, optional-column visibility (persisted per key), pagination, and a
 * narrow-container card fallback are defined once. Search and filtering stay
 * with the caller, which owns the complete record set and its request
 * lifecycle. Empty, loading, and error states are caller-supplied so no
 * table ever renders zero rows as if they were measured.
 */
export function ResponsiveDataTable<Row>({
  rows,
  columns,
  rowKey,
  ariaLabel,
  empty,
  loading,
  error,
  toolbar,
  footer,
  pageSize = 10,
  initialSort,
  renderCard,
  persistedColumnsKey,
}: {
  rows: Row[]
  columns: Array<DataTableColumn<Row>>
  rowKey: (row: Row) => string
  ariaLabel: string
  empty: ReactNode
  loading?: ReactNode
  error?: ReactNode
  toolbar?: ReactNode
  footer?: ReactNode
  pageSize?: number
  initialSort?: DataTableSort
  /** Narrow-container row rendering; defaults to a compact label/value list. */
  renderCard?: (row: Row) => ReactNode
  /** localStorage key for the optional-column choices. */
  persistedColumnsKey?: string
}) {
  const [sort, setSort] = useState<DataTableSort | null>(initialSort ?? null)
  const [hidden, setHidden] = useState<ReadonlySet<string>>(() =>
    readHiddenColumns(persistedColumnsKey),
  )
  const [page, setPage] = useState(0)

  const optionalColumns = columns.filter((column) => column.optional)
  const visibleColumns = columns.filter(
    (column) => !column.optional || !hidden.has(column.id),
  )

  const sorted = useMemo(() => {
    if (!sort) return rows
    const column = columns.find((entry) => entry.id === sort.id)
    if (!column?.sortValue) return rows
    const direction = sort.direction === "asc" ? 1 : -1
    return rows.slice().sort((left, right) => {
      const leftValue = column.sortValue!(left)
      const rightValue = column.sortValue!(right)
      if (typeof leftValue === "number" && typeof rightValue === "number") {
        return (leftValue - rightValue) * direction
      }
      return String(leftValue).localeCompare(String(rightValue)) * direction
    })
  }, [rows, columns, sort])

  const totalPages = Math.max(1, Math.ceil(sorted.length / pageSize))
  const currentPage = Math.min(page, totalPages - 1)
  const paged = sorted.slice(currentPage * pageSize, (currentPage + 1) * pageSize)

  function toggleSort(id: string) {
    setSort((current) =>
      current?.id === id
        ? { id, direction: current.direction === "asc" ? "desc" : "asc" }
        : { id, direction: "asc" },
    )
  }

  function toggleColumn(id: string) {
    setHidden((current) => {
      const next = new Set(current)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      writeHiddenColumns(persistedColumnsKey, next)
      return next
    })
  }

  function card(row: Row) {
    if (renderCard) return renderCard(row)
    const [primary, ...rest] = visibleColumns
    return (
      <div className="grid min-w-0 gap-(--spacing-group)">
        {primary ? <div className="min-w-0 text-sm">{primary.cell(row)}</div> : null}
        <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs">
          {rest.slice(0, 6).map((column) => (
            <div key={column.id} className="contents">
              <dt className="text-muted-foreground">{column.header}</dt>
              <dd className="min-w-0 truncate text-right">{column.cell(row)}</dd>
            </div>
          ))}
        </dl>
      </div>
    )
  }

  return (
    <div className="grid min-w-0 gap-(--spacing-group)">
      {toolbar || optionalColumns.length > 0 ? (
        <div className="flex flex-wrap items-end justify-between gap-2">
          <div className="flex min-w-0 flex-1 flex-wrap items-end gap-2">{toolbar}</div>
          {optionalColumns.length > 0 ? (
            <DropdownMenu>
              <DropdownMenuTrigger
                render={
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    aria-label="Choose table columns"
                  />
                }
              >
                <Columns3 aria-hidden="true" /> Columns
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" className="w-52">
                {optionalColumns.map((column) => (
                  <DropdownMenuCheckboxItem
                    key={column.id}
                    checked={!hidden.has(column.id)}
                    onCheckedChange={() => toggleColumn(column.id)}
                  >
                    {column.header}
                  </DropdownMenuCheckboxItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          ) : null}
        </div>
      ) : null}

      {error ? (
        error
      ) : loading ? (
        loading
      ) : rows.length === 0 ? (
        empty
      ) : (
        <>
          <div className="hidden min-w-0 @min-[44rem]:block">
            <Table wide aria-label={ariaLabel}>
              <TableHeader>
                <TableRow>
                  {visibleColumns.map((column) => (
                    <TableHead
                      key={column.id}
                      aria-sort={
                        sort?.id === column.id
                          ? sort.direction === "asc"
                            ? "ascending"
                            : "descending"
                          : undefined
                      }
                      className={cn(
                        column.align === "end" && "text-right",
                        column.hideBelow === "md" && "@max-[56rem]:hidden",
                        column.hideBelow === "lg" && "@max-[68rem]:hidden",
                        column.headerClassName,
                      )}
                    >
                      {column.sortValue ? (
                        <Button
                          type="button"
                          variant="ghost"
                          size="xs"
                          className={cn("-ml-1", column.align === "end" && "flex-row-reverse")}
                          onClick={() => toggleSort(column.id)}
                        >
                          {column.header}
                          {sort?.id === column.id ? (
                            sort.direction === "asc" ? (
                              <ArrowUp aria-hidden="true" />
                            ) : (
                              <ArrowDown aria-hidden="true" />
                            )
                          ) : (
                            <ArrowUpDown className="text-muted-foreground" aria-hidden="true" />
                          )}
                        </Button>
                      ) : (
                        column.header
                      )}
                    </TableHead>
                  ))}
                </TableRow>
              </TableHeader>
              <TableBody>
                {paged.map((row) => (
                  <TableRow key={rowKey(row)}>
                    {visibleColumns.map((column) => (
                      <TableCell
                        key={column.id}
                        numeric={column.align === "end"}
                        className={cn(
                          column.align === "end" && "text-right",
                          column.hideBelow === "md" && "@max-[56rem]:hidden",
                          column.hideBelow === "lg" && "@max-[68rem]:hidden",
                          column.cellClassName,
                        )}
                      >
                        {column.cell(row)}
                      </TableCell>
                    ))}
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>

          <ul aria-label={ariaLabel + " (compact)"} className="grid gap-2 @min-[44rem]:hidden">
            {paged.map((row) => (
              <li key={rowKey(row)} className="min-w-0 rounded-surface border p-3">
                {card(row)}
              </li>
            ))}
          </ul>
        </>
      )}

      {rows.length > 0 && !error ? (
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
          <span className="tabular-nums">
            {sorted.length === 1 ? "1 record" : sorted.length + " records"}
            {totalPages > 1
              ? " · page " + (currentPage + 1) + " of " + totalPages
              : ""}
          </span>
          {totalPages > 1 ? (
            <div className="flex gap-1">
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={currentPage === 0}
                onClick={() => setPage(Math.max(0, currentPage - 1))}
              >
                Previous
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={currentPage >= totalPages - 1}
                onClick={() => setPage(Math.min(totalPages - 1, currentPage + 1))}
              >
                Next
              </Button>
            </div>
          ) : null}
        </div>
      ) : null}
      {footer ? <div className="text-xs text-muted-foreground">{footer}</div> : null}
    </div>
  )
}
