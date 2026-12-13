import type { FolderTreeNode } from "../contracts"

/**
 * Folder-tree presentation helpers shared by the folder picker and the
 * organization sidebar. Kept free of components so FolderPicker.tsx
 * stays component-only for React Fast Refresh.
 */

/**
 * Internal item value representing the vault root. The shared engine's folder
 * vocabulary uses the empty string (absent parent) for the root, but popover
 * hierarchies need a stable non-empty sentinel. It can never collide with a
 * real folder id because the engine generates ids as `folder_`-prefixed UUIDs.
 * The sentinel never leaves presentation code: `onChange` always receives the
 * engine value ("" for root).
 */
export const FOLDER_ROOT_VALUE = "root"

interface FolderOption {
  id: string
  path: string
  depth: number
}

/**
 * All folders in tree order. `excludeFolderId` hides only that folder itself
 * (moving a folder into itself); its descendants stay selectable and the
 * engine rejects descendant targets fail-closed — the established contract.
 */
export function flattenFolderTree(
  nodes: FolderTreeNode[],
  excludeFolderId?: string,
): FolderOption[] {
  const flat: FolderOption[] = []
  const visit = (list: FolderTreeNode[], depth: number) => {
    for (const node of list) {
      if (!(excludeFolderId && node.folder.id === excludeFolderId)) {
        flat.push({ id: node.folder.id, path: node.folder.path, depth })
      }
      visit(node.children, depth + 1)
    }
  }
  visit(nodes, 0)
  return flat
}
