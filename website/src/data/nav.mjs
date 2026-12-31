/**
 * The sections of the site and the order of their pages (DOC-FR-YCUF). The
 * sidebar and the list of all pages on the home page both read it.
 */
export const SECTIONS = [
  ["Start", ["start/what-is-synthesis", "start/install", "start/first-task", "start/concepts"]],
  ["Set up", ["setup/ai-providers", "setup/coding-agents", "setup/agent-image", "setup/github", "setup/voice"]],
  [
    "Daily work",
    [
      "work/window",
      "work/write-a-task",
      "work/discuss-a-task",
      "work/implement-a-task",
      "work/review-and-merge",
      "work/editor-and-diagrams",
      "work/notes-and-documents",
      "work/two-versions",
      "work/terminals",
    ],
  ],
  [
    "Plan a product",
    ["plan/factory", "plan/roadmap", "plan/tasks", "plan/decisions-and-limits", "plan/drift-check", "plan/map", "plan/openspec"],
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
  ["Extend", ["extend/agents", "extend/memory", "extend/skills", "extend/mcp-servers", "extend/external-agents", "extend/remote-agents"]],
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

/** The old address of each page that moved, and the page that it leads to (DOC-FR-RNKH). */
export const MOVED = [
  ["start/first-change", "start/first-task"],
  ["work/write-a-change", "work/write-a-task"],
  ["work/discuss-a-change", "work/discuss-a-task"],
  ["work/implement-a-change", "work/implement-a-task"],
  ["plan/change-requests", "plan/tasks"],
];
