import { useState } from "react"
import { ChevronsUpDown, ShieldCheck, Vault } from "lucide-react"

import { Button } from "@/components/ui/button"
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import type { VaultSummary } from "@/features/credentials/contracts"

/**
 * Vault identity and switcher for the application shell.
 *
 * The vault is the parent security boundary of both workspaces, so this
 * control never acts as a list filter. Switching is a deliberate re-unlock:
 * the shell confirms, locks the session, and returns to the unlock screen for
 * the chosen vault. Labels come from the authenticated catalog (post-unlock
 * only); the raw id appears solely as a tooltip, never as the name.
 */
export function VaultSelector({
  vaults,
  activeVaultId,
  vaultNames,
  onRequestSwitch,
}: {
  vaults: VaultSummary[]
  activeVaultId?: string
  /** Post-unlock vault labels by id. Missing ids render as "Active vault". */
  vaultNames?: Record<string, string>
  onRequestSwitch: (vaultId: string) => void
}) {
  const [open, setOpen] = useState(false)
  const labelFor = (id: string) => vaultNames?.[id] ?? (id === activeVaultId ? "Active vault" : "Vault")
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        render={
          <Button
            type="button"
            variant="ghost"
            aria-label={`${labelFor(activeVaultId ?? "")}, unlocked. Open vault switcher.`}
            title={activeVaultId ? `Vault ${activeVaultId} â€” unlocked. Switch vault` : "Switch vault"}
            className="relative h-auto w-full justify-between gap-2 rounded-control px-2 py-1.5 group-data-[collapsible=icon]:flex group-data-[collapsible=icon]:size-(--shell-nav-icon-size) group-data-[collapsible=icon]:shrink-0 group-data-[collapsible=icon]:items-center group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:gap-0 group-data-[collapsible=icon]:rounded-control group-data-[collapsible=icon]:p-0 group-data-[collapsible=icon]:text-sidebar-foreground group-data-[collapsible=icon]:ring-sidebar-ring group-data-[collapsible=icon]:outline-hidden group-data-[collapsible=icon]:transition-colors group-data-[collapsible=icon]:duration-(--motion-instant) group-data-[collapsible=icon]:ease-(--ease-enter) group-data-[collapsible=icon]:motion-reduce:transition-none group-data-[collapsible=icon]:hover:bg-hover group-data-[collapsible=icon]:hover:text-selected-foreground group-data-[collapsible=icon]:focus-visible:ring-2 group-data-[collapsible=icon]:focus-visible:ring-offset-0 group-data-[collapsible=icon]:focus-visible:ring-inset group-data-[collapsible=icon]:active:bg-pressed group-data-[collapsible=icon]:active:text-selected-foreground group-data-[collapsible=icon]:disabled:pointer-events-none group-data-[collapsible=icon]:disabled:opacity-50 group-data-[collapsible=icon]:aria-disabled:pointer-events-none group-data-[collapsible=icon]:aria-disabled:opacity-50 group-data-[collapsible=icon]:data-active:bg-selected group-data-[collapsible=icon]:data-active:text-selected-foreground group-data-[collapsible=icon]:[&_svg]:size-[18px] group-data-[collapsible=icon]:[&_svg]:shrink-0 group-data-[collapsible=icon]:[&_svg]:pointer-events-none"
          />
        }
      >
        <span className="flex min-w-0 items-center gap-2">
          <span className="flex size-[18px] shrink-0 items-center justify-center text-sidebar-foreground">
            <Vault className="size-[18px]" aria-hidden="true" />
          </span>
          <span className="grid min-w-0 gap-0.5 text-left group-data-[collapsible=icon]:hidden">
            <span
              className="truncate text-xs leading-4 font-medium"
              title={activeVaultId ?? undefined}
            >
              {activeVaultId ? labelFor(activeVaultId) : "No vault selected"}
            </span>
            <span className="flex items-center gap-1 text-xs leading-4 text-muted-foreground">
              <ShieldCheck className="size-3" aria-hidden="true" /> Unlocked
            </span>
          </span>
        </span>
        <ChevronsUpDown
          className="size-3.5 shrink-0 text-muted-foreground group-data-[collapsible=icon]:hidden"
          aria-hidden="true"
        />
      </PopoverTrigger>
      <PopoverContent align="start" className="w-72 gap-0 p-0">
        <Command>
          <CommandInput placeholder="Search vaultsâ€¦" />
          <CommandList>
            <CommandEmpty>No vault found.</CommandEmpty>
            <CommandGroup heading="Vaults">
              {vaults.map((vault) => (
                <CommandItem
                  key={vault.id}
                  value={vault.id}
                  data-checked={vault.id === activeVaultId || undefined}
                  aria-current={vault.id === activeVaultId ? "true" : undefined}
                  onSelect={() => {
                    setOpen(false)
                    if (vault.id !== activeVaultId) onRequestSwitch(vault.id)
                  }}
                >
                  <Vault className="shrink-0" aria-hidden="true" />
                  <span className="min-w-0 flex-1 truncate" title={vault.id}>
                    {labelFor(vault.id)}
                  </span>
                </CommandItem>
              ))}
            </CommandGroup>
          </CommandList>
        </Command>
        <p className="border-t border-sidebar-border px-3 py-2.5 text-xs text-muted-foreground">
          Switching vault locks this session and asks for the master passphrase again. It does not change the default vault saved for this profile.
        </p>
      </PopoverContent>
    </Popover>
  )
}
