/** The connections of external agents (`EXA-external-agent-connections.md`). */

export interface ExternalConnection {
  id: string;
  name: string;
  createdAt: string;
  lastUsedAt: string | null;
}

/** EXA-FR-HMHO: `in_use` where another program has the saved port. */
export type ExternalPortState = "ok" | "in_use" | "unavailable";

export interface ExternalConnections {
  url: string | null;
  portState: ExternalPortState;
  savedPort: number | null;
  connections: ExternalConnection[];
}

/** EXA-FR-LORZ: the one answer that holds a token. */
export interface CreatedConnection {
  connection: ExternalConnection;
  token: string;
  url: string;
}
