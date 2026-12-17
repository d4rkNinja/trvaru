import { useState } from "react"
import { Bot, Copy, MoreHorizontal, Pencil, Plus, Search, Star, Trash2 } from "lucide-react"

import { Toolbar } from "@/components/layout/section"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Input } from "@/components/ui/input"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { Tabs, TabsTrigger } from "@/components/ui/tabs"
import { Tabs as BaseTabs } from "@base-ui/react/tabs"
import { cn } from "@/lib/utils"
import type { EnvironmentSummary } from "../service"

export interface EnvironmentTabActions {
  onSelect: (environment: EnvironmentSummary) => void
  onCreate: () => void
  onRename: (environment: EnvironmentSummary) => void
  onClone: (environment: EnvironmentSummary) => void
  onRemove: (environment: EnvironmentSummary) => void
  onSetDefault: (environment: EnvironmentSummary) => void
  onAgentInstructions?: (environment: EnvironmentSummary) => void
}

/**
 * Dynamic environment tab strip. Tabs come from the backend list; every action
 * (select/create/rename/clone/remove/default) is wired to a real handler, and
 * long lists get an overflow search instead of silently hiding entries.
 */
export function EnvironmentTabs({
  environments,
  activeId,
  actions,
  disabled,
  bare = false,
}: {
  environments: EnvironmentSummary[]
  activeId?: string
  actions: EnvironmentTabActions
  disabled?: boolean
  /**
   * Render the strip without its own bordered toolbar so a host header can
   * own the single aligned row (title, selector, primary action). The tab
   * list, overflow search, and create button are unchanged.
   */
  bare?: boolean
}) {
  const [overflowQuery, setOverflowQuery] = useState("")
  const overflowing = environments.length > 5
  const filtered = environments.filter((environment) =>
    environment.name.toLowerCase().includes(overflowQuery.trim().toLowerCase()),
  )

  function menu(environment: EnvironmentSummary) {
    return (
      <DropdownMenu>
        <DropdownMenuTrigger
          render={
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              aria-label={`Actions for ${environment.name}`}
              disabled={disabled}
            />
          }
        >
          <MoreHorizontal />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-48">
          <DropdownMenuGroup>
            <DropdownMenuLabel clip>{environment.name}</DropdownMenuLabel>
            <DropdownMenuItem onClick={() => actions.onRename(environment)}>
              <Pencil /> Rename
            </DropdownMenuItem>
            <DropdownMenuItem onClick={() => actions.onClone(environment)}>
              <Copy /> Clone
            </DropdownMenuItem>
            <DropdownMenuItem
              disabled={environment.isDefault}
              onClick={() => actions.onSetDefault(environment)}
            >
              <Star /> {environment.isDefault ? "Default environment" : "Set as default"}
            </DropdownMenuItem>
            {actions.onAgentInstructions ? (
              <DropdownMenuItem onClick={() => actions.onAgentInstructions?.(environment)}>
                <Bot /> Copy agent instructions
              </DropdownMenuItem>
            ) : null}
          </DropdownMenuGroup>
          <DropdownMenuSeparator />
          <DropdownMenuItem variant="destructive" onClick={() => actions.onRemove(environment)}>
            <Trash2 /> Remove
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    )
  }

  // One flex item per role so the host header keeps title, selector, and
  // primary action on a single row: the strip owns the flexible middle
  // (tabs scroll internally), the overflow search and create button are
  // fixed trailing items. Below 48rem of host pane width the strip drops
  // to its own full-width row (order/basis) instead of squeezing between
  // the title and primary actions. In bare mode the fragment children are
  // the host's direct flex items; otherwise the toolbar wraps them.
  const content = (
    <>
      <Tabs
        value={activeId ?? ""}
        onValueChange={(value) => {
          const environment = environments.find((item) => item.id === value)
          if (environment) actions.onSelect(environment)
        }}
        gap="none"
        className="min-w-0 flex-1 basis-40 @max-[48rem]:order-4 @max-[48rem]:basis-full"
      >
        <BaseTabs.List
          aria-label="Environments"
          className="flex h-8 min-w-0 flex-1 items-center justify-start gap-(--spacing-group-tight) self-center overflow-x-auto rounded-surface bg-muted p-0 text-muted-foreground"
        >
          {environments.map((environment) => {
            const active = environment.id === activeId
            return (
              <div
                key={environment.id}
                className={cn(
                  "flex h-8 shrink-0 items-center rounded-control border text-sm transition-colors motion-reduce:transition-none",
                  active
                    ? "border-border bg-selected text-selected-foreground"
                    : "border-transparent text-muted-foreground",
                )}
              >
                <TabsTrigger
                  value={environment.id}
                  aria-controls={active ? "environment-panel" : undefined}
                  id={`environment-tab-${environment.id}`}
                  // Wrapper owns the active fill (bg-selected); trigger must not double-paint data-active:bg-background over it.
                  strip
                  className="flex-none"
                >
                  {environment.isDefault ? (
                    <Star
                      className="size-3 shrink-0 fill-current"
                      aria-label="Default environment"
                    />
                  ) : null}
                  <span className="max-w-40 truncate">{environment.name}</span>
                </TabsTrigger>
                {menu(environment)}
              </div>
            )
          })}
          {environments.length === 0 ? (
            <span className="px-2 text-xs text-muted-foreground">No environments yet.</span>
          ) : null}
        </BaseTabs.List>
      </Tabs>
      {overflowing ? (
        <Popover>
          <PopoverTrigger render={<Button type="button" variant="ghost" size="icon-sm" aria-label="Search environments" />}>
            <Search />
          </PopoverTrigger>
          <PopoverContent align="end" padding="md" className="w-64">
            <Input
              aria-label="Search environments"
              placeholder="Search environments…"
              value={overflowQuery}
              onChange={(event) => setOverflowQuery(event.target.value)}
            />
            <div className="grid max-h-64 gap-(--spacing-group-tight) overflow-x-clip overflow-y-auto">
              {filtered.map((environment) => (
                <div key={environment.id} className="flex items-center gap-1">
                  <Button
                    type="button"
                    variant={environment.id === activeId ? "secondary" : "ghost"}
                    size="sm"
                    className="min-w-0 flex-1 justify-start"
                    aria-current={environment.id === activeId ? "page" : undefined}
                    onClick={() => actions.onSelect(environment)}
                  >
                    <span className="truncate">{environment.name}</span>
                    {environment.isDefault ? <Star className="ml-auto size-3.5 shrink-0 fill-current" aria-label="Default environment" /> : null}
                  </Button>
                  {menu(environment)}
                </div>
              ))}
              {filtered.length === 0 ? (
                <p className="px-2 py-3 text-xs text-muted-foreground">No matching environment.</p>
              ) : null}
            </div>
          </PopoverContent>
        </Popover>
      ) : null}
      <Button type="button" size="sm" disabled={disabled} onClick={actions.onCreate}>
        <Plus /> Environment
      </Button>
    </>
  )

  // Bare mode drops the bordered toolbar so a host header can own the
  // single aligned row (title, selector, primary action). The strip,
  // overflow search, and create button are unchanged.
  if (bare) return content

  return (
    <Toolbar className="gap-1">
      {content}
    </Toolbar>
  )
}
