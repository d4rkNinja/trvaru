import type { OnboardingStepId } from "../contracts"

/**
 * Presentation copy for each onboarding step.
 *
 * The step contract keeps short stepper labels; these longer headings and
 * summaries are what the content column shows, so one title never repeats in
 * the stepper, a card header, and the page heading at the same time.
 */
export const ONBOARDING_STEP_COPY: Record<
  OnboardingStepId,
  { heading: string; summary: string }
> = {
  welcome: {
    heading: "Set up Trvaru",
    summary:
      "Create the encrypted vault that stores credentials and controls how projects and agents receive them.",
  },
  storage: {
    heading: "Choose storage",
    summary:
      "Store an encrypted container on this device, or use your own remote database (MongoDB, PostgreSQL, or Neon). Neither location holds readable secrets.",
  },
  security: {
    heading: "Protect the owner key",
    summary:
      "The master passphrase encrypts the owner key for this installation. Use a unique passphrase you can remember.",
  },
  vault: {
    heading: "Name your vault",
    summary:
      "Credentials and projects share this vault. You can add projects and more vaults after setup.",
  },
  recovery: {
    heading: "Configure recovery",
    summary:
      "A separate recovery kit and passphrase restore access if the master passphrase is lost. Store them apart from each other.",
  },
  review: {
    heading: "Review your configuration",
    summary:
      "Check the sanitized plan, then let the engine validate it and create the vault. Secrets are never displayed here.",
  },
  completion: {
    heading: "Setup result",
    summary:
      "Trvaru reports completion only after the engine verifies the owner key, encrypted database, recovery kit, and profile.",
  },
}

/** Existing-vault registration copy: same steps, honest verbs. */
export const ONBOARDING_EXISTING_STEP_COPY: Record<
  OnboardingStepId,
  { heading: string; summary: string }
> = {
  welcome: {
    heading: "Set up Trvaru",
    summary:
      "Register the encrypted vault you already initialized, so this device can open it. Nothing is created or overwritten.",
  },
  storage: {
    heading: "Locate the existing vault",
    summary:
      "Point to the encrypted container file (or remote database) of the vault you already initialized. It is only read, never rewritten.",
  },
  security: {
    heading: "Prove owner-key access",
    summary:
      "Give the original owner key file and its master passphrase. The engine verifies them during registration.",
  },
  vault: {
    heading: "Name this profile",
    summary:
      "Choose the profile id this device uses to reach the existing vault. The vault itself already exists and is not renamed.",
  },
  recovery: ONBOARDING_STEP_COPY.recovery,
  review: {
    heading: "Review your configuration",
    summary:
      "Check the sanitized plan, then register the existing vault. Secrets are never displayed here.",
  },
  completion: {
    heading: "Setup result",
    summary:
      "Trvaru reports completion only after the engine verifies your passphrase opens the owner key and that the key belongs to this vault.",
  },
}

/**
 * Import copy. Only the Storage step differs from existing-vault
 * registration: the copy for every later step comes from
 * `ONBOARDING_EXISTING_STEP_COPY` once the import completes and the draft
 * flips to `existing` (parenthetical aside, this record must stay
 * exhaustive so the copy lookup never breaks on the import mode itself).
 */
export const ONBOARDING_IMPORT_STEP_COPY: Record<
  OnboardingStepId,
  { heading: string; summary: string }
> = {
  ...ONBOARDING_EXISTING_STEP_COPY,
  welcome: {
    heading: "Set up Trvaru",
    summary:
      "Restore a vault from a Trvaru workspace export archive. The archive is verified and unpacked into a new folder, then registration proves your master passphrase. No existing vault is needed first.",
  },
  storage: {
    heading: "Import the workspace archive",
    summary:
      "Choose the export archive and a new folder for it. The engine verifies every archived file before unpacking, and refuses an occupied destination.",
  },
}
