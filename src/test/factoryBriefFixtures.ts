/** A brief of the Factory (`FBR-factory-brief.md`) for the tests of its surface. */
import type { FactoryBrief } from "../types/factoryBrief";

export function factoryBrief(extra: Partial<FactoryBrief> = {}): FactoryBrief {
  return {
    since: "2026-12-20T09:00:00Z",
    focus: null,
    focusProposal: null,
    changed: [],
    running: [],
    waits: { counts: { blocks_work: 0, approvals: 0, merges: 0 }, first: [] },
    stuck: [],
    next: [],
    outside: [],
    reminders: { unplanned: 0, changedSincePlanned: 0, offHldSpecifications: 0, changeSets: [], notes: [], shelfDue: [] },
    setup: [],
    ...extra,
  };
}
