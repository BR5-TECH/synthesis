// @vitest-environment jsdom
/**
 * INB-FR-XMNU: the entry ids of the agent notes and the follow-ups of a run.
 */
import { describe, expect, it } from "vitest";

import { entryElement, followUpEntryId, noteEntryId } from "./runEntries";

describe("run entries", () => {
  it("INB-FR-XMNU: a note and a follow-up have entry ids of their own kind", () => {
    expect(noteEntryId("n1")).toBe("note:n1");
    expect(followUpEntryId("f1")).toBe("follow_up:f1");
    expect(noteEntryId("f1")).not.toBe(followUpEntryId("f1"));
  });

  it("INB-FR-XMNU: the row of an entry is found by its id, and nothing is found where no row holds it", () => {
    const root = document.createElement("div");
    root.innerHTML = '<ul><li data-entry-id="note:n1"></li><li data-entry-id=\'follow_up:"f1"\'></li></ul>';
    expect(entryElement(root, "note:n1")).toBe(root.querySelector("li"));
    expect(entryElement(root, 'follow_up:"f1"')).toBe(root.querySelectorAll("li")[1]);
    expect(entryElement(root, "note:n9")).toBeNull();
    expect(entryElement(null, "note:n1")).toBeNull();
  });
});
