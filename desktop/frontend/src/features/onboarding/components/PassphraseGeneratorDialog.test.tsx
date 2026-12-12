import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import type { OnboardingService } from "../service"
import { PassphraseGeneratorDialog } from "./PassphraseGeneratorDialog"

function makeService(
  overrides: Partial<OnboardingService> = {},
): OnboardingService {
  return {
    generatePassphrase: vi.fn(async () => ({ passphrase: "Xq!Harbor42#z9" })),
    ...overrides,
  } as unknown as OnboardingService
}

function renderDialog(service: OnboardingService = makeService()) {
  const onClose = vi.fn()
  const onUse = vi.fn()
  render(
    <PassphraseGeneratorDialog
      service={service}
      title="Generate a passphrase"
      description="A memorable reference word, randomized around it."
      length={20}
      onClose={onClose}
      onUse={onUse}
    />,
  )
  return { service, onClose, onUse }
}

describe("PassphraseGeneratorDialog", () => {
  it("disables Generate until an 8-character reference word is entered", async () => {
    const user = userEvent.setup()
    renderDialog()
    const generate = screen.getByRole("button", { name: "Generate" })
    expect(generate).toBeDisabled()
    await user.type(screen.getByLabelText("Reference word"), "Harbor4")
    expect(generate).toBeDisabled()
    await user.type(screen.getByLabelText("Reference word"), "2")
    expect(generate).toBeEnabled()
  })

  it("strips non-alphanumeric characters from the reference word", async () => {
    const user = userEvent.setup()
    renderDialog()
    const input = screen.getByLabelText("Reference word")
    await user.type(input, "Har-bor_42!!")
    expect(input).toHaveValue("Harbor42")
  })

  it("generates through the service and enables Use with the exact value", async () => {
    const user = userEvent.setup()
    const { service, onUse } = renderDialog()
    expect(screen.getByRole("button", { name: "Use this passphrase" })).toBeDisabled()
    await user.type(screen.getByLabelText("Reference word"), "Harbor42")
    await user.click(screen.getByRole("button", { name: "Generate" }))
    expect(await screen.findByLabelText("Generated passphrase")).toHaveValue(
      "Xq!Harbor42#z9",
    )
    expect(service.generatePassphrase).toHaveBeenCalledWith({
      reference: "Harbor42",
      length: 20,
    })
    await user.click(screen.getByRole("button", { name: "Use this passphrase" }))
    expect(onUse).toHaveBeenCalledWith("Xq!Harbor42#z9")
  })

  it("generated passphrase can be hidden and re-shown with pressed toggle", async () => {
    const user = userEvent.setup()
    renderDialog()
    await user.type(screen.getByLabelText("Reference word"), "Harbor42")
    await user.click(screen.getByRole("button", { name: "Generate" }))
    const generated = await screen.findByLabelText("Generated passphrase")
    const hide = screen.getByRole("button", { name: "Hide generated passphrase" })
    expect(hide).toHaveAttribute("aria-pressed", "true")
    await user.click(hide)
    expect(generated).toHaveAttribute("type", "password")
    await user.click(screen.getByRole("button", { name: "Show generated passphrase" }))
    expect(generated).toHaveAttribute("type", "text")
  })

  it("shows the service error inline and keeps Use disabled", async () => {
    const user = userEvent.setup()
    const service = makeService({
      generatePassphrase: vi.fn(async () => {
        throw new Error("Random source unavailable.")
      }),
    })
    renderDialog(service)
    await user.type(screen.getByLabelText("Reference word"), "Harbor42")
    await user.click(screen.getByRole("button", { name: "Generate" }))
    expect(await screen.findByText("Random source unavailable.")).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Use this passphrase" })).toBeDisabled()
    expect(screen.queryByLabelText("Generated passphrase")).not.toBeInTheDocument()
  })

  it("cancel closes without generating", async () => {
    const user = userEvent.setup()
    const { service, onClose } = renderDialog()
    await user.click(screen.getByRole("button", { name: "Cancel" }))
    expect(onClose).toHaveBeenCalledTimes(1)
    expect(service.generatePassphrase).not.toHaveBeenCalled()
  })

  it("a second generation replaces the first value", async () => {
    const user = userEvent.setup()
    let call = 0
    const service = makeService({
      generatePassphrase: vi.fn(async () => {
        call += 1
        return { passphrase: `generated-${call}` }
      }),
    })
    renderDialog(service)
    await user.type(screen.getByLabelText("Reference word"), "Harbor42")
    await user.click(screen.getByRole("button", { name: "Generate" }))
    expect(await screen.findByLabelText("Generated passphrase")).toHaveValue("generated-1")
    await user.click(screen.getByRole("button", { name: "Regenerate" }))
    await waitFor(() =>
      expect(screen.getByLabelText("Generated passphrase")).toHaveValue("generated-2"),
    )
  })
})
