import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import type { KeyStatus, SecurityService } from "./contracts"
import { SecurityScreen } from "./screens/SecurityScreen"

const crypto = {
  authenticatedEncryption: "XChaCha20-Poly1305",
  keyDerivation: "Argon2id",
  purposeDerivation: "HKDF-SHA256",
  revisionAuthentication: "HMAC-SHA256",
  integrityDigest: "SHA-256",
  randomness: "operating-system-csprng",
  keyBytes: 32,
  nonceBytes: 24,
  authenticationTagBytes: 16,
  argon2idSaltBytes: 32,
  hkdfSaltBytes: 32,
  argon2idMemoryKibRange: { minimum: 8192, maximum: 1048576 },
  argon2idPassesRange: { minimum: 1, maximum: 8 },
  argon2idParallelismRange: { minimum: 1, maximum: 4 },
  maximumEnvelopeCiphertextBytes: 1048576,
  databaseEnvelopeFormat: "trvaru-db-envelope-v1",
  ownerKeyFileVersions: [1, 2],
  revisionAnchorFormatVersion: 1,
}

const key = {
  profileId: "default",
  keyFile: "/test/config/profiles/default/owner.key",
  fileExists: true,
  fileProtected: true,
  formatVersion: 1,
  databaseId: "database-id",
  keySlotId: "key-slot-id",
  databaseBindingMatchesProfile: true,
  kdfMemoryKib: 65536,
  kdfPasses: 3,
  kdfParallelism: 1,
  kdfParametersSupported: true,
  armorValid: true,
  anchorFile: "/test/config/profiles/default/revision-anchor",
  anchorExists: true,
  anchorProtected: true,
  authentication: "not-run",
  warnings: [],
}

const verification = {
  key: {
    profileId: "default",
    databaseId: "database-id",
    keySlotId: "key-slot-id",
    formatVersion: 1,
    fileValidated: true,
    passphraseAuthenticated: true,
    bindingVerified: true,
    databaseAccessVerified: true,
    catalogVerified: true,
    vaultCount: 1,
    vaultsVerified: true,
    anchorVerified: true,
    databaseRevision: 2,
  },
  revisionAnchorVerified: true,
  catalogVerified: true,
  vaultsVerified: true,
  result: "verified",
}

function serviceMock(
  overrides: { key?: Partial<KeyStatus>; warnings?: string[]; keyWarnings?: string[] } = {},
): SecurityService {
  const effectiveKey = { ...key, ...overrides.key, warnings: overrides.keyWarnings ?? key.warnings }
  return {
    isBackendAvailable: () => true,
    status: vi.fn(),
    inspect: vi.fn(async () => ({
      status: {
        crypto,
        key: effectiveKey,
        integrityVerification: "not-run",
        warnings: overrides.warnings ?? [],
      },
      vaultIsolation: "vault keys are separated",
      keyHierarchy: "portable key wraps database key",
      inspectionAuthenticated: false,
    })),
    verify: vi.fn(async () => verification),
    cryptoInformation: vi.fn(async () => crypto),
    integrityStatus: vi.fn(),
    keyStatus: vi.fn(),
    keyVerify: vi.fn(),
    changePassphrase: vi.fn(),
    copyProtected: vi.fn(),
    createShare: vi.fn(),
  } as unknown as SecurityService
}

describe("SecurityScreen", () => {
  it("leads with the authenticated claim and keeps technical details collapsed by default", async () => {
    render(<SecurityScreen service={serviceMock()} />)
    expect(await screen.findByRole("heading", { name: /security/i })).toBeInTheDocument()
    // Two separate claims: authenticated vault integrity first, then the
    // unauthenticated structure summary.
    expect(await screen.findByText("Vault integrity not verified")).toBeInTheDocument()
    expect(screen.getByText("Unverified")).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Verify integrity" })).toBeEnabled()
    expect(screen.getByText("Structure looks valid")).toBeInTheDocument()
    expect(screen.getByText(/not proof of verification/i)).toBeInTheDocument()
    // Paths, identifiers, and KDF parameters are disclosed on request only.
    expect(screen.getByRole("button", { name: /show technical details/i })).toBeInTheDocument()
    expect(screen.queryByText(key.keyFile)).not.toBeInTheDocument()
    expect(screen.queryByText("Argon2id")).not.toBeInTheDocument()
  })

  it("shows unavailable structural states without inventing verification", async () => {
    const user = userEvent.setup()
    render(
      <SecurityScreen
        service={serviceMock({
          key: {
            ...key,
            fileProtected: false,
            armorValid: false,
            databaseBindingMatchesProfile: null,
            kdfMemoryKib: null,
            kdfPasses: null,
            kdfParallelism: null,
            kdfParametersSupported: false,
            anchorExists: false,
            anchorProtected: false,
            formatVersion: null,
            databaseId: null,
            keySlotId: null,
          },
          warnings: ["database revision anchor is missing", "database revision anchor is missing"],
          keyWarnings: ["database revision anchor is missing"],
        })}
      />,
    )
    expect(await screen.findByText("Structure is incomplete")).toBeInTheDocument()
    expect(screen.getAllByText("Unprotected").length).toBeGreaterThan(0)
    expect(screen.getAllByText("Unknown").length).toBeGreaterThan(0)
    expect(screen.getAllByText("Missing").length).toBeGreaterThan(0)
    expect(screen.getAllByText("Unreadable").length).toBeGreaterThan(0)
    expect(screen.queryByText(/null/)).not.toBeInTheDocument()
    expect(screen.getByText("Vault integrity not verified")).toBeInTheDocument()
    expect(screen.getAllByText("database revision anchor is missing")).toHaveLength(1)
    expect(screen.queryByText("Vault integrity verified")).not.toBeInTheDocument()

    const writeText = vi.fn(async () => undefined)
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    })
    await user.click(screen.getByRole("button", { name: /show technical details/i }))
    await user.click(screen.getByRole("button", { name: "Copy Key file path" }))
    expect(writeText).toHaveBeenCalledWith(key.keyFile)
    expect(await screen.findByRole("button", { name: "Key file path copied" })).toBeInTheDocument()
  })

  it("copies identifiers, paths, and KDF parameters from technical details", async () => {
    const user = userEvent.setup()
    const writeText = vi.fn(async () => undefined)
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    })
    render(<SecurityScreen service={serviceMock()} />)
    await user.click(await screen.findByRole("button", { name: /show technical details/i }))

    await user.click(screen.getByRole("button", { name: "Copy Database identifier" }))
    expect(writeText).toHaveBeenCalledWith(key.databaseId)
    await user.click(screen.getByRole("button", { name: "Copy KDF parameters" }))
    expect(writeText).toHaveBeenLastCalledWith(expect.stringContaining("3 passes"))
    await user.click(screen.getByRole("button", { name: "Copy Revision anchor path" }))
    expect(writeText).toHaveBeenLastCalledWith(key.anchorFile)
  })

  it("records an authenticated session verification only after a verified result", async () => {
    const service = serviceMock()
    const user = userEvent.setup()
    render(<SecurityScreen service={service} />)
    await user.click(await screen.findByRole("button", { name: "Verify integrity" }))
    await user.type(screen.getByLabelText("Owner key passphrase"), "correct horse passphrase")
    await user.click(screen.getAllByRole("button", { name: "Verify integrity" }).at(-1)!)
    expect((await screen.findAllByText("Vault integrity verified")).length).toBeGreaterThan(0)
    await user.click(screen.getAllByRole("button", { name: "Close" }).at(-1)!)
    expect(screen.getByText("Vault integrity verified")).toBeInTheDocument()
    expect(screen.getByText(/Ran .* in this session/)).toBeInTheDocument()
    expect(screen.getAllByText("Verified").length).toBeGreaterThan(0)
  })

  it("reports a failed authenticated result even when the engine result word says verified", async () => {
    const service = serviceMock()
    vi.mocked(service.verify).mockResolvedValueOnce({ ...verification, catalogVerified: false })
    const user = userEvent.setup()
    render(<SecurityScreen service={service} />)
    await user.click(await screen.findByRole("button", { name: "Verify integrity" }))
    await user.type(screen.getByLabelText("Owner key passphrase"), "correct horse passphrase")
    await user.click(screen.getAllByRole("button", { name: "Verify integrity" }).at(-1)!)

    expect((await screen.findAllByText("Vault integrity check failed")).length).toBeGreaterThan(0)
    expect(screen.queryByText("Vault integrity verified")).not.toBeInTheDocument()
    expect(screen.getByText("Failed")).toBeInTheDocument()
    expect(screen.getAllByText("Not verified").length).toBeGreaterThan(0)
  })

  it("explains an inspection without owner-key status and retries", async () => {
    const service = serviceMock()
    vi.mocked(service.inspect).mockResolvedValueOnce({ status: { key: null } } as never)
    const user = userEvent.setup()
    render(<SecurityScreen service={service} />)

    expect(await screen.findByText(/did not include owner-key status/)).toBeInTheDocument()
    expect(screen.queryByText("Structure inspection")).not.toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Retry" }))
    expect(await screen.findByText("Structure looks valid")).toBeInTheDocument()
  })

  it("sends verify passphrases only through the typed operation request", async () => {
    const service = serviceMock()
    const user = userEvent.setup()
    render(<SecurityScreen service={service} />)
    await user.click(await screen.findByRole("button", { name: "Verify integrity" }))
    await user.type(screen.getByLabelText("Owner key passphrase"), "correct horse passphrase")
    await user.click(screen.getAllByRole("button", { name: "Verify integrity" }).at(-1)!)
    await waitFor(() => expect(service.verify).toHaveBeenCalledWith({
      context: {},
      passphrase: "correct horse passphrase",
    }))
    expect((await screen.findAllByText("Vault integrity verified")).length).toBeGreaterThan(0)
    expect(screen.getByLabelText("Owner key passphrase")).toHaveValue("")
    expect(localStorage.getItem("correct horse passphrase")).toBeNull()
    expect(sessionStorage.getItem("correct horse passphrase")).toBeNull()
  })

  it("submits the verification form with Enter", async () => {
    const service = serviceMock()
    let resolveVerify: ((value: typeof verification) => void) | undefined
    vi.mocked(service.verify).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveVerify = resolve
        }),
    )
    const user = userEvent.setup()
    render(<SecurityScreen service={service} />)
    await user.click(await screen.findByRole("button", { name: "Verify integrity" }))
    const field = screen.getByLabelText("Owner key passphrase")
    await user.type(field, "correct horse passphrase{Enter}")
    expect(service.verify).toHaveBeenCalledTimes(1)
    expect(
      screen.getAllByRole("button", { name: "Verifying…" }).at(-1),
    ).toBeDisabled()
    resolveVerify?.(verification)
    expect((await screen.findAllByText("Vault integrity verified")).length).toBeGreaterThan(0)
  })

  it("does not submit verification with Enter when the passphrase is empty", async () => {
    const service = serviceMock()
    const user = userEvent.setup()
    render(<SecurityScreen service={service} />)
    await user.click(await screen.findByRole("button", { name: "Verify integrity" }))
    await user.type(screen.getByLabelText("Owner key passphrase"), "{Enter}")
    expect(service.verify).not.toHaveBeenCalled()
  })

  it("shows explicit broad-access warnings before share-key creation", async () => {
    const user = userEvent.setup()
    render(<SecurityScreen service={serviceMock()} />)
    await user.click(await screen.findByRole("button", { name: "Create share key" }))
    expect(await screen.findByText("Broad access warning")).toBeInTheDocument()
    expect(screen.getByText(/not fine-grained, not per-credential revocable/i)).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Create share key" })).toBeDisabled()
  })
})
