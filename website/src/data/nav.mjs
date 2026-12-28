/**
 * The sections of the site and the order of their pages (DOC-FR-YCUF). The
 * sidebar and the list of all pages on the home page both read it.
 */
export const SECTIONS = [
  ["Start", ["start/what-is-synthesis", "start/install", "start/first-change", "start/concepts"]],
  ["Set up", ["setup/ai-providers", "setup/coding-agents", "setup/agent-image", "setup/github", "setup/voice"]],
  [
    "Daily work",
    [
      "work/window",
      "work/write-a-change",
      "work/discuss-a-change",
      "work/implement-a-change",
      "work/review-and-merge",
      "work/editor-and-diagrams",
      "work/notes-and-documents",
      "work/terminals",
    ],
  ],
  [
    "Plan a product",
    ["plan/factory", "plan/roadmap", "plan/change-requests", "plan/decisions-and-limits", "plan/map", "plan/openspec"],
  ],
  [
    "Work on other computers",
    [
      "computers/executors",
      "computers/remote-environments",
      "computers/move-a-project",
      "computers/cloud-machines",
      "computers/networks",
    ],
  ],
  ["Extend", ["extend/agents", "extend/memory", "extend/skills", "extend/mcp-servers", "extend/external-agents"]],
  [
    "Reference",
    [
      "reference/settings",
      "reference/shortcuts",
      "reference/data-and-security",
      "reference/limits",
      "reference/troubleshooting",
    ],
  ],
];
