/**
 * The answer of `open_factory_discussion` for the Dashboard conversation of a
 * project where nobody wrote yet (`FDS-factory-discussions.md` FDS-FR-ZIGT). The
 * Dashboard is the tab that opens with a project, so the `invoke` mock of each
 * suite that renders the shell gives this answer.
 */
import type { Discussion } from "../types";

export function emptyConversation(): Discussion {
  return {
    id: "floor-1",
    target: { kind: "factory", surface: "floor", subject: null },
    fragmentTarget: null,
    comments: [],
    resolved: false,
    createdAt: "2026-05-15T09:00:00Z",
    updatedAt: "2026-05-15T09:00:00Z",
  };
}
