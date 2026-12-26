/**
 * A client of version 2 of the ACP server of Synthesis, on the official SDK
 * (specifications/core/APS-acp-server.md). acpx speaks version 1 alone.
 *
 *   npm install
 *   node v2.mjs <project folder> <prompt> [<prompt> ...] [--surface <value>]
 *
 * It sends each prompt in one session, after the turn of the one before, and
 * prints each update as one line of JSON.
 */
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";

import * as acp from "@agentclientprotocol/sdk/experimental/v2";
import { createWebSocketStream } from "@agentclientprotocol/sdk/experimental/ws-client";
import WebSocket from "ws";

const args = process.argv.slice(2);
const at = args.indexOf("--surface");
const surface = at === -1 ? null : args.splice(at, 2)[1];
const [project, ...prompts] = args;
if (project === undefined || prompts.length === 0) {
  console.error("usage: node v2.mjs <project folder> <prompt> [<prompt> ...] [--surface <value>]");
  process.exit(64);
}

const file =
  process.env.SYNTHESIS_ACP_FILE ??
  join(homedir(), "Library/Application Support/synthesis/acp-server.json");
const { url, token } = JSON.parse(readFileSync(file, "utf8"));
const stream = createWebSocketStream(url, {
  WebSocket,
  headers: { Authorization: `Bearer ${token}` },
});

let idle = () => {};
const client = acp
  .client({ name: "synthesis-acp-probe" })
  .onNotification(acp.methods.client.session.update, ({ params }) => {
    console.log(JSON.stringify(params.update));
    if (params.update.sessionUpdate === "state_update" && params.update.state === "idle") idle();
  });

await client.connectWith(stream, async (ctx) => {
  await ctx.request(acp.methods.agent.initialize, {
    protocolVersion: acp.PROTOCOL_VERSION,
    info: { name: "synthesis-acp-probe", version: "1.0.0" },
  });
  const cwd = resolve(project);
  const { sessionId } = await ctx.request(acp.methods.agent.session.new, { cwd });
  if (surface !== null) {
    const choice = { sessionId, configId: "surface", type: "id", value: surface };
    await ctx.request(acp.methods.agent.session.setConfigOption, choice);
  }
  for (const text of prompts) {
    const ended = new Promise((done) => (idle = done));
    await ctx.request(acp.methods.agent.session.prompt, {
      sessionId,
      prompt: [{ type: "text", text }],
    });
    await ended;
  }
});
process.exit(0);
