// EXA-external-agent-connections.md, in memory. `?extport` starts with the
// saved port in use, and `?extnone` starts with no connection.
const query = () => new URLSearchParams(window.location.search);

const state = {
  savedPort: 52110,
  port: query().has("extport") ? 52999 : 52110,
  connections: query().has("extnone")
    ? []
    : [
        {
          id: "c1",
          name: "synthesis",
          createdAt: new Date(Date.now() - 9 * 86_400_000).toISOString(),
          lastUsedAt: new Date(Date.now() - 4 * 60_000).toISOString() as string | null,
        },
      ],
};

const view = () => ({
  url: `http://127.0.0.1:${state.port}/mcp`,
  portState: state.port === state.savedPort ? "ok" : "in_use",
  savedPort: state.savedPort,
  connections: state.connections.map((c) => ({ ...c })),
});

export function externalAgentsCommand(
  cmd: string,
  a: Record<string, any>,
): { value: Promise<unknown> } | null {
  switch (cmd) {
    case "list_external_connections":
      return { value: Promise.resolve(view()) };
    case "create_external_connection": {
      if (!/^[A-Za-z0-9_-]{1,40}$/.test(a.name)) return { value: Promise.reject("invalid_name") };
      if (state.connections.some((c) => c.name.toLowerCase() === a.name.toLowerCase()))
        return { value: Promise.reject("duplicate_name") };
      const connection = {
        id: `c${Date.now()}`,
        name: a.name,
        createdAt: new Date().toISOString(),
        lastUsedAt: null,
      };
      state.connections.push(connection);
      return {
        value: Promise.resolve({ connection, token: "0123456789abcdef".repeat(4), url: view().url }),
      };
    }
    case "remove_external_connection":
      state.connections = state.connections.filter((c) => c.id !== a.id);
      return { value: Promise.resolve(null) };
    case "save_current_external_port":
      state.savedPort = state.port;
      return { value: Promise.resolve(view()) };
    default:
      return null;
  }
}
