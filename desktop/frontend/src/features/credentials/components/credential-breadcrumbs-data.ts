import type { FolderDetails } from "@/features/organization/contracts"

/**
 * Breadcrumb derivations over already-loaded folder metadata. Kept free
 * of components so CredentialBreadcrumbs.tsx stays component-only for
 * React Fast Refresh.
 */

/**
 * Ancestor chain for a folder, derived from the flattened folder set by
 * following `parentId` links. The engine exposes no ancestor-id array, so
 * this is presentation-only derivation over already-loaded folder metadata.
 */
export function folderAncestors(
  folderId: string | null | undefined,
  folders: FolderDetails[],
): FolderDetails[] {
  if (!folderId) return []
  const byId = new Map(folders.map((folder) => [folder.id, folder]))
  const chain: FolderDetails[] = []
  const seen = new Set<string>()
  let current = byId.get(folderId)
  while (current && !seen.has(current.id)) {
    seen.add(current.id)
    chain.unshift(current)
    current = current.parentId ? byId.get(current.parentId) : undefined
  }
  return chain
}

