import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import type { CredentialService } from "../service"
import {
  CredentialActionDialog,
  type CredentialActionRequest,
} from "./CredentialActionDialog"

const TARGET = { id: "cred_1", vaultId: "vault_1", name: "Database", revision: 3 }

function makeService(overrides: Partial<CredentialService> = {}): CredentialService {
  return {
    rename: vi.fn(async () => ({ credentialId: "cred_1", credentialRevision: 4, vaultRevision: 9 })),
    duplicate: vi.fn(async () => ({ credentialId: "cred_2", credentialRevision: 0, vaultRevision: 10 })),
    remove: vi.fn(async () => ({ credentialId: "cred_1", credentialRevision: 3, vaultRevision: 11 })),
    ...overrides,
  } as unknown as CredentialService
}

function renderDialog(
  action: CredentialActionRequest | null,
  service: CredentialService = makeService(),
) {
  const onClose = vi.fn()
  const onChanged = vi.fn()
  const onRemoved = vi.fn()
  render(
    <CredentialActionDialog
      action={action}
      service={service}
      onClose={onClose}
      onChanged={onChanged}
      onRemoved={onRemoved}
    />,
  )
  return { service, onClose, onChanged, onRemoved }
}

describe("CredentialActionDialog", () => {
  it("renders nothing interactive when closed", () => {
    renderDialog(null)
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument()
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument()
  })

  it("prefills the current name for rename and submits the revision precondition", async () => {
    const user = userEvent.setup()
    const { service, onChanged, onClose } = renderDialog({
      kind: "rename",
      target: TARGET,
    })
    const input = screen.getByLabelText("Name")
    expect(input).toHaveValue("Database")
    await user.clear(input)
    await user.type(input, "Primary database")
    await user.click(screen.getByRole("button", { name: "Rename credential" }))
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1))
    expect(service.rename).toHaveBeenCalledWith({
      reference: { id: "cred_1" },
      vaultId: "vault_1",
      expectedRevision: 3,
      newName: "Primary database",
    })
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it("disables rename submit for a blank name", async () => {
    const user = userEvent.setup()
    renderDialog({ kind: "rename", target: TARGET })
    const input = screen.getByLabelText("Name")
    await user.clear(input)
    expect(screen.getByRole("button", { name: "Rename credential" })).toBeDisabled()
  })

  it("prefills a copy name for duplicate and requires authorization flag", async () => {
    const user = userEvent.setup()
    const { service, onChanged } = renderDialog({
      kind: "duplicate",
      target: TARGET,
    })
    expect(screen.getByLabelText("Name")).toHaveValue("Database copy")
    await user.click(screen.getByRole("button", { name: "Duplicate credential" }))
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1))
    expect(service.duplicate).toHaveBeenCalledWith({
      reference: { id: "cred_1" },
      vaultId: "vault_1",
      newName: "Database copy",
      authorized: true,
    })
  })

  it("remove demands the exact credential name before enabling submit", async () => {
    const user = userEvent.setup()
    const { service, onRemoved } = renderDialog({ kind: "remove", target: TARGET })
    expect(screen.getByRole("alertdialog", { name: /Remove credential/ })).toBeInTheDocument()
    const input = screen.getByLabelText("Confirm name")
    const submit = screen.getByRole("button", { name: "Remove credential" })
    expect(submit).toBeDisabled()
    await user.type(input, "database")
    expect(submit).toBeDisabled()
    await user.type(input, "x")
    expect(submit).toBeDisabled()
    await user.clear(input)
    await user.type(input, "Database")
    expect(submit).toBeEnabled()
    await user.click(submit)
    await waitFor(() => expect(onRemoved).toHaveBeenCalledTimes(1))
    expect(service.remove).toHaveBeenCalledWith({
      reference: { id: "cred_1" },
      vaultId: "vault_1",
      expectedRevision: 3,
      confirmationName: "Database",
    })
  })

  it("surfaces a service failure inline and does not close or report success", async () => {
    const user = userEvent.setup()
    const service = makeService({
      rename: vi.fn(async () => {
        throw new Error("Revision conflict: the credential changed elsewhere.")
      }),
    })
    const { onChanged, onClose } = renderDialog(
      { kind: "rename", target: TARGET },
      service,
    )
    await user.click(screen.getByRole("button", { name: "Rename credential" }))
    expect(
      await screen.findByText(/Revision conflict/),
    ).toBeInTheDocument()
    expect(onChanged).not.toHaveBeenCalled()
    expect(onClose).not.toHaveBeenCalled()
    // Dialog stays open so the user can react.
    expect(screen.getByLabelText("Name")).toBeInTheDocument()
  })

  it("cancel closes without calling the service", async () => {
    const user = userEvent.setup()
    const { service, onClose } = renderDialog({ kind: "rename", target: TARGET })
    await user.click(screen.getByRole("button", { name: "Cancel" }))
    expect(onClose).toHaveBeenCalledTimes(1)
    expect(service.rename).not.toHaveBeenCalled()
  })

  it("remove cancel is the safe first choice in the alert dialog", async () => {
    const user = userEvent.setup()
    const { service, onClose } = renderDialog({ kind: "remove", target: TARGET })
    await user.click(screen.getByRole("button", { name: "Cancel" }))
    expect(onClose).toHaveBeenCalledTimes(1)
    expect(service.remove).not.toHaveBeenCalled()
  })
})
