/**
 * The two views of the discussion column of an Editor tab
 * (`DDS-task-discussion.md` DDS-FR-BYRP to DDS-FR-XAKA): **Project**, the
 * Dashboard conversation, and **This document**, the threads of the file.
 */
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import { onDiscussionChanged } from "../../events";
import { setEditorView, useEditorView, type EditorView } from "../../state/editorViews";
import type { EditSessionStore } from "../../state/editSessions";
import type { MessageSubject } from "../../state/messageSubject";
import { isForAgentAlone } from "../../text/factoryEvent";
import type { Discussion } from "../../types";
import { CompactConversation } from "./talk/CompactConversation";
import { openThing } from "./openThing";

/** The view that shows a discussion, or null for a discussion of another surface. */
export function viewOf({ target }: Pick<Discussion, "target">, path: string): EditorView | null {
  if (target.kind === "factory") return target.surface === "floor" ? "project" : null;
  return target.kind === "artifact" && target.artifactId === path ? "document" : null;
}

/** DDS-FR-XAKA: whether the view that is not shown has a new message. */
function useNewMessage(path: string, view: EditorView): boolean {
  const [held, setHeld] = useState<EditorView | null>(null);
  const shown = useRef(view);
  shown.current = view;
  useEffect(() => {
    const seen = new Set<string>();
    const pending = onDiscussionChanged((thread) => {
      const last = thread.comments[thread.comments.length - 1];
      if (!last || last.author.kind !== "agent" || isForAgentAlone(last) || seen.has(last.id)) return;
      seen.add(last.id);
      const at = viewOf(thread, path);
      if (at && at !== shown.current) setHeld(at);
    });
    return () => void pending.then((un) => un()).catch(() => {});
  }, [path]);
  useEffect(() => setHeld((now) => (now === view ? null : now)), [view]);
  return held !== null && held !== view;
}

export function ColumnViews({
  path,
  sessions,
  hidden,
  open,
  children,
}: {
  path: string;
  sessions: EditSessionStore;
  /** DDS-FR-XQMF: the column is hidden. */
  hidden: boolean;
  /** DDS-FR-BYRP: the count of the open discussions of the file. */
  open: number;
  /** The column of the threads. It stays mounted, so an unsent reply is not lost. */
  children: (shown: boolean) => ReactNode;
}) {
  const view = useEditorView(path);
  const isNew = useNewMessage(path, view);
  const name = path.split("/").pop() ?? path;
  // DDS-FR-DKNF: the file is the subject of the next message.
  const subject = useMemo<MessageSubject>(() => ({ label: name, quote: { text: "", from: `About ${path}` } }), [name, path]);
  const tab = (value: EditorView, label: ReactNode) => (
    <button
      type="button"
      role="tab"
      aria-selected={view === value}
      tabIndex={view === value ? 0 : -1}
      data-testid={`column-view-${value}`}
      onClick={() => setEditorView(path, value)}
    >
      {label}
      {isNew && view !== value && <i className="dash-views__new" role="img" aria-label="new message" />}
    </button>
  );
  return (
    <div className="dash-views" hidden={hidden}>
      <div
        className="dash-views__tabs"
        role="tablist"
        aria-label="Conversation"
        onKeyDown={(e) => {
          if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
          e.preventDefault();
          setEditorView(path, view === "project" ? "document" : "project");
          e.currentTarget.querySelector<HTMLElement>('[aria-selected="false"]')?.focus();
        }}
      >
        {tab("project", "Project")}
        {tab(
          "document",
          <>
            This document {open > 0 && <span>{open}</span>}
          </>,
        )}
      </div>
      {view === "project" && !hidden && (
        <CompactConversation owner="editor-project" sessions={sessions} subject={subject} here={path} onShow={openThing} />
      )}
      {children(view === "document")}
    </div>
  );
}
