import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import { useState } from "react"
import { describe, expect, it, vi } from "vitest"

import type { CredentialSummary } from "@/features/credentials/contracts"
import type { OrganizationService, TagDetails } from "../contracts"
import {
  CredentialOrganizeDialog,
  type CredentialOrganizeRequest,
} from "./CredentialOrganizeDialog"

const prodTag: TagDetails = {
  id: "tag_prod",
  name: "prod",
  normalizedName: "prod",
  usageCount: 3,
  noteUsageCount: 0,
  revision: 1,
  createdAt: "2024-01-01T00:00:00.000Z",
  updatedAt: "2024-01-01T00:00:00.000Z",
}

interface EngineRecord {
  id: string
  name: string
  tags: string[]
  revision: number
}

function summary(record: EngineRecord): CredentialSummary {
  return {
    id: record.id,
    vaultId: "vault_1",
    name: record.name,
    templateId: "template_1",
    tags: [...record.tags],
    tagIds: [],
    createdAt: "2024-01-01T00:00:00.000Z",
    updatedAt: "2024-01-01T00:00:00.000Z",
    revision: record.revision,
  }
}

function engineFixture(): EngineRecord[] {
  return [
    { id: "c1", name: "Alpha", tags: [], revision: 1 },
    { id: "c2", name: "Bravo", tags: [], revision: 1 },
    { id: "c3", name: "Charlie", tags: [], revision: 1 },
    { id: "c4", name: "Delta", tags: [], revision: 1 },
    { id: "c5", name: "Echo", tags: [], revision: 1 },
  ]
}

function makeService(engine: EngineRecord[], rejectId: string) {
  const tagAssign = vi.fn(
    async (input: { credential: { id: string }; tags: string[]; expectedRevision?: number }) => {
      const record = engine.find((item) => item.id === input.credential.id)
      if (!record) throw new Error("unknown credential")
      if (record.id === rejectId) throw new Error("conflict: credential revision changed")
      if (record.revision !== input.expectedRevision) {
        throw new Error(
          `stale revision for ${record.name}: sent ${input.expectedRevision}, engine has ${record.revision}`,
        )
      }
      record.tags = Array.from(new Set([...record.tags, ...input.tags]))
      record.revision += 1
      return {
        tagId: "tag_prod",
        tagRevision: 2,
        vaultRevision: 10,
        affectedCredentials: 1,
        affectedNotes: 0,
      }
    },
  )
  const service = {
    isBackendAvailable: () => true,
    tagList: vi.fn(async () => [prodTag]),
    tagAssign,
    tagUnassign: vi.fn(),
  } as unknown as OrganizationService
  return { service, tagAssign }
}

function callsFor(tagAssign: ReturnType<typeof vi.fn>, id: string): number {
  return tagAssign.mock.calls.filter(
    (call) => (call[0] as { credential: { id: string } }).credential.id === id,
  ).length
}

function Harness({ service, engine }: { service: OrganizationService; engine: EngineRecord[] }) {
  const [request, setRequest] = useState<CredentialOrganizeRequest | null>({
    kind: "add-tags",
    items: engine.map(summary),
  })
  const [view, setView] = useState(() => engine.map((item) => ({ id: item.id, tags: [...item.tags] })))
  return (
    <>
      <ul aria-label="Displayed credential tags">
        {view.map((item) => (
          <li key={item.id} data-testid={`tags-${item.id}`}>
            {item.tags.join(",")}
          </li>
        ))}
      </ul>
      <button
        type="button"
        onClick={() => setRequest({ kind: "add-tags", items: engine.map(summary) })}
      >
        Open dialog
      </button>
      <CredentialOrganizeDialog
        request={request}
        service={service}
        onClose={() => setRequest(null)}
        onCompleted={() => setView(engine.map((item) => ({ id: item.id, tags: [...item.tags] })))}
      />
    </>
  )
}

async function chooseProdTag() {
  const input = screen.getByRole("combobox")
  fireEvent.focus(input)
  fireEvent.change(input, { target: { value: "prod" } })
  await screen.findByRole("option", { name: /prod/ })
  fireEvent.keyDown(input, { key: "ArrowDown" })
  fireEvent.keyDown(input, { key: "Enter" })
}

// The combobox popup stays mounted after selection and marks the rest of the
// dialog inert, so footer buttons are queried as hidden but still clickable.
function footerButton(name: string): HTMLElement {
  return screen.getByRole("button", { name, hidden: true })
}

describe("CredentialOrganizeDialog tag mutations", () => {
  it("reports a partial result, refreshes engine truth, and retries only failed credentials", async () => {
    const engine = engineFixture()
    const { service, tagAssign } = makeService(engine, "c3")
    render(<Harness service={service} engine={engine} />)

    await chooseProdTag()
    fireEvent.click(footerButton("Add tags"))

    const alert = await screen.findByText(/4 of 5 credentials updated/)
    expect(alert).toHaveTextContent("Alpha, Bravo, Delta, Echo")
    expect(alert).toHaveTextContent("Charlie")
    expect(alert).toHaveTextContent("conflict: credential revision changed")

    // The dialog stays open on a partial result instead of claiming success.
    expect(footerButton("Retry failed")).toBeInTheDocument()

    // Engine truth is refreshed for every credential that actually changed.
    await waitFor(() => {
      for (const id of ["c1", "c2", "c4", "c5"]) {
        expect(screen.getByTestId(`tags-${id}`)).toHaveTextContent("prod")
      }
    })
    expect(screen.getByTestId("tags-c3")).not.toHaveTextContent("prod")

    // First pass: each credential was attempted exactly once.
    for (const id of ["c1", "c2", "c3", "c4", "c5"]) expect(callsFor(tagAssign, id)).toBe(1)

    fireEvent.click(footerButton("Retry failed"))

    const retryAlert = await screen.findByText(/0 of 1 credentials updated/)
    expect(retryAlert).toHaveTextContent("Charlie")
    expect(retryAlert).not.toHaveTextContent("stale revision")
    // Only the failed credential is retried; succeeded ones are never re-sent
    // with their now-stale revisions.
    for (const id of ["c1", "c2", "c4", "c5"]) expect(callsFor(tagAssign, id)).toBe(1)
    expect(callsFor(tagAssign, "c3")).toBe(2)
  })

  it("closes and reports every credential when the whole batch succeeds", async () => {
    const engine = engineFixture()
    const { service, tagAssign } = makeService(engine, "")
    render(<Harness service={service} engine={engine} />)

    await chooseProdTag()
    fireEvent.click(footerButton("Add tags"))

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
    expect(tagAssign).toHaveBeenCalledTimes(5)
    for (const id of ["c1", "c2", "c3", "c4", "c5"]) {
      expect(screen.getByTestId(`tags-${id}`)).toHaveTextContent("prod")
    }
  })
})
