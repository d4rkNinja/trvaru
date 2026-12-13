import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { ExecutionReviewDialog } from "./ExecutionReviewDialog"

const LONG_COMMAND =
  "node ./scripts/migrate.js --from postgres://localhost:5432/legacy --to postgres://localhost:5432/current --batch-size 250 --dry-run=false"
const LONG_DIRECTORY =
  "D:\\Codeverse\\credsmanger\\desktop\\frontend\\src\\features\\projects\\components\\deeply\\nested\\working-directory"

function renderDialog(
  overrides: Partial<React.ComponentProps<typeof ExecutionReviewDialog>> = {},
) {
  const onOpenChange = vi.fn()
  const onConfirm = vi.fn()
  render(
    <ExecutionReviewDialog
      open
      onOpenChange={onOpenChange}
      project="Demo"
      environments={["dev", "staging"]}
      command={LONG_COMMAND}
      workingDirectory={LONG_DIRECTORY}
      variableCount={12}
      onConfirm={onConfirm}
      {...overrides}
    />,
  )
  return { onOpenChange, onConfirm }
}

function valueFor(label: string): HTMLElement {
  const term = screen.getByText(label)
  const value = term.nextElementSibling
  if (!(value instanceof HTMLElement)) throw new Error(`Missing value for ${label}`)
  return value
}

describe("ExecutionReviewDialog", () => {
  it("shows the execution context and the authorization explanation", () => {
    renderDialog()

    expect(screen.getByRole("alertdialog", { name: "Confirm environment execution" })).toBeInTheDocument()
    expect(screen.getByText("Demo")).toBeInTheDocument()
    expect(screen.getByText("dev, staging")).toBeInTheDocument()
    expect(screen.getByText("12")).toBeInTheDocument()
    expect(screen.getByText(/no secret value is shown here/)).toBeInTheDocument()
  })

  it("renders a very long command in full with wrapping instead of truncation", () => {
    renderDialog()

    const command = valueFor("Command")
    expect(command).toHaveTextContent(LONG_COMMAND)
    expect(command).toHaveClass("whitespace-pre-wrap", "wrap-anywhere")
    expect(command).not.toHaveClass("truncate")
  })

  it("renders a very long working directory in full with wrapping instead of truncation", () => {
    renderDialog()

    const directory = valueFor("Working directory")
    expect(directory).toHaveTextContent(LONG_DIRECTORY)
    expect(directory).toHaveClass("whitespace-pre-wrap", "wrap-anywhere")
    expect(directory).not.toHaveClass("truncate")
  })

  it("constrains the dialog to the viewport and scrolls only the body", () => {
    renderDialog()

    const content = screen.getByTestId("execution-review-content")
    expect(content).toHaveClass("flex", "flex-col", "max-h-[calc(100dvh-2rem)]", "overflow-y-hidden")
    expect(content).not.toHaveClass("overflow-y-auto")

    const body = screen.getByTestId("execution-review-body")
    expect(body).toHaveClass("min-h-0", "flex-1", "overflow-y-auto", "overflow-x-clip")

    const header = screen.getByText("Confirm environment execution").closest('[data-slot="alert-dialog-header"]')
    const footer = screen.getByRole("button", { name: "Confirm & Run" }).closest('[data-slot="alert-dialog-footer"]')
    expect(header).toHaveClass("shrink-0")
    expect(footer).toHaveClass("shrink-0")
  })

  it("keeps the confirm and cancel actions reachable and wired", async () => {
    const user = userEvent.setup()
    const { onConfirm, onOpenChange } = renderDialog()

    await user.click(screen.getByRole("button", { name: "Confirm & Run" }))
    expect(onConfirm).toHaveBeenCalledOnce()

    await user.click(screen.getByRole("button", { name: "Cancel" }))
    expect(onOpenChange).toHaveBeenCalledWith(false, expect.anything())
  })

  it("omits optional preflight fields when the engine has not resolved them", () => {
    renderDialog({ workingDirectory: undefined, variableCount: undefined })

    expect(screen.queryByText("Working directory")).not.toBeInTheDocument()
    expect(screen.queryByText("Variables authorized")).not.toBeInTheDocument()
  })
})
