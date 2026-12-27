/**
 * `?diagrams`: agent comments with a Mermaid fence, a CALM fence, and an
 * invalid fence (CMT-FR-QRFJ, CMT-FR-WFWM), and a panel with two `Diagram`
 * parts, one more in a `Modal`, and a `ChoiceCard` (ASF-FR-UZOH, ASF-FR-PDOK),
 * on the draft discussion `disc-1`, the Flow discussion `disc-flow-1`, the
 * thread `t-1`, and the Dashboard conversation. Off by default, because the comments change what other checks
 * measure.
 */
import { CALM_TEMPLATES } from "../../../../src/calm/templates";

const DISCUSSIONS = ["disc-1", "disc-flow-1", "t-1", "factory-floor-1"];
const DIRECT = "flowchart TD\n  web[Web shop] --> api[Order API]\n  api --> db[(Orders)]";
const QUEUED =
  "flowchart TD\n  web[Web shop] --> api[Order API]\n  api --> queue[[Queue]]\n  queue --> worker[Worker]\n  worker --> db[(Orders)]";
const WIDE =
  "flowchart LR\n  a[Author asks a question] --> b[Agent loads a skill] --> c[Agent writes a diagram] --> d[Backend stores the comment] --> e[Chat draws it]";
const TALL = `flowchart TD\n${Array.from({ length: 14 }, (_, i) => `  s${i}[Step ${i}] --> s${i + 1}[Step ${i + 1}]`).join("\n")}`;
const fence = (language: string, source: string) => `\n\n\`\`\`${language}\n${source}\n\`\`\`\n\n`;

export const DIAGRAM_SURFACE_PREFIX = "surf-diagrams-";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function diagramComments(id: string, author: unknown, at?: string): any[] {
  if (!DISCUSSIONS.includes(id)) return [];
  const row = (n: number, body: string, attachments: unknown[] = []) => ({
    id: `${id}-dg${n}`,
    author,
    body,
    quotes: [],
    attachments,
    createdAt: at ?? `2026-07-28T12:0${n}:00Z`,
  });
  const calm = CALM_TEMPLATES.find((t) => t.key === "flow")!.source;
  return [
    row(1, `The shop writes each order at once.${fence("mermaid", DIRECT)}Do you want a queue between them?`),
    row(2, `A wide one and a tall one.${fence("mermaid", WIDE)}${fence("mermaid", TALL)}`),
    row(3, `The same as a model.${fence("calm", calm)}`),
    row(4, `This one is broken.${fence("mermaid", "flowchart TD\n  A --> ]B[")}`),
    row(5, "Pick a design.", [{ kind: "agentSurface", surfaceId: `${DIAGRAM_SURFACE_PREFIX}${id}` }]),
  ];
}

export const DIAGRAM_COMPONENTS = [
  { id: "root", component: "Column", children: ["direct", "queued", "more", "pick"] },
  { id: "direct", component: "Diagram", kind: "mermaid", source: DIRECT, caption: "**A:** the API writes the order itself" },
  { id: "queued", component: "Diagram", kind: "mermaid", source: QUEUED, caption: "B: a worker writes the order from a queue" },
  { id: "more", component: "Modal", trigger: "more_btn", content: "more_body" },
  { id: "more_btn", component: "Button", child: "more_label", action: { event: { name: "noop" } } },
  { id: "more_label", component: "Text", text: "More detail" },
  { id: "more_body", component: "Diagram", kind: "mermaid", source: WIDE },
  {
    id: "pick",
    component: "ChoiceCard",
    question: "Which design do you want?",
    options: [
      { value: "direct", label: "A: direct write", description: "Fewer parts." },
      { value: "queued", label: "B: queue", description: "The shop stays fast." },
    ],
    action: { name: "choose_design" },
  },
];
