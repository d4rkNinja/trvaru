import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { IncompleteInspectionAction } from "./components/IncompleteInspectionAction"
import type { OnboardingDraft } from "./contracts/form"
import { createMockOnboardingService } from "@/test/mock-onboarding-service"

const draft: OnboardingDraft = {
  mode: "create",
  additionalProfile: false,
  existingProfileIds: [],
  profileId: "default",
  storageType: "mongodb",
  localDataFile: "/tmp/trvaru/container.kvx",
  mongoDatabase: "trvaru",
  mongoDatabaseCollection: "databases",
  mongoVaultCollection: "vaults",
  mongoAllowInsecureTransport: false,
  postgresInputMode: "url",
  postgresSchema: "",
  postgresHost: "",
  postgresPort: "",
  postgresDatabase: "",
  postgresUsername: "",
  postgresSslMode: "prefer",
  postgresCaCertPath: "",
  postgresConnectTimeout: "",
  postgresAllowInsecureTransport: false,
  neonSchema: "",
  keyFile: "/tmp/trvaru/owner.key",
  recoveryFile: "/tmp/trvaru/recovery.kvx",
  vaultName: "Personal",
  recoveryAcknowledged: true,
  importArchive: "",
  importDestination: "",
  importCompleted: false,
}

describe("incomplete inspection action", () => {
  it("sends a MongoDB inspection URI once, clears it, and never browser-persists it", async () => {
    const inspectionSecret = "mongodb+srv://inspection-sentinel-94ca@example.invalid/trvaru"
    const service = createMockOnboardingService()
    const user = userEvent.setup()
    render(
      <IncompleteInspectionAction
        draft={draft}
        service={service}
        onUseDetected={vi.fn()}
        onStartFresh={vi.fn()}
      />,
    )

    const input = screen.getByLabelText("MongoDB connection URL for one-time inspection")
    await user.type(input, inspectionSecret)
    await user.click(screen.getByRole("button", { name: "Inspect incomplete setup" }))

    await waitFor(() => expect(service.inspectIncomplete).toHaveBeenCalledTimes(1))
    expect(service.inspectIncomplete).toHaveBeenCalledWith(
      expect.objectContaining({ databaseUrl: inspectionSecret }),
    )
    await waitFor(() => expect(input).toHaveValue(""))
    expect(
      await screen.findByText("Backend inspection: no incomplete setup found"),
    ).toBeInTheDocument()
    expect(document.body.innerHTML).not.toContain(inspectionSecret)
    expect(window.localStorage.length).toBe(0)
    expect(window.sessionStorage.length).toBe(0)
  })

  it("omits the server credential when left empty so backend uncertainty is explicit", async () => {
    const service = createMockOnboardingService()
    const user = userEvent.setup()
    render(
      <IncompleteInspectionAction
        draft={draft}
        service={service}
        onUseDetected={vi.fn()}
        onStartFresh={vi.fn()}
      />,
    )

    await user.click(screen.getByRole("button", { name: "Inspect incomplete setup" }))

    await waitFor(() => expect(service.inspectIncomplete).toHaveBeenCalledTimes(1))
    expect(service.inspectIncomplete).toHaveBeenCalledWith(
      expect.not.objectContaining({ databaseUrl: expect.anything() }),
    )
  })

  it("does not render a MongoDB URI input for local storage inspection", () => {
    const service = createMockOnboardingService()
    render(
      <IncompleteInspectionAction
        draft={{ ...draft, storageType: "local" }}
        service={service}
        onUseDetected={vi.fn()}
        onStartFresh={vi.fn()}
      />,
    )

    expect(
      screen.queryByLabelText("MongoDB connection URL for one-time inspection"),
    ).not.toBeInTheDocument()
  })

  it("offers the detected container, owner key, and recovery kit paths", async () => {
    const service = createMockOnboardingService()
    service.inspectIncomplete = vi.fn(async () => ({
      state: "incomplete" as const,
      retrySafe: true,
      artifacts: [
        {
          path: "/tmp/retained/container.kvx",
          artifactKind: "data-file",
          kind: "file",
          consistency: "consistent" as const,
        },
        {
          path: "/tmp/retained/owner.key",
          artifactKind: "owner-key-file",
          kind: "file",
          consistency: "consistent" as const,
        },
        {
          path: "/tmp/retained/recovery.kit",
          artifactKind: "recovery-kit",
          kind: "file",
          consistency: "unknown" as const,
        },
      ],
      guidance: ["Retained setup artifacts were found."],
    }))
    const onUseDetected = vi.fn()
    const onStartFresh = vi.fn()
    const user = userEvent.setup()
    render(
      <IncompleteInspectionAction
        draft={{ ...draft, storageType: "local" }}
        service={service}
        onUseDetected={onUseDetected}
        onStartFresh={onStartFresh}
      />,
    )

    await user.click(
      screen.getByRole("button", { name: "Inspect incomplete setup" }),
    )

    expect(await screen.findByText("/tmp/retained/container.kvx")).toBeInTheDocument()
    expect(screen.getByText("/tmp/retained/owner.key")).toBeInTheDocument()
    expect(screen.getByText("/tmp/retained/recovery.kit")).toBeInTheDocument()
    // The existing inspection result list stays visible.
    expect(screen.getByText("Backend inspection: incomplete setup found")).toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Use detected vault" }))

    expect(onUseDetected).toHaveBeenCalledTimes(1)
    expect(onUseDetected).toHaveBeenCalledWith({
      dataFile: "/tmp/retained/container.kvx",
      keyFile: "/tmp/retained/owner.key",
      recoveryFile: "/tmp/retained/recovery.kit",
    })
    expect(onStartFresh).not.toHaveBeenCalled()
  })

  it("offers no local prefill when only a remote database was detected", async () => {
    const service = createMockOnboardingService()
    service.inspectIncomplete = vi.fn(async () => ({
      state: "incomplete" as const,
      retrySafe: true,
      artifacts: [
        {
          path: "trvaru",
          artifactKind: "mongodb-database",
          kind: "database",
          consistency: "unknown" as const,
        },
      ],
      guidance: [],
    }))
    const user = userEvent.setup()
    render(
      <IncompleteInspectionAction
        draft={draft}
        service={service}
        onUseDetected={vi.fn()}
        onStartFresh={vi.fn()}
      />,
    )

    await user.click(
      screen.getByRole("button", { name: "Inspect incomplete setup" }),
    )

    expect(
      await screen.findByText(/remote database was detected/i),
    ).toBeInTheDocument()
    expect(
      screen.queryByRole("button", { name: "Use detected vault" }),
    ).not.toBeInTheDocument()
  })

  it("starts fresh without deleting retained files or calling any service mutation", async () => {
    const service = createMockOnboardingService()
    service.inspectIncomplete = vi.fn(async () => ({
      state: "incomplete" as const,
      retrySafe: true,
      artifacts: [
        {
          path: "/tmp/retained/container.kvx",
          artifactKind: "data-file",
          kind: "file",
          consistency: "consistent" as const,
        },
        {
          path: "/tmp/retained/owner.key",
          artifactKind: "owner-key-file",
          kind: "file",
          consistency: "consistent" as const,
        },
      ],
      guidance: [],
    }))
    const onUseDetected = vi.fn()
    const onStartFresh = vi.fn()
    const user = userEvent.setup()
    render(
      <IncompleteInspectionAction
        draft={{ ...draft, storageType: "local" }}
        service={service}
        onUseDetected={onUseDetected}
        onStartFresh={onStartFresh}
      />,
    )

    await user.click(
      screen.getByRole("button", { name: "Inspect incomplete setup" }),
    )
    await screen.findByRole("button", { name: "Start fresh with new locations" })
    await user.click(
      screen.getByRole("button", { name: "Start fresh with new locations" }),
    )

    expect(onStartFresh).toHaveBeenCalledTimes(1)
    expect(onUseDetected).not.toHaveBeenCalled()
    expect(service.pickFile).not.toHaveBeenCalled()
    expect(service.initialize).not.toHaveBeenCalled()
    expect(service.registerExisting).not.toHaveBeenCalled()
    expect(
      screen.getByText(/does not delete, move, or overwrite the retained files/i),
    ).toBeInTheDocument()
  })
})
