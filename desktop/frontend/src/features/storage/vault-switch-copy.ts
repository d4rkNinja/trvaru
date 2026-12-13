/**
 * Confirmation copy for the two vault-switch paths. They are not the same
 * operation, so the wording must not be interchangeable: the Settings path
 * persists the profile default before the re-unlock, while the shell vault
 * switcher only scopes this session and leaves the saved default alone.
 */

/**
 * Settings > Vault Management switch. `vault_admin_use` selects the vault and
 * writes it to the profile registry as `default_vault_id` before the shell
 * locks and asks for the passphrase, so the default is already changed if the
 * user abandons the unlock.
 */
export function defaultVaultSwitchDescription(vaultName: string): string {
  return `Switching locks this workspace and immediately saves ${vaultName} as this profile's default vault, before you unlock it. You will need its master passphrase. The default stays changed even if you do not finish unlocking, and the current vault remains in the database unchanged.`
}

/**
 * Shell vault switcher. It locks the current session and passes the chosen
 * vault id to the next unlock; it never rewrites `default_vault_id`.
 */
export function sessionVaultSwitchDescription(vaultName?: string): string {
  const name = vaultName ?? "the selected vault"
  return `Switching locks the current session and scopes the next unlock to ${name}. You will need its master passphrase. This does not change the default vault saved for this profile, so a later unlock without a selection still uses that default. Unsaved edits are discarded.`
}
