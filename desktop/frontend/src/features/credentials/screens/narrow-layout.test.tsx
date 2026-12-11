import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import type { CredentialDetails, CredentialField, CredentialSummary } from "../contracts"
import type { CredentialService } from "../service"
import { CredentialsScreen } from "./CredentialsScreen"

vi.mock("@/hooks/use-media-query", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/hooks/use-media-query")>()
  return {
    ...actual,
    useContainerMinWidth: () => false,
  }
})

const summary: CredentialSummary = {
  id: "item_1",
  vaultId: "vault_1",
  name: "Router admin",
  templateId: "login",
  tags: [],
  tagIds: [],
  createdAt: "2024-01-01T00:00:00.000Z",
  updatedAt: "2024-01-01T00:00:00.000Z",
  revision: 0,
}

const field: CredentialField = {
  id: "f1",
  key: "password",
  label: "Password",
  fieldType: "password",
  origin: "template",
  required: true,
  sensitive: true,
  repeatable: false,
  copyable: true,
  searchableLocally: false,
  showInPreview: false,
  copyPolicy: "confirm",
  revealPolicy: "confirm",
  reauthenticationPolicy: "never",
  exportPolicy: "never",
  sortOrder: 0,
  validation: { allowedSchemes: [] },
  valueState: { kind: "present", redacted: true, elementCount: 1 },
}

const details: CredentialDetails = {
  ...summary,
  templateVersion: 1,
  fields: [field],
  favorite: false,
  productionSensitive: true,
}

function makeService(): CredentialService {
  return {
    isBackendAvailable: () => true,
    status: vi.fn(async () => ({ locked: false, vaultId: "vault_1" })),
    unlock: vi.fn(),
    lock: vi.fn(async () => {}),
    list: vi.fn(async () => ({ items: [summary], total: 1, offset: 0, limit: 100 })),
    vaults: vi.fn(async () => []),
    get: vi.fn(async () => details),
    metadata: vi.fn(async () => summary),
    duplicateCheck: vi.fn(async () => []),
    create: vi.fn(),
    update: vi.fn(),
    rename: vi.fn(),
    remove: vi.fn(),
    duplicate: vi.fn(),
    revealField: vi.fn(async () => ({ kind: "secret", value: "x" }) as never),
    copyField: vi.fn(async () => {}),
    fieldAdd: vi.fn(),
    fieldUpdate: vi.fn(),
    fieldUpdateLabel: vi.fn(),
    fieldRemove: vi.fn(),
    fieldReorder: vi.fn(),
    validateDraft: vi.fn(async () => ({ valid: true, issues: [] })),
  }
}

describe("CredentialsScreen narrow layout", () => {
  it("mounts exactly one credential pane and returns to the list", async () => {
    const user = userEvent.setup()
    render(<CredentialsScreen service={makeService()} organizationSelection={{ kind: "all" }} />)

    await waitFor(() => expect(screen.getByText("Router admin")).toBeInTheDocument())
    expect(screen.getByRole("list", { name: "Credentials" })).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "Back to list" })).not.toBeInTheDocument()
    expect(screen.queryByText("Password")).not.toBeInTheDocument()

    await user.click(screen.getByText("Router admin"))
    await waitFor(() => expect(screen.getByText("Password")).toBeInTheDocument())
    expect(screen.getByRole("button", { name: "Back to list" })).toBeInTheDocument()
    expect(screen.queryByRole("list", { name: "Credentials" })).not.toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Back to list" }))
    expect(screen.getByRole("list", { name: "Credentials" })).toBeInTheDocument()
    expect(screen.queryByText("Password")).not.toBeInTheDocument()
  })
})
