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

/**
 * Case-insensitive partial match on the displayed vault name. The cmdk item
 * value carries `"<label> <id>"`, so the search matches what the operator
 * sees; the id suffix keeps values unique and lets id searches still work.
 * Returns 1 for a visible row and 0 to hide it; an empty query keeps all rows.
 */
function vaultFilter(value: string, search: string): number {
  const needle = search.trim().toLowerCase()
  if (!needle) return 1
  return value.toLowerCase().includes(needle) ? 1 : 0
}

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
            size="identity"
            rail
            aria-label={`${labelFor(activeVaultId ?? "")}, unlocked. Open vault switcher.`}
            title={activeVaultId ? `Vault ${activeVaultId} — unlocked. Switch vault` : "Switch vault"}
            className="relative w-full justify-between"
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
      <PopoverContent align="start" padding="none" className="w-72">
        <Command label="Vault switcher" filter={vaultFilter}>
          <CommandInput placeholder="Search vaults…" aria-label="Search vaults" />
          <CommandList>
            <CommandEmpty>No vault found.</CommandEmpty>
            <CommandGroup heading="Vaults">
              {vaults.map((vault) => {
                const label = labelFor(vault.id)
                return (
                  <CommandItem
                    key={vault.id}
                    value={`${label} ${vault.id}`}
                    keywords={[label, vault.id]}
                    data-checked={vault.id === activeVaultId || undefined}
                    aria-current={vault.id === activeVaultId ? "page" : undefined}
                    onSelect={() => {
                      setOpen(false)
                      if (vault.id !== activeVaultId) onRequestSwitch(vault.id)
                    }}
                  >
                    <Vault className="shrink-0" aria-hidden="true" />
                    <span className="min-w-0 flex-1 truncate" title={vault.id}>
                      {label}
                    </span>
                  </CommandItem>
                )
              })}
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
