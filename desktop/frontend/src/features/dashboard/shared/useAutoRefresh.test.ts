import { act, renderHook } from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { useAutoRefresh } from "./useAutoRefresh"

describe("useAutoRefresh", () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it("ticks on the interval only while not paused", () => {
    const onTick = vi.fn()
    const { result } = renderHook(() => useAutoRefresh({ intervalMs: 5_000, onTick }))

    act(() => {
      vi.advanceTimersByTime(5_000)
    })
    expect(onTick).toHaveBeenCalledTimes(1)

    act(() => {
      result.current.setPaused(true)
    })
    act(() => {
      vi.advanceTimersByTime(20_000)
    })
    expect(onTick).toHaveBeenCalledTimes(1)

    act(() => {
      result.current.setPaused(false)
    })
    act(() => {
      vi.advanceTimersByTime(5_000)
    })
    expect(onTick).toHaveBeenCalledTimes(2)
  })

  it("skips ticks while the window is hidden and catches up when visible", () => {
    const onTick = vi.fn()
    const visibility = vi
      .spyOn(Document.prototype, "visibilityState", "get")
      .mockReturnValue("hidden")
    renderHook(() => useAutoRefresh({ intervalMs: 5_000, onTick }))

    act(() => {
      vi.advanceTimersByTime(5_000)
    })
    expect(onTick).not.toHaveBeenCalled()

    visibility.mockReturnValue("visible")
    act(() => {
      document.dispatchEvent(new Event("visibilitychange"))
    })
    expect(onTick).toHaveBeenCalledTimes(1)
  })
})
