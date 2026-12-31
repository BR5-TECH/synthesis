/** What a comment says in voice mode (`VOM-voice-mode.md` VOM-FR-XKTR). */
import { describe, expect, it } from "vitest";

import type { Comment } from "../types";
import { commentSpeech } from "./voiceSpeech";

const said = (agentId: string, body: string) =>
  commentSpeech({ id: "c1", author: { kind: "agent", agentId, handle: "sage" }, body } as Comment)
    ?.text;

describe("the speech of a comment", () => {
  it.each([
    ["a remote agent speaks its text", "remote:a1:sage", "The **port** is 1420.", "The port is 1420."],
    ["a remote spoken part wins", "remote:a1:sage", "Long text. <spoken>Short.</spoken>", "Short."],
    ["a local agent stays silent", "a1", "The **port** is 1420.", ""],
  ])("VOM-FR-XKTR, VOM-FR-VSCQ: with no spoken part, %s", (_, agentId, body, text) => {
    expect(said(agentId, body)).toBe(text);
  });
});
