/** What the author asks about in a document, as the subject of the next message. */
import { beforeEach, describe, expect, it, vi } from "vitest";

import { readMessageSubject, setMessageSubject, withQuote } from "../../../state/messageSubject";
import { subjectRoutes } from "./subjectRoutes";

const PATH = "docs/HLD.md";
const onSubject = vi.fn();
const routes = subjectRoutes(PATH, onSubject);
const hunk = { proposalId: "p1", hunkId: "h1", path: PATH, position: 1, total: 2 };
const edit = { kind: "proposalHunk", proposalId: "p1", hunkId: "h1", artifactId: PATH, path: PATH };
const step = { id: "retry", label: "Retry" };

beforeEach(() => {
  setMessageSubject(null);
  onSubject.mockClear();
});

it.each([
  ["an edit with a title", () => routes.onDiscussHunk({ ...hunk, title: "Refunds in parts" }), { label: "HLD.md: Refunds in parts", attachment: edit }],
  ["an edit with no title", () => routes.onDiscussHunk({ ...hunk, title: null }), { label: "An edit in HLD.md", attachment: edit }],
  ["a step of a drawing", () => routes.onAskStep({ ...hunk, diagramName: "Payout flow", step }), { label: "Payout flow, Retry", attachment: { ...edit, step } }],
  ["a passage of a section", () => routes.onAskPassage?.({ quote: "60 days", section: "Refunds" }), { label: "Refunds, HLD.md", quote: { text: "60 days", from: "Refunds, HLD.md" } }],
  ["a passage above each heading", () => routes.onAskPassage?.({ quote: "60 days", section: null }), { label: "HLD.md", quote: { text: "60 days", from: "HLD.md" } }],
])("DSD-FR-OWCO, DSD-FR-NELW, DCR-FR-JGBZ, PCR-FR-LKWR: %s", (_name, act, subject) => {
  act();
  expect(readMessageSubject()).toEqual(subject);
  expect(onSubject).toHaveBeenCalledOnce();
});

describe("the text of a message with its passage", () => {
  const from = "Refunds, HLD.md";
  it.each([
    ["no subject", null, "Why?"],
    ["a passage of two lines", { label: "x", quote: { text: "One\nTwo", from } }, `> One\n> Two\n>\n> *${from}*\n\nWhy?`],
    ["a place with no passage", { label: "x", quote: { text: "", from } }, `> *${from}*\n\nWhy?`],
    ["a passage that is too long", { label: "x", quote: { text: "a".repeat(1300), from } }, `> ${"a".repeat(1200)}…\n>\n> *${from}*\n\nWhy?`],
  ])("DSD-FR-NELW, DSH-FR-ODRO: %s", (_name, subject, text) => {
    expect(withQuote("Why?", subject)).toBe(text);
  });
});
