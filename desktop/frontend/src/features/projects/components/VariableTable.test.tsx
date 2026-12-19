import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import type { CredentialService } from "@/features/credentials/service"
import type { EnvironmentVariable, ValidationIssue } from "../service"
import { VariableTable } from "./VariableTable"

const NOW = "2026-01-01T00:00:00.000Z"

function variable(overrides: Partial<EnvironmentVariable> = {}): EnvironmentVariable {
  return {
    id: "var_1",
    name: "API_TOKEN",
    sourceKind: "direct",
    sensitive: true,
    required: false,
    revision: 1,
    createdAt: NOW,
    updatedAt: NOW,
    empty: false,
    ...overrides,
  }
}

const referenceVariable: EnvironmentVariable = {
  ...variable(),
  id: "var_2",
  name: "DB_PASSWORD",
  sourceKind: "credentialReference",
  credentialId: "cred_prod_db",
  fieldKey: "password",
  required: true,
}

function renderTable(props: {
  variables?: EnvironmentVariable[]
  issues?: Map<string, ValidationIssue[]>
  onDuplicate?: (variable: EnvironmentVariable) => void
  credentialService?: CredentialService
  credentialNames?: ReadonlyMap<string, string | null>
  onOpenCredential?: (credentialId: string) => void
  onImport?: () => void
}) {
  return render(
    <VariableTable
      variables={props.variables ?? [variable(), referenceVariable]}
      issues={props.issues ?? new Map()}
      selected={new Set()}
      onSelectedChange={vi.fn()}
      onImport={props.onImport}
      onEdit={vi.fn()}
      onDuplicate={props.onDuplicate}
      onRemove={vi.fn()}
      onBulkRemove={vi.fn()}
      credentialService={props.credentialService}
      credentialNames={props.credentialNames}
      onOpenCredential={props.onOpenCredential}
    />,
  )
}

describe("VariableTable", () => {
  it("shows the referenced credential name and field, never a value", async () => {
    const metadata = vi.fn(async ({ reference }: { reference: { id: string } }) => ({
      id: reference.id,
      vaultId: "vault_1",
      name: "Production database",
      templateId: "database",
      tags: [],
      tagIds: [],
      createdAt: NOW,
      updatedAt: NOW,
      revision: 7,
    }))
    const list = vi.fn()
    const credentialService = {
      isBackendAvailable: () => true,
      metadata,
      list,
    } as unknown as CredentialService
    renderTable({ credentialService })
    expect(await screen.findByText("Production database")).toBeInTheDocument()
    // Resolved by id through metadata only; the alphabetical first page is
    // irrelevant and no credential content operation is used.
    expect(metadata).toHaveBeenCalledWith({ reference: { id: "cred_prod_db" } })
    expect(list).not.toHaveBeenCalled()
    expect(screen.getByText("password")).toBeInTheDocument()
    expect(screen.queryByText(/secret-canary/)).not.toBeInTheDocument()
  })

  it("shows an explicit unavailable state instead of the stored id when resolution fails", async () => {
    const credentialService = {
      metadata: vi.fn(async () => {
        throw new Error("not found")
      }),
    } as unknown as CredentialService
    renderTable({ credentialService })
    expect(await screen.findByText("Unavailable reference")).toBeInTheDocument()
    expect(screen.queryByText("cred_prod_db")).not.toBeInTheDocument()
  })

  it("navigates to the referenced credential from the source cell", async () => {
    const user = userEvent.setup()
    const onOpenCredential = vi.fn()
    renderTable({
      credentialNames: new Map([["cred_prod_db", "Production database"]]),
      onOpenCredential,
    })
    // Exactly one navigation button (the reference row); the direct row has none.
    expect(screen.getAllByRole("button", { name: /Open credential/ })).toHaveLength(1)
    await user.click(
      screen.getByRole("button", { name: "Open credential Production database" }),
    )
    expect(onOpenCredential).toHaveBeenCalledWith("cred_prod_db")
  })

  it("offers Open credential in the row menu for references only", async () => {
    const user = userEvent.setup()
    const onOpenCredential = vi.fn()
    renderTable({ onOpenCredential })
    await user.click(screen.getByRole("button", { name: "Actions for DB_PASSWORD" }))
    await user.click(await screen.findByRole("menuitem", { name: "Open credential" }))
    expect(onOpenCredential).toHaveBeenCalledWith("cred_prod_db")
  })

  it("filters by source and required flag, then clears back to all rows", async () => {
    const user = userEvent.setup()
    renderTable({})
    const trigger = screen.getByRole("combobox", { name: "Filter by source" })
    // The trigger reserves room for the longest label and keeps the full
    // label available even when the visible text has to truncate.
    expect(trigger).toHaveClass("w-48")
    expect(trigger).toHaveAttribute("title", "All sources")
    await user.click(trigger)
    // The select opens; while it is open the trigger tooltip is suppressed.
    const referencesOption = await screen.findByRole("option", { name: "Credential references" })
    expect(trigger).not.toHaveAttribute("title")
    await user.click(referencesOption)
    expect(screen.queryByText("API_TOKEN")).not.toBeInTheDocument()
    expect(screen.getByText("DB_PASSWORD")).toBeInTheDocument()
    expect(trigger).toHaveAttribute("title", "Credential references")
    expect(trigger.querySelector(".truncate")?.textContent).toBe("Credential references")

    await user.type(screen.getByRole("textbox", { name: "Search variables" }), "zzz-no-match")
    expect(screen.getByText("No variables match the current filters")).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Clear search and filters" }))
    expect(await screen.findByText("API_TOKEN")).toBeInTheDocument()
    expect(screen.getByText("DB_PASSWORD")).toBeInTheDocument()
    expect(trigger).toHaveAttribute("title", "All sources")
  })

  it("selects a source option with the keyboard", async () => {
    const user = userEvent.setup()
    renderTable({})
    const trigger = screen.getByRole("combobox", { name: "Filter by source" })
    trigger.focus()
    await user.keyboard("{Enter}")
    await screen.findByRole("option", { name: "Credential references" })
    expect(trigger).not.toHaveAttribute("title")
    await user.keyboard("{ArrowDown}{ArrowDown}{Enter}")
    expect(screen.queryByText("API_TOKEN")).not.toBeInTheDocument()
    expect(screen.getByText("DB_PASSWORD")).toBeInTheDocument()
    expect(trigger).toHaveAttribute("title", "Credential references")
  })

  it("keeps the source filter usable with 1000 rows", async () => {
    const user = userEvent.setup()
    const rows = Array.from({ length: 1000 }, (_, index) =>
      variable({
        id: `var_${index}`,
        name: `KEY_${index}`,
        sourceKind: index % 2 === 0 ? "direct" : "credentialReference",
        credentialId: index % 2 === 0 ? undefined : "cred_prod_db",
        fieldKey: index % 2 === 0 ? undefined : "password",
      }),
    )
    renderTable({ variables: rows })
    const trigger = screen.getByRole("combobox", { name: "Filter by source" })
    expect(trigger).toHaveClass("w-48")
    await user.click(trigger)
    await user.click(await screen.findByRole("option", { name: "Credential references" }))
    expect(screen.getByText("500 of 1000")).toBeInTheDocument()
    expect(trigger).toHaveAttribute("title", "Credential references")
  })

  it("sorts by name when the header is toggled", async () => {
    const user = userEvent.setup()
    renderTable({
      variables: [
        variable({ id: "a", name: "ZZLAST" }),
        variable({ id: "b", name: "AAFIRST" }),
      ],
    })
    const names = () =>
      screen
        .getAllByText(/^(AAFIRST|ZZLAST)$/)
        .map((element) => element.textContent)
    expect(names()).toEqual(["AAFIRST", "ZZLAST"])
    await user.click(screen.getByRole("button", { name: /Sort by Variable/ }))
    expect(names()).toEqual(["ZZLAST", "AAFIRST"])
  })

  it("offers duplicate from the row actions and hands over the variable", async () => {
    const user = userEvent.setup()
    const onDuplicate = vi.fn()
    renderTable({ onDuplicate })
    await user.click(screen.getByRole("button", { name: "Actions for API_TOKEN" }))
    await user.click(await screen.findByRole("menuitem", { name: /Duplicate/ }))
    await waitFor(() => expect(onDuplicate).toHaveBeenCalledOnce())
    expect(onDuplicate.mock.calls[0][0].name).toBe("API_TOKEN")
  })

  it("labels required-empty findings distinctly from broken references", () => {
    const issues = new Map<string, ValidationIssue[]>([
      [
        "API_TOKEN",
        [
          {
            variableName: "API_TOKEN",
            code: "required-empty",
            message: "required direct value is empty",
            severity: "error",
          },
        ],
      ],
    ])
    renderTable({ issues })
    expect(screen.getByText("required empty")).toBeInTheDocument()
  })

  it("offers only the secondary import action in the empty state, without the filter toolbar", async () => {
    const user = userEvent.setup()
    const onImport = vi.fn()
    renderTable({ variables: [], onImport })

    expect(screen.getByText("No variables in this environment")).toBeInTheDocument()
    expect(screen.queryByRole("textbox", { name: "Search variables" })).not.toBeInTheDocument()
    // The single Add variable action lives in the panel header above this
    // table: no add button here, only the secondary import path.
    expect(screen.queryByRole("button", { name: "Variable" })).not.toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "Add variable" })).not.toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Import .env" }))
    expect(onImport).toHaveBeenCalledOnce()
  })

  it("shows the filter toolbar without an add action when variables exist", async () => {
    renderTable({})

    expect(screen.getByRole("textbox", { name: "Search variables" })).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "Variable" })).not.toBeInTheDocument()
    expect(screen.queryByText("No variables in this environment")).not.toBeInTheDocument()
  })

  it("keeps narrow-container columns readable instead of letter-wrapping names", () => {
    const { container } = renderTable({})

    // The table keys responsive hiding to its own pane width, staged like
    // ProjectsInventory: Updated first, then Flags, then Value state.
    expect(screen.getByText("API_TOKEN")).toHaveClass("break-all")
    expect(screen.getByRole("columnheader", { name: /Value state/ })).toHaveClass(
      "hidden",
      "@min-[36rem]:table-cell",
      "whitespace-nowrap",
    )
    expect(screen.getByRole("columnheader", { name: /Flags/ })).toHaveClass(
      "hidden",
      "@min-[40rem]:table-cell",
      "whitespace-nowrap",
    )
    expect(screen.getByRole("columnheader", { name: /Updated/ })).toHaveClass(
      "hidden",
      "@min-[48rem]:table-cell",
      "whitespace-nowrap",
    )
    expect(container.firstElementChild).toHaveClass("@container")
  })
})
