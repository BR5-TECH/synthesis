import { describe, expect, it } from "vitest";

import cases from "./featureBody.cases.json";
import { parseFeatureBody, type TextPart } from "./featureBody";

const titles = (parts: readonly TextPart[]) => parts.flatMap((p) => (p.kind === "scenario" ? [p.title] : []));

describe("the form of a feature body", () => {
  // TCV-FR-NLBS: the backend gives each scenario its id from the same cases.
  it.each(cases)("RMP-FR-KILY: the surface and the backend read the same scenarios: $name", ({ body, scenarios }) => {
    const doc = parseFeatureBody(body);
    const inStories = doc.stories.flatMap((s) => titles(s.parts).map((title, i) => [`${s.id}.${i + 1}`, title]));
    const outside = [...doc.summary, ...doc.more.flatMap((m) => m.parts)];
    expect([...inStories, ...titles(outside).map((title, i) => [`S0.${i + 1}`, title])]).toEqual(scenarios);
  });
});
