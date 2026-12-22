import { describe, expect, it } from "vitest";

import cases from "./citationMarkers.cases.json";
import { stripCitationMarkers } from "./citationMarkers";

// The backend test of the same rule reads the same rows
// (`src-tauri/src/agent_conversations/tests/citation_markers.rs`).
describe("stripCitationMarkers", () => {
  it("CVL-FR-VSSU: the shared rows are read", () => {
    expect(cases.length).toBeGreaterThanOrEqual(20);
  });

  it.each(cases)(
    "CVL-FR-VSSU, CMT-FR-AWIE: a span goes with the spaces before it, a lone character goes alone, and other text stays ($text)",
    ({ text, stripped }) => {
      expect(stripCitationMarkers(text)).toBe(stripped);
      // A second removal removes nothing more.
      expect(stripCitationMarkers(stripped)).toBe(stripped);
    },
  );
});
