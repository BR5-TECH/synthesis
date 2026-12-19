import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));
// Swagger UI does not run in jsdom. The mock shows the title of the document it
// is given, so a test sees which buffer the API view renders.
vi.mock("./Editor/OpenApiSwagger", () => ({
  default: ({ spec }: { spec: { info?: { title?: string } } }) => {
    if (spec.info?.title === "Boom") throw new Error("renderer failed");
    return <div data-testid="swagger-mock">{spec.info?.title ?? "untitled"}</div>;
  },
}));

import { Editor } from "./Editor";
import { OPENAPI_SETTLE_MS, useOpenApiView } from "./Editor/OpenApiView";
import { EditSessionStore } from "../state/editSessions";
import { readOpenApi } from "../state/openApi";
import * as logging from "../logging";
import { resetLogBufferForTest } from "../logging";

const FILE = "api/openapi.yaml";
const SPEC = (title: string) =>
  `openapi: 3.0.3\ninfo:\n  title: ${title}\n  version: '1'\npaths:\n  /pets:\n    get:\n      responses:\n        '200':\n          description: ok\n`;
const SOURCE = SPEC("Pets");

/** Long enough for the settle delay on a slow runner. */
const SETTLE = { timeout: 3000 };

interface Backend {
  body: string;
  saves: string[];
}

function wireBackend(body: string): Backend {
  const backend: Backend = { body, saves: [] };
  invokeMock.mockImplementation(async (cmd: string, args: unknown) => {
    if (cmd === "load_artifact_contents_by_id") return { body: backend.body, checksum: "ck1" };
    if (cmd === "save_artifact_contents") {
      backend.saves.push((args as { body: string }).body);
      return { checksum: `ck-saved-${backend.saves.length}` };
    }
    if (cmd === "append_log_records") return undefined;
    return Promise.reject(new Error(`unexpected invoke ${cmd}`));
  });
  return backend;
}

let sessions: EditSessionStore;

function mount(
  body = SOURCE,
  props: { file?: string; readOnly?: boolean; artifactType?: "architecture" } = {},
) {
  const file = props.file ?? FILE;
  const backend = wireBackend(body);
  const view = render(
    <Editor
      artifactId={file}
      artifactName={file.split("/").pop()}
      artifactType={props.artifactType}
      sessions={sessions}
      readOnly={props.readOnly}
    />,
  );
  return { backend, view };
}

const toggle = () => screen.getByTestId("openapi-view-toggle");
const queryToggle = () => screen.queryByTestId("openapi-view-toggle");
const apiView = () => screen.queryByTestId("openapi-view");
const sourceBox = () => document.querySelector(".editor__source-wrap") as HTMLElement;
const textarea = () => document.querySelector("textarea.editor__source") as HTMLTextAreaElement;

function type(text: string) {
  act(() => {
    fireEvent.change(textarea(), { target: { value: text } });
  });
}

beforeEach(() => {
  invokeMock.mockReset();
  wireBackend(SOURCE);
  resetLogBufferForTest();
  sessions = new EditSessionStore();
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("the OpenAPI tab", () => {
  it("OAV-FR-BMQE, OAV-FR-PLTS: an OpenAPI file opens on the API view of its buffer", async () => {
    mount();
    expect(await screen.findByTestId("swagger-mock", undefined, SETTLE)).toHaveTextContent("Pets");
    expect(apiView()).toBeInTheDocument();
    expect(sourceBox()).toHaveStyle({ display: "none" });
  });

  it("OAV-FR-KDWT: a JSON OpenAPI file opens on the API view", async () => {
    mount(JSON.stringify({ swagger: "2.0", info: { title: "Legacy", version: "1" }, paths: {} }), {
      file: "swagger.JSON",
    });
    expect(await screen.findByTestId("swagger-mock", undefined, SETTLE)).toHaveTextContent("Legacy");
  });

  it("OAV-FR-VGZC, OAV-FR-CDKI: the toggle switches the views and changes no byte", async () => {
    const { backend } = mount();
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    expect(toggle()).toHaveAccessibleName("Show OpenAPI source");
    expect(toggle()).toHaveAttribute("title", "Show OpenAPI source");
    fireEvent.click(toggle());
    expect(apiView()).toBeNull();
    expect(sourceBox()).not.toHaveStyle({ display: "none" });
    expect(toggle()).toHaveAccessibleName("Show API view");
    expect(toggle()).toHaveAttribute("title", "Show API view");
    fireEvent.click(toggle());
    expect(await screen.findByTestId("swagger-mock", undefined, SETTLE)).toBeInTheDocument();
    expect(screen.queryByText("● unsaved")).toBeNull();
    await act(async () => {
      await sessions.flush(FILE, { force: true });
    });
    expect(backend.saves).toEqual([SOURCE]);
  });

  it("OAV-FR-VGZC: the toggle is a button that the keyboard can reach", async () => {
    mount();
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    const button = toggle();
    expect(button.tagName).toBe("BUTTON");
    button.focus();
    expect(document.activeElement).toBe(button);
    expect(button).not.toHaveAttribute("tabindex", "-1");
  });

  it("ESH-FR-LKNM, OAV-FR-VGZC: an OpenAPI tab has the API / Source toggle and no editing-mode toggle", async () => {
    mount();
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    expect(screen.queryByTestId("editor-mode-toggle")).toBeNull();
    expect(screen.queryByTestId("architecture-view-toggle")).toBeNull();
    expect(toggle()).toBeInTheDocument();
  });

  it("ESH-FR-SSDV, OAV-FR-KDWT: a YAML file that is not OpenAPI has no toggle and no API view", async () => {
    mount("name: build\nsteps: []\n", { file: "ci.yml" });
    await waitFor(() => expect(sourceBox()).toBeInTheDocument());
    expect(queryToggle()).toBeNull();
    expect(apiView()).toBeNull();
  });

  it("OAV-FR-RXHN: a Markdown file whose text is OpenAPI keeps the Markdown surfaces", async () => {
    mount(SOURCE, { file: "notes.md" });
    await screen.findByTestId("editor-mode-toggle");
    expect(queryToggle()).toBeNull();
    expect(apiView()).toBeNull();
  });

  it("ESH-FR-SSDV: an Architecture artifact gets no API view, whatever its text", async () => {
    mount(JSON.stringify({ openapi: "3.0.0", info: { title: "X", version: "1" }, paths: {} }), {
      file: "system.calm.json",
      artifactType: "architecture",
    });
    await screen.findByTestId("architecture-view-toggle");
    expect(queryToggle()).toBeNull();
  });

  it("OAV-FR-PLTS: an empty file opens on the Source view, and a buffer that becomes OpenAPI gets the toggle and stays on Source", async () => {
    mount("", { file: "new.yaml" });
    await waitFor(() => expect(textarea()).toBeInTheDocument());
    expect(queryToggle()).toBeNull();
    type(SPEC("Fresh"));
    await waitFor(() => expect(queryToggle()).toBeInTheDocument(), SETTLE);
    expect(apiView()).toBeNull();
    expect(sourceBox()).not.toHaveStyle({ display: "none" });
    expect(toggle()).toHaveAccessibleName("Show API view");
    fireEvent.click(toggle());
    expect(await screen.findByTestId("swagger-mock", undefined, SETTLE)).toHaveTextContent("Fresh");
  });

  it("OAV-FR-PLTS: a file with a syntax error at load opens on the Source view without the toggle", async () => {
    mount("openapi: 3.0.0\ninfo: [unclosed\n");
    await waitFor(() => expect(textarea()).toBeInTheDocument());
    expect(queryToggle()).toBeNull();
    expect(apiView()).toBeNull();
  });

  it("OAV-FR-NWUA: the API view reads the buffer again after an edit", async () => {
    mount();
    expect(await screen.findByTestId("swagger-mock", undefined, SETTLE)).toHaveTextContent("Pets");
    type(SPEC("Cats"));
    await waitFor(() => expect(screen.getByTestId("swagger-mock")).toHaveTextContent("Cats"), SETTLE);
  });

  it("OAV-FR-JCYE, OAV-FR-HFQO: a syntax error keeps the toggle, and Show source puts the caret on its line", async () => {
    mount();
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    // The parser names line 3, and lines of text follow it.
    const broken = "openapi: 3.0.3\ninfo:\n  title: x\n   bad: indent\npaths: {}\n";
    type(broken);
    const statement = await screen.findByText("The OpenAPI document has an error", undefined, SETTLE);
    expect(statement).toBeInTheDocument();
    expect(screen.queryByTestId("swagger-mock")).toBeNull();
    expect(toggle()).toBeInTheDocument();
    const detail = apiView()!.querySelector(".openapi-view__detail")!;
    expect(detail.textContent).toMatch(/^Line 3: \S/);
    fireEvent.click(screen.getByRole("button", { name: "Show source" }));
    expect(apiView()).toBeNull();
    expect(sourceBox()).not.toHaveStyle({ display: "none" });
    await waitFor(() => expect(textarea()).toHaveFocus());
    expect(textarea().selectionStart).toBe(broken.indexOf("  title: x"));
  });

  it("OAV-FR-HFQO: an error at the end of the text names the last line that holds text", async () => {
    mount();
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    const broken = "openapi: 3.0.3\ninfo:\n  title: [unclosed\n";
    type(broken);
    await screen.findByText("The OpenAPI document has an error", undefined, SETTLE);
    expect(apiView()!.querySelector(".openapi-view__detail")!.textContent).toMatch(/^Line 3: /);
    fireEvent.click(screen.getByRole("button", { name: "Show source" }));
    await waitFor(() => expect(textarea()).toHaveFocus());
    expect(textarea().selectionStart).toBe(broken.indexOf("  title"));
  });

  it("OAV-FR-NWUA: the API view reads the buffer again after an undo", async () => {
    mount();
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    type(SPEC("Cats"));
    await waitFor(() => expect(screen.getByTestId("swagger-mock")).toHaveTextContent("Cats"), SETTLE);
    act(() => {
      fireEvent.keyDown(textarea(), { key: "z", metaKey: true });
    });
    await waitFor(() => expect(screen.getByTestId("swagger-mock")).toHaveTextContent("Pets"), SETTLE);
  });

  it("OAV-FR-JCYE: a buffer that becomes another document loses the toggle and shows the source", async () => {
    mount();
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    type("name: not-an-api\n");
    await waitFor(() => expect(queryToggle()).toBeNull(), SETTLE);
    expect(apiView()).toBeNull();
    expect(sourceBox()).not.toHaveStyle({ display: "none" });
    // A buffer that is OpenAPI again gives the toggle back on the Source view.
    type(SPEC("Back"));
    await waitFor(() => expect(queryToggle()).toBeInTheDocument(), SETTLE);
    expect(apiView()).toBeNull();
  });

  it("OAV-FR-ZTMB: opening Find while the API view shows switches to the Source view", async () => {
    mount();
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    act(() => {
      sessions.setFind(FILE, { form: "find" });
    });
    await waitFor(() => expect(apiView()).toBeNull());
    expect(sourceBox()).not.toHaveStyle({ display: "none" });
    // While Find stays open, the author can switch back.
    fireEvent.click(toggle());
    expect(await screen.findByTestId("swagger-mock", undefined, SETTLE)).toBeInTheDocument();
  });

  it("OAV-FR-ZTMB: activating a comment thread while the API view shows switches to the Source view", () => {
    const sourceRef = { current: null };
    const props = {
      name: FILE,
      eligible: true,
      loaded: true,
      buffer: SOURCE,
      findActive: false,
      sourceRef,
    };
    const { result, rerender } = renderHook(
      ({ focusedThread }: { focusedThread: string | null }) =>
        useOpenApiView({ ...props, focusedThread }),
      { initialProps: { focusedThread: null as string | null } },
    );
    expect(result.current.active).toBe(true);
    expect(result.current.view).toBe("api");
    rerender({ focusedThread: "thread-1" });
    expect(result.current.view).toBe("source");
  });

  it("OAV-FR-NWUA: the read follows the buffer within 500 ms of the last change", () => {
    vi.useFakeTimers();
    try {
      const props = {
        name: FILE,
        eligible: true,
        loaded: true,
        findActive: false,
        focusedThread: null,
        sourceRef: { current: null },
      };
      const { result, rerender } = renderHook(
        ({ buffer }: { buffer: string }) => useOpenApiView({ ...props, buffer }),
        { initialProps: { buffer: SOURCE } },
      );
      const title = () =>
        result.current.read.state === "openapi"
          ? (result.current.read.spec.info as { title: string }).title
          : null;
      expect(title()).toBe("Pets");
      rerender({ buffer: SPEC("Ca") });
      act(() => vi.advanceTimersByTime(100));
      rerender({ buffer: SPEC("Cats") });
      act(() => vi.advanceTimersByTime(OPENAPI_SETTLE_MS - 1));
      // A burst of edits: nothing is read until the last one settles.
      expect(title()).toBe("Pets");
      act(() => vi.advanceTimersByTime(1));
      expect(title()).toBe("Cats");
      expect(OPENAPI_SETTLE_MS).toBeLessThan(500);
    } finally {
      vi.useRealTimers();
    }
  });

  it("OAV-FR-ZTMB, OAV-FR-PLTS: a tab that opens with Find open opens on the Source view", () => {
    const { result } = renderHook(() =>
      useOpenApiView({
        name: FILE,
        eligible: true,
        loaded: true,
        buffer: SOURCE,
        findActive: true,
        focusedThread: null,
        sourceRef: { current: null },
      }),
    );
    expect(result.current.active).toBe(true);
    expect(result.current.view).toBe("source");
  });

  it("OAV-FR-EGNA: on a tab that accepts no input the toggle stays enabled", async () => {
    mount(SOURCE, { readOnly: true });
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    expect(toggle()).toBeEnabled();
    fireEvent.click(toggle());
    expect(apiView()).toBeNull();
    fireEvent.click(toggle());
    expect(await screen.findByTestId("swagger-mock", undefined, SETTLE)).toBeInTheDocument();
  });

  it("OAV-FR-IMRY: a switch of the view logs the new view and no document text", async () => {
    const debug = vi.spyOn(logging, "logDebug");
    mount();
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    debug.mockClear();
    const switches = () => debug.mock.calls.filter((c) => c[1] === "the OpenAPI view changed");
    fireEvent.click(toggle());
    expect(switches()).toEqual([[["frontend"], "the OpenAPI view changed", { view: "source" }]]);
    fireEvent.click(toggle());
    expect(switches()).toHaveLength(2);
    expect(switches()[1]).toEqual([["frontend"], "the OpenAPI view changed", { view: "api" }]);
    expect(JSON.stringify(debug.mock.calls)).not.toContain("Pets");
  });

  it("OAV-FR-IMRY: a failure of the renderer shows a statement and logs a WARN with no document text", async () => {
    const warn = vi.spyOn(logging, "logWarn");
    vi.spyOn(console, "error").mockImplementation(() => {});
    mount();
    await screen.findByTestId("swagger-mock", undefined, SETTLE);
    type(SPEC("Boom"));
    expect(
      await screen.findByText("The API view could not render the document", undefined, SETTLE),
    ).toBeInTheDocument();
    expect(warn).toHaveBeenCalledWith(["frontend"], "the API view could not render", {
      reason: "Error",
    });
    expect(JSON.stringify(warn.mock.calls)).not.toContain("Boom");
    // A new document gives the renderer a new chance.
    type(SPEC("Fixed"));
    expect(await screen.findByTestId("swagger-mock", undefined, SETTLE)).toHaveTextContent("Fixed");
  });

  it("OAV-FR-UQCP: the Swagger UI code is loaded on demand and not with the Editor", () => {
    const read = (file: string) => readFileSync(resolve(__dirname, file), "utf8");
    const view = read("./Editor/OpenApiView.tsx");
    expect(view).toMatch(/lazy\(\(\) => import\("\.\/OpenApiSwagger"\)\)/);
    for (const file of ["./Editor/OpenApiView.tsx", "./Editor/EditorView.tsx", "./Editor/toolbar.tsx"]) {
      expect(read(file), file).not.toMatch(/from "swagger-ui-react/);
      expect(read(file), file).not.toMatch(/from "\.\/OpenApiSwagger"/);
    }
  });
});
