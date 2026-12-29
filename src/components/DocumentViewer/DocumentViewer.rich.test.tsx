// The rich view of the Document tab reader (`DTV-document-text-viewer.md`
// DTV-FR-SSQI, DTV-FR-HCHX, DTV-FR-RYHA, DTV-FR-NCXQ, DTV-FR-LVIN,
// DTV-FR-SPUB): the Editor's rich surface, read-only, that never runs a
// script, never renders raw HTML, and never loads a remote resource.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

import { resetMermaidMock } from "../../test/mermaidMock";
import { resetMermaidForTest } from "../markdownMermaidRender";
import { VIEW_DIAGRAM_LABEL, EDIT_DIAGRAM_LABEL } from "../markdownMermaid";
import { DocumentTextViewer } from ".";
import { ID, backend, documentText, invokeMock, readReturns, resetFixtures } from "./viewerFixtures";
import { resetReaderStores } from "./viewerStores";

vi.mock("mermaid", async () => (await import("../../test/mermaidMock")).mermaidModule);
vi.mock("@xyflow/react", async (importOriginal) =>
  (await import("../../test/calmMock")).xyflowModule(await importOriginal()),
);
vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./viewerFixtures")).invokeMock,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./viewerFixtures")).listenMock,
}));
vi.mock("../../logging", async () => (await import("./viewerFixtures")).loggingMock);

let scrollIntoView: ReturnType<typeof vi.fn>;
const originalScroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");

beforeEach(() => {
  resetFixtures();
  resetReaderStores();
  resetMermaidForTest();
  resetMermaidMock();
  scrollIntoView = vi.fn();
  Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
    configurable: true,
    writable: true,
    value: scrollIntoView,
  });
});
afterEach(() => {
  cleanup();
  if (originalScroll) Object.defineProperty(HTMLElement.prototype, "scrollIntoView", originalScroll);
  else delete (HTMLElement.prototype as unknown as Record<string, unknown>).scrollIntoView;
});

async function rich(markdown: string) {
  readReturns(documentText(markdown));
  const view = render(<DocumentTextViewer documentId={ID} />);
  const region = await screen.findByRole("region", { name: "Document text" });
  await waitFor(() => expect(region.querySelector(".ProseMirror")?.childElementCount).toBeGreaterThan(0));
  return { region, view };
}

describe("DTV-FR-SSQI: the elements of Markdown", () => {
  it("DTV-FR-SSQI: shows headings, lists, emphasis, code, quotes, and a table as Markdown shows them", async () => {
    const { region } = await rich(
      [
        "# One",
        "",
        "## Two",
        "",
        "Some *soft* and **strong** and `inline` text.",
        "",
        "- first",
        "- second",
        "",
        "1. alpha",
        "2. beta",
        "",
        "> quoted words",
        "",
        "```ts",
        "const x = 1;",
        "```",
        "",
        "| a | b |",
        "|---|---|",
        "| 1 | 2 |",
      ].join("\n"),
    );
    expect(within(region).getByRole("heading", { level: 1, name: "One" })).toBeInTheDocument();
    expect(within(region).getByRole("heading", { level: 2, name: "Two" })).toBeInTheDocument();
    expect(region.querySelector("em")?.textContent).toBe("soft");
    expect(region.querySelector("strong")?.textContent).toBe("strong");
    expect(region.querySelector("p code")?.textContent).toBe("inline");
    expect(region.querySelectorAll("ul > li")).toHaveLength(2);
    expect(region.querySelectorAll("ol > li")).toHaveLength(2);
    expect(region.querySelector("blockquote")?.textContent).toBe("quoted words");
    expect(region.querySelector("pre code")?.textContent).toContain("const x = 1;");
    const table = region.querySelector("table") as HTMLElement;
    expect(within(table).getByText("a")).toBeInTheDocument();
    expect(within(table).getByText("2")).toBeInTheDocument();
  });

  it("DTV-FR-SSQI, OVW-FR-13: the rich view is the Editor's prose surface in the Rich Markdown role", async () => {
    const { region } = await rich("# x");
    expect(region.querySelector(".doc.editor__prose")).not.toBeNull();
  });
});

describe("DTV-FR-SSQI: nothing runs and nothing loads", () => {
  it("DTV-FR-SSQI: raw HTML never becomes an element, and no script runs", async () => {
    const hostile =
      "Text.\n\n<script>window.__ran = 1</script>\n\n<b>bold</b> <iframe src=\"https://example.com\"></iframe>\n\n<img src=x onerror=\"window.__ran = 2\">";
    const { region } = await rich(hostile);
    expect(region.querySelector("script, b, iframe")).toBeNull();
    expect(region.querySelector("img[src='x']")).toBeNull();
    expect(region.querySelector("[onerror]")).toBeNull();
    expect((window as unknown as { __ran?: number }).__ran).toBeUndefined();
  });

  it("DTV-FR-SPUB, DTV-FR-SSQI: a remote image makes no request, and each image that does not resolve shows the placeholder", async () => {
    const { region } = await rich(
      "![a remote chart](https://example.com/x.png) and ![a file](file:///etc/passwd) and ![rel](./local.png)",
    );
    // The Markdown reader keeps no image whose destination is a `file:` URL,
    // so two images stand, each with its placeholder.
    const pictures = Array.from(region.querySelectorAll("img[data-destination]"));
    expect(pictures).toHaveLength(2);
    await waitFor(() =>
      expect(region.querySelectorAll(".editor__image--unresolved, [class*='unresolved']").length).toBe(2),
    );
    expect(backend.unknown).toEqual([]);
    for (const img of pictures) {
      const src = img.getAttribute("src") ?? "";
      expect(src.startsWith("data:")).toBe(true);
      expect(src).not.toContain("example.com");
      expect(src).not.toContain("passwd");
    }
  });

  it("DTV-FR-SPUB, EDT-FR-85: a web address is never the source of an image element, not even for a moment", async () => {
    // WebKit requests an image when its `src` is set, before a decoration can
    // replace it. So each write counts, and not only the last one.
    const written: string[] = [];
    const attribute = vi.spyOn(Element.prototype, "setAttribute");
    const property = vi.spyOn(HTMLImageElement.prototype, "src", "set");
    try {
      const { region, view } = await rich("![a remote chart](https://example.com/x.png)");
      await waitFor(() => expect(region.querySelector("[data-unresolved]")).not.toBeNull());
      // The library draws the document one more time when the surface goes.
      view.unmount();
      written.push(...attribute.mock.calls.filter(([name]) => name === "src").map(([, value]) => value));
      written.push(...property.mock.calls.map(([value]) => value));
    } finally {
      attribute.mockRestore();
      property.mockRestore();
    }
    expect(written.length).toBeGreaterThan(0);
    expect(written.filter((src) => src.includes("example.com"))).toEqual([]);
  });

  it("DTV-FR-SPUB: an image file of the project is read with the path of the document", async () => {
    backend.images = { "img/a.png": { mediaType: "image/png", data: "QUJD" } };
    const { region } = await rich("![a](img/a.png)");
    await waitFor(() =>
      expect(region.querySelector("img[data-destination]")?.getAttribute("src")).toBe(
        "data:image/png;base64,QUJD",
      ),
    );
    expect(invokeMock).toHaveBeenCalledWith("read_document_image", {
      document: "/refs/notes.md",
      destination: "img/a.png",
    });
  });

  it("DTV-FR-SPUB: an image that holds its own raster bytes is shown", async () => {
    const png = "data:image/png;base64,iVBORw0KGgo=";
    const { region } = await rich(`![inline pic](${png})`);
    await waitFor(() =>
      expect(region.querySelector("img[data-destination]")?.getAttribute("src")).toBe(png),
    );
  });
});

describe("DTV-FR-HCHX: HTML comments", () => {
  it("DTV-FR-HCHX: a break is a spacer, a marker aligns its block, and a comment is a chip", async () => {
    const { region } = await rich(
      ["<!-- % -->", "<!-- center -->", "# Title", "", "<!-- right -->", "- a", "- b", "", "Body <!-- inline --> text."].join("\n"),
    );
    expect(within(region).getByRole("separator", { name: "Vertical break V1" })).toBeInTheDocument();
    expect(within(region).getByRole("heading", { name: "Title" })).toHaveAttribute("data-align", "center");
    expect(region.querySelector("ul")).toHaveAttribute("data-align", "right");
    expect(within(region).getAllByRole("img", { name: "HTML comment" })).toHaveLength(1);
    expect(region.textContent).not.toContain("center");
  });

  it("DTV-FR-HCHX: a chip takes focus and shows its text as plain text, and offers no removal", async () => {
    const { region } = await rich("Body <!-- <b>bold</b> note --> text.");
    const chip = within(region).getByRole("img", { name: "HTML comment" });
    expect(chip).toHaveAttribute("tabindex", "0");
    act(() => chip.focus());
    const tooltip = await screen.findByRole("tooltip");
    expect(tooltip).toHaveTextContent("<b>bold</b> note");
    expect(tooltip.querySelector("b")).toBeNull();
    expect(within(region).queryByRole("button", { name: /remove|delete/i })).toBeNull();
  });
});

describe("DTV-FR-RYHA: diagrams in line", () => {
  it("DTV-FR-RYHA: a Mermaid fence shows its diagram in line, inert", async () => {
    const { region } = await rich("# T\n\n```mermaid\ngraph TD\nA-->B\n```\n");
    const fence = region.querySelector("pre") as HTMLElement;
    await waitFor(() => expect(fence.getAttribute("data-diagram-view")).toBe("diagram"));
    expect(fence.querySelector("svg")).not.toBeNull();
    expect(screen.queryByRole("button", { name: VIEW_DIAGRAM_LABEL })).toBeNull();
    expect(screen.queryByRole("button", { name: EDIT_DIAGRAM_LABEL })).toBeNull();
  });

  it("DTV-FR-RYHA: an invalid Mermaid fence shows its source and its error", async () => {
    const { region } = await rich("```mermaid\nINVALID\n```\n");
    const fence = region.querySelector("pre") as HTMLElement;
    await waitFor(() => expect(fence.getAttribute("data-diagram-view")).toBe("error"));
    expect(fence.textContent).toContain("INVALID");
    expect(fence.querySelector(".mermaid-error")).not.toBeNull();
  });

  it("DTV-FR-RYHA: a CALM fence shows its diagram in line, inert", async () => {
    const calm = JSON.stringify({
      $schema: "https://calm.finos.org/release/1.3/meta/calm.json",
      nodes: [
        { "unique-id": "a", "node-type": "service", name: "Alpha", description: "A." },
        { "unique-id": "b", "node-type": "database", name: "Beta", description: "B." },
      ],
      relationships: [
        {
          "unique-id": "ab",
          "relationship-type": { connects: { source: { node: "a" }, destination: { node: "b" } } },
        },
      ],
    });
    await rich("# T\n\n```calm\n" + calm + "\n```\n");
    const canvas = await screen.findByRole("img", { name: "CALM architecture diagram" });
    expect(canvas).not.toHaveAttribute("tabindex");
    expect(screen.queryByRole("button", { name: "Edit diagram" })).toBeNull();
  });
});

describe("DTV-FR-RYHA: an invalid CALM fence", () => {
  it("DTV-FR-RYHA: shows its source and its error", async () => {
    const { region } = await rich("# T\n\n```calm\n{ not json\n```\n");
    await waitFor(() => expect(region.textContent).toContain("{ not json"));
    expect(screen.queryByRole("img", { name: "CALM architecture diagram" })).toBeNull();
    await waitFor(() => expect(region.querySelector("[class*='error']")).not.toBeNull());
  });
});

describe("DTV-FR-NCXQ: frontmatter", () => {
  it("DTV-FR-NCXQ: the rich view shows the frontmatter region, read-only, and the source view the plain block", async () => {
    const text = "---\ntitle: x\n---\n# Body\n";
    await rich(text);
    const front = screen.getByRole("textbox", { name: "Frontmatter" }) as HTMLTextAreaElement;
    expect(front.value).toBe("title: x");
    expect(front).toHaveAttribute("readonly");
    fireEvent.click(screen.getByTestId("editor-mode-toggle"));
    const source = screen.getByRole("textbox", { name: "Markdown source" }) as HTMLTextAreaElement;
    expect(source.value).toBe(text);
  });
});

describe("DTV-FR-LVIN: the table of contents", () => {
  it("DTV-FR-LVIN: lists the headings, and an entry scrolls to its heading", async () => {
    await rich("# Intro\n\nText.\n\n## Details\n\nEnd.\n");
    fireEvent.click(screen.getByRole("button", { name: "Table of contents" }));
    const list = screen.getByRole("listbox", { name: "Table of contents" });
    expect(within(list).getAllByRole("option")).toHaveLength(2);
    fireEvent.click(within(list).getByRole("option", { name: /^Details/ }));
    await waitFor(() => expect(scrollIntoView).toHaveBeenCalled());
    expect(scrollIntoView.mock.contexts.map((el) => (el as Element).textContent)).toContain("Details");
  });

  it("DTV-FR-LVIN: in the source view an entry moves to its heading", async () => {
    const text = "# Intro\n\nText.\n\n## Details\n\nEnd.\n";
    await rich(text);
    fireEvent.click(screen.getByTestId("editor-mode-toggle"));
    fireEvent.click(screen.getByRole("button", { name: "Table of contents" }));
    const list = screen.getByRole("listbox", { name: "Table of contents" });
    fireEvent.click(within(list).getByRole("option", { name: /^Details/ }));
    const source = screen.getByRole("textbox", { name: "Markdown source" }) as HTMLTextAreaElement;
    await waitFor(() => expect(source.selectionStart).toBe(text.indexOf("## Details")));
  });
});
