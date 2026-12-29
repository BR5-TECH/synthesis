/*
 * Documents collection stand-in (DCL-documents-collection.md), for UI auditing
 * only.
 *
 * The collection starts empty, so the Documents panel shows its empty state and
 * the Add documents choice (DPN-FR-UKXW, DPN-FR-ZMBQ). A pick adds one seeded
 * source: Files adds one Markdown file, Folder adds a folder with a Markdown
 * file, a text file and a PDF. `?documentsSeeded` starts with the folder.
 * `?documentsReader` starts with the `/refs` folder instead: two Markdown
 * documents and a text document outside the worktree, for the Document tab
 * reader (DTV-document-text-viewer.md), with the discussions of the `document`
 * target (CMS-FR-LHUM) kept here.
 */

import { NOT_HANDLED } from "./mock-github-polling";

type Source = {
  kind: "file" | "folder";
  path: string;
  status: "available";
  origin?: "manual" | "type" | "both";
};
type Entry = {
  id: string;
  path: string;
  project_path?: string;
  name: string;
  format: "pdf" | "markdown" | "text";
  status: "available";
  revision: string;
};

const FILE_SOURCE: Source = {
  kind: "file",
  path: "/Users/demo/notes/meeting.md",
  status: "available",
};
const FOLDER_SOURCE: Source = {
  kind: "folder",
  path: "/Users/demo/reference",
  status: "available",
};

function entry(path: string, format: Entry["format"], hex: string): Entry {
  return {
    id: `doc-${hex.repeat(32 / hex.length)}`,
    path,
    name: path.split("/").pop() ?? path,
    format,
    status: "available",
    revision: "r1",
  };
}

/** DTV: the reference folder outside the worktree that the reader opens from. */
const REFS_SOURCE: Source = { kind: "folder", path: "/refs", status: "available" };

const REFS_GUIDE_TEXT = [
  "---",
  "title: Reference guide",
  "owner: platform",
  "tags: [reference, demo]",
  "---",
  "",
  "# Reference guide",
  "",
  "This guide is reference material for the acme project. It is read-only in the app.",
  "",
  "<!-- note -->",
  "",
  "## Overview",
  "",
  "The service accepts orders and sends them to the warehouse. See [other](./other.md#Intro) for the intake rules,",
  "and the [public docs](https://example.com/docs) for the API. Jump to [Data flow](#data-flow).",
  "",
  "### Components",
  "",
  "| Component | Owner | Status |",
  "| --- | --- | --- |",
  "| Intake | platform | stable |",
  "| Router | logistics | beta |",
  "| Ledger | finance | stable |",
  "",
  "## Data flow",
  "",
  "```mermaid",
  "graph LR",
  "  A[Intake] --> B[Router]",
  "  B --> C[Ledger]",
  "```",
  "",
  "![logo](https://example.com/logo.png)",
  "",
  "![A picture of the project](img/check.png)",
  "",
  ...Array.from({ length: 6 }, (_, i) => [
    `## Section ${i + 1}`,
    "",
    `Paragraph ${i + 1} of the long tail. The router retries a failed hand-off three times, then it parks the order and raises an alert for the operator on duty.`,
    "",
  ]).flat(),
  "## Glossary",
  "",
  "- **Order**: one request from a customer.",
  "- **Hand-off**: the transfer of an order to the warehouse.",
  "",
].join("\n");

const REFS_OTHER_TEXT = [
  "# Intake rules",
  "",
  "## Intro",
  "",
  "Each order carries an id, a customer, and a list of items.",
  "",
  "## Limits",
  "",
  "An order holds at most 50 items. Back to the [guide](./guide.md).",
  "",
].join("\n");

const REFS_PLAIN_TEXT = "Plain text notes.\n  Indented line, kept as stored.\nLast line.\n";

/** The text `read_document` answers for each seeded path; others get a stub. */
const TEXT_BY_PATH: Record<string, string> = {
  "/refs/guide.md": REFS_GUIDE_TEXT,
  "/refs/other.md": REFS_OTHER_TEXT,
  "/refs/plain.txt": REFS_PLAIN_TEXT,
};

const BY_SOURCE: Record<string, Entry[]> = {
  [REFS_SOURCE.path]: [
    entry("/refs/guide.md", "markdown", "e5"),
    entry("/refs/other.md", "markdown", "f6"),
    entry("/refs/plain.txt", "text", "a7"),
  ],
  [FILE_SOURCE.path]: [entry(FILE_SOURCE.path, "markdown", "a1")],
  [FOLDER_SOURCE.path]: [
    entry(`${FOLDER_SOURCE.path}/guide.md`, "markdown", "b2"),
    entry(`${FOLDER_SOURCE.path}/notes.txt`, "text", "c3"),
    entry(`${FOLDER_SOURCE.path}/paper.pdf`, "pdf", "d4"),
  ],
};

const harnessQuery = new URLSearchParams(location.search);
const sources: Source[] = harnessQuery.has("documentsReader")
  ? [REFS_SOURCE]
  : harnessQuery.has("documentsSeeded")
    ? [FOLDER_SOURCE]
    : [];

/** The project root the harness's demo project opens at. */
const PROJECT_ROOT = "/Users/demo/dev/acme";

/**
 * DCL-FR-DKXQ / DCL-FR-TQZB: the Document-typed files and folders of the demo
 * project, and the supported files that resolve to `doc`. Set by the mock of
 * `assign_artifact_type` / `clear_artifact_type` in `mock-core.ts`.
 */
let typeSources: { kind: "file" | "folder"; rel: string }[] = [];
let typeFiles: string[] = [];

export function setDocumentTypes(
  next: { kind: "file" | "folder"; rel: string }[],
  files: string[],
): unknown {
  typeSources = next;
  typeFiles = files.filter((f) => /\.(md|markdown|txt|pdf)$/i.test(f));
  return snapshot();
}

function hexOf(text: string): string {
  let h = 0;
  for (const c of text) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return h.toString(16).padStart(8, "0").repeat(4);
}

function snapshot() {
  const typed = typeSources.map((t) => ({
    kind: t.kind,
    path: `${PROJECT_ROOT}/${t.rel}`,
    status: "available" as const,
    origin: "type" as const,
  }));
  const typedDocs: Entry[] = typeFiles.map((rel) => ({
    id: `doc-${hexOf(rel)}`,
    path: `${PROJECT_ROOT}/${rel}`,
    project_path: rel,
    name: rel.split("/").pop() ?? rel,
    format: rel.toLowerCase().endsWith(".pdf")
      ? "pdf"
      : rel.toLowerCase().endsWith(".txt")
        ? "text"
        : "markdown",
    status: "available",
    revision: "r1",
  }));
  return {
    sources: [...sources.map((s) => ({ ...s, origin: "manual" as const })), ...typed],
    documents: [...sources.flatMap((s) => BY_SOURCE[s.path] ?? []), ...typedDocs],
  };
}

/** The path a type source names, relative to the project, or null. */
export function typeSourceAt(path: string): string | null {
  const prefix = `${PROJECT_ROOT}/`;
  if (!path.startsWith(prefix)) return null;
  const rel = path.slice(prefix.length);
  return typeSources.some((t) => t.rel === rel) ? rel : null;
}

export function documentsInvoke(cmd: string, a: Record<string, any>): unknown {
  switch (cmd) {
    case "list_documents":
      return snapshot();
    case "pick_document_sources": {
      const source = a.mode === "folder" ? FOLDER_SOURCE : FILE_SOURCE;
      if (!sources.some((s) => s.path === source.path)) sources.push(source);
      return { cancelled: false, ignored_count: 0, snapshot: snapshot() };
    }
    case "remove_document_source": {
      const at = sources.findIndex((s) => s.path === a.path);
      if (at >= 0) sources.splice(at, 1);
      // DCL-FR-ATNL: a type source is removed by clearing its type, which
      // `mock-core.ts` does when it sees this command name a type source.
      return snapshot();
    }
    case "read_document": {
      const doc = snapshot().documents.find((d) => d.id === a.id);
      if (!doc) throw "unknown_document";
      return {
        id: doc.id,
        name: doc.name,
        path: doc.path,
        format: doc.format,
        text:
          TEXT_BY_PATH[doc.path] ??
          `# ${doc.name}\n\nSeeded content of the harness, with an inline <!-- doc note --> chip.\n\n<!-- A block note in a document -->\n\n<!-- %% -->\n<!-- center -->\nCentered paragraph.\n`,
        revision: doc.revision,
      };
    }
    default:
      return NOT_HANDLED;
  }
}

// ---- discussions of a document (CMS-FR-LHUM, DTV-FR-JPNW) -----------------

type DocumentTarget = { kind: "document"; documentId: string };
type DocumentFragment = {
  owner: DocumentTarget;
  path: string;
  start: number;
  end: number;
  quote: string;
};
type DocumentComment = {
  id: string;
  author: { kind: "human"; login: string };
  body: string;
  quotes: unknown[];
  attachments: unknown[];
  createdAt: string;
};
type DocumentDiscussion = {
  id: string;
  target: DocumentTarget;
  fragmentTarget: DocumentFragment | null;
  comments: DocumentComment[];
  resolved: boolean;
  createdAt: string;
  updatedAt: string;
};

const ME = { kind: "human" as const, login: "" };

function isDocumentTarget(t: unknown): t is DocumentTarget {
  return !!t && typeof t === "object" && (t as DocumentTarget).kind === "document";
}

/** One seeded fragment discussion on the guide, so its passage shows a mark (DTV-FR-ELRU). */
function seededDocumentDiscussions(): DocumentDiscussion[] {
  if (!sources.includes(REFS_SOURCE)) return [];
  const guide = BY_SOURCE[REFS_SOURCE.path][0];
  const target: DocumentTarget = { kind: "document", documentId: guide.id };
  const quote = "accepts orders and sends them to the warehouse";
  const start = REFS_GUIDE_TEXT.indexOf(quote);
  const at = "2026-12-01T10:00:00.000Z";
  return [
    {
      id: "dd-1",
      target,
      fragmentTarget: { owner: target, path: guide.id, start, end: start + quote.length, quote },
      comments: [
        { id: "dd-1-c1", author: ME, body: "Does the warehouse confirm each order?", quotes: [], attachments: [], createdAt: at },
      ],
      resolved: false,
      createdAt: at,
      updatedAt: at,
    },
  ];
}

const documentDiscussions: DocumentDiscussion[] = seededDocumentDiscussions();
let nextDocumentDiscussion = documentDiscussions.length + 1;

function ownDocumentDiscussion(id: unknown): DocumentDiscussion | undefined {
  return documentDiscussions.find((d) => d.id === id);
}

function commentOf(a: Record<string, any>, at: string): DocumentComment {
  return {
    id: `dd-c-${Date.now()}`,
    author: ME,
    body: String(a.body ?? ""),
    quotes: a.quotes ?? [],
    attachments: a.attachments ?? [],
    createdAt: at,
  };
}

/** Handle one discussion command of a `document` target, or answer NOT_HANDLED. */
export function documentDiscussionsInvoke(cmd: string, a: Record<string, any>): unknown {
  switch (cmd) {
    case "list_discussions":
      if (!isDocumentTarget(a.target)) return NOT_HANDLED;
      return documentDiscussions
        .filter((d) => d.target.documentId === a.target.documentId)
        .map((d) => structuredClone(d));
    case "open_discussion": {
      if (!isDocumentTarget(a.target)) return NOT_HANDLED;
      const at = new Date().toISOString();
      const created: DocumentDiscussion = {
        id: `dd-${++nextDocumentDiscussion}`,
        target: a.target,
        fragmentTarget: a.fragmentTarget ?? null,
        comments: [commentOf(a, at)],
        resolved: false,
        createdAt: at,
        updatedAt: at,
      };
      documentDiscussions.push(created);
      return structuredClone(created);
    }
    case "add_comment": {
      const d = ownDocumentDiscussion(a.discussionId);
      if (!d) return NOT_HANDLED;
      const at = new Date().toISOString();
      d.comments.push(commentOf(a, at));
      d.updatedAt = at;
      return structuredClone(d);
    }
    case "set_discussion_resolution": {
      const d = ownDocumentDiscussion(a.discussionId);
      if (!d) return NOT_HANDLED;
      d.resolved = !!a.resolved;
      d.updatedAt = new Date().toISOString();
      return structuredClone(d);
    }
    case "reanchor_discussion_fragment": {
      const d = ownDocumentDiscussion(a.discussionId);
      if (!d || !d.fragmentTarget) return NOT_HANDLED;
      const ft = a.fragmentTarget ?? {};
      d.fragmentTarget = { ...d.fragmentTarget, start: ft.start, end: ft.end, quote: ft.quote ?? d.fragmentTarget.quote };
      return structuredClone(d);
    }
    case "read_discussion": {
      const d = ownDocumentDiscussion(a.discussionId);
      return d ? structuredClone(d) : NOT_HANDLED;
    }
    default:
      return NOT_HANDLED;
  }
}
