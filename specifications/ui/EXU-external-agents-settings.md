# Connected agents settings

**Spec code:** `EXU`
**HLD:** KN-6, FA-21

## Intent
The group **Agents that send requests to Synthesis** of the **Remote agents** section of the Settings window (per `RAS-remote-agents-settings.md` RAS-FR-AWJB). Here the author connects an agent that runs outside the application, such as Claude Code in a terminal, to this project. The author gives the connection a name, copies one command or the connection data, and sees when the agent last used it. The group also says plainly what such an agent can do, and that the author gives each Go in the application.

## Functional requirements

### The list
1. **EXU-FR-JUZX** The setting `Connect an agent to this project` of the group has the note `Connect an agent outside Synthesis, such as Claude Code, to this project. It can send requests for new work, answer questions about them, and read the brief. You give each Go in Synthesis.`
2. **EXU-FR-IRRN** The group lists each connection of `list_external_connections`, in that order. A row shows the name, `Created <date>`, `Last used <relative time>` or `Not used yet`, and a `Remove` button.
3. **EXU-FR-JAJW** With no connection, the group shows `No agent is connected.` and the `Connect an agent` button.
4. **EXU-FR-APBT** The group reads the list again at each `external-connections-changed` event of its project.
5. **EXU-FR-UQTF** The group shows the line `Synthesis must run with this project open. Agents on this computer only.`

### Connect
6. **EXU-FR-FOSH** `Connect an agent` opens a dialog with a `Name` field that holds `claude`, or `claude-2` and so on where that name is taken. The hint under it is `Requests from this agent show this name.` `Create` calls `create_external_connection`.
7. **EXU-FR-RAGG** `invalid_name` shows `Use 1 to 40 letters, digits, hyphens, or underscores.` under the field, and `duplicate_name` shows `Another connection or an agent has this name.` The dialog stays open.
8. **EXU-FR-CTXY** After a success, the dialog shows the connection data in place of the field, with a choice of `Claude Code`, `Local command`, and `Other`. `Claude Code` is chosen first. Each value has a `Copy` button, and the focus is on the first one.
8. **EXU-FR-GPRM** `Local command` shows the text `For an app that starts its MCP servers with a command, such as Claude Desktop. Add this to the MCP configuration of the app. It uses mcp-proxy, which needs uv on this computer.` and one JSON value (EXU-FR-AUQG).
8. **EXU-FR-AUQG** The JSON value holds the server `synthesis` in `mcpServers`. Its command is `uvx` with the arguments `mcp-proxy@0.15.3`, `--transport`, `streamablehttp`, and the URL. The token is in its environment as `API_ACCESS_TOKEN`, and never in an argument or in the URL.
   - *Why:* Other programs can read the arguments of a process, and a URL goes into logs.
8. **EXU-FR-AMTG** `Other` shows the text `For an app that connects to an MCP server over HTTP.`, the `URL`, and the `Token`.
9. **EXU-FR-PMYY** The command is exactly `claude mcp add --transport http synthesis <url> --header "Authorization: Bearer <token>"`.
10. **EXU-FR-ATLD** The dialog shows `Copy this now. Synthesis does not show the token again.` The token leaves the memory of the window when the dialog closes.
11. **EXU-FR-ODPT** While the dialog shows the token, a click outside it does not close it. `Done` and `Escape` close it.

### Remove
12. **EXU-FR-SKKU** `Remove` opens a confirmation with the text `Remove <name>? The agent that uses it loses its access at once.` and the buttons `Cancel` and `Remove`. `Remove` calls `remove_external_connection`.

### The port
13. **EXU-FR-SBLD** While `port_state` is `in_use`, the group shows `Another program uses port <saved port>, so the connected agents cannot reach Synthesis. Close that program and start Synthesis again, or use a new port and connect each agent again.` and the button `Use a new port`, which calls `save_current_external_port`.
13. **EXU-FR-KVOR** `Connect an agent` is disabled while the notice of EXU-FR-SBLD shows, and it gets the focus when the notice goes away.
14. **EXU-FR-BCHN** While `port_state` is `unavailable` and a connection exists, the group shows `The connection service did not start. Start Synthesis again.`
15. **EXU-FR-ANUS** Each other failure shows its message as an inline error, and the list stays.

## UI contract boundary
- **Owned by the UI**: the layout, the default name, the texts, the command text, the clipboard, and the dialogs.
- **Delegated to backend (abstract)**: `list_external_connections`, `create_external_connection`, `remove_external_connection`, `save_current_external_port`, and the event `external-connections-changed`.

## Non-functional requirements
- The token is in no log record and in no stored state of the frontend.
- Each control is reachable with the keyboard, and each dialog returns the focus to the control that opened it.
