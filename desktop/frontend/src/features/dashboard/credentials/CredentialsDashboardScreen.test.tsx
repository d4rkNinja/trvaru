import { fireEvent, render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, describe, expect, it, vi } from "vitest"
import type { DashboardService } from "../service"
import { CredentialsDashboardScreen } from "./CredentialsDashboardScreen"
import { credentialsDashboard } from "../__fixtures__/dashboard"
import { CREDENTIALS_LAYOUT_KEY } from "../shared/customization"

function fakeService(overrides: Partial<DashboardService> = {}): DashboardService {
  return {
    credentialsDashboard: vi.fn(async () => credentialsDashboard),
    projectsDashboard: vi.fn(),
    ...overrides,
  } as unknown as DashboardService
}

describe("CredentialsDashboardScreen", () => {
  beforeEach(() => {
    localStorage.clear()
  })
  it("renders recorded metrics and rankings from the service", async () => {
    const service = fakeService()
    render(<CredentialsDashboardScreen service={service} vaultId="vault-1" vaultLabel="Work" />)
    expect((await screen.findAllByText("API key")).length).toBeGreaterThan(0)
    expect(screen.getByText("Credentials dashboard")).toBeInTheDocument()
    expect(screen.getByText("Work")).toBeInTheDocument()
    expect(screen.getByText("Not enough activity for a trend")).toBeInTheDocument()
    expect(screen.queryByText("Operation distribution")).not.toBeInTheDocument()
    expect(service.credentialsDashboard).toHaveBeenCalledWith(
      expect.objectContaining({ vaultId: "vault-1", bucket: "day" }),
    )
  })

  it("shows retention coverage and deep-links into Usage", async () => {
    const onOpenUsage = vi.fn()
    const service = fakeService()
    render(
      <CredentialsDashboardScreen
        service={service}
        vaultId="vault-1"
        onOpenUsage={onOpenUsage}
      />,
    )
    expect(await screen.findByText(/Retained 1 of 2,000 usage events/)).toBeInTheDocument()
    const buttons = await screen.findAllByRole("button", { name: /Open in Usage/i })
    expect(buttons.length).toBeGreaterThan(0)
    fireEvent.click(buttons[0])
    expect(onOpenUsage).toHaveBeenCalled()
  })

  it("persists widget visibility from the customize dialog locally", async () => {
    const service = fakeService()
    render(<CredentialsDashboardScreen service={service} vaultId="vault-1" />)
    const customize = await screen.findByRole("button", { name: /Customize dashboard/i })
    fireEvent.click(customize)
    const hide = await screen.findByRole("button", { name: /^Hide Field types$/i })
    fireEvent.click(hide)
    const stored = JSON.parse(localStorage.getItem(CREDENTIALS_LAYOUT_KEY) ?? "{}") as {
      hidden?: string[]
      order?: string[]
    }
    expect(stored.hidden?.length).toBe(1)
    expect(stored.order?.length).toBeGreaterThan(0)
  })

  it("uses a grammatical empty-state sentence for every activity filter", async () => {
    const user = userEvent.setup()
    const emptyDashboard = {
      ...credentialsDashboard,
      series: {
        ...credentialsDashboard.series,
        buckets: [
          {
            ...credentialsDashboard.series.buckets[0],
            events: 0,
            executions: 0,
            deliveries: 0,
            denied: 0,
            references: 0,
            reveals: 0,
            copies: 0,
          },
        ],
        totals: {
          ...credentialsDashboard.series.totals,
          events: 0,
          executions: 0,
          deliveries: 0,
          denied: 0,
          references: 0,
        },
        average: 0,
        peak: 0,
      },
    }
    render(
      <CredentialsDashboardScreen
        service={fakeService({ credentialsDashboard: vi.fn(async () => emptyDashboard) as never })}
        vaultId="vault-1"
      />,
    )
    expect(await screen.findByText("No activity recorded in this period.")).toBeInTheDocument()

    const expected: Array<[string, string]> = [
      [
        "Reveal",
        "No reveal events recorded in this period. Disclosure recording starts with this version, so earlier activity does not appear here.",
      ],
      [
        "Copy",
        "No copy events recorded in this period. Disclosure recording starts with this version, so earlier activity does not appear here.",
      ],
      ["Injection", "No injection events recorded in this period."],
      ["Denied", "No denied events recorded in this period."],
      ["All activity", "No activity recorded in this period."],
    ]
    for (const [option, sentence] of expected) {
      await user.click(screen.getByLabelText("Activity metric"))
      await user.click(await screen.findByRole("option", { name: option }))
      expect(await screen.findByText(sentence)).toBeInTheDocument()
    }
  })

  it("shows an honest error instead of placeholder data", async () => {
    const service = fakeService({
      credentialsDashboard: vi.fn(async () => {
        throw new Error("vault is locked")
      }),
    })
    render(<CredentialsDashboardScreen service={service} vaultId="vault-1" />)
    expect(await screen.findByText(/locked/i)).toBeInTheDocument()
    expect(screen.queryByText("API key")).not.toBeInTheDocument()
  })

  it("renders expiry, rotation, and source shares as distribution bars", async () => {
    const dashboard = {
      ...credentialsDashboard,
      sources: [
        { id: "desktop", label: "Desktop", executions: 6, deliveries: 6, denied: 0, references: 6 },
        { id: "agent", label: "Agent", executions: 3, deliveries: 3, denied: 0, references: 3 },
        { id: "unattributed", label: "Unattributed", executions: 1, deliveries: 0, denied: 0, references: 1 },
      ],
      series: {
        ...credentialsDashboard.series,
        totals: { ...credentialsDashboard.series.totals, executions: 10 },
      },
      expiry: { expired: 1, within7Days: 2, within30Days: 0, within90Days: 3, later: 0, noExpiry: 4, total: 10 },
      rotation: { overdue: 2, dueSoon: 1, current: 5, noInterval: 2, total: 10, intervalBased: true },
    }
    render(
      <CredentialsDashboardScreen
        service={fakeService({
          credentialsDashboard: vi.fn(async () => dashboard) as never,
        })}
        vaultId="vault-1"
      />,
    )
    // Sources: shares of the 10 recorded executions.
    const sources = await screen.findByRole("img", { name: /Executions by recorded source/ })
    expect(sources.getAttribute("aria-label")).toContain("Desktop: 6 (60%)")
    expect(sources.getAttribute("aria-label")).toContain("Unattributed: 1 (10%)")
    // Expiry buckets are inventory state: shares of the 10 active credentials.
    const expiry = await screen.findByRole("img", { name: /Active credentials by expiry bucket/ })
    expect(expiry.getAttribute("aria-label")).toContain("No expiry: 4 (40%)")
    expect(expiry.getAttribute("aria-label")).toContain("Expired: 1 (10%)")
    // Rotation readiness likewise divides the credential total.
    const rotation = await screen.findByRole("img", { name: /Rotation readiness/ })
    expect(rotation.getAttribute("aria-label")).toContain("Current: 5 (50%)")
  })
})
