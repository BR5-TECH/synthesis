/**
 * The pure model of the roadmap proposal tab (`RMP-roadmap-proposal.md`) and
 * the parts of a feature body.
 */
import { describe, expect, it } from "vitest";

import { factoryState, gaps, hldIndex, plan } from "../../test/factoryFixtures";
import type { DeliverySource, MapPlanProposal, MapPlanRow, OrderRef } from "../../types";
import { parseFeatureBody, separateFactLines, splitScenarios } from "./featureBody";
import {
  acceptedItemId,
  approvalOf,
  cardState,
  coverageLine,
  coverageRows,
  decidedLine,
  featureCards,
  groupCards,
  issueUrl,
  planItemId,
  roadmapLabel,
} from "./roadmapModel";

const issue = (key: string, fields: Record<string, unknown>, over: Partial<MapPlanRow> = {}): MapPlanRow =>
  ({
    key,
    kind: "create_issue",
    state: "waiting",
    blockedBy: null,
    error: null,
    result: null,
    fields: { title: key, labels: [], ...fields },
    ...over,
  }) as MapPlanRow;

const proposal = (rows: MapPlanRow[], extra: Partial<MapPlanProposal> = {}): MapPlanProposal => ({
  id: "pp1",
  discussionId: "d1",
  commentId: "c1",
  createdAt: "2026-12-20T09:00:00Z",
  source: "file",
  rows,
  ...extra,
});

describe("feature cards", () => {
  it("RMP-FR-KLYF, MPR-FR-SDHR: a card lists the tasks of its package in their order, less the rejected ones", () => {
    const change = (key: string, after: OrderRef[], over: Partial<MapPlanRow> = {}): MapPlanRow =>
      ({ key, kind: "new_draft", state: "waiting", blockedBy: null, error: null, result: null, fields: { name: `Change ${key}`, body: "", parentRow: "F-1", after }, ...over }) as MapPlanRow;
    const [card, other] = featureCards([
      proposal([
        issue("F-1", {}),
        change("c3", [{ row: "c1" }, { item: "t9", name: "Ledger" }]),
        change("c1", [{ row: "c2" }]),
        change("c2", []),
        change("c4", [], { state: "rejected" }),
        issue("F-2", {}),
      ]),
    ]);
    expect(card.changes.map((c) => [c.name, c.after])).toEqual([
      ["Change c2", null],
      ["Change c1", "Change c2"],
      ["Change c3", "Change c1, Ledger"],
    ]);
    expect(other.changes).toEqual([]);
  });

  it("RMP-FR-BTBA: a card for each new or changed issue, with its ID, name, citations, and milestone", () => {
    const cards = featureCards([
      proposal([
        issue("F-1", { title: "Alerts", hld: ["FA-3"], milestone: { number: "m2", title: "GA" } }),
        { key: "M-9", kind: "create_milestone", state: "waiting", blockedBy: null, error: null, result: null, fields: { title: "RC", release: "R2" } },
        issue("F-2", { title: "Report", milestoneRow: "M-9" }),
        { key: "D-1", kind: "new_draft", state: "waiting", blockedBy: null, error: null, result: null, fields: { name: "x", body: "" } },
      ]),
    ]);
    expect(cards.map((c) => [c.label, c.name, c.cites, c.milestone])).toEqual([
      ["F-1", "Alerts", ["FA-3"], { kind: "plan", itemId: "m2", title: "GA" }],
      ["F-2", "Report", [], { kind: "row", key: "M-9", title: "RC", release: "R2" }],
    ]);
  });

  it("RMP-FR-YETW: the decision state of each row status", () => {
    expect(cardState(issue("a", {}))).toBe("to decide");
    expect(cardState(issue("a", {}, { state: "accepted" }))).toBe("accepted");
    expect(cardState(issue("a", {}, { state: "rejected" }))).toBe("rejected");
    expect(cardState(issue("a", {}, { state: "failed" }))).toBe("failed");
  });

  it("RMP-FR-AZRJ: the plan item of an accepted row, by the source of the proposal", () => {
    expect(planItemId(12, "issue", "github")).toBe("issue-12");
    expect(planItemId("f9", "issue", "file")).toBe("f9");
    expect(acceptedItemId(issue("a", {}, { state: "accepted", result: { issueNumber: 7 } }), "github")).toBe("issue-7");
    expect(acceptedItemId(issue("a", {}), "github")).toBeNull();
  });

  it("RMP-FR-VIBD, RMP-FR-VTJF: the approval of the plan item of an accepted card", () => {
    const state = factoryState();
    expect(approvalOf(state, "f1")).toBe("approved");
    expect(approvalOf(state, "f2")).toBe("not_approved");
    expect(approvalOf(state, "zz")).toBe("unknown");
    expect(approvalOf(null, "f1")).toBe("unknown");
  });
});

describe("groups and lines", () => {
  it("RMP-FR-JABO: by release, then by milestone in plan order; untouched milestones are context; new and no milestone follow", () => {
    const cards = featureCards([
      proposal([
        issue("F-1", { milestone: { number: "m2", title: "GA" } }),
        { key: "M-9", kind: "create_milestone", state: "waiting", blockedBy: null, error: null, result: null, fields: { title: "RC", release: "R1" } },
        issue("F-2", { milestoneRow: "M-9" }),
        issue("F-3", {}),
      ]),
    ]);
    const groups = groupCards(cards, plan(), new Map([["m1", "in_progress"]]));
    expect(groups.map((g) => [g.release, g.milestones.map((m) => [m.title, m.context, m.cards.map((c) => c.label)])])).toEqual([
      ["R1", [["Beta", true, []]]],
      [null, [["GA", false, ["F-1"]]]],
      ["R1", [["RC", false, ["F-2"]]]],
      [null, [["No milestone", false, ["F-3"]]]],
    ]);
    const beta = groups[0].milestones[0];
    expect(beta.state).toBe("in_progress");
    expect(beta.planFeatures).toBe(2);
  });

  it("RMP-FR-KSLV: the label names the one milestone of every pending card", () => {
    const one = featureCards([proposal([issue("a", { milestone: { number: "m2", title: "GA" } }), issue("b", { milestone: { number: "m2", title: "GA" } })])]);
    expect(roadmapLabel(one)).toBe("Roadmap proposal · GA");
    const two = featureCards([proposal([issue("a", { milestone: { number: "m2", title: "GA" } }), issue("b", { milestone: { number: "m1", title: "Beta" } })])]);
    expect(roadmapLabel(two)).toBe("Roadmap proposal");
    const none = featureCards([proposal([issue("a", {}, { state: "accepted" })])]);
    expect(roadmapLabel(none)).toBe("Roadmap proposal");
  });

  const none = { ...gaps(), unplanned: [] };
  const missing = { ...hldIndex(), files: hldIndex().files.map((f) => ({ ...f, missing: true })) };
  it.each([
    ["a gap", hldIndex(), gaps(), "1 gap in the HLD"],
    ["no gap after a check", hldIndex(), { ...none, checkedAt: "2026-12-20T09:00:00Z" }, "0 gaps in the HLD"],
    ["no gap and no check", hldIndex(), none, "No HLD check yet"],
    ["no HLD file", missing, gaps(), null],
    ["no gap analysis", hldIndex(), null, null],
  ])("RMP-FR-ZKNO: the coverage line with %s", (_case, index, data, line) => {
    expect(coverageLine(index, data)).toBe(line);
  });

  it("RMP-FR-ZKNO: the decision count", () => {
    const cards = featureCards([proposal([issue("a", {}), issue("b", {}, { state: "rejected" })])]);
    expect(decidedLine(cards)).toBe("1 of 2 decided");
  });

  it("RMP-FR-WVPE: each unplanned HLD part with the cards that link it, and none for a part with no link", () => {
    const cards = featureCards([proposal([issue("a", { hld: ["FA-3"] }), issue("b", { hld: ["FA-3"] }, { state: "rejected" })])]);
    const rows = coverageRows(hldIndex(), gaps(), cards);
    expect(rows.map((r) => [r.featureId, r.title, r.cards.map((c) => c.label)])).toEqual([["FA-3", "Alerts", ["a"]]]);
    expect(coverageRows(hldIndex(), { ...gaps(), unplanned: ["FA-2"] }, cards)[0].cards).toEqual([]);
    const titled = featureCards([proposal([issue("c", { hld: ["Alerts"] })])]);
    expect(coverageRows(hldIndex(), gaps(), titled)[0].cards).toHaveLength(1);
  });
});

const BODY = [
  "The author hands a project over.",
  "It continues.",
  "",
  "Value: work goes on",
  "After: F-31",
  "Open HLD decision: worker secrets",
  "",
  "### S1 Hand over",
  "",
  "```gherkin",
  "Feature: hand over",
  "Scenario: one",
  "  Given a",
  "Scenario: two",
  "  Given b",
  "```",
  "",
  "### S2 Take back",
  "",
  "```gherkin",
  "Scenario: three",
  "```",
  "",
  "## Qualities",
  "",
  "- Fast.",
  "",
  "## Open questions",
  "",
  "- One?",
  "- Two?",
].join("\n");

describe("feature body", () => {
  it("RMP-FR-BTBA: the summary line, the value, the item it waits for, and an open HLD decision", () => {
    const doc = parseFeatureBody(BODY);
    expect(doc.summaryLine).toBe("The author hands a project over. It continues.");
    expect(doc.value).toBe("work goes on");
    expect(doc.after).toBe("F-31");
    expect(doc.openDecision).toBe("worker secrets");
  });

  it("RMP-FR-UUAH: the stories with their scenario counts, the sections of More, and the counts of the footer", () => {
    const doc = parseFeatureBody(BODY);
    expect(doc.stories.map((s) => [s.id, s.title, s.scenarios])).toEqual([
      ["S1", "Hand over", 2],
      ["S2", "Take back", 1],
    ]);
    expect(doc.more.map((m) => [m.name, m.items])).toEqual([
      ["Qualities", 1],
      ["Open questions", 2],
    ]);
    expect(doc.scenarios).toBe(3);
    expect(doc.lines).toBe(BODY.split("\n").length);
  });

  it("RMP-FR-ZBFI: a Gherkin fence splits into one part for each scenario, numbered across the body", () => {
    const parts = splitScenarios("Intro\n```gherkin\nFeature: f\nScenario: a\n  Given x\nScenario: b\n```\nOutro", 4);
    expect(parts.map((p) => p.kind)).toEqual(["markdown", "scenario", "scenario", "markdown"]);
    expect(parts[1]).toEqual(expect.objectContaining({ index: 4, title: "a" }));
    expect(parts[1].text).toContain("Feature: f");
    expect(parts[2]).toEqual(expect.objectContaining({ index: 5, title: "b" }));
    // A fence with no scenario stays Markdown.
    expect(splitScenarios("```gherkin\nGiven x\n```").every((p) => p.kind === "markdown")).toBe(true);
  });
});

describe("the form of a feature body", () => {
  it("RMP-FR-KILY: a body in the form has its stories, its Scenario: lines, and its Value, After, and Open HLD decision lines", () => {
    const doc = parseFeatureBody(BODY);
    expect(doc.form).toBe(true);
    expect(doc.stories.map((s) => s.id)).toEqual(["S1", "S2"]);
    expect(doc.scenarios).toBe(3);
  });

  it("RMP-FR-KILY: a body with no ### S<n> heading shows as text, with no story or scenario count", () => {
    const text = ["Free text about the feature.", "", "## S1 Not a level 3 story", "", "```gherkin", "Scenario: x", "```", "", "Value: speed"].join("\n");
    const doc = parseFeatureBody(text);
    expect(doc.form).toBe(false);
    expect(doc.stories).toEqual([]);
    expect(doc.scenarios).toBe(0);
    expect(doc.summary).toEqual([{ kind: "markdown", text }]);
    expect(doc.summaryLine).toBe("Free text about the feature.");
    expect(doc.value).toBe("speed");
  });
});

describe("the issue of a feature", () => {
  it("RMP-FR-ISEC: Open stories of an issue opens the URL of the delivery source and the issue number", () => {
    const github: DeliverySource = {
      kind: "github",
      project: { nodeId: "p", title: "Plan", ownerLogin: "acme", number: 1, url: "" },
      repository: { host: "github.example.com", owner: "acme", name: "shop" },
      configuration: { state: "valid" } as never,
    };
    expect(issueUrl("issue-42", github)).toBe("https://github.example.com/acme/shop/issues/42");
    expect(issueUrl("issue-42", { ...github, repository: { host: "", owner: "acme", name: "shop" } })).toBe(
      "https://github.com/acme/shop/issues/42",
    );
    expect(issueUrl("f1", github)).toBeNull();
    expect(issueUrl("issue-42", { kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" })).toBeNull();
  });
});

describe("the fact lines of a feature body", () => {
  it("RMP-FR-KILY: the Value, After, and Open HLD decision lines stay paragraphs of their own, so Markdown does not join them", () => {
    const body = ["The checkout tokenizes the card.", "Value: no late answer", "After: f5", "Open HLD decision: FA-10", "", "### S1 Pay", "Text."].join("\n");
    const doc = parseFeatureBody(body);
    const summary = doc.summary.map((p) => p.text).join("\n");
    const paragraphs = summary.split(/\n\s*\n/).map((p) => p.trim()).filter(Boolean);
    expect(paragraphs).toEqual(["The checkout tokenizes the card.", "Value: no late answer", "After: f5", "Open HLD decision: FA-10"]);
    expect(doc.value).toBe("no late answer");
    expect(doc.after).toBe("f5");
    expect(doc.openDecision).toBe("FA-10");
  });

  it("RMP-FR-KILY: a fact line in a fence or in a list stays as it is", () => {
    const text = ["```gherkin", "Scenario: a", "Value: inside", "```", "- Value: an item", "- After: next"].join("\n");
    expect(separateFactLines(text)).toBe(text);
  });
});

