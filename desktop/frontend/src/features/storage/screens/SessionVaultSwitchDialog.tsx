import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { sessionVaultSwitchDescription } from "../vault-switch-copy"

/**
 * Confirmation for the shell vault switcher. This path only scopes the next
 * unlock to the chosen vault; persisting a new profile default belongs to the
 * Settings vault switch, and the copy says so explicitly.
 */
export function SessionVaultSwitchDialog({
  vaultName,
  open,
  onOpenChange,
  onConfirm,
}: {
  vaultName?: string
  open: boolean
  onOpenChange: (open: boolean) => void
  onConfirm: () => void
}) {
  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>
            {vaultName ? `Switch to vault ${vaultName}?` : "Switch vault?"}
          </AlertDialogTitle>
          <AlertDialogDescription>
            {sessionVaultSwitchDescription(vaultName)}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Stay in this vault</AlertDialogCancel>
          <AlertDialogAction onClick={onConfirm}>Lock and switch vault</AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
