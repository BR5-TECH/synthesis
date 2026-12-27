/**
 * The coding-agent CLIs that the application knows, in the order each list shows
 * them. This is the one list of the frontend: a new CLI is one row here. It
 * matches the registry of the backend (IMA-FR-FHPO), which
 * `src-tauri/src/tools/agent_exec/tests/cli_registry.rs` checks.
 */
export const CLI_VENDORS = [
  { id: "claude_code", name: "Claude Code", executable: "claude", canRun: true },
  { id: "codex", name: "Codex", executable: "codex", canRun: true },
  { id: "mistral_vibe", name: "Mistral Vibe", executable: "vibe", canRun: true },
  { id: "opencode", name: "OpenCode", executable: "opencode", canRun: false },
] as const;

export type CliVendorId = (typeof CLI_VENDORS)[number]["id"];

export function isCliVendor(id: string): id is CliVendorId {
  return CLI_VENDORS.some((vendor) => vendor.id === id);
}

/** The display name of a vendor, or its id where the vendor is not known. */
export function cliVendorName(id: string): string {
  return CLI_VENDORS.find((vendor) => vendor.id === id)?.name ?? id;
}

/** The program of a vendor's CLI, or its id where the vendor is not known. */
export function cliVendorExecutable(id: string): string {
  return CLI_VENDORS.find((vendor) => vendor.id === id)?.executable ?? id;
}
