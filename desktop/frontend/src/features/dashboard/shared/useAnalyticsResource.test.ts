import { act, renderHook, waitFor } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import { useAnalyticsResource } from "./useAnalyticsResource"

type Dashboard = { total: number }
type Loader = (() => Promise<Dashboard>) | null

interface Props {
  loader: Loader
  deps: unknown[]
}

function renderResource(initial: Props) {
  return renderHook(({ loader, deps }: Props) => useAnalyticsResource(loader, deps), {
    initialProps: initial,
  })
}

describe("useAnalyticsResource", () => {
  it("clears the previous period's data and error when the request becomes invalid", async () => {
    const loader = vi.fn().mockResolvedValue({ total: 3 })
    const { result, rerender } = renderResource({ loader, deps: ["90d"] })

    await waitFor(() => expect(result.current.data).toEqual({ total: 3 }))
    expect(result.current.error).toBeNull()

    rerender({ loader: null, deps: ["custom-oversized"] })

    await waitFor(() => expect(result.current.data).toBeNull())
    expect(result.current.error).toBeNull()
    expect(result.current.loading).toBe(false)
  })

  it("clears a previous error when the range changes", async () => {
    const loader = vi.fn().mockRejectedValue(new Error("dashboard unavailable"))
    const { result, rerender } = renderResource({ loader, deps: ["7d"] })

    await waitFor(() => expect(result.current.error).toBe("dashboard unavailable"))

    rerender({ loader: null, deps: ["custom-oversized"] })

    await waitFor(() => expect(result.current.error).toBeNull())
    expect(result.current.data).toBeNull()
    expect(result.current.loading).toBe(false)
  })

  it("does not render one period's data under the next period's parameters", async () => {
    let resolveSecond: ((value: Dashboard) => void) | undefined
    const first = vi.fn().mockResolvedValue({ total: 1 })
    const second = vi.fn(
      () =>
        new Promise<Dashboard>((resolve) => {
          resolveSecond = resolve
        }),
    )
    const { result, rerender } = renderResource({ loader: first, deps: ["7d"] })

    await waitFor(() => expect(result.current.data).toEqual({ total: 1 }))

    rerender({ loader: second, deps: ["30d"] })

    await waitFor(() => expect(result.current.loading).toBe(true))
    expect(result.current.data).toBeNull()

    await act(async () => {
      resolveSecond?.({ total: 2 })
    })

    await waitFor(() => expect(result.current.data).toEqual({ total: 2 }))
    expect(result.current.loading).toBe(false)
  })
})
