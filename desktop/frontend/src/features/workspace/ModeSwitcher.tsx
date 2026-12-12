import { type KeyboardEvent } from "react"
import { FolderGit2, KeyRound } from "lucide-react"

import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import type { VaultMode } from "./use-vault-mode"

const SEGMENTS = [
  {
    id: "credentials",
    label: "Credentials",
    icon: KeyRound,
  },
  {
    id: "projects",
    label: "Projects",
    icon: FolderGit2,
  },
] as const

/**
 * Primary workspace switcher for the unlocked vault.
 *
 * Credentials and Projects are different workspaces over the same vault
 * session, so this is a full-width segmented control, not a table filter.
 * It is a real tablist and renders no counts it cannot verify. Every path
 * commits immediately; pointer switches play the panel fade, keyboard
 * switches do not animate at all (see `requestMode` callers in App.tsx).
 */
export function ModeSwitcher({
  mode,
  onRequestMode,
}: {
  mode: VaultMode
  /**
   * Returns true when the mode switched immediately. The second argument
   * marks keyboard-initiated requests, which skip the panel fade.
   */
  onRequestMode: (next: VaultMode, initiatedByKeyboard?: boolean) => boolean
}) {
  function onKeyDown(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    const last = SEGMENTS.length - 1
    let next: number | null = null
    if (event.key === "ArrowRight" || event.key === "ArrowDown") next = index === last ? 0 : index + 1
    else if (event.key === "ArrowLeft" || event.key === "ArrowUp") next = index === 0 ? last : index - 1
    else if (event.key === "Home") next = 0
    else if (event.key === "End") next = last
    if (next === null) return
    event.preventDefault()
    const target = SEGMENTS[next]
    // A dirty panel parks the switch behind a guard: keep focus on the
    // currently selected tab so roving tabindex never lands on an
    // unselected segment.
    if (onRequestMode(target.id, true)) {
      document.getElementById(`vault-mode-tab-${target.id}`)?.focus()
    }
  }

  return (
    <Tabs
      value={mode}
      onValueChange={(value) => onRequestMode(value as VaultMode)}
      className="w-full gap-0"
    >
      <TabsList
        aria-label="Vault workspace mode"
        variant="line"
        className="grid h-auto w-full grid-cols-2 grid-rows-[calc(var(--density-control)-0.5rem)] items-stretch gap-1 px-1 pb-1 group-data-[collapsible=icon]:mx-auto group-data-[collapsible=icon]:h-auto group-data-[collapsible=icon]:w-9 group-data-[collapsible=icon]:grid-cols-1 group-data-[collapsible=icon]:grid-rows-[repeat(2,var(--shell-nav-icon-size))] group-data-[collapsible=icon]:px-0 group-data-[collapsible=icon]:pb-0"
      >
        {SEGMENTS.map((segment, index) => {
          const Icon = segment.icon
          return (
            <TabsTrigger
              key={segment.id}
              value={segment.id}
              id={`vault-mode-tab-${segment.id}`}
              aria-controls="vault-workspace-panel"
              title={segment.label}
              onKeyDown={(event) => onKeyDown(event, index)}
              className="h-full w-full min-w-0 flex-none items-center justify-center gap-1.5 rounded-control px-2 py-0 text-control group-data-[collapsible=icon]:flex group-data-[collapsible=icon]:size-(--shell-nav-icon-size) group-data-[collapsible=icon]:shrink-0 group-data-[collapsible=icon]:items-center group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:gap-0 group-data-[collapsible=icon]:rounded-control group-data-[collapsible=icon]:p-0 group-data-[collapsible=icon]:text-sidebar-foreground group-data-[collapsible=icon]:ring-sidebar-ring group-data-[collapsible=icon]:outline-hidden group-data-[collapsible=icon]:transition-colors group-data-[collapsible=icon]:duration-(--motion-instant) group-data-[collapsible=icon]:ease-(--ease-enter) group-data-[collapsible=icon]:motion-reduce:transition-none group-data-[collapsible=icon]:hover:bg-hover group-data-[collapsible=icon]:hover:text-selected-foreground group-data-[collapsible=icon]:focus-visible:ring-2 group-data-[collapsible=icon]:focus-visible:ring-offset-0 group-data-[collapsible=icon]:focus-visible:ring-inset group-data-[collapsible=icon]:active:bg-pressed group-data-[collapsible=icon]:active:text-selected-foreground group-data-[collapsible=icon]:disabled:pointer-events-none group-data-[collapsible=icon]:disabled:opacity-50 group-data-[collapsible=icon]:aria-disabled:pointer-events-none group-data-[collapsible=icon]:aria-disabled:opacity-50 group-data-[collapsible=icon]:data-active:bg-selected group-data-[collapsible=icon]:data-active:text-selected-foreground group-data-[collapsible=icon]:[&_svg]:size-[18px] group-data-[collapsible=icon]:[&_svg]:shrink-0 group-data-[collapsible=icon]:[&_svg]:pointer-events-none data-active:bg-sidebar-accent data-active:text-sidebar-accent-foreground dark:data-active:bg-sidebar-accent"
            >
              <Icon aria-hidden="true" className="size-[18px] shrink-0" />
              <span className="leading-none whitespace-nowrap group-data-[collapsible=icon]:sr-only">{segment.label}</span>
            </TabsTrigger>
          )
        })}
      </TabsList>
    </Tabs>
  )
}
