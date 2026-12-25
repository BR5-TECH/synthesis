/**
 * The act that ends the cause of a failure of a provider
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-XJOD). One map
 * for each surface that shows such a failure.
 */

/**
 * `sign_in` opens the browser, `price` and `check` ask what is missing in
 * place, `policy` shows what the role needs, and `edit` opens the settings of the provider.
 */
export type FixKind = "sign_in" | "price" | "check" | "policy" | "edit";

export interface ProviderFix {
  kind: FixKind;
  /** The text of the button. */
  label: string;
}

const EDIT: ProviderFix = { kind: "edit", label: "Edit" };
const CONFIRM_KEY: ProviderFix = { kind: "check", label: "Confirm the key" };

const FIXES: Record<string, ProviderFix | null> = {
  login_required: { kind: "sign_in", label: "Sign in again" },
  spend_not_confirmed: { kind: "price", label: "Confirm the price" },
  host_key_unconfirmed: CONFIRM_KEY,
  host_key_mismatch: CONFIRM_KEY,
  ssh_needs_approval: { kind: "check", label: "Approve the connection" },
  tool_missing: { kind: "check", label: "Install the tools" },
  ssh_auth_failed: { kind: "check", label: "Correct the sign-in" },
  ssh_key_locked: { kind: "check", label: "Enter the passphrase" },
  permission_missing: { kind: "policy", label: "Show the permissions" },
  // The project does not permit another machine, so no act on the provider helps.
  devcontainer_unsupported: null,
  codex_login_folder: null,
};

/** `null` where the author can do nothing about it at the provider. */
export function fixFor(code: string | null | undefined): ProviderFix | null {
  if (!code) return null;
  return code in FIXES ? FIXES[code] : EDIT;
}
