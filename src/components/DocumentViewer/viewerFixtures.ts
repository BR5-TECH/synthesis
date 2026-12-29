// Shared fixtures for the Document text viewer tests. The test files mock the
// Tauri modules and the logging module with the mocks that live here.
import { act } from "@testing-library/react";
import { vi } from "vitest";
import type {
  Discussion,
  DocumentEntry,
  DocumentFormat,
  DocumentImage,
  DocumentsSnapshot,
  DocumentText,
} from "../../types";

export const invokeMock = vi.fn();
export const logInfoMock = vi.fn();
export const logWarnMock = vi.fn();
export const logErrorMock = vi.fn();

type Handler = (event: { payload: DocumentsSnapshot }) => void;
const handlers: Handler[] = [];

export const listenMock = vi.fn((name: string, handler: Handler) => {
  if (name === "documents-changed") handlers.push(handler);
  return Promise.resolve(() => {
    const at = handlers.indexOf(handler);
    if (at >= 0) handlers.splice(at, 1);
  });
});

export const loggingMock = {
  logDebug: vi.fn(),
  logInfo: (...args: unknown[]) => logInfoMock(...args),
  logWarn: (...args: unknown[]) => logWarnMock(...args),
  logError: (...args: unknown[]) => logErrorMock(...args),
  flushLogs: vi.fn(),
};

export const ID = "doc-0123456789abcdef0123456789abcdef";

export function resetFixtures(): void {
  invokeMock.mockReset();
  backend.read = () => Promise.reject(new Error("no read"));
  backend.discussions = [];
  backend.documents = [];
  backend.unknown = [];
  backend.images = {};
  // A call left over from the last test gets an answer or a rejection, never
  // undefined.
  wire();
  listenMock.mockClear();
  loggingMock.logDebug.mockReset();
  logInfoMock.mockReset();
  logWarnMock.mockReset();
  logErrorMock.mockReset();
  handlers.length = 0;
}

export function documentText(
  text: string,
  format: DocumentFormat = "markdown",
  revision = "r1",
): DocumentText {
  return { id: ID, name: "notes.md", path: "/refs/notes.md", format, text, revision };
}

/**
 * The backend the reader talks to. `read_document` answers from `read`, the
 * discussion column reads `discussions`, and `list_documents` answers from
 * `documents`. A command the reader does not send is a rejected promise and is
 * recorded in `unknown`.
 */
export interface ReaderBackend {
  read: () => Promise<DocumentText>;
  discussions: Discussion[];
  documents: DocumentEntry[];
  unknown: string[];
  /** By destination: the image files of the project. */
  images: Record<string, DocumentImage>;
}

export const backend: ReaderBackend = {
  read: () => Promise.reject(new Error("no read")),
  discussions: [],
  documents: [],
  unknown: [],
  images: {},
};

const ME = { kind: "human", login: "me", name: "Me", avatarUrl: null } as const;

function wire(): void {
  invokeMock.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "append_log_records":
        return undefined;
      case "read_document":
        return backend.read();
      case "read_document_image": {
        const image = backend.images[String(args.destination)];
        if (!image) throw "image_not_found";
        return image;
      }
      case "list_documents":
        return { sources: [], documents: backend.documents };
      case "list_discussions":
        return backend.discussions;
      case "read_discussion": {
        const found = backend.discussions.find((d) => d.id === args.discussionId);
        if (!found) throw "discussion_not_found";
        return found;
      }
      case "resolve_comment_author_identity":
        return ME;
      case "list_project_agents":
      case "list_agent_turns":
      case "list_agent_turn_image_notices":
      case "list_recoverable_agent_turn_failures":
        return [];
      case "read_discussion_question_set":
      case "estimate_discussion_context":
        return null;
      case "reanchor_discussion_fragment": {
        const found = backend.discussions.find((d) => d.id === args.discussionId);
        if (!found) throw "discussion_not_found";
        return { ...found, fragmentTarget: args.fragmentTarget };
      }
      case "open_discussion": {
        const created: Discussion = {
          id: `t-${backend.discussions.length + 1}`,
          target: { kind: "document", documentId: ID },
          fragmentTarget: (args.fragmentTarget as Discussion["fragmentTarget"]) ?? null,
          comments: [
            {
              id: "c-new",
              author: ME,
              body: String(args.body ?? ""),
              quotes: [],
              attachments: [],
              createdAt: "2026-01-02T00:00:00Z",
            },
          ],
          resolved: false,
          createdAt: "2026-01-02T00:00:00Z",
          updatedAt: "2026-01-02T00:00:00Z",
        } as Discussion;
        backend.discussions = [...backend.discussions, created];
        return created;
      }
      default:
        backend.unknown.push(cmd);
        throw new Error(`unexpected command ${cmd}`);
    }
  });
}

/** Make `read_document` answer with the given text. */
export function readReturns(value: DocumentText): void {
  backend.read = () => Promise.resolve(value);
  wire();
}

/** Make `read_document` refuse with the given error. */
export function readRejects(error: unknown): void {
  backend.read = () => Promise.reject(error);
  wire();
}

export const readCalls = () =>
  invokeMock.mock.calls.filter((call) => call[0] === "read_document");

export function entry(
  patch: Partial<DocumentEntry> = {},
): DocumentEntry {
  return {
    id: ID,
    path: "/refs/notes.md",
    name: "notes.md",
    format: "markdown",
    status: "available",
    revision: "r1",
    ...patch,
  };
}

/** Send a `documents changed` event to every listener. */
export async function emitDocuments(
  documents: DocumentEntry[],
): Promise<void> {
  await act(async () => {
    for (const handler of [...handlers]) {
      handler({ payload: { sources: [], documents } });
    }
  });
}

export const listenerCount = () => handlers.length;
