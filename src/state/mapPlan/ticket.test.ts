import { describe, expect, it } from "vitest";

import { createRow, proposal, ticketRef } from "../../test/mapPlanFixtures";
import type { CreateIssueFields, TicketRef } from "../../types";
import { rowRef } from "./derive";
import shared from "./ticket.cases.json";
import { ticketChanges, ticketLine } from "./ticket";

const row = (fields: Partial<CreateIssueFields> = {}, ticket: Partial<TicketRef> = {}) =>
  createRow("t", fields.title ?? "Export hangs", {}, { body: "It hangs.", type: "Bug", ticket: ticketRef(ticket), ...fields });

describe("a row that takes a ticket", () => {
  it("MPV-FR-XUMS: it has the number of the ticket, and shows each field that it changes against the ticket", () => {
    expect(rowRef(row())).toBe("#290");
    const changed = row(
      { title: "The export must end", type: "Task", body: "It must end.", labels: ["docs", "BUG"], parent: { issue: 2 }, hld: ["FA-1"], milestone: { number: 4, title: "M" } },
      { labels: ["bug"], parent: 1 },
    );
    expect(ticketChanges(changed).map((c) => [c.field, c.before, c.after])).toEqual([
      ["title", "Export hangs", "The export must end"],
      ["type", "Bug", "Task"],
      ["milestone", null, { number: 4, title: "M" }],
      ["parent", { issue: 1 }, { issue: 2 }],
      ["labels", ["bug"], ["bug", "docs"]],
      ["hld", [], ["FA-1"]],
      ["body", "It hangs.", "It must end."],
    ]);
    expect(ticketChanges(createRow("n", "New"))).toEqual([]);
  });

  // map_plan/ticket.rs reads the same cases, so the page shows what the accept writes.
  it.each(shared.cases as { name: string; ticket?: object; row?: object; changed: string[] }[])("MPR-FR-XTPU: what changes: $name", (one) => {
    const ticket = { ...shared.ticket, ...one.ticket } as TicketRef;
    const fields = { ...shared.row, ...one.row, ticket } as unknown as CreateIssueFields;
    expect(ticketChanges(createRow("t", fields.title, {}, fields)).map((c) => c.field)).toEqual(one.changed);
  });

  it.each([
    ["nothing changes", {}, {}, "github", null],
    ["the title and the text", { title: "New", body: "New." }, null, "github", { changes: "the title and the text", canKeep: true }],
    ["the Type alone, which the plan needs", { type: "Task" }, null, "github", { changes: "the Type", canKeep: false }],
    ["the author keeps the ticket", {}, { title: "New" }, "github", { changes: null, canKeep: true }],
    ["the author keeps the text, and the plan still writes its own", { hld: ["DC-2"] }, { title: "New", hld: ["DC-2"] }, "github", { changes: "the HLD line", canKeep: true }],
    ["a Flow plan changes no ticket", { title: "New" }, null, "file", null],
  ] as [string, Partial<CreateIssueFields>, Partial<CreateIssueFields> | null, "github" | "file", ReturnType<typeof ticketLine>][])("DPR-FR-AWMC, DPR-FR-YFJU: %s", (_, shown, agent, source, line) => {
    expect(ticketLine(proposal([], { source }), row(shown), row(agent ?? shown))).toEqual(line);
  });
});
