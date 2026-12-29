/**
 * The Markdown the WYSIWYG surface parses on the way in and serialises on the
 * way out (EDT-FR-66–EDT-FR-69).
 *
 * The rich surface is a round trip: Markdown becomes a ProseMirror document and
 * a document becomes Markdown again. Anything the schema cannot model is lost in
 * the middle of that trip, and anything the serialiser escapes differently from
 * how the author wrote it comes back altered — so which extensions the editor
 * carries, and how text is written back out, are the two things that decide
 * whether a file survives being opened (EDT-FR-67).
 *
 * Two departures from the defaults carry that guarantee:
 *
 * - **Text is written without HTML escaping.** `tiptap-markdown` rewrites every
 *   `<` and `>` in a text node as `&lt;`/`&gt;`, which is right for Markdown
 *   destined for an HTML renderer and wrong for a Markdown *file*: it turns the
 *   prose `5 < 6` into `5 &lt; 6` and the placeholder `<discussion_history>`
 *   into an entity soup. `LiteralText` overrides that one method and leaves the
 *   ordinary Markdown escaping — the part that keeps a literal `*` from becoming
 *   emphasis — exactly as it was.
 * - **Raw HTML is not parsed** (`html: false`). With HTML parsing on, a sequence
 *   that merely looks like a tag is read as markup the schema has no node for
 *   and is dropped outright: `<artifact>` disappears from the file. Off, it is
 *   the prose the author wrote, and it round-trips as itself. HTML comments are
 *   the one exception: rules of their own read them as vertical breaks,
 *   alignment markers, and chips (`markdownMarkup.ts`, EDT-FR-68), and each
 *   writes back the comment it was read from.
 *
 * The rest is coverage: every construct this project's files are written in has
 * a node in the schema, so round-tripping one is a question of spelling rather
 * than of survival (EDT-FR-68).
 */
import { Extension, Node } from "@tiptap/react";
import type { Extensions, Mark } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { Table, TableCell, TableHeader, TableRow } from "@tiptap/extension-table";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { Markdown } from "tiptap-markdown";
import { LiteralBacktick } from "./markdownBacktick";
import { HostedImage } from "./hostImages";
import { LinkNavigation } from "./linkNavigation";
import type { LinkHost } from "./linkFollow";
import { MermaidDiagrams } from "./markdownMermaid";
import { GherkinHighlight } from "./markdownGherkin";
import { IdMarkers } from "./markdownIdMarkers";
import { markupExtensions } from "./markdownMarkup";
import { RichClipboard } from "./richClipboard";

/** The shape `tiptap-markdown` calls a node's serializer with. */
type SerializerState = { text: (value: string, escape?: boolean) => void };
type TextNode = { text?: string };

/**
 * The `text` node, serialised as the characters the author actually wrote
 * (EDT-FR-67).
 *
 * This replaces StarterKit's Text — which is why the kit is configured with
 * `text: false` below. The node definition is Text's own (an inline leaf); only
 * the Markdown serializer differs, and `getMarkdownSpec` prefers an extension's
 * own `storage.markdown` over the library's default, so this wins.
 *
 * `state.text(value)` keeps `escape` at its default, so Markdown syntax the
 * author meant literally is still escaped. What is dropped is the extra pass
 * that rewrote `<` and `>` as HTML entities.
 */
export const LiteralText = Node.create({
  name: "text",
  group: "inline",
  addStorage() {
    return {
      markdown: {
        serialize(state: SerializerState, node: TextNode) {
          // EDT-FR-67 / EDT-FR-UYPS: prose that holds `<!--` is prose, so it is
          // written as `\<!--` and does not come back as an HTML comment.
          const parts = (node.text ?? "").split("<!--");
          parts.forEach((part, index) => {
            if (index > 0) state.text("\\<!--", false);
            if (part) state.text(part);
          });
        },
        parse: {},
      },
    };
  },
});

/**
 * A task list is a **tight** list, like the bullet list it is written as
 * (EDT-FR-68).
 *
 * `tiptap-markdown` carries a tight-list attribute but applies it to
 * `bulletList` and `orderedList` alone, so a task list serialises loose — a
 * blank line between every item, which is a different construct from the one
 * the author wrote. This supplies the same attribute for `taskList`, on the
 * same terms: a list whose items hold no paragraph is tight.
 */
export const TightTaskList = Extension.create({
  name: "markdownTightTaskList",
  addGlobalAttributes() {
    return [
      {
        types: ["taskList"],
        attributes: {
          tight: {
            default: true,
            parseHTML: (element: HTMLElement) =>
              element.getAttribute("data-tight") === "true" ||
              !element.querySelector("p"),
            renderHTML: (attributes: { tight?: boolean }) => ({
              "data-tight": attributes.tight ? "true" : null,
            }),
          },
        },
      },
    ];
  },
});

/**
 * StarterKit with the Code mark's own exit turned off (EDT-FR-CCBX).
 *
 * Tiptap's exit moves out of inline code with the right arrow only at the end
 * of a paragraph, and inserts a space to do it. `LiteralBacktick` closes the
 * open span in place, wherever it ends, so the two must not both act on the
 * same key press.
 *
 * The Strike mark binds no key: its own one is Save All (SNV-FR-30).
 */
const MarkdownStarterKit = StarterKit.extend({
  addExtensions() {
    return (this.parent?.() ?? []).map((extension) =>
      extension.name === "code"
        ? (extension as Mark).extend({ exitable: false })
        : extension.name === "strike"
          ? (extension as Mark).extend({ addKeyboardShortcuts: () => ({}) })
          : extension,
    );
  },
});

/**
 * EDT-FR-18: a leading YAML frontmatter block (`---` fences), matched verbatim
 * so that an untouched one round-trips byte-for-byte.
 *
 * Shared rather than kept private to the Editor, because the frontmatter region
 * is the one part of a Markdown file the WYSIWYG surface deliberately does not
 * hold: it is split off before the body is parsed, and anything else that mounts
 * that surface over a file's lines has to make the same split or the round trip
 * writes the fences back as a horizontal rule with a paragraph between them
 * (`DFV-diff-viewer.md` DFV-FR-47).
 */
export const FRONTMATTER_RE = /^---[ \t]*\r?\n([\s\S]*?)\r?\n---[ \t]*(?:\r?\n|$)/;

/** How many lines the leading frontmatter block occupies, zero if there is none. */
export function frontmatterLineCount(text: string): number {
  const match = FRONTMATTER_RE.exec(text);
  if (!match) return 0;
  const raw = match[0];
  const lines = raw.split("\n").length;
  return raw.endsWith("\n") ? lines - 1 : lines;
}

/**
 * The Markdown a Tiptap surface currently holds, as the fidelity extension
 * serialises it (EDT-FR-67, EDT-FR-69).
 *
 * Shared rather than reached for through the Editor, because the editable rich
 * target of a Diff tab and of a task-change review write back through exactly
 * this serialisation (`DFV-diff-viewer.md` DFV-FR-47) — a second reading of the
 * storage would be a second place for the round-trip guarantee to be lost.
 */
export function getMarkdown(editor: {
  storage: unknown;
}): string {
  const storage = editor.storage as {
    markdown?: { getMarkdown?: () => string };
  };
  return storage.markdown?.getMarkdown?.() ?? "";
}

/**
 * The extension set the WYSIWYG surface runs on, given the extensions the
 * Editor supplies for its own concerns (find highlighting, comment
 * highlighting, and whatever else the tab carries).
 *
 * `undoRedo` is off because undo and redo are served from the tab-wide history
 * (EDT-FR-22); two competing stacks would let ⌘Z reverse a body edit without the
 * tab knowing. A field that is no tab has no such history, and sets it
 * (`MIV-map-issue-view.md` MIV-FR-PUEB).
 *
 * `diagramEditor` is false on the candidate of a review modal, which offers no
 * Edit button on its diagram fences (EDT-FR-MOQW).
 *
 * `linkHost` says where a file link of the surface goes (EDT-FR-QBIE). With no
 * host, only external links and fragments are followed.
 */
export function markdownExtensions(
  extra: Extensions = [],
  {
    diagramEditor = true,
    undoRedo = false,
    linkHost,
    imagesHosted = () => false,
  }: {
    diagramEditor?: boolean;
    undoRedo?: boolean;
    linkHost?: () => LinkHost | null;
    /** EDT-FR-85: whether a host decides what each image draws. */
    imagesHosted?: () => boolean;
  } = {},
): Extensions {
  return [
    // EDT-FR-YHKG: the Link extension opens nothing itself. `window.open` does
    // nothing in the WebView, so LinkNavigation follows a link instead.
    MarkdownStarterKit.configure({
      undoRedo: undoRedo ? {} : false,
      text: false,
      link: { openOnClick: false },
    }),
    // EDT-FR-YHKG to EDT-FR-QBIE: links can be followed on every rich surface.
    LinkNavigation.configure({ host: linkHost ?? (() => null) }),
    LiteralText,
    // EDT-FR-FDGH, EDT-FR-VCOH, EDT-FR-LLBU: the backtick key opens, closes and
    // wraps inline code, and the platform adds no backtick of its own.
    LiteralBacktick,
    // EDT-FR-68: the constructs this project's Markdown is written in, each
    // modelled so it renders as itself and round-trips as itself.
    // An image sits in the line of prose that carries it, so it must be an
    // inline node — a block image would be lifted into a paragraph of its own
    // and the sentence around it broken in two. `allowBase64` because an image
    // written as a `data:` URI is an image like any other: the extension's
    // default parse rule excludes `src^="data:"`, which would drop it from the
    // document and so from the bytes a save writes (EDT-FR-68).
    HostedImage.configure({ inline: true, allowBase64: true, hosted: imagesHosted }),
    Table,
    TableRow,
    TableHeader,
    TableCell,
    TaskList,
    TaskItem,
    TightTaskList,
    // EDT-FR-MOYS: a `mermaid` fence shows as its diagram. Decorations only, so
    // the fence round-trips as the plain fenced block it is (EDT-FR-67).
    MermaidDiagrams.configure({ editButton: diagramEditor }),
    // EDT-FR-QHVR: a `gherkin` fence is highlighted. Decorations only, so the
    // fence round-trips as the plain fenced block it is (EDT-FR-NXUD).
    GherkinHighlight,
    // EDT-FR-QALB, EDT-FR-XPMC, EDT-FR-UYPS: HTML comments as vertical breaks,
    // alignment markers, and chips.
    ...markupExtensions,
    // EDT-FR-CJCF: the hidden ID of an HLD feature.
    IdMarkers,
    Markdown.configure({ html: false }),
    // EDT-FR-PAZL: a copy writes Markdown and semantic HTML.
    RichClipboard,
    ...extra,
  ];
}
