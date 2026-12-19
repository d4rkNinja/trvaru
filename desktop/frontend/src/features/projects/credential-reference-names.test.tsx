import { renderHook, waitFor } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import type { CredentialService } from "@/features/credentials/service"
import { useCredentialReferenceNames } from "./credential-reference-names"

const NOW = "2026-01-01T00:00:00.000Z"

function summary(id: string, name: string) {
  return {
    id,
    vaultId: "vault_1",
    name,
    templateId: "login",
    tags: [],
    tagIds: [],
    createdAt: NOW,
    updatedAt: NOW,
    revision: 1,
  }
}

describe("useCredentialReferenceNames", () => {
  it("resolves each id through metadata and never lists credentials", async () => {
    const metadata = vi.fn(async ({ reference }: { reference: { id: string } }) =>
      summary(reference.id, `Name ${reference.id}`),
    )
    const list = vi.fn()
    const service = { metadata, list } as unknown as CredentialService
    const { result } = renderHook(() =>
      useCredentialReferenceNames(service, ["item_1", "item_106"]),
    )
    await waitFor(() => {
      expect(result.current.get("item_1")).toBe("Name item_1")
      expect(result.current.get("item_106")).toBe("Name item_106")
    })
    expect(metadata).toHaveBeenCalledWith({ reference: { id: "item_1" } })
    expect(metadata).toHaveBeenCalledWith({ reference: { id: "item_106" } })
    expect(list).not.toHaveBeenCalled()
  })

  it("records a failed lookup as unavailable instead of keeping the id", async () => {
    const service = {
      metadata: vi.fn(async () => {
        throw new Error("gone")
      }),
    } as unknown as CredentialService
    const { result } = renderHook(() => useCredentialReferenceNames(service, ["item_404"]))
    await waitFor(() => expect(result.current.get("item_404")).toBeNull())
    expect(result.current.has("item_404")).toBe(true)
  })

  it("re-resolves after a rename when the owning data reloads", async () => {
    let name = "Before rename"
    const metadata = vi.fn(async ({ reference }: { reference: { id: string } }) =>
      summary(reference.id, name),
    )
    const service = { metadata } as unknown as CredentialService
    const { result, rerender } = renderHook(
      ({ refreshKey }: { refreshKey: number }) =>
        useCredentialReferenceNames(service, ["item_1"], refreshKey),
      { initialProps: { refreshKey: 0 } },
    )
    await waitFor(() => expect(result.current.get("item_1")).toBe("Before rename"))
    name = "After rename"
    rerender({ refreshKey: 1 })
    await waitFor(() => expect(result.current.get("item_1")).toBe("After rename"))
  })
})
