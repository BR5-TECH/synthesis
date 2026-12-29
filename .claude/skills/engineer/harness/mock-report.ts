/**
 * `?report`: agent comments with a document card (ASF-FR-AQSG), on the
 * discussions of `?diagrams` and in the Dashboard conversation: a long report
 * with diagrams and a table, a short one, and one in a panel that is sent. Off
 * by default.
 */
import { CALM_TEMPLATES } from "../../../../src/calm/templates";

const DISCUSSIONS = ["disc-1", "disc-flow-1", "t-1", "factory-floor-1"];
export const REPORT_SURFACE_PREFIX = "surf-report-";

const sections = Array.from({ length: 8 }, (_, i) =>
  [
    `## Area ${i + 1}: ${["Merge rule", "Remote computers", "Intake", "Dreams", "Export", "Voice", "Search", "Plan"][i]}`,
    "The requirements of this area have tests, and each test names the requirement that it proves. Two of them only prove that the rule is connected, which is what a higher layer is for.",
    "- The rules of the area stand in one specification.\n- One test covers each rule.\n  - A new case is a new row of its table.\n- No test depends on the speed of the machine.",
  ].join("\n\n"),
).join("\n\n");

const LONG = `---
title: Test coverage
owner: Gerald
---
# Test coverage of the Factory

The Factory has **84%** of its requirements under test. Three areas have gaps, and one of them can let a wrong merge through: the merge rule. Start there. See [the design](/docs/HLD.md) and \`specifications/core/MGD-merge-decision.md\`.

## How a change reaches main

\`\`\`mermaid
flowchart LR
  run[Run] --> checks[Check gate]
  checks --> review[Review]
  review --> rule{Merge rule}
  rule -->|passes| main[(main)]
  rule -->|asks| author[Author]
\`\`\`

![Two parts of the check](docs/img/check.png)

![An old picture](docs/img/missing.png) and ![Logo](https://example.com/logo.png)

## Findings

| Area | Requirements | Tested | Risk |
| --- | --- | --- | --- |
| Merge rule | 41 | 29 | High |
| Remote computers | 88 | 71 | Medium |
| Intake | 37 | 36 | Low |

## The parts

\`\`\`calm
${CALM_TEMPLATES.find((t) => t.key === "flow")!.source}
\`\`\`

\`\`\`rust
fn may_merge(change: &Change) -> bool {
    change.checks.all_green() && change.reviews >= 1
}
\`\`\`

${sections}

## What I recommend

1. Write the 12 tests of the merge rule first.
2. Then test the loss of the link to a remote computer.
`;

const SHORT = "Each of the four tasks is merged. Nothing waits for you.\n\n- Export\n- Voice";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function reportComments(id: string, author: unknown, at?: string): any[] {
  if (!DISCUSSIONS.includes(id)) return [];
  const row = (n: number, body: string, kind: string) => ({
    id: `${id}-rp${n}`,
    author,
    body,
    quotes: [],
    attachments: [{ kind: "agentSurface", surfaceId: `${REPORT_SURFACE_PREFIX}${kind}-${id}` }],
    createdAt: at ?? `2026-07-28T12:1${n}:00Z`,
  });
  return [
    row(1, "This week is done.", "short"),
    row(2, "Three areas have gaps. The merge rule is the one to do first.", "long"),
  ];
}

export function reportComponents(id: string) {
  const long = id.startsWith(`${REPORT_SURFACE_PREFIX}long`);
  return [
    {
      id: "root",
      component: "Document",
      title: long ? "Test coverage of the Factory" : "Week 52: what the Factory delivered, what waits, and what comes next in the plan",
      source: long ? LONG : SHORT,
    },
  ];
}
