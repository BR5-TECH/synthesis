import { beforeEach, describe, expect, it } from "vitest";
import {
  forgetEverything,
  recallFilters,
  recallRun,
  rememberFilters,
  rememberRun,
} from "./graduationSelection";

/**
 * What the graduation section remembers between renders of itself
 * (GRH-FR-ODLT, GRH-FR-QVEX).
 *
 * Tested directly rather than only through the component, because the whole
 * point of this module is that it outlives the component: a bug here is a
 * reading position quietly lost, or one project's positions destroyed by
 * opening another, and neither shows up as a render that looks wrong.
 */

beforeEach(() => forgetEverything());

describe("the run each project was left reading (GRH-FR-ODLT)", () => {
  it("recalls nothing for a project it has never been told about", () => {
    expect(recallRun("/dev/acme")).toBeNull();
  });

  it("holds one run per project, independently", () => {
    rememberRun("/dev/acme", "run-a");
    rememberRun("/dev/notes", "run-b");
    expect(recallRun("/dev/acme")).toBe("run-a");
    expect(recallRun("/dev/notes")).toBe("run-b");
  });

  it("takes the latest run told for a project", () => {
    rememberRun("/dev/acme", "run-a");
    rememberRun("/dev/acme", "run-c");
    expect(recallRun("/dev/acme")).toBe("run-c");
  });
});

describe("the test seam", () => {
  it("drops what it holds", () => {
    rememberRun("/dev/acme", "run-a");
    forgetEverything();
    expect(recallRun("/dev/acme")).toBeNull();
  });
});

describe("the rail's filters, per project (GRH-FR-QVEX)", () => {
  it("recalls nothing for a project that has not been narrowed", () => {
    expect(recallFilters("/dev/acme")).toBeNull();
  });

  it("holds each project's view and text apart from every other's", () => {
    // GRH-FR-QVEX: one project's filters are never read for another, on the same
    // footing the selection is held on (GRH-FR-ODLT).
    rememberFilters("/dev/acme", { view: "archived", text: "overlay" });
    rememberFilters("/dev/other", { view: "in-flight", text: "" });

    expect(recallFilters("/dev/acme")).toEqual({
      view: "archived",
      text: "overlay",
    });
    expect(recallFilters("/dev/other")).toEqual({ view: "in-flight", text: "" });
    expect(recallFilters("/dev/never-opened")).toBeNull();
  });

  it("replaces what a project was narrowed by rather than merging it", () => {
    rememberFilters("/dev/acme", { view: "archived", text: "overlay" });
    rememberFilters("/dev/acme", { view: "all", text: "" });
    expect(recallFilters("/dev/acme")).toEqual({ view: "all", text: "" });
  });

  it("is dropped by the test seam like everything else held here", () => {
    // It is memory rather than storage: nothing here survives a relaunch.
    rememberFilters("/dev/acme", { view: "all", text: "x" });
    forgetEverything();
    expect(recallFilters("/dev/acme")).toBeNull();
  });
});
