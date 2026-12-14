import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { ExecutionReviewDialog } from "./ExecutionReviewDialog"

const LONG_EXECUTABLE = "C:\\Program Files\\Trvaru\\bin\\trvaru-runner.exe"
const LONG_ARGUMENTS = [
  "--from",
  "postgres://localhost:5432/legacy-database-with-a-very-long-name",
  "--to",
  "postgres://localhost:5432/current-database-with-an-even-longer-name",
  "--migration-token=header.payload.signature-value-that-keeps-going-for-a-while",
  "--batch-size",
  "250",
]
const LONG_DIRECTORY =
  "D:\\Codeverse\\credsmanger\\desktop\\frontend\\src\\features\\projects\\components\\deeply\\nested\\working-directory"
const ENVIRONMENTS = ["development", "staging", "production"]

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
      environments={ENVIRONMENTS}
      executable={LONG_EXECUTABLE}
      arguments={LONG_ARGUMENTS}
      workingDirectory={LONG_DIRECTORY}
      variableCount={12}
      onConfirm={onConfirm}
      {...overrides}
    />,
  )
  return { onOpenChange, onConfirm }
}

function rowValue(label: string): HTMLElement {
  const term = screen.getByText(label)
  const value = term.nextElementSibling
  if (!(value instanceof HTMLElement)) throw new Error(`Missing value for ${label}`)
  return value
}

function rowLabels(): (string | null)[] {
  return Array.from(document.querySelectorAll("dt")).map((node) => node.textContent)
}

describe("ExecutionReviewDialog", () => {
  it("shows the execution fields as separate rows in execution order", () => {
    renderDialog()

    expect(screen.getByRole("alertdialog", { name: "Confirm environment execution" })).toBeInTheDocument()
    expect(rowLabels()).toEqual([
      "Executable",
      "Arguments",
      "Working directory",
      "Environments",
      "Project",
      "Variables authorized",
    ])
    expect(screen.getByText("Demo")).toBeInTheDocument()
    expect(screen.getByText("12")).toBeInTheDocument()
    expect(screen.getByText(/does not authorize anything by itself/)).toBeInTheDocument()
  })

  it("keeps every argument in its own wrapping token", () => {
    renderDialog()

    const list = screen.getByRole("list", { name: "Arguments in execution order" })
    const items = within(list).getAllByRole("listitem")
    expect(items).toHaveLength(LONG_ARGUMENTS.length)
    items.forEach((item, index) => {
      expect(item).toHaveTextContent(LONG_ARGUMENTS[index])
    })
    // A long value wraps inside its own token instead of merging with the
    // next argument or being truncated.
    const longToken = within(items[4]).getByText(LONG_ARGUMENTS[4])
    expect(longToken).toHaveClass("whitespace-pre-wrap", "wrap-anywhere", "max-w-full")
    expect(longToken).not.toHaveClass("truncate")
  })

  it("renders a very long executable and working directory in full with wrapping", () => {
    renderDialog()

    for (const [label, expected] of [
      ["Executable", LONG_EXECUTABLE],
      ["Working directory", LONG_DIRECTORY],
    ] as const) {
      const value = rowValue(label)
      expect(value).toHaveTextContent(expected)
      const code = value.querySelector("code")
      expect(code).toHaveClass("whitespace-pre-wrap", "wrap-anywhere")
      expect(code).not.toHaveClass("truncate")
    }
  })

  it("lists multiple environments in the order the engine applies them", () => {
    renderDialog()

    const list = screen.getByRole("list", { name: "Environments in execution order" })
    expect(Array.from(list.querySelectorAll("code")).map((node) => node.textContent)).toEqual(ENVIRONMENTS)
    expect(list.textContent).toContain("→")
  })

  it("constrains the dialog to the viewport and pins the footer", () => {
    renderDialog()

    const content = screen.getByTestId("execution-review-content")
    expect(content).toHaveClass("flex", "flex-col", "max-h-[calc(100dvh-2rem)]", "overflow-y-hidden")
    expect(content).not.toHaveClass("overflow-y-auto")

    const body = screen.getByTestId("execution-review-body")
    expect(body).toHaveClass("min-h-0", "flex-1", "overflow-y-auto", "overflow-x-clip", "overscroll-contain")

    const header = screen.getByText("Confirm environment execution").closest('[data-slot="alert-dialog-header"]')
    const footer = screen.getByRole("button", { name: "Confirm & Run" }).closest('[data-slot="alert-dialog-footer"]')
    expect(header).toHaveClass("shrink-0")
    expect(footer).toHaveClass("shrink-0")
    expect(within(footer as HTMLElement).getByRole("button", { name: "Cancel" })).toBeInTheDocument()
  })

  it("keeps the confirm and cancel actions reachable and wired", async () => {
    const user = userEvent.setup()
    const { onConfirm, onOpenChange } = renderDialog()

    await user.click(screen.getByRole("button", { name: "Confirm & Run" }))
    expect(onConfirm).toHaveBeenCalledOnce()

    await user.click(screen.getByRole("button", { name: "Cancel" }))
    expect(onOpenChange).toHaveBeenCalledWith(false, expect.anything())
  })

  it("omits optional preflight fields and states empty lists explicitly", () => {
    renderDialog({ workingDirectory: undefined, variableCount: undefined, arguments: [], environments: [] })

    expect(screen.queryByText("Working directory")).not.toBeInTheDocument()
    expect(screen.queryByText("Variables authorized")).not.toBeInTheDocument()
    expect(screen.getAllByText("none")).toHaveLength(2)
  })

  it("shows environment names and the authorized count, never variable values", () => {
    renderDialog({ environments: ["production"], variableCount: 3 })

    const body = screen.getByTestId("execution-review-body")
    expect(within(body).getByText("production")).toBeInTheDocument()
    expect(within(body).getByText("3")).toBeInTheDocument()
    // The dialog receives no values, so no KEY=value assignment can render.
    expect(body.textContent).not.toMatch(/[A-Z][A-Z0-9_]*=/)
  })
})
