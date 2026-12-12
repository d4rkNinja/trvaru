import { useState } from "react"
import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { SecretInput } from "./SecretInput"

function Harness(props: Partial<React.ComponentProps<typeof SecretInput>>) {
  const [value, setValue] = useState("")
  return (
    <SecretInput
      id="master-passphrase"
      label="Master passphrase"
      value={value}
      onChange={setValue}
      {...props}
    />
  )
}

describe("SecretInput", () => {
  it("masks the value by default and associates it with its label", async () => {
    const user = userEvent.setup()
    render(<Harness />)
    const input = screen.getByLabelText("Master passphrase")
    expect(input).toHaveAttribute("type", "password")
    await user.type(input, "correct horse")
    expect(input).toHaveValue("correct horse")
    expect(input).toHaveAttribute("type", "password")
  })

  it("toggles visibility with an accessible pressed state", async () => {
    const user = userEvent.setup()
    render(<Harness />)
    const toggle = screen.getByRole("button", { name: "Show Master passphrase" })
    expect(toggle).toHaveAttribute("aria-pressed", "false")
    await user.click(toggle)
    expect(screen.getByLabelText("Master passphrase")).toHaveAttribute("type", "text")
    const hide = screen.getByRole("button", { name: "Hide Master passphrase" })
    expect(hide).toHaveAttribute("aria-pressed", "true")
    await user.click(hide)
    expect(screen.getByLabelText("Master passphrase")).toHaveAttribute("type", "password")
  })

  it("marks errors invalid and wires aria-describedby to description and error", () => {
    render(<Harness description="At least 12 characters." error="Too short." />)
    const input = screen.getByLabelText("Master passphrase")
    expect(input).toHaveAttribute("aria-invalid", "true")
    const describedBy = input.getAttribute("aria-describedby") ?? ""
    expect(describedBy).toContain("master-passphrase-description")
    expect(describedBy).toContain("master-passphrase-error")
    expect(screen.getByText("At least 12 characters.")).toBeInTheDocument()
    expect(screen.getByText("Too short.")).toBeInTheDocument()
  })

  it("omits aria-invalid and describedby when there is no description or error", () => {
    render(<Harness />)
    const input = screen.getByLabelText("Master passphrase")
    expect(input).not.toHaveAttribute("aria-invalid")
    expect(input).not.toHaveAttribute("aria-describedby")
  })

  it("disabled state disables both the field and the visibility toggle", () => {
    render(<Harness disabled />)
    expect(screen.getByLabelText("Master passphrase")).toBeDisabled()
    expect(screen.getByRole("button", { name: "Show Master passphrase" })).toBeDisabled()
  })

  it("reports typed values through onChange", async () => {
    const user = userEvent.setup()
    const onChange = vi.fn()
    render(<SecretInput id="s" label="Secret" value="" onChange={onChange} />)
    await user.type(screen.getByLabelText("Secret"), "ab")
    expect(onChange).toHaveBeenCalledWith("a")
    expect(onChange).toHaveBeenCalledWith("b")
    expect(onChange).toHaveBeenCalledTimes(2)
  })

  it("supports keyboard-only reveal via focus + Enter on the toggle", async () => {
    const user = userEvent.setup()
    render(<Harness />)
    screen.getByRole("button", { name: "Show Master passphrase" }).focus()
    await user.keyboard("{Enter}")
    expect(screen.getByLabelText("Master passphrase")).toHaveAttribute("type", "text")
  })
})
