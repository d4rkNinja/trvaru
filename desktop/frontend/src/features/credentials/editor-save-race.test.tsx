import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeAll, describe, expect, it, vi } from "vitest"

import { CredentialServiceError, type CredentialService } from "./service"
import type { CredentialDetails, CredentialField } from "./contracts"
import { CredentialEditor } from "./components/CredentialEditor"

beforeAll(() => {
  if (!("getAnimations" in Element.prototype)) {
    Object.defineProperty(Element.prototype, "getAnimations", {
      configurable: true,
      writable: true,
      value: () => [],
    })
  }
})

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
  id: "item_1",
  vaultId: "vault_1",
  name: "Router admin",
  templateId: "login",
  templateVersion: 1,
  fields: [field],
  tags: [],
  tagIds: [],
  createdAt: "2024-01-01T00:00:00.000Z",
  updatedAt: "2024-01-01T00:00:00.000Z",
  revision: 0,
  favorite: false,
  productionSensitive: true,
}

const addedField: CredentialField = {
  ...field,
  id: "f2",
  key: "field-added",
  label: "Recovery codes",
  fieldType: "recovery-code-list",
  origin: "custom",
  sortOrder: 1,
}

function makeService(overrides: Partial<CredentialService> = {}): CredentialService {
  return {
    isBackendAvailable: () => true,
    status: vi.fn(async () => ({ locked: false, vaultId: "vault_1" })),
    unlock: vi.fn(),
    lock: vi.fn(async () => {}),
    list: vi.fn(async () => ({ items: [], total: 0, offset: 0, limit: 100 })),
    vaults: vi.fn(async () => []),
    get: vi.fn(async () => details),
    metadata: vi.fn(),
    duplicateCheck: vi.fn(async () => []),
    create: vi.fn(),
    update: vi.fn(),
    rename: vi.fn(),
    remove: vi.fn(),
    duplicate: vi.fn(),
    revealField: vi.fn(),
    copyField: vi.fn(async () => {}),
    fieldAdd: vi.fn(),
    fieldUpdate: vi.fn(),
    fieldUpdateLabel: vi.fn(),
    fieldRemove: vi.fn(),
    fieldReorder: vi.fn(),
    validateDraft: vi.fn(async () => ({ valid: true, issues: [] })),
    ...overrides,
  }
}

async function stageNewField(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByLabelText("Add field of type"))
  await user.click(await screen.findByRole("option", { name: "Recovery codes" }))
}

describe("CredentialEditor save/discard race", () => {
  it("refuses to discard while a save is committing mutations", async () => {
    const user = userEvent.setup()
    let resolveUpdate: ((value: {
      credentialId: string
      credentialRevision: number
      vaultRevision: number
    }) => void) | null = null
    const update = vi.fn(
      () =>
        new Promise<{
          credentialId: string
          credentialRevision: number
          vaultRevision: number
        }>((resolve) => {
          resolveUpdate = resolve
        }),
    )
    const fieldAdd = vi.fn(async () => ({
      credentialId: "item_1",
      credentialRevision: 2,
      vaultRevision: 1,
    }))
    const get = vi.fn(async () => ({
      ...details,
      revision: 2,
      fields: [field, addedField],
    }))
    const onClose = vi.fn()
    const onSaved = vi.fn()
    render(
      <CredentialEditor
        open
        existing={details}
        service={makeService({ update, fieldAdd, get })}
        onClose={onClose}
        onSaved={onSaved}
      />,
    )
    await user.type(screen.getByLabelText("Password value"), "replacement-secret")
    await stageNewField(user)

    // Dirty close asks for confirmation, then a save starts from behind the
    // still-open confirmation (the destructive path must stay guarded).
    await user.click(screen.getByRole("button", { name: "Cancel" }))
    expect(screen.getByText("Discard unsaved changes?")).toBeInTheDocument()
    fireEvent.click(
      screen.getByRole("button", { name: "Save changes", hidden: true }),
    )
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Saving…", hidden: true }),
      ).toBeDisabled(),
    )
    const discard = screen.getByRole("button", { name: "Discard", hidden: true })
    expect(discard).toBeDisabled()
    fireEvent.click(discard)

    // The discard attempt changed nothing and issued no later mutation yet.
    expect(onClose).not.toHaveBeenCalled()
    expect(screen.getByText("Discard unsaved changes?")).toBeInTheDocument()
    expect(fieldAdd).not.toHaveBeenCalled()

    // Escape cannot bypass the guard either: it dismisses the confirmation,
    // then the editor close request is refused while saving.
    fireEvent.keyDown(document, { key: "Escape" })
    await waitFor(() =>
      expect(screen.queryByText("Discard unsaved changes?")).not.toBeInTheDocument(),
    )
    fireEvent.keyDown(document, { key: "Escape" })
    expect(screen.getByRole("heading", { name: "Edit credential" })).toBeInTheDocument()
    expect(onClose).not.toHaveBeenCalled()

    ;(resolveUpdate as ((value: {
      credentialId: string
      credentialRevision: number
      vaultRevision: number
    }) => void) | null)?.({
      credentialId: "item_1",
      credentialRevision: 1,
      vaultRevision: 1,
    })
    await waitFor(() => expect(fieldAdd).toHaveBeenCalledTimes(1))
    await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1))
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it("reconciles a partially committed edit so a retry never duplicates an added field", async () => {
    const user = userEvent.setup()
    let revision = 0
    const bump = () => ({
      credentialId: "item_1",
      credentialRevision: ++revision,
      vaultRevision: 1,
    })
    const update = vi.fn(async () => bump())
    const fieldAdd = vi.fn(async () => bump())
    let getCalls = 0
    const get = vi.fn(async () => {
      getCalls += 1
      if (getCalls === 1) {
        throw new CredentialServiceError({
          category: "internal",
          code: "INTERNAL",
          message: "details reload failed after field add",
        })
      }
      return { ...details, revision, fields: [field, addedField] }
    })
    const onSaved = vi.fn()
    render(
      <CredentialEditor
        open
        existing={details}
        service={makeService({ update, fieldAdd, get })}
        onClose={() => {}}
        onSaved={onSaved}
      />,
    )
    await stageNewField(user)
    await user.click(screen.getByRole("button", { name: "Save changes" }))
    expect(
      await screen.findByText("details reload failed after field add"),
    ).toBeInTheDocument()
    expect(fieldAdd).toHaveBeenCalledTimes(1)

    // Retry: the created field is now recorded with its stored identity.
    await user.click(screen.getByRole("button", { name: "Save changes" }))
    await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1))
    expect(fieldAdd).toHaveBeenCalledTimes(1)
  })
})
