import { useRef, useState } from "react"
import {
  Braces,
  CalendarClock,
  Cloud,
  Database,
  FileKey2,
  Folder,
  KeyRound,
  MoreHorizontal,
  NotebookPen,
  Plus,
  ScanFace,
  Terminal,
  type LucideIcon,
} from "lucide-react"

import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"

import { Badge } from "@/components/ui/badge"
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyTitle,
} from "@/components/ui/empty"
import { Skeleton } from "@/components/ui/skeleton"
import { cn } from "@/lib/utils"
import { formatTimestamp } from "@/lib/format"
import type { FolderDetails, TagDetails } from "@/features/organization/contracts"
import { TagBadge } from "@/features/organization/components/TagBadge"
import type { CredentialSummary } from "../contracts"
import type { CredentialListDensity } from "../workspace-layout"
import {
  CredentialRowContextMenu,
  CredentialRowMenuItems,
  type CredentialRowMenuActions,
} from "./CredentialRowContextMenu"

/**
 * Row glyph by real template family (AS-025): database, cloud, terminal,
 * key file, note, identity, and structured/JSON credentials each show
 * their own glyph; the key glyph is reserved for genuinely unknown
 * templates. Matching is by template-id family, never by credential name.
 */
function credentialTemplateIcon(templateId: string): LucideIcon {
  const id = templateId.trim().toLowerCase()
  if (id.includes("database") || id.includes("sql")) return Database
  if (id.includes("cloud")) return Cloud
  if (id.includes("terminal") || id.includes("ssh") || id.includes("cli")) return Terminal
  if (id.includes("key") && (id.includes("file") || id.includes("pair"))) return FileKey2
  if (id.includes("note")) return NotebookPen
  if (id.includes("identity") || id.includes("login") || id.includes("account")) return ScanFace
  if (id.includes("json") || id.includes("structured") || id.includes("map")) return Braces
  return KeyRound
}

function TemplateGlyph({ templateId }: { templateId: string }) {
  // Each glyph is rendered as a direct JSX element (never a component
  // variable), so the React Compiler static-components rule stays clean
  // and the stable module-level Lucide types never remount.
  const className = "size-4 text-muted-foreground"
  switch (credentialTemplateIcon(templateId)) {
    case Database:
      return <Database className={className} aria-hidden="true" />
    case Cloud:
      return <Cloud className={className} aria-hidden="true" />
    case Terminal:
      return <Terminal className={className} aria-hidden="true" />
    case FileKey2:
      return <FileKey2 className={className} aria-hidden="true" />
    case NotebookPen:
      return <NotebookPen className={className} aria-hidden="true" />
    case ScanFace:
      return <ScanFace className={className} aria-hidden="true" />
    case Braces:
      return <Braces className={className} aria-hidden="true" />
    default:
      return <KeyRound className={className} aria-hidden="true" />
  }
}

function isExpiringSoon(iso: string | undefined): boolean {
  if (!iso) return false
  const when = Date.parse(iso)
  if (!Number.isFinite(when)) return false
  const horizon = Date.now() + 30 * 24 * 60 * 60 * 1000
  return when <= horizon
}

/**
 * Per-row action menu. A real button beside the row (never hover-only), so
 * mouse and keyboard users reach every row action without discovering it
 * by hover. Content is the shared `CredentialRowMenuItems` set, reused for
 * the right-click menu; opening it applies the same selection
 * standardization as the context menu.
 */
function CredentialRowMenuButton({
  item,
  actions,
  tabStop,
}: {
  item: CredentialSummary
  actions: CredentialRowMenuActions
  /** Roving-tabindex participation: the row owns tab order, so only the
      active row's menu button is tabbable; the rest stay reachable by
      arrow keys through the row, then Tab from the active button. */
  tabStop: boolean
}) {
  // The dropdown trigger `render` prop replaces the trigger element, so
  // stopPropagation rides on the rendered button itself (a wrapper span
  // would break `render={row}` adoption on ContextMenuTrigger). The row
  // button owns selection; the menu button never toggles it on its own —
  // onMenuOpen standardizes it instead. A real button in tab order
  // (never hover-only), so keyboard users discover every row action
  // without hover.
  return (
    <DropdownMenu
      onOpenChange={(open) => {
        if (open) actions.onMenuOpen(item)
      }}
    >
      <DropdownMenuTrigger
        render={
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            tabIndex={tabStop ? undefined : -1}
            aria-label={`Actions for ${item.name}`}
            onClick={(event) => event.stopPropagation()}
            className="shrink-0"
          />
        }
      >
        <MoreHorizontal aria-hidden="true" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-52">
        <CredentialRowMenuItems item={item} actions={actions} />
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

function isExpired(iso: string | undefined): boolean {
  if (!iso) return false
  const when = Date.parse(iso)
  return Number.isFinite(when) && when < Date.now()
}

export function CredentialListItem({
  item,
  selected,
  checked,
  selectionMode,
  density = "comfortable",
  foldersById,
  tagsById,
  tabIndex,
  rowRef,
  menuTabStop = true,
  onToggleChecked,
  onSelect,
  menuActions,
}: {
  item: CredentialSummary
  selected: boolean
  checked?: boolean
  selectionMode?: boolean
  density?: CredentialListDensity
  foldersById?: Map<string, FolderDetails>
  tagsById?: Map<string, TagDetails>
  tabIndex?: number
  rowRef?: (node: HTMLButtonElement | null) => void
  /** Whether this row's menu button participates in tab order (roving). */
  menuTabStop?: boolean
  onToggleChecked?: (checked: boolean) => void
  onSelect: () => void
  menuActions?: CredentialRowMenuActions
}) {
  const compact = density === "compact"
  const folder = item.folderId ? foldersById?.get(item.folderId) : undefined
  const folderLabel = folder ? folder.path : "Vault root"
  const managedTags = item.tagIds
    .map((id) => tagsById?.get(id))
    .filter((tag): tag is TagDetails => Boolean(tag))
  const legacyTags = item.tags.filter(
    (name) => !managedTags.some((tag) => tag.name === name),
  )
  const expired = isExpired(item.expiresAt)
  const expiringSoon = !expired && isExpiringSoon(item.expiresAt)
  const titleRef = useRef<HTMLSpanElement | null>(null)
  const [titleTooltipOpen, setTitleTooltipOpen] = useState(false)

  // Measure only when the tooltip is about to open: a truncated name needs
  // the full-title affordance, an ordinary short label does not.
  function syncTitleTooltip(next: boolean) {
    if (!next) {
      setTitleTooltipOpen(false)
      return
    }
    const node = titleRef.current
    setTitleTooltipOpen(node !== null && node.scrollWidth > node.clientWidth)
  }

  // One ruled list, not stacked cards (AS-002): rows are square-edged
  // full-width lines separated by the list's hairlines; hover is a quiet
  // surface step, selection the stepped-up selected surface spanning the
  // row. Focus keeps the canonical ring inside the row bounds.
  const rowClass = cn(
    "flex w-full items-center gap-2 overflow-hidden px-4 transition-colors has-focus-visible:ring-2 has-focus-visible:ring-ring/50 has-focus-within:ring-2 has-focus-within:ring-ring/50 motion-reduce:transition-none",
    compact ? "h-12" : "h-14",
    selected ? "bg-selected text-selected-foreground" : "hover:bg-hover active:bg-pressed",
  )

  const inner = (
    <>
      {selectionMode && onToggleChecked ? (
        <Checkbox
          aria-label={`Select ${item.name} for bulk actions`}
          checked={checked ?? false}
          onCheckedChange={(value) => onToggleChecked(value === true)}
          className="shrink-0"
        />
      ) : null}
      <Tooltip open={titleTooltipOpen} onOpenChange={syncTitleTooltip}>
        <TooltipTrigger
          render={
            <Button
              ref={rowRef}
              type="button"
              variant="ghost"
              tabIndex={tabIndex}
              onClick={onSelect}
              draggable
              onDragStart={(event) => {
                event.dataTransfer.setData("application/x-trvaru-credential-id", item.id)
                event.dataTransfer.effectAllowed = "move"
              }}
              onContextMenu={() => menuActions?.onMenuOpen(item)}
              aria-current={selected ? "page" : undefined}
              size="bare"
              plain
              quiet
              spaced
              // Row owns the hover/selected fill; the inner ghost button must not double-paint it.
              // No own padding: the row's px-2/py rhythm is the single spacing owner.
              className="min-w-0 flex-1 items-start justify-start overflow-hidden text-left"
            >
              {/* Icon box matches the title line height so the icon aligns with the
                  credential name, not the two-line block's midpoint. The glyph
                  is the template family's own icon (AS-025), key only if unknown. */}
              <span className="flex h-5 shrink-0 items-center">
                <TemplateGlyph templateId={item.templateId} />
              </span>
              {/* Name first, expiry state beside it; folder line below. The
                  name ellipsizes inside its own box and the badge never wraps
                  or pushes it out of the row; the full name is in the tooltip. */}
              <span className="min-w-0 flex-1">
                <span className="flex min-w-0 items-center gap-(--spacing-group)">
                  <span ref={titleRef} className="min-w-0 flex-1 truncate text-sm leading-5">{item.name}</span>
                  {expired ? (
                    <Badge variant="destructive" className="shrink-0" title={`Expired ${item.expiresAt}`}>
                      <CalendarClock className="size-3" aria-hidden="true" /> expired
                    </Badge>
                  ) : expiringSoon ? (
                    <Badge variant="secondary" className="shrink-0" title={`Expires ${item.expiresAt}`}>
                      <CalendarClock className="size-3" aria-hidden="true" /> expiring
                    </Badge>
                  ) : null}
                  {item.deletedAt ? <Badge variant="secondary" className="shrink-0">removed</Badge> : null}
                </span>
                <span className="mt-(--spacing-group-tight) flex h-5 min-w-0 items-center gap-2 overflow-hidden text-xs text-muted-foreground">
                  <span className="flex min-w-0 items-center gap-1" title={folderLabel}>
                    <Folder className="size-3 shrink-0" aria-hidden="true" />
                    <span className="min-w-0 truncate">{folderLabel}</span>
                  </span>
                  {!compact && (managedTags.length > 0 || legacyTags.length > 0) ? (
                    <span className="flex min-w-0 items-center gap-1 overflow-hidden">
                      {managedTags.slice(0, 3).map((tag) => (
                        <TagBadge key={tag.id} tag={tag} className="max-w-20 shrink-0">
                          <span className="truncate" title={tag.name}>{tag.name}</span>
                        </TagBadge>
                      ))}
                      {legacyTags.slice(0, 2).map((name) => (
                        <Badge key={name} variant="outline" className="max-w-20 shrink-0">
                          <span className="truncate" title={name}>{name}</span>
                        </Badge>
                      ))}
                      {managedTags.length + legacyTags.length > 5 ? (
                        <span className="shrink-0">+{managedTags.length + legacyTags.length - 5}</span>
                      ) : null}
                    </span>
                  ) : null}
                </span>
              </span>
              {/* Secondary metadata yields to the name when the list is narrow:
                  the list is its own container, so this tracks the pane width, not
                  the window. */}
              <span className="hidden shrink-0 text-right text-xs text-muted-foreground @min-[24rem]:block">
                <span className="font-technical tabular-nums">{formatTimestamp(item.updatedAt)}</span>
              </span>
              {/* Per-row actions: a real button beside the row (never hover-only),
                  so mouse and keyboard users reach every row action without
                  discovering it by hover. The menu never duplicates selection —
                  the row itself selects. The Button `render` prop replaces the
                  trigger element, so pass stopPropagation through it rather than
                  wrapping (a wrapper span would break `render={row}` adoption).
                  The trigger `render` element keeps the row layout (shrink-0). */}
            </Button>
          }
        />
        <TooltipContent side="bottom" align="start" className="break-all">
          {item.name}
        </TooltipContent>
      </Tooltip>
      {menuActions ? (
        <CredentialRowMenuButton item={item} actions={menuActions} tabStop={menuTabStop} />
      ) : null}
    </>
  )

  // Fixed-h rows keep the list on one rhythm at every width and density:
  // comfortable h-14 (name + folder/tags lines), compact h-12
  // (name + folder line only). Fill states: selected is the tinted
  // bg-selected (hover-stable), hover is bg-hover, keyboard focus is the
  // has-focus-visible ring — three visibly different treatments.
  // The context-menu trigger renders as this row element (right-click
  // and Shift+F10/ContextMenu key work on the focused row); the per-row
  // menu button is the always-visible equivalent for mouse users and Tab
  // navigation — the same items, no hover needed.
  const row = menuActions ? (
    <CredentialRowContextMenu
      item={item}
      actions={menuActions}
      row={<div className={rowClass}>{inner}</div>}
    />
  ) : (
    <div className={rowClass}>{inner}</div>
  )
  return row
}

export function CredentialList({
  items,
  loading,
  selectedId,
  selectionMode,
  checkedIds,
  density = "comfortable",
  foldersById,
  tagsById,
  filtered = false,
  onToggleChecked,
  onSelect,
  onCreate,
  onClearFilters,
  menuActions,
}: {
  items: CredentialSummary[] | null
  loading: boolean
  selectedId?: string
  selectionMode?: boolean
  checkedIds?: ReadonlySet<string>
  density?: CredentialListDensity
  foldersById?: Map<string, FolderDetails>
  tagsById?: Map<string, TagDetails>
  /** Whether a search or organization filter is narrowing the collection. */
  filtered?: boolean
  onToggleChecked?: (item: CredentialSummary, checked: boolean) => void
  onSelect: (item: CredentialSummary) => void
  onCreate?: () => void
  onClearFilters?: () => void
  menuActions?: CredentialRowMenuActions
}) {
  const rowRefs = useRef(new Map<string, HTMLButtonElement>())
  if (loading && items === null) {
    // Ruled placeholder rows matching the loaded list geometry; the
    // Skeleton primitive keeps its own shape (no border restyle).
    return (
      <div className="grid" aria-busy="true" aria-label="Loading credentials">
        {Array.from({ length: 6 }, (_, index) => (
          <div
            key={index}
            className={cn(
              "flex items-center border-b border-border px-4 last:border-b-0",
              density === "compact" ? "h-13" : "h-14",
            )}
          >
            <Skeleton className="h-5 w-48 max-w-full" />
          </div>
        ))}
      </div>
    )
  }
  if (!items || items.length === 0) {
    return (
      <Empty className="m-2">
        <EmptyHeader>
          <EmptyTitle>{filtered ? "No credentials match" : "No credentials yet"}</EmptyTitle>
          <EmptyDescription>
            {filtered
              ? "Adjust the search, folder, or tag filters to see stored credentials."
              : "Create a credential to store it in this vault."}
          </EmptyDescription>
        </EmptyHeader>
        {filtered ? (
          onClearFilters ? (
            <EmptyContent>
              <Button type="button" size="sm" variant="outline" onClick={onClearFilters}>
                Clear filters
              </Button>
            </EmptyContent>
          ) : null
        ) : onCreate ? (
          <EmptyContent>
            <Button type="button" size="sm" onClick={onCreate}>
              <Plus className="size-4" aria-hidden="true" /> New credential
            </Button>
          </EmptyContent>
        ) : null}
      </Empty>
    )
  }
  const listItems = items
  const activeIndex = listItems.findIndex((item) => item.id === selectedId)
  const tabbableIndex = activeIndex === -1 ? 0 : activeIndex

  function focusRow(id: string) {
    requestAnimationFrame(() => rowRefs.current.get(id)?.focus())
  }

  function selectRow(item: CredentialSummary) {
    onSelect(item)
    focusRow(item.id)
  }

  return (
    <ul
      className="@container grid"
      aria-label="Credentials"
      onKeyDown={(event) => {
        if (event.key === "ArrowDown" || event.key === "ArrowUp") {
          event.preventDefault()
          const delta = event.key === "ArrowDown" ? 1 : -1;
          const currentIndex = listItems.findIndex((item) => item.id === selectedId)
          const nextIndex =
            currentIndex === -1
              ? delta > 0
                ? 0
                : listItems.length - 1
              : Math.min(listItems.length - 1, Math.max(0, currentIndex + delta))
          selectRow(listItems[nextIndex])
        } else if (event.key === "Home") {
          event.preventDefault()
          selectRow(listItems[0])
        } else if (event.key === "End") {
          event.preventDefault()
          selectRow(listItems[listItems.length - 1])
        }
      }}
    >
      {listItems.map((item, index) => (
        <li key={item.id} className="min-w-0 border-b border-border last:border-b-0">
          <CredentialListItem
            item={item}
            selected={item.id === selectedId}
            density={density}
            foldersById={foldersById}
            tagsById={tagsById}
            tabIndex={index === tabbableIndex ? 0 : -1}
            menuTabStop={index === tabbableIndex}
            rowRef={(node) => {
              if (node) rowRefs.current.set(item.id, node)
              else rowRefs.current.delete(item.id)
            }}
            {...(selectionMode && checkedIds && onToggleChecked
              ? {
                  selectionMode: true,
                  checked: checkedIds.has(item.id),
                  onToggleChecked: (checked: boolean) => onToggleChecked(item, checked),
                }
              : {})}
            onSelect={() => onSelect(item)}
            {...(menuActions ? { menuActions } : {})}
          />
        </li>
      ))}
    </ul>
  )
}
