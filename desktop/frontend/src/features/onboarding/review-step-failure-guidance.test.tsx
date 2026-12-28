import { render, screen } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import {
  createInitialOnboardingDraft,
  createInitialStepValidation,
  type OnboardingClientErrorCategory,
} from "./contracts"
import { ReviewStep } from "./steps/ReviewStep"
import { createMockOnboardingService } from "@/test/mock-onboarding-service"

const RAW_ENGINE_MESSAGE = "key file passphrase or binding is invalid"

function renderFailedRegistration(
  category: OnboardingClientErrorCategory,
  message = RAW_ENGINE_MESSAGE,
) {
  render(
    <ReviewStep
      draft={{ ...createInitialOnboardingDraft(), mode: "existing" }}
      preview={{ status: "idle", revision: 0, result: null, message: null }}
      validation={createInitialStepValidation()}
      backendPhase="available"
      initialization={{
        phase: "failed",
        message,
        errorCategory: category,
        result: null,
        cancellation: { phase: "idle", message: null },
      }}
      masterSecretPresent={false}
      recoverySecretPresent={false}
      remoteSecretPresent={false}
      canValidate={false}
      service={createMockOnboardingService()}
      onValidatePreview={async () => false}
      onNavigateToStep={() => true}
      onUseDetectedVault={vi.fn()}
      onStartFresh={vi.fn()}
    />,
  )
}

describe("review step registration failure guidance", () => {
  it("renders actionable guidance for an authentication failure and keeps the engine message", () => {
    renderFailedRegistration("authentication")

    expect(screen.getByText("Owner key could not be opened")).toBeInTheDocument()
    expect(screen.getByText(new RegExp(RAW_ENGINE_MESSAGE))).toBeInTheDocument()
    expect(
      screen.getByText(/master passphrase did not open this owner key file/i),
    ).toBeInTheDocument()
    expect(screen.getByText(/belongs to this container/i)).toBeInTheDocument()
  })

  it("renders actionable guidance for a profile id conflict", () => {
    renderFailedRegistration("conflict", "profile id is already registered")

    expect(screen.getByText("Profile id already registered")).toBeInTheDocument()
    expect(screen.getByText(/choose another profile id/i)).toBeInTheDocument()
  })

  it("renders actionable guidance when the owner key is not bound to the container", () => {
    renderFailedRegistration(
      "not-found",
      "key file is not bound to a database present in the selected storage",
    )

    expect(
      screen.getByText("Owner key is not bound to this container"),
    ).toBeInTheDocument()
    expect(screen.getByText(/both the container path/i)).toBeInTheDocument()
  })

  it("renders actionable guidance when the engine refuses the paths", () => {
    renderFailedRegistration("storage", "unsafe protected destination")

    expect(screen.getByText("The engine refused these paths")).toBeInTheDocument()
    expect(screen.getByText(/permissions/i)).toBeInTheDocument()
    expect(screen.getByText(/unsafe protected destination/i)).toBeInTheDocument()
  })
})
