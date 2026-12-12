import { useState } from "react"
import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { SearchInput } from "./search-input"

function Harness({ onClear }: { onClear?: () => void }) {
  const [value, setValue] = useState("")
  return (
    <SearchInput
      ariaLabel="Search credentials"
      placeholder="Search credentials"
      value={value}
      onValueChange={setValue}
      onClear={onClear}
    />
  )
}

describe("SearchInput", () => {
  it("exposes an accessible name and reports each keystroke", async () => {
    const user = userEvent.setup()
    render(<Harness />)
    const input = screen.getByRole("textbox", { name: "Search credentials" })
    await user.type(input, "prod")
    expect(input).toHaveValue("prod")
  })

  it("hides the clear button while the query is empty and shows it with a query", async () => {
    const user = userEvent.setup()
    render(<Harness />)
    expect(screen.queryByRole("button", { name: "Clear search" })).not.toBeInTheDocument()
    await user.type(screen.getByRole("textbox", { name: "Search credentials" }), "a")
    expect(screen.getByRole("button", { name: "Clear search" })).toBeInTheDocument()
  })

  it("clears the value via the clear button and invokes onClear", async () => {
    const user = userEvent.setup()
    const onClear = vi.fn()
    render(<Harness onClear={onClear} />)
    const input = screen.getByRole("textbox", { name: "Search credentials" })
    await user.type(input, "prod")
    await user.click(screen.getByRole("button", { name: "Clear search" }))
    expect(input).toHaveValue("")
    expect(onClear).toHaveBeenCalledTimes(1)
    expect(screen.queryByRole("button", { name: "Clear search" })).not.toBeInTheDocument()
  })

  it("clears with Escape only while a query is active", async () => {
    const user = userEvent.setup()
    const onClear = vi.fn()
    render(<Harness onClear={onClear} />)
    const input = screen.getByRole("textbox", { name: "Search credentials" })
    await user.type(input, "prod")
    await user.keyboard("{Escape}")
    expect(input).toHaveValue("")
    expect(onClear).toHaveBeenCalledTimes(1)
  })

  it("does not invoke onClear for Escape on an empty query", async () => {
    const user = userEvent.setup()
    const onClear = vi.fn()
    render(<Harness onClear={onClear} />)
    const input = screen.getByRole("textbox", { name: "Search credentials" })
    input.focus()
    await user.keyboard("{Escape}")
    expect(onClear).not.toHaveBeenCalled()
  })

  it("calls onValueChange directly when uncontrolled by a harness", async () => {
    const user = userEvent.setup()
    const onValueChange = vi.fn()
    render(
      <SearchInput ariaLabel="Find" value="" onValueChange={onValueChange} />,
    )
    await user.type(screen.getByRole("textbox", { name: "Find" }), "x")
    expect(onValueChange).toHaveBeenCalledWith("x")
  })
})
