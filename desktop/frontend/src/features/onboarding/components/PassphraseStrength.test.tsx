import { render, screen } from "@testing-library/react"
import { describe, expect, it } from "vitest"

import type {
  OnboardingPassphraseStrength,
  OnboardingValidationLifecycle,
} from "../contracts"
import { PassphraseStrength } from "./PassphraseStrength"

function strength(
  overrides: Partial<OnboardingPassphraseStrength> = {},
): OnboardingPassphraseStrength {
  return { score: 2, label: "fair", feedback: [], ...overrides }
}

function renderStrength(props: {
  status: OnboardingValidationLifecycle
  authoritative?: boolean
  strength?: OnboardingPassphraseStrength | null
  label?: string
}) {
  return render(
    <PassphraseStrength
      status={props.status}
      authoritative={props.authoritative ?? true}
      strength={props.strength ?? null}
      label={props.label}
    />,
  )
}

describe("PassphraseStrength", () => {
  it("shows a loading status while validation is pending", () => {
    renderStrength({ status: "pending" })
    expect(screen.getByRole("status")).toHaveTextContent("Checking passphrase")
    expect(screen.queryByText(/Backend validation|accepted the passphrase/i)).not.toBeInTheDocument()
  })

  it("shows idle guidance before any validation has run", () => {
    renderStrength({ status: "idle" })
    expect(
      screen.getByText("Strength feedback appears here after validation."),
    ).toBeInTheDocument()
  })

  it("never claims approval or rejection when strength is unavailable", () => {
    renderStrength({ status: "unavailable" })
    expect(screen.getByRole("status")).toHaveTextContent(/neither approval nor rejection/i)
  })

  it("explains authoritative invalid input without inventing strength details", () => {
    renderStrength({ status: "invalid", authoritative: true })
    expect(screen.getByRole("status")).toHaveTextContent(/strength details were not returned/i)
  })

  it("distinguishes preliminary invalid input from backend validation", () => {
    renderStrength({ status: "invalid", authoritative: false })
    expect(screen.getByRole("status")).toHaveTextContent(
      /Backend validation has not run/i,
    )
  })

  it("reports backend acceptance even when no strength details were returned", () => {
    renderStrength({ status: "valid" })
    expect(screen.getByRole("status")).toHaveTextContent(
      /accepted the passphrase but did not return strength/i,
    )
  })

  it("renders the label and feedback list from the engine result", () => {
    renderStrength({
      status: "valid",
      strength: strength({
        score: 1,
        label: "very-weak",
        feedback: ["Add another word.", "Avoid a dictionary phrase."],
      }),
    })
    expect(screen.getByText("very weak")).toBeInTheDocument()
    expect(screen.getByText("Add another word.")).toBeInTheDocument()
    expect(screen.getByText("Avoid a dictionary phrase.")).toBeInTheDocument()
  })

  it("colors meter segments by score band", () => {
    const { container, rerender } = renderStrength({
      status: "valid",
      strength: strength({ score: 0 }),
    })
    let segments = container.querySelectorAll("[aria-hidden='true'] span")
    // Weak scores use the destructive band for filled segments.
    expect(segments[0]?.className).toContain("bg-destructive")

    rerender(
      <PassphraseStrength status="valid" authoritative strength={strength({ score: 4 })} />,
    )
    segments = container.querySelectorAll("[aria-hidden='true'] span")
    expect(segments[0]?.className).toContain("bg-primary")
    expect(segments[4]?.className).toContain("bg-primary")
  })

  it("wraps feedback in a polite live region with a custom label", () => {
    renderStrength({ status: "idle", label: "Recovery strength" })
    const region = screen.getByTestId("passphrase-strength")
    expect(region).toHaveAttribute("aria-live", "polite")
    expect(region).toHaveTextContent("Recovery strength")
  })
})
