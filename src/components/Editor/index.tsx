import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { MouseEvent as ReactMouseEvent } from "react";
import type { Editor as TiptapEditor } from "@tiptap/react";
import type { EditorImageHost } from "../hostImages";
import { threadIdAtEvent } from "../commentHighlight";
import { focusDiscussion, requestPendingFocus } from "../../state/discussionFocus";
import { fileColumn, useRailSelection } from "../../state/discussionColumn";
import { diffEdit, shiftAnchor } from "../../state/commentAnchors";
import { useHunkPlacement } from "./useHunkPlacement";
import { useArtifactDocument } from "../../hooks/useArtifactDocument";
import { useExternalChanges } from "../../hooks/useExternalChanges";
import { usePromptProposals } from "../../state/promptProposals";
import { artifactReviewKey, revealHunk } from "../../state/taskDiscussion";
import { firstUndecidedHunk } from "../../state/taskProposals";
import { useHunkDiscussion } from "../NewArtifactWorkspace/useHunkDiscussion";
import { useArtifactReview } from "./useArtifactReview";
import { logInfo } from "../../logging";
import { recordEdit, redoStep, undoStep } from "../../state/editHistory";
import type {
  EditMode,
  EditSurface,
  HistoryMove,
} from "../../state/editHistory";
import { EditSessionStore } from "../../state/editSessions";
import { isMarkdownFile } from "../../state/syntaxHighlight";
import { parseStreamDocKey } from "../../state/streamDocKey";
import { takeEditorFocus } from "../../state/editRedirect";
import { useProjectAgents } from "../../state/agentRegistry";
import { undecidedCount } from "../../types";
import { useHunkHost } from "./hunkHost";
import { joinFrontmatter, splitFrontmatter } from "./frontmatter";
import {
  bodyOffsetOfSelection,
  selectionPoint,
  sourceRange,
  type CommentSelection,
  type PendingSelection,
} from "./selection";
import { REVIEW_SELECTOR, type EditorProps } from "./props";
import { MockEditor } from "./MockEditor";
import { EditorView } from "./EditorView";
import { useDocumentOutline } from "./useDocumentOutline";
import { useEditorLinkHost, usePendingFragment } from "./useEditorLinks";
import { useCommentAnchors } from "./useCommentAnchors";
import { useEditorDiscussions } from "./useEditorDiscussions";
import { useEditorFind } from "./useEditorFind";
import { useEditorScrollMemory } from "./useEditorScrollMemory";
import { useEditorSurface } from "./useEditorSurface";
import { usePageView } from "./usePageView";
import { useFragmentHost } from "./useFragmentHost";
import { useSourceComments } from "./useSourceComments";
import { useHldEditor } from "./hld/useHldEditor";

export { AFFORDANCE_WIDTH } from "./selection";

export function Editor(props: EditorProps) {
  const fallback = useState(() => new EditSessionStore())[0];
  // EDT-FR-01/02: a real filesystem artifact loads/saves live via the backend.
  // Surfaces without a backend id (e.g. Dashboard canned rows) keep the mock.
  // EDR-FR-HVLA: a file of a stream's working copy has no discussions of the
  // branch's file, so its tab shows none and sends no discussion read for it.
  const inStream = props.artifactId ? parseStreamDocKey(props.artifactId) !== null : false;
  return props.artifactId ? (
    <LiveEditor
      {...props}
      {...(inStream || props.embedded ? { showComments: false, showActions: false } : {})}
      artifactId={props.artifactId}
      sessions={props.sessions ?? fallback}
    />
  ) : (
    <MockEditor {...props} />
  );
}

/**
 * EDT-FR-01/02/09–15: a live, backend-backed WYSIWYG editor.
 *
 * Tiptap (StarterKit + the Markdown extension) renders the artifact's Markdown
 * as WYSIWYG (EDT-FR-02); the on-disk file stays plain Markdown — `tiptap-markdown`
 * parses it on load and serialises it back on save, so no Synthesis-specific
 * syntax leaks into the file. The `useArtifactDocument` hook owns the lifecycle
 * (load/save/baseline/external-change); this component owns the editing surface
 * and bridges the two. Cut/copy/paste/select-all come from the contenteditable
 * plus the shell's native Edit menu (SNV-FR-14); undo and redo are claimed by
 * this component and served from the artifact's single history spanning both
 * editing modes (EDT-FR-22–EDT-FR-25 / `EXC-editor-external-change.md` EXC-FR-QDMC), so Tiptap's own history is switched off.
 *
 * The component is a *view* onto the artifact's edit session (EDT-FR-28): the
 * buffer, dirty flag, editing mode and history all live in that record, so this
 * component can unmount (a tab switch) and remount without the artifact losing
 * anything or being reloaded (EDT-FR-29 / EDT-FR-30).
 */
function LiveEditor({
  artifactId,
  artifactName,
  artifactType,
  sessions,
  focusThreadId,
  onThreadFocused,
  onEdit,
  showComments = true,
  showActions = true,
  readOnly,
  report,
  imageHost,
  announce,
  review,
  fragmentHost,
  toc = false,
  pages = false,
  linkPlace,
  linkHost,
  reader = false,
  takePendingFragment,
  hostSplit,
  hostLayout,
  embedded,
  hunkHost,
}: EditorProps & { artifactId: string; sessions: EditSessionStore }) {
  // EXC-FR-LKHZ: keep the store's divergence watch alive while an Editor is up, so
  // the surface works on its own (embedded, or without the shell) rather than
  // relying on an ambient watcher. Ref-counted — the shell holds one too.
  useExternalChanges(sessions);
  const inStream = parseStreamDocKey(artifactId) !== null;
  // EDR-FR-JZVG: a file of the code branch asks where its first change goes.
  const doc = useArtifactDocument(artifactId, sessions, { redirect: !reader && !readOnly });
  /**
   * PCR-FR-16 / PCR-FR-27: the artifact's proposals, from the one reading per
   * artifact every surface here renders from. Subscribing is what takes the
   * reading and what makes this tab somewhere an arriving proposal can arrive.
   */
  // DTV-FR-THTI: a document of the collection has no proposals.
  const promptProposals = usePromptProposals(reader || inStream ? null : artifactId);
  const pendingProposal = promptProposals.find((p) => p.state === "pending");
  const session = doc.session;

  /**
   * ESH-FR-BLTT: which of the two shapes of file this tab has open.
   *
   * Read from the file's name alone — `.md` in any letter case is a Markdown
   * file, everything else is a source file — and from the same string the
   * session record derived its starting mode from, so the two can never disagree
   * about which surface the tab is on.
   */
  const isMarkdown = isMarkdownFile(artifactId);
  // EDT-FR-17/EDT-FR-29: WYSIWYG is the default the first time a Markdown file
  // opens in a session, and a reopened tab resumes the mode its record carries.
  // ESH-FR-LKNM: a source file has one surface, so its record starts on `text` and
  // nothing offers to move it — the guard here is belt-and-braces against a
  // record built before the file's shape was known.
  const mode: EditMode = isMarkdown ? session.mode : "text";
  // EDT-FR-18: in WYSIWYG, frontmatter is carved out and edited independently of
  // the rich body; `fm` is its inner text (null when the file has none).
  const [fm, setFm] = useState<string | null>(null);
  // The canonical body buffer (frontmatter stripped, WYSIWYG side), held in a ref
  // so the WYSIWYG sync effect, the mode toggle, and save read the latest without
  // re-rendering on every keystroke. origFmRef holds the current frontmatter
  // baseline for byte-preserving round-trips.
  const bodyRef = useRef("");
  const origFmRef = useRef<{ fm: string | null; raw: string }>({
    fm: null,
    raw: "",
  });
  /**
   * EDT-FR-66 / CMT-FR-66: set on the edit that first replaces the loaded bytes
   * with the rich surface's serialisation.
   *
   * That step can respell Markdown anywhere in the file, not only where the
   * author typed, so the anchors cannot be tracked through it as a single edit
   * — they are re-resolved from scratch instead (CMT-FR-66). Cleared once that
   * has happened; every later edit is an ordinary one the diff can follow.
   */
  const respellPendingRef = useRef(false);
  /**
   * EDT-FR-66: the body exactly as the artifact loaded with it.
   *
   * `bodyRef` equals this for as long as the loaded bytes stand, which is what
   * makes "the next edit is the one that first serialises them" a question the
   * buffer answers rather than a flag to keep in step with it. Undo reaches the
   * floor by restoring these very bytes (EDT-FR-24), so an artifact undone all
   * the way back is once again unserialised — and the edit after that respells
   * the file and re-resolves the anchors, exactly as the first one did.
   */
  const loadedBodyRef = useRef("");
  // EDT-FR-17/EDT-FR-18: in raw-text mode the source surface holds the WHOLE
  // file (frontmatter + body) as one editable document — no separate region.
  const [sourceText, setSourceText] = useState("");
  // Mirrors of the two pieces of surface state the history path reads from
  // outside React's render flow: Tiptap's onUpdate is captured once at editor
  // creation, and the undo/redo listeners are native. Written next to their
  // setState so a reader is never a commit behind. (The mode needs no mirror —
  // it lives on the session record, which is itself a stable mutable object.)
  const fmRef = useRef<string | null>(null);
  const sourceTextRef = useRef("");
  const applyMode = useCallback(
    (next: EditMode) => {
      // ESH-FR-SSDV: a source file has one surface. Nothing in the tab offers to
      // leave it, but a history step or an arriving activation can still name a
      // mode, and honouring one would put a Rust file on the rich surface.
      if (!isMarkdown && next !== "text") return;
      sessions.update(artifactId, { mode: next });
    },
    [artifactId, isMarkdown, sessions],
  );
  const applyFm = useCallback((next: string | null) => {
    fmRef.current = next;
    setFm(next);
  }, []);
  const applySourceText = useCallback((next: string) => {
    sourceTextRef.current = next;
    setSourceText(next);
  }, []);
  // The whole Markdown the artifact currently holds, in either mode — the unit
  // the history records and restores (EDT-FR-22), and the bytes a save writes.
  /**
   * The bytes a save writes right now. Text mode is the whole file verbatim
   * (byte-exact); WYSIWYG rejoins the carved-out frontmatter with the body
   * (EDT-FR-18).
   *
   * EDT-FR-66: the body is `bodyRef`, which holds the bytes the artifact loaded
   * with until a user edit replaces them with the rich surface's serialisation
   * — it is not re-derived from the editor here. Re-serialising on every save
   * would rewrite a file the author had only read, spelling its Markdown the
   * serialiser's way and producing a diff nobody authored. `bodyRef` is kept
   * current by the surface's own `onUpdate` and by the replacement path, both of
   * which are user edits, so what a save writes is still the document on screen.
   */
  const currentDoc = useCallback(
    () =>
      session.mode === "text"
        ? sourceTextRef.current
        : joinFrontmatter(fmRef.current, bodyRef.current, origFmRef.current),
    [session],
  );
  /**
   * EDT-FR-22/EDT-FR-28: a user edit — the artifact's buffer moves to `next`, the
   * step joins its history, and the artifact is dirty. Every editing surface
   * funnels through here, so the buffer a flush writes (EDT-FR-31) is always the
   * document the user is looking at, whichever surface produced it.
   */
  /**
   * EFR-FR-DOQR, EFR-FR-KQWT: whether the find panel moves the view to its
   * current match. A find action sets it; an edit of the author clears it, so
   * the recomputation that the edit causes leaves the view on the caret.
   */
  const findFollowRef = useRef(true);
  const noteEdit = useCallback(
    (next: string, editMode: EditMode, surface: EditSurface) => {
      findFollowRef.current = false;
      session.buffer = next;
      recordEdit(session.history, next, editMode, surface);
      doc.markDirty();
      // NAW-FR-13: every edit, not only the one that turned the document dirty
      // — a debounce is only a debounce if the last keystroke restarts it.
      onEdit?.();
    },
    [session, doc, onEdit],
  );
  // EDT-FR-20: the WYSIWYG frontmatter region collapses as the artifact scrolls
  // down. `atTop` tracks the body scroll position (authoritative); `expandOverride`
  // is a manual peek (true) / minimize (false) that the next scroll dismisses.
  // Displayed expanded = expandOverride ?? atTop.
  const [atTop, setAtTop] = useState(true);
  const [expandOverride, setExpandOverride] = useState<boolean | null>(null);
  const fmExpanded = expandOverride ?? atTop;

  // Bumped on every document change the WYSIWYG surface makes, user or
  // programmatic, so the find panel's projection of the body (`bodyIndex`)
  // recomputes. Not derived from `onUpdate`: that deliberately does not fire for
  // programmatic writes, which still change what there is to match against.
  const [docVersion, setDocVersion] = useState(0);
  // Set while a replacement is being applied, so the surfaces' own change
  // handlers do not each record a history step — the replacement records
  // exactly one for the whole operation (EFR-FR-FYRJ).
  const replacingRef = useRef(false);

  /**
   * The live surface, for the handlers ProseMirror captures at creation — they
   * are installed before `editor` exists and must still reach it.
   */
  const editorRef = useRef<TiptapEditor | null>(null);
  const imageHostRef = useRef<EditorImageHost | undefined>(imageHost);
  imageHostRef.current = imageHost;
  const announceRef = useRef<((message: string) => void) | undefined>(announce);
  announceRef.current = announce;
  /**
   * EDT-FR-85 / EDT-FR-86 / NAW-FR-50 .. NAW-FR-54: the rich editing surface and
   * everything about the images it carries.
   */
  // EDT-FR-QBIE: where the file links of the rich surface go.
  const linkHostRef = useEditorLinkHost(artifactId, linkPlace, linkHost);
  const surfaceGroup = useEditorSurface({
    session,
    guarded: !sessions.transport.writesSynthesis,
    pages: pages && isMarkdown,
    mode,
    imageHost,
    imageHostRef,
    linkHostRef,
    editorRef,
    announceRef,
    bodyRef,
    loadedBodyRef,
    respellPendingRef,
    replacingRef,
    origFmRef,
    sourceTextRef,
    docVersion,
    setDocVersion,
    currentDoc,
    noteEdit,
    applyFm,
    applySourceText,
  });
  const { editor } = surfaceGroup;


  // EXC-FR-VTUH/EXC-FR-QDMC: the external-change modal blocks the tab outright —
  // every edit operation is inert while it is unresolved, and the write the
  // author had scheduled is held rather than performed (EDT-FR-70).
  // EDT-FR-BBJK: so does a file whose first read failed — its buffer holds
  // nothing of the file, and an edit to it could only be lost or written over
  // the real file.
  // DTV-FR-THTI: the Document tab takes no edit.
  // PCR-FR-BJGC, DSD-FR-UUQS: nor does the text in the side while edits wait.
  const heldByEdits = embedded?.lockWhileProposal === true && pendingProposal !== undefined;
  const blocked = doc.conflict || doc.unreadable || readOnly === true || reader || heldByEdits;
  // EFR-FR-VSHV: a read-only Editor still searches. Only the modal and an
  // unreadable file make the find panels inert (EFR-FR-HLGY); read-only refuses
  // the replace form and the replace actions alone, which `blocked` holds.
  const findBlocked = doc.conflict || doc.unreadable;
  // DTV-FR-GAEL: the Document tab takes no edit, but a selection still starts
  // a comment. Every other read-only surface starts none.
  const commentBlocked = reader || embedded ? findBlocked : blocked;

  // EXC-FR-VTUH: the modal is blocking — editing is disabled while it is up.
  // `false` suppresses Tiptap's update event so toggling editability never
  // marks the doc dirty (it would otherwise fire on mount and on resolution).
  useEffect(() => {
    editor?.setEditable(!blocked, false);
  }, [editor, blocked]);

  // EDT-FR-17: switch modes, carrying edits across without loss and without
  // marking the doc dirty (no markDirty here; setContent uses emitUpdate:false).
  // A toggle is not an edit: it records nothing, so undo never reverses one
  // (EDT-FR-25) — it is byte-neutral, so both modes describe the same document.
  const enterMode = useCallback(
    (next: EditMode) => {
      // EDT-FR-20: the body scroll container is display:none in text mode and the
      // webview resets its scrollTop, so re-baseline the frontmatter collapse state
      // to the top (expanded) on any switch rather than trusting stale scroll state.
      setAtTop(true);
      setExpandOverride(null);
      // EFR-FR-DOQR: an editing-mode change is a find action.
      findFollowRef.current = true;
      if (next === "text") {
        // Compose the full file from the live WYSIWYG state for inline editing.
        applySourceText(
          joinFrontmatter(fmRef.current, bodyRef.current, origFmRef.current),
        );
      } else {
        // Re-split the (possibly edited) source; it becomes the new split baseline,
        // so the WYSIWYG region reflects inline frontmatter edits made in text mode.
        const parsed = splitFrontmatter(sourceTextRef.current);
        origFmRef.current = { fm: parsed.fm, raw: parsed.raw };
        bodyRef.current = parsed.body;
        applyFm(parsed.fm);
      }
      applyMode(next);
    },
    [applyFm, applyMode, applySourceText],
  );

  // ESH-FR-LKNM: offered over a Markdown file alone — a source file's cluster has
  // no toggle at all, so this is never reachable there.
  const toggleMode = () =>
    enterMode(session.mode === "wysiwyg" ? "text" : "wysiwyg");

  /**
   * EDT-FR-25: the tab's own root. Declared before the find surface,
   * which scrolls the current match into view through it.
   */
  const rootRef = useRef<HTMLDivElement>(null);

  // EFR-editor-find-replace.md: the two panels, their match engine, and the
  // decorations and replace actions built on it.
  const findGroup = useEditorFind({
    artifactId,
    sessions,
    session,
    blocked,
    findBlocked,
    reader,
    mode,
    isMarkdown,
    editor,
    sourceText,
    sourceTextRef,
    fm,
    fmRef,
    fmExpanded,
    bodyRef,
    replacingRef,
    followRef: findFollowRef,
    rootRef,
    docVersion,
    currentDoc,
    noteEdit,
    applyFm,
    applySourceText,
    setExpandOverride,
  });
  const { sourceRef, sourceHlRef, sourceWrapRef } = findGroup;
  // EDR-FR-PUCS: after a redirect reloaded the file, focus is on the surface.
  useEffect(() => {
    if (!doc.loaded || !takeEditorFocus(artifactId)) return;
    if (session.mode === "text") sourceRef.current?.focus();
    else editor?.commands.focus();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [doc.loaded, editor, artifactId]);

  // EDT-FR-LGQA / NAW-FR-TFFX: the headings of the document, for the table of
  // contents control in this tab's cluster.
  const outline = useDocumentOutline({ editor, mode, sourceText, sourceRef });
  // EDT-FR-YXUD: the heading that a link from another surface named.
  usePendingFragment({
    artifactId,
    loaded: doc.loaded,
    editor,
    mode,
    outline,
    sourceText,
    buffer: session.buffer,
    take: takePendingFragment,
  });


  /**
   * EDT-FR-25: put the tab back into the state a history move describes. The
   * move carries the mode its step was authored in, so the Editor switches there
   * first and the reversal is visible where the user made it; a frontmatter step
   * additionally peeks the region open if it sits collapsed (EDT-FR-20).
   */
  const restore = useCallback(
    (move: HistoryMove) => {
      const target = move.mode ?? session.mode;
      // EFR-FR-KQWT: an undo or redo is an edit of the author.
      findFollowRef.current = false;
      if (target !== session.mode) {
        // Not enterMode(): that derives one surface from the other, which would
        // overwrite the restored document with the live buffer.
        setAtTop(true);
        setExpandOverride(null);
        applyMode(target);
      }
      const parsed = splitFrontmatter(move.doc);
      origFmRef.current = { fm: parsed.fm, raw: parsed.raw };
      bodyRef.current = parsed.body;
      // CMT-FR-66: a traversal replaces the buffer wholesale rather than
      // editing it in place, so — like the step that first serialises it —
      // there is no single edit for the diff to follow. Re-resolve the anchors
      // instead: undo is not a passage-destroying edit, and a thread must not
      // orphan for a step that put its passage back (CMT-FR-20).
      respellPendingRef.current = true;
      applyFm(parsed.fm);
      applySourceText(move.doc);
      if (target === "wysiwyg") {
        // emitUpdate:false — restoring is not itself an edit (EDT-FR-23).
        editor?.commands.setContent(parsed.body, { emitUpdate: false });
        if (move.surface === "frontmatter") setExpandOverride(true);
      }
      // A traversal changes the buffer, so the artifact is dirty. Undoing all the
      // way back to the loaded document also leaves it flagged: the indicator is
      // conservative here rather than tracking byte equality with the last write.
      session.buffer = move.doc;
      doc.markDirty();
    },
    [applyFm, applyMode, applySourceText, doc, editor, session],
  );

  // EXC-FR-QDMC: while a modal blocks the tab, undo and redo are inert like every
  // other edit operation.
  const undo = useCallback(() => {
    if (blocked) return;
    const move = undoStep(session.history);
    if (move) restore(move);
  }, [blocked, session, restore]);

  const redo = useCallback(() => {
    if (blocked) return;
    const move = redoStep(session.history);
    if (move) restore(move);
  }, [blocked, session, restore]);

  /**
   * EDT-FR-15/EDT-FR-22: the Editor claims undo/redo for the whole tab. Both
   * routes are intercepted natively (React's synthetic beforeInput does not
   * carry `inputType`) and in the capture phase, so neither the contenteditable
   * nor a textarea gets to run its own surface-local history first:
   *  - the accelerators (⌘Z / ⇧⌘Z / ⌘Y) as keydown, and
   *  - the native Edit menu's Undo/Redo roles (SNV-FR-14), which reach the
   *    webview as a beforeinput with inputType historyUndo/historyRedo.
   * The default is always prevented — including while blocked (EXC-FR-QDMC) — so a
   * surface-local stack can never diverge from the tab history.
   *
   * EDT-FR-84 / DCR-FR-24: the one thing inside this tab the claim does **not**
   * reach is the proposed text of a change under review. That text is not this
   * artifact's editing session — it holds its own buffer and its own undo
   * history — so one undo issued in the tab and one issued in the proposed text
   * have to reverse two different edits. The claim is in the capture phase on
   * the tab's own root, which is an ancestor of the proposed text, so without
   * this it would run first, prevent the default, and undo the **artifact**
   * while the author was editing the proposed text.
   */
  useEffect(() => {
    const el = rootRef.current;
    if (!el) return;
    const inTheReview = (target: EventTarget | null): boolean =>
      target instanceof Node &&
      (target instanceof Element
        ? target.closest(REVIEW_SELECTOR) !== null
        : target.parentElement?.closest(REVIEW_SELECTOR) != null);
    const onKeyDown = (e: KeyboardEvent) => {
      if (!e.metaKey && !e.ctrlKey) return;
      const key = e.key.toLowerCase();
      const isRedo = key === "y" || (key === "z" && e.shiftKey);
      const isUndo = key === "z" && !e.shiftKey;
      if (!isUndo && !isRedo) return;
      if (inTheReview(e.target)) return;
      e.preventDefault();
      e.stopPropagation();
      if (isRedo) redo();
      else undo();
    };
    const onBeforeInput = (e: Event) => {
      const type = (e as InputEvent).inputType;
      if (type !== "historyUndo" && type !== "historyRedo") return;
      if (inTheReview(e.target)) return;
      e.preventDefault();
      e.stopPropagation();
      if (type === "historyRedo") redo();
      else undo();
    };
    el.addEventListener("keydown", onKeyDown, true);
    el.addEventListener("beforeinput", onBeforeInput, true);
    return () => {
      el.removeEventListener("keydown", onKeyDown, true);
      el.removeEventListener("beforeinput", onBeforeInput, true);
    };
  }, [undo, redo]);

  /**
   * CMT-FR-05: the passage the column's opening composer is about, recorded by
   * the Comment affordance and moved with the buffer until it is posted.
   */
  const [draft, setDraft] = useState<CommentSelection | null>(null);

  // ---- Discussion column (CMT-comments.md, hosted per EDT-FR-61) ----------
  const railGroup = useEditorDiscussions({
    artifactId,
    session,
    doc,
    showComments,
    showActions,
    currentDoc,
  });
  const { comments } = railGroup;
  /** CMT-FR-02 / ESH-FR-SSDV: a source file marks its fragments on its source. */
  const railOnSource = !isMarkdown;


  /**
   * CMT-FR-20: keep every anchor pointed at its passage as the buffer moves.
   *
   * Derived from the buffer rather than reported by each editing surface: the
   * surfaces are three (rich body, frontmatter region, raw source) and a
   * replacement rewrites several at once, so watching the composed document is
   * the one place that sees every change exactly once.
   */
  const lastSourceRef = useRef<string | null>(null);
  useEffect(() => {
    if (!doc.loaded) return;
    const now = currentDoc();
    const before = lastSourceRef.current;
    lastSourceRef.current = now;
    if (before === null || before === now) return;
    // CMT-FR-66: the step that replaced the loaded bytes with the surface's
    // serialisation can respell Markdown anywhere in the file, so there is no
    // single edit for the diff to follow. Re-resolve every anchor against the
    // new buffer instead, on the terms a load resolves them (CMT-FR-18), so a
    // thread whose passage survives in a different spelling keeps its anchor
    // rather than orphaning on a rewriting the author did not perform.
    if (respellPendingRef.current) {
      respellPendingRef.current = false;
      comments.reanchorAll(now);
      return;
    }
    comments.noteBufferChange(before, now);
    // CMT-FR-20 applies to the draft's passage too. Nothing else tracks it —
    // it belongs to no thread yet — and posting an anchor the buffer has moved
    // out from under would persist a thread pointing at the wrong text.
    const edit = diffEdit(before, now);
    if (edit) {
      setDraft((prev) => {
        if (!prev) return prev;
        const moved = shiftAnchor(prev, edit);
        // An edit that lands *inside* the passage leaves nothing to comment on:
        // the same case that orphans a thread (CMT-FR-19), except this one has
        // no thread to orphan.
        return moved === null ? null : { ...moved };
      });
      // The affordance describes a selection the edit has just invalidated,
      // pixels included. Any real selection gesture re-creates it.
      setPendingSelection(null);
    }
  });

  /**
   * CMT-FR-18 / CMT-FR-22: a load the Editor adopts replaces the buffer wholesale
   * — a first open, or Load-from-filesystem — so anchors are re-resolved from
   * scratch rather than tracked through an edit that has nothing to track.
   */
  useEffect(() => {
    if (!doc.loaded) return;
    const content = currentDoc();
    lastSourceRef.current = content;
    // EDT-FR-66: a load adopts the file's own bytes, so the next edit is once
    // again the one that first serialises them.
    loadedBodyRef.current = bodyRef.current;
    respellPendingRef.current = false;
    comments.reanchorAll(content);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [session.seedToken, doc.loaded]);

  /**
   * CMT-FR-28: activating a highlight shows the column where it is hidden and
   * focuses that discussion in it. The fragment quote in the column closes the
   * loop in the other direction.
   */
  const { showColumn } = railGroup;
  // The frame a highlight's focus waits for. A tab that closes first takes the
  // request with it, so no surface of another tab picks it up later.
  const focusFrameRef = useRef<number | null>(null);
  useEffect(
    () => () => {
      if (focusFrameRef.current !== null) cancelAnimationFrame(focusFrameRef.current);
    },
    [],
  );
  const focusThreadFromBody = useCallback(
    (e: ReactMouseEvent) => {
      const threadId = threadIdAtEvent(e.target);
      if (!threadId) return;
      setFocusedThread(threadId);
      if (showComments) {
        // CMT-FR-28 / CVP-FR-06: the column shows the discussion, and its
        // surface takes focus. The column may be hidden, or showing another
        // discussion, so the focus waits for the next frame, when the surface
        // is on screen. A surface that mounts later still takes it from the
        // held request. The text is not touched.
        showColumn();
        if (focusFrameRef.current !== null) cancelAnimationFrame(focusFrameRef.current);
        focusFrameRef.current = requestAnimationFrame(() => {
          focusFrameRef.current = null;
          if (focusDiscussion(threadId) === "closed") requestPendingFocus(threadId);
        });
      } else {
        focusDiscussion(threadId);
      }
      // DDS-FR-QMBC: activating a fragment focuses its discussion in the host.
      fragmentHost?.onActivate(threadId);
    },
    [fragmentHost, showComments, showColumn],
  );

  // CMT-FR-05: the selection a Comment affordance would open a thread over, and
  // where on the editing surface that affordance sits.
  const [pendingSelection, setPendingSelection] = useState<PendingSelection | null>(
    null,
  );
  /**
   * The passage the open draft composer belongs to. Held separately from
   * `pendingSelection` so the composer survives the browser selection being
   * collapsed — a click anywhere in the body does that, and it must not silently
   * discard what has been typed.
   */
  // DDS-FR-WTNQ: the column's discussion survives a tab switch.
  const [focusedThread, setFocusedThread] = useRailSelection(fileColumn(artifactId));
  // CMT-FR-17 / CMT-FR-30: per artifact and part of its retained edit state, so
  // it survives the tab closing and reopening within the session.
  const showResolved = session.resolvedOpen;
  // CMT-FR-25: the picker is open because the column asked for it. Cancelling
  // leaves the column disabled with the reason still stated; confirming
  // re-resolves the identity, which is what enables commenting.
  const [pickerOpen, setPickerOpen] = useState(false);

  /**
   * PCR-FR-HDMC / DDS-FR-EHDK: Discuss on a change of the file's proposal opens
   * a discussion of its own in the column. A host that passes a review of its
   * own (the draft column) has its own discussions too.
   */
  const [hunkFocus, setHunkFocus] = useState(0);
  const hunkDiscussion = useHunkDiscussion({
    artifactId,
    proposal: review === undefined && !reader ? pendingProposal : undefined,
    discussions: railGroup.columnDiscussions,
    selectDiscussion: setFocusedThread,
    focusComposer: () => setHunkFocus((n) => n + 1),
    showColumn,
  });
  const hostRoutes = useHunkHost(artifactId, pendingProposal, embedded ?? hunkHost);
  const publishedAgents = useProjectAgents();
  /**
   * PCR-FR-QHZN: the file's pending proposal, reviewed in place in the document
   * column. The draft column passes its own review, which wins.
   */
  const { review: artifactReview, footer: reviewFooter } = useArtifactReview({
    artifactId,
    sessions,
    proposal: pendingProposal,
    proposals: promptProposals,
    enabled: review === undefined && !reader,
    locked: readOnly === true,
    onDiscussHunk: hostRoutes?.discuss ?? hunkDiscussion.discuss,
    onAskStep: hostRoutes?.askStep ?? hunkDiscussion.askStep,
    decidedAt: (embedded ?? hunkHost)?.decidedAt,
    // The side loads no discussion of the file, so it takes the shared roster.
    agents: embedded ? publishedAgents : comments.agents,
  });
  const activeReview = review ?? artifactReview;
  const pageView = usePageView({ artifactId, offered: pages && isMarkdown, mode, reviewing: activeReview !== undefined, editor });
  /**
   * PCR-FR-WLTE / EDT-FR-RCHS: the review shows on the rich surface only, so a
   * Markdown file showing its raw surface switches to rich while a proposal is
   * pending.
   */
  const reviewing = artifactReview !== undefined;
  useEffect(() => {
    if (!reviewing || !isMarkdown || session.mode !== "text") return;
    logInfo(["frontend"], "a proposed change switched the tab to rich text", {
      artifactId,
    });
    enterMode("wysiwyg");
  }, [reviewing, isMarkdown, session.mode, enterMode, artifactId]);
  /**
   * PCR-FR-16 / DCR-FR-03: the action row's indication scrolls the document to
   * the first undecided change.
   */
  const showProposal = useCallback(() => {
    if (pendingProposal === undefined) return;
    const first = firstUndecidedHunk(pendingProposal);
    if (first) revealHunk(artifactReviewKey(artifactId), first.id);
  }, [pendingProposal, artifactId]);

  // CMT-FR-28 / CMT-FR-36: where each thread's passage sits on the surface,
  // and which discussion has the focus.
  const hosted = useFragmentHost(fragmentHost, setFocusedThread, rootRef);
  const anchorComments = useMemo(
    () => ({
      threads: [...comments.threads, ...hosted.threads],
      identityError: comments.identityError,
    }),
    [comments.threads, comments.identityError, hosted.threads],
  );
  const anchorGroup = useCommentAnchors({
    editor,
    session,
    mode,
    marksShown: showComments || hosted.active,
    docVersion,
    comments: anchorComments,
    focusedThread,
    setFocusedThread,
    focusThreadId,
    onThreadFocused,
  });
  const { bodyScrollRef, identityBlock } = anchorGroup;
  // EDT-FR-UERT / EDT-FR-NYCP: the document comes back where the author left
  // it when the tab is activated again.
  const rememberScroll = useEditorScrollMemory({
    artifactId,
    mode,
    bodyScrollRef,
    sourceRef,
    sourceHlRef,
    docVersion,
    sourceText,
    setAtTop,
    setExpandOverride,
  });


  // DCR-FR-05 / DCR-FR-06: the proposal's changes, placed in the document as it
  // stands and pushed into the decoration plugin. A hook rather than a block
  // here, because placing a change is a lookup in the text and has nothing to
  // do with the rest of this surface.
  const hunkGroup = useHunkPlacement(
    editor,
    activeReview,
    docVersion,
    mode,
  );

  // HLE-hld-editor.md: the HLD parts of an HLD file, in the Editor tab alone.
  const hld = useHldEditor({ artifactId, enabled: toc && isMarkdown && !reader, editor, mode, source: session.buffer, sourceRef, headings: outline, review: activeReview, agents: comments.agents, sessions });
  const askName = (embedded ?? hunkHost)?.agentName;
  const shownReview = useMemo(() => activeReview && { ...activeReview, askName, ...(hld ? { chipNote: hld.chipNote } : {}) }, [hld, activeReview, askName]);

  // CMT-FR-28 / CMT-FR-05 / DTV-FR-GAEL: the marks and the Comment affordance
  // of the source surface.
  const { sourceAnchors, captureSourceSelection } = useSourceComments({
    mode,
    onSource: railOnSource || reader,
    marksShown: showComments || hosted.active,
    commentBlocked,
    identityBlocked: identityBlock !== null,
    draft,
    sourceText,
    threads: anchorComments.threads,
    focusedThread,
    sourceRef,
    sourceHlRef,
    sourceWrapRef,
    setPendingSelection,
  });

  /**
   * CMT-FR-06: map the rich body's selection onto a range of the Markdown source.
   *
   * The selected text is located in the source near where the body's own offset
   * puts it — the same nearest-occurrence rule re-anchoring uses — because the
   * rendered body and the source differ by exactly the Markdown syntax the
   * WYSIWYG surface hides. `sourceRange` handles both the single-block case and
   * the cross-block one; a selection it cannot place at all opens no thread
   * rather than anchoring to the wrong passage.
   */
  const captureSelection = useCallback(() => {
    if (mode !== "wysiwyg" || commentBlocked || identityBlock !== null) return;
    // An open composer owns the passage until it is submitted or cancelled.
    // Re-reading the selection here would collapse it out from under a draft the
    // author is still writing.
    if (draft) return;
    const sel = typeof window !== "undefined" ? window.getSelection() : null;
    const text = sel?.toString() ?? "";
    if (text.trim() === "") {
      setPendingSelection(null);
      return;
    }
    const source = currentDoc();
    // Nearest to where the *rendered* body puts the selection, not the first
    // occurrence: a spec that repeats a heading would otherwise anchor every
    // thread on the later ones to the first, and CMT-FR-06's promise that the
    // anchor means the same passage in either mode would fail immediately.
    const hint = bodyOffsetOfSelection(editor, sel);
    const range = sourceRange(source, text, hint);
    if (range === null) {
      setPendingSelection(null);
      return;
    }
    setPendingSelection({
      ...range,
      // The quote is read back out of the source, so it is the passage as the
      // file spells it — which is what re-anchoring searches for later.
      quote: source.slice(range.start, range.end),
      ...selectionPoint(sel, bodyScrollRef.current),
    });
  }, [mode, commentBlocked, identityBlock, currentDoc, editor, draft]);

  /**
   * A Markdown file toggled to raw text takes the affordance off screen
   * (CMT-FR-02), so it may not stay armed behind the source surface. The
   * column's opening composer stays, because the column stands in both modes.
   */
  useEffect(() => {
    if (mode !== "wysiwyg") setPendingSelection(null);
  }, [mode]);

  /**
   * CMT-FR-21: a write is when a drifted anchor is recorded, so the next load
   * starts its search from where the passage now is.
   *
   * Keyed on the artifact going clean rather than hung off a Save control,
   * because with EDT-FR-70 there is no longer an interaction to hang it off:
   * the write that lands may be the rest elapsing, a Save, or a close-time
   * flush, and every one of them ends the same way — dirty falling to false.
   */
  const wasDirty = useRef(false);
  useEffect(() => {
    if (wasDirty.current && !doc.dirty) void comments.persistDrift();
    wasDirty.current = doc.dirty;
  }, [doc.dirty, comments]);

  return (
    <EditorView
      findGroup={findGroup}
      railGroup={railGroup}
      anchorGroup={anchorGroup}
      surfaceGroup={surfaceGroup}
      hunkGroup={hunkGroup}
      artifactId={artifactId}
      artifactName={artifactName}
      artifactType={artifactType}
      session={session}
      sessions={sessions}
      doc={doc}
      mode={mode}
      isMarkdown={isMarkdown}
      blocked={blocked}
      fm={fm}
      fmExpanded={fmExpanded}
      atTop={atTop}
      setAtTop={setAtTop}
      setExpandOverride={setExpandOverride}
      rememberScroll={rememberScroll}
      bodyRef={bodyRef}
      origFmRef={origFmRef}
      applyFm={applyFm}
      applySourceText={applySourceText}
      noteEdit={noteEdit}
      sourceText={sourceText}
      sourceAnchors={sourceAnchors}
      imageHost={imageHost}
      report={report}
      review={shownReview}
      reviewFooter={reviewFooter}
      showComments={showComments}
      showActions={showActions}
      outline={toc && isMarkdown ? outline : undefined}
      showResolved={showResolved}
      pendingProposal={pendingProposal}
      onShowProposal={showProposal}
      modeLocked={
        reviewing && isMarkdown
          ? "A proposal is under review. Decide it before you switch to raw text."
          : undefined
      }
      hunkOpening={hunkDiscussion.opening}
      onCancelHunk={hunkDiscussion.cancel}
      onHunkDiscussionOpened={hunkDiscussion.opened}
      hunkFocus={hunkFocus}
      rootRef={rootRef}
      draft={draft}
      setDraft={setDraft}
      focusedThread={focusedThread}
      setFocusedThread={setFocusedThread}
      pendingSelection={pendingSelection}
      setPendingSelection={setPendingSelection}
      pickerOpen={pickerOpen}
      setPickerOpen={setPickerOpen}
      toggleMode={toggleMode}
      captureSelection={captureSelection}
      captureSourceSelection={captureSourceSelection}
      focusThreadFromBody={focusThreadFromBody}
      onHostComment={fragmentHost?.onComment}
      reader={reader}
      hostSplit={hostSplit}
      hostLayout={hostLayout}
      onHostActivate={fragmentHost?.onActivate}
      hld={hld}
      pageView={pageView}
      embedded={embedded}
      waitingEdits={heldByEdits ? undecidedCount(pendingProposal.counts) : 0}
    />
  );

}
