import { ChevronRight } from "lucide-react"

import type { FolderDetails } from "@/features/organization/contracts"

import { folderAncestors } from "./credential-breadcrumbs-data"

export interface CredentialBreadcrumbItem {
  id: string
  label: string
  title: string
  /** Stable folder id for click handling; null for vault root. */
  folderId: string | null
}

/**
 * Breadcrumb trail for the selected credential: button for the vault root,
 * one button per ancestor folder (root-first), and the credential name as
 * the current (non-actionable) item. Clicking a folder segment navigates
 * the location filter there by stable id; the credential segment does
 * nothing. Vault identity is shown via the caller-supplied label prop.
 */
export function CredentialBreadcrumb({
  vaultLabel,
  folders,
  folderId,
  credentialName,
  onOpenFolder,
}: {
  vaultLabel?: string
  folders: FolderDetails[]
  folderId?: string | null
  credentialName: string
  /**
   * Invoked with the folder details for a clicked folder segment, or null
   * when the vault-root segment is clicked (navigates to "all").
   */
  onOpenFolder(folder: FolderDetails | null): void
}) {
  const ancestors = folderAncestors(folderId, folders)
  const items: CredentialBreadcrumbItem[] = [
    {
      id: "root",
      label: "Vault root",
      title: vaultLabel ? `Vault root — ${vaultLabel}` : "Vault root",
      folderId: null,
    },
    ...ancestors.map((folder) => ({
      id: folder.id,
      label: folder.name,
      title: folder.path,
      folderId: folder.id,
    })),
  ]

  return (
    <nav aria-label={`Location of ${credentialName}`} className="min-w-0">
      <ol className="flex flex-wrap items-center gap-(--spacing-group-tight) text-xs text-muted-foreground">
        {items.map((item, index) => (
          <li key={item.id} className="flex min-w-0 items-center gap-(--spacing-group-tight)">
            {index > 0 ? (
              <ChevronRight className="size-3 shrink-0" aria-hidden="true" />
            ) : null}
            <button
              type="button"
              title={item.title}
              onClick={() =>
                onOpenFolder(
                  item.folderId
                    ? (folders.find((folder) => folder.id === item.folderId) ?? null)
                    : null,
                )
              }
              className="max-w-40 truncate rounded-control-inset px-1 py-(--spacing-group-tight) transition-colors hover:bg-hover hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none motion-reduce:transition-none"
            >
              {item.label}
            </button>
          </li>
        ))}
        <li className="flex min-w-0 items-center gap-(--spacing-group-tight)">
          <ChevronRight className="size-3 shrink-0" aria-hidden="true" />
          <span aria-current="page" className="max-w-56 truncate px-1 py-(--spacing-group-tight) font-medium text-foreground" title={credentialName}>
            {credentialName}
          </span>
        </li>
      </ol>
    </nav>
  )
}
