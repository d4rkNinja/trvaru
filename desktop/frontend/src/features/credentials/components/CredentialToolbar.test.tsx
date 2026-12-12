import { useState } from "react"
import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { CredentialToolbar } from "./CredentialToolbar"

function makeProps(overrides: Partial<React.ComponentProps<typeof CredentialToolbar>> = {}) {
  return {
    title: "Credentials",
    query: "",
    sort: "name" as const,
    direction: "ascending" as const,
    refreshing: false,
    selectionMode: false,
    onQueryChange: vi.fn(),
    onSortChange: vi.fn(),
    onRefresh: vi.fn(),
    onCreate: vi.fn(),
    onToggleSelectionMode: vi.fn(),
    ...overrides,
  }
}

describe("CredentialToolbar", () => {
  it("renders a single page heading and the New credential primary action", () => {
    render(<CredentialToolbar {...makeProps()} />)
    expect(screen.getByRole("heading", { name: "Credentials" })).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "New credential" })).toBeInTheDocument()
  })

  it("fires onCreate from the primary button", async () => {
    const user = userEvent.setup()
    const props = makeProps()
    render(<CredentialToolbar {...props} />)
    await user.click(screen.getByRole("button", { name: "New credential" }))
    expect(props.onCreate).toHaveBeenCalledTimes(1)
  })

  it("search field is labelled and reports typed queries", async () => {
    const user = userEvent.setup()
    const props = makeProps()
    render(<CredentialToolbar {...props} />)
    await user.type(
      screen.getByRole("textbox", { name: "Search credentials" }),
      "prod",
    )
    expect(props.onQueryChange).toHaveBeenCalledWith("p")
    expect(props.onQueryChange).toHaveBeenCalledWith("r")
    expect(props.onQueryChange).toHaveBeenCalledWith("o")
    expect(props.onQueryChange).toHaveBeenCalledWith("d")
    expect(props.onQueryChange).toHaveBeenCalledTimes(4)
  })

  it("opening the sort menu lists every sort option and choosing one reports key and direction", async () => {
    const user = userEvent.setup()
    const props = makeProps()
    render(<CredentialToolbar {...props} />)
    await user.click(screen.getByRole("button", { name: "Sort credentials" }))
    for (const label of [
      "Name A–Z",
      "Name Z–A",
      "Template",
      "Recently updated",
      "Recently created",
    ]) {
      expect(await screen.findByRole("menuitem", { name: new RegExp(label) })).toBeInTheDocument()
    }
    await user.click(screen.getByRole("menuitem", { name: /Recently updated/ }))
    expect(props.onSortChange).toHaveBeenCalledWith("updatedAt", "descending")
  })

  it("sort menu is keyboard reachable: Enter opens it and Escape closes it", async () => {
    const user = userEvent.setup()
    render(<CredentialToolbar {...makeProps()} />)
    screen.getByRole("button", { name: "Sort credentials" }).focus()
    await user.keyboard("{Enter}")
    expect(await screen.findByRole("menuitem", { name: /Name Z–A/ })).toBeInTheDocument()
    await user.keyboard("{Escape}")
    await waitFor(() =>
      expect(screen.queryByRole("menuitem", { name: /Name Z–A/ })).not.toBeInTheDocument(),
    )
  })

  it("overflow menu refreshes and toggles selection mode", async () => {
    const user = userEvent.setup()
    const props = makeProps()
    render(<CredentialToolbar {...props} />)
    await user.click(screen.getByRole("button", { name: "More credential actions" }))
    await user.click(await screen.findByRole("menuitem", { name: /Refresh/ }))
    expect(props.onRefresh).toHaveBeenCalledTimes(1)

    await user.click(screen.getByRole("button", { name: "More credential actions" }))
    await user.click(await screen.findByRole("menuitem", { name: /Select multiple/ }))
    expect(props.onToggleSelectionMode).toHaveBeenCalledTimes(1)
  })

  it("labels the overflow toggle as Exit selection while selection mode is on", async () => {
    const user = userEvent.setup()
    render(<CredentialToolbar {...makeProps({ selectionMode: true })} />)
    await user.click(screen.getByRole("button", { name: "More credential actions" }))
    expect(await screen.findByRole("menuitem", { name: /Exit selection/ })).toBeInTheDocument()
  })

  it("disables Refresh while a refresh is in flight", async () => {
    const user = userEvent.setup()
    render(<CredentialToolbar {...makeProps({ refreshing: true })} />)
    await user.click(screen.getByRole("button", { name: "More credential actions" }))
    const item = await screen.findByRole("menuitem", { name: /Refresh/ })
    expect(item).toHaveAttribute("data-disabled")
  })

  it("density choices appear only when a density handler is supplied", async () => {
    const user = userEvent.setup()
    const onDensityChange = vi.fn()
    function Harness() {
      const [density, setDensity] = useState<"comfortable" | "compact">("comfortable")
      return (
        <CredentialToolbar
          {...makeProps({
            density,
            onDensityChange: (next) => {
              setDensity(next)
              onDensityChange(next)
            },
          })}
        />
      )
    }
    render(<Harness />)
    await user.click(screen.getByRole("button", { name: "More credential actions" }))
    await user.click(await screen.findByRole("menuitem", { name: /Compact rows/ }))
    expect(onDensityChange).toHaveBeenCalledWith("compact")
  })

  it("omits density items when no density handler is supplied", async () => {
    const user = userEvent.setup()
    render(<CredentialToolbar {...makeProps()} />)
    await user.click(screen.getByRole("button", { name: "More credential actions" }))
    expect(await screen.findByRole("menuitem", { name: /Refresh/ })).toBeInTheDocument()
    expect(screen.queryByRole("menuitem", { name: /Compact rows/ })).not.toBeInTheDocument()
    expect(screen.queryByRole("menuitem", { name: /Comfortable rows/ })).not.toBeInTheDocument()
  })
})
