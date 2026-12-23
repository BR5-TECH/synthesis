/**
 * The description editor of the issue view and its unsaved text
 * (`../../../specifications/ui/MIV-map-issue-view.md` MIV-FR-LENY, MIV-FR-PUEB
 * .. MIV-FR-LSAS, MIV-FR-SWZY).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../../test/flowMocks")).invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../../test/flowMocks")).listen,
}));

import { resetLogBufferForTest } from "../../logging";
import { resetToasts } from "../../state/toasts";
import { setItemDescription } from "../../state/flowDocument";
import { callsOf } from "../../test/flowCanvasHarness";
import { canvas, chooseIssueAction, clickItem, issueView, queryIssueView, viewDescriptionSource } from "../../test/flowFixtures";
import { resetListeners } from "../../test/flowMocks";
import { item, plan } from "../../test/flowPlanFixtures";
import {
  clearLensStores,
  deliveryBackend,
  fileSource,
  githubAnswer,
  githubSource,
  issueFacts,
  renderLens,
  settle,
  type DeliveryBackend,
} from "../../test/deliveryLensHarness";

const BODY = "Body of **T1**\n\n* one\n* two";
const DOC = plan([item("t1", "task", { description: BODY }), item("t2", "task")]);
const TRACKER = [issueFacts("t1", 51), issueFacts("t2", 53)];

let b: DeliveryBackend;

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  resetListeners();
  let doc = DOC;
  b = deliveryBackend(DOC, githubAnswer(DOC, { tracker: TRACKER }));
  b.plan = () => githubAnswer(doc, { tracker: TRACKER });
  b.apply = (edit) => {
    doc = setItemDescription(doc, "t1", String(edit.description));
    return githubAnswer(doc, { tracker: TRACKER });
  };
});

afterEach(() => {
  cleanup();
  clearLensStores();
});

async function open(id = "t1") {
  const r = await renderLens({ source: async () => githubSource() });
  await screen.findByTestId("flow-item-t1");
  await settle();
  clickItem(id);
  await screen.findByTestId("map-issue-view");
  await settle();
  return r;
}

const sent = () => callsOf(b, "apply_github_delivery_edit") as { edit: Record<string, unknown>; seen?: unknown }[];
const bar = () => within(issueView()).queryByTestId("miv-save-bar");
const press = (name: string) => fireEvent.click(within(bar()!).getByRole("button", { name }));
const type = (text: string) => fireEvent.change(viewDescriptionSource(), { target: { value: text } });
const question = () => screen.queryByRole("alertdialog", { name: "Discard unsaved changes?" });
const answer = (name: string) => fireEvent.click(within(question()!).getByRole("button", { name }));

describe("the description editor (MIV-FR-LENY, MIV-FR-PUEB, MIV-FR-DGAJ)", () => {
  it("MIV-FR-LENY, MIV-FR-PUEB: the text shows rich; to open the editor and to change its mode change no character", async () => {
    await open();
    expect(within(issueView()).getByTestId("flow-item-description-t1").querySelector("strong")).toHaveTextContent("T1");
    fireEvent.click(within(issueView()).getByRole("button", { name: "Edit description" }));
    const rich = within(issueView()).getByRole("textbox", { name: "Description" });
    expect(rich.querySelector("strong")).toHaveTextContent("T1");
    expect(bar()).toHaveTextContent("No changes yet");
    press("Source");
    expect(within(issueView()).getByRole("textbox", { name: "Description" })).toHaveValue(BODY);
    press("Source");
    expect(bar()).toHaveTextContent("No changes yet");
    press("Save to GitHub");
    expect(bar()).toBeNull();
    expect(sent()).toHaveLength(0);
  });

  it("MIV-FR-DGAJ: Ctrl+Enter saves once with the text that the author started from, and the editor closes when it lands", async () => {
    await open();
    type("New body");
    expect(bar()).toHaveTextContent("Unsaved changes");
    expect(bar()).not.toHaveTextContent("new approval");
    expect(sent()).toHaveLength(0);
    fireEvent.keyDown(viewDescriptionSource(), { key: "Enter", ctrlKey: true });
    await waitFor(() => expect(bar()).toBeNull());
    expect(sent()).toHaveLength(1);
    expect(sent()[0]).toMatchObject({
      edit: { kind: "set_description", itemId: "t1", description: "New body" },
      seen: { value: BODY },
    });
    expect(within(issueView()).getByTestId("flow-item-description-t1")).toHaveTextContent("New body");
  });

  it("MIV-FR-DGAJ, MIV-FR-ODWE: in a file plan the save writes the plan, and no text names GitHub", async () => {
    b = deliveryBackend(DOC);
    await renderLens({ source: async () => fileSource("plan.flow.md") });
    await screen.findByTestId("flow-item-t1");
    await settle();
    clickItem("t1");
    await screen.findByTestId("map-issue-view");
    type("New body");
    expect(bar()).not.toHaveTextContent("GitHub");
    press("Save");
    await waitFor(() => expect(bar()).toBeNull());
    expect(within(issueView()).getByTestId("flow-item-description-t1")).toHaveTextContent("New body");
    expect(sent()).toHaveLength(0);
  });

  it("MIV-FR-LSAS: a change of the text of an approved item says that it needs a new approval", async () => {
    b.on.get_factory_state = () => ({ items: [{ itemId: "t1", approval: "approved" }] });
    await open();
    type("New body");
    await waitFor(() => expect(bar()).toHaveTextContent("A new description needs a new approval."));
    press("Save to GitHub");
    await waitFor(() => expect(sent()).toHaveLength(1));
  });

  it("MIV-FR-PMCA: text typed while a save runs stays in the editor, and the next save starts from the saved text", async () => {
    const apply = b.apply;
    let land!: () => void;
    b.apply = (edit) => new Promise((resolve) => (land = () => resolve(apply(edit))));
    await open();
    type("First");
    press("Save to GitHub");
    await waitFor(() => expect(sent()).toHaveLength(1));
    type("First and more");
    land();
    await waitFor(() => expect(within(bar()!).getByRole("button", { name: "Save to GitHub" })).toBeEnabled());
    expect(viewDescriptionSource()).toHaveValue("First and more");
    press("Save to GitHub");
    await waitFor(() => expect(sent()).toHaveLength(2));
    expect(sent()[1]).toMatchObject({ edit: { description: "First and more" }, seen: { value: "First" } });
  });

  it("MIV-FR-QJDF: a token that cannot write is stated at the editor, and the text stays", async () => {
    b.apply = () => Promise.reject({ code: "github_write_forbidden", message: "x" });
    await open();
    type("New body");
    press("Save to GitHub");
    expect(await within(bar()!).findByRole("alert")).toHaveTextContent("This token cannot write to GitHub.");
    expect(viewDescriptionSource()).toHaveValue("New body");
  });

  it("MIV-FR-YFKK, MIV-FR-PMCA: Retry after a refused save sends the text of now", async () => {
    const apply = b.apply;
    b.apply = () => Promise.reject({ code: "github_unreachable", message: "GitHub is unreachable." });
    await open();
    type("First");
    press("Save to GitHub");
    await within(bar()!).findByRole("button", { name: "Retry" });
    type("First and more");
    b.apply = apply;
    press("Retry");
    await waitFor(() => expect(bar()).toBeNull());
    expect(sent()[1]).toMatchObject({ edit: { description: "First and more" }, seen: { value: BODY } });
  });

  it("MIV-FR-DGAJ: a refused save keeps the editor with its text and shows the reason; Cancel discards the text", async () => {
    b.apply = () => Promise.reject({ code: "github_unreachable", message: "GitHub is unreachable." });
    await open();
    type("New body");
    press("Save to GitHub");
    expect(await within(bar()!).findByRole("alert")).toHaveTextContent("GitHub is unreachable.");
    expect(viewDescriptionSource()).toHaveValue("New body");
    press("Cancel");
    expect(bar()).toBeNull();
    expect(within(issueView()).getByTestId("flow-item-description-t1")).toHaveTextContent("Body of T1");
  });

  it("MIV-FR-SWZY: Escape in the editor loses no text and closes no view", async () => {
    await open();
    type("New body");
    fireEvent.keyDown(viewDescriptionSource(), { key: "Escape" });
    expect(viewDescriptionSource()).toHaveValue("New body");
  });
});

describe("unsaved text (MIV-FR-PMCA)", () => {
  it.each<[string, () => void, string | null]>([
    ["Close", () => fireEvent.click(within(issueView()).getByRole("button", { name: "Close" })), null],
    ["Escape on the view", () => fireEvent.keyDown(issueView(), { key: "Escape" }), null],
    ["Next item", () => fireEvent.click(within(issueView()).getByRole("button", { name: "Next item" })), "t2"],
    ["a click on another item", () => clickItem("t2"), "t2"],
    ["Show on the map", () => chooseIssueAction("Show on the map"), null],
    [
      "a press on the empty canvas",
      () => {
        fireEvent.pointerDown(canvas(), { pointerId: 1, buttons: 1, clientX: 900, clientY: 900 });
        fireEvent.pointerUp(canvas(), { pointerId: 1, clientX: 900, clientY: 900 });
      },
      null,
    ],
  ])("MIV-FR-PMCA: %s asks first; Cancel keeps the text, and Discard goes on", async (_, leave, next) => {
    await open();
    type("New body");
    leave();
    await waitFor(() => expect(question()).not.toBeNull());
    answer("Cancel");
    expect(question()).toBeNull();
    expect(issueView()).toHaveAttribute("data-item", "t1");
    expect(viewDescriptionSource()).toHaveValue("New body");
    leave();
    await waitFor(() => expect(question()).not.toBeNull());
    answer("Discard");
    await waitFor(() => {
      if (next === null) expect(queryIssueView()).toBeNull();
      else expect(issueView()).toHaveAttribute("data-item", next);
    });
    expect(question()).toBeNull();
    expect(sent()).toHaveLength(0);
  });

  it("MIV-FR-PMCA: a save that lands while the question shows goes on with the action", async () => {
    const apply = b.apply;
    let land!: () => void;
    b.apply = (edit) => new Promise((resolve) => (land = () => resolve(apply(edit))));
    await open();
    type("New body");
    press("Save to GitHub");
    await waitFor(() => expect(sent()).toHaveLength(1));
    fireEvent.click(within(issueView()).getByRole("button", { name: "Next item" }));
    await waitFor(() => expect(question()).not.toBeNull());
    land();
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t2"));
    expect(question()).toBeNull();
  });

  it("MIV-FR-PMCA: with no change nothing asks, and a lens switch keeps the unsaved text", async () => {
    await open();
    fireEvent.click(within(issueView()).getByRole("button", { name: "Edit description" }));
    fireEvent.click(within(issueView()).getByRole("button", { name: "Next item" }));
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t2"));
    expect(question()).toBeNull();
    clickItem("t1");
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t1"));
    type("New body");
    const lens = () => within(screen.getByRole("radiogroup", { name: "Lens" }));
    fireEvent.click(lens().getByRole("radio", { name: "Specifications" }));
    await waitFor(() => expect(queryIssueView()).toBeNull());
    fireEvent.click(lens().getByRole("radio", { name: "Delivery" }));
    await screen.findByTestId("map-issue-view");
    expect(bar()).toHaveTextContent("Unsaved changes");
    press("Source");
    expect(within(issueView()).getByRole("textbox", { name: "Description" })).toHaveValue("New body");
  });
});
