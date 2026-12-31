/** The texts of the agents that send requests (`EXU-external-agents-settings.md`). */
import type { CreatedConnection } from "../types";

/** The code of a refusal. Every command of the section rejects with one. */
export const errorCode = (error: unknown): string =>
  typeof error === "string" ? error : error instanceof Error ? error.message : "unknown";

const FAILURES: Record<string, string> = {
  invalid_name: "Use 1 to 40 letters, digits, hyphens, or underscores.",
  duplicate_name: "Another connection or an agent has this name.",
  port_in_use: "Another program uses the port of Synthesis. Use a new port first.",
  endpoint_unavailable: "The connection service did not start. Start Synthesis again.",
  unknown_connection: "This connection does not exist any more.",
  store_failed: "The settings could not be saved.",
  no_project_open: "No project is open.",
};

/** EXU-FR-RAGG, EXU-FR-ANUS. */
export const failureText = (error: unknown): string =>
  FAILURES[errorCode(error)] ?? "The operation failed.";

/** EXU-FR-FOSH: `claude`, or `claude-2` and so on where it is taken. */
export function freeName(taken: readonly string[]): string {
  const used = new Set(taken.map((name) => name.toLowerCase()));
  let name = "claude";
  for (let n = 2; used.has(name); n += 1) name = `claude-${n}`;
  return name;
}

/** EXU-FR-PMYY. */
export const claudeCommand = ({ token, url }: CreatedConnection): string =>
  `claude mcp add --transport http synthesis ${url} --header "Authorization: Bearer ${token}"`;

/**
 * EXU-FR-AUQG: the entry of an app that speaks to its MCP servers over stdio.
 * `mcp-proxy` connects it to the endpoint. The token goes in the environment,
 * because other programs can read the arguments of a process.
 */
export const stdioConfig = ({ token, url }: CreatedConnection): string =>
  JSON.stringify(
    {
      mcpServers: {
        synthesis: {
          command: "uvx",
          args: ["mcp-proxy@0.15.3", "--transport", "streamablehttp", url],
          env: { API_ACCESS_TOKEN: token },
        },
      },
    },
    null,
    2,
  );
