/**
 * The Commits panel record of one worktree: the mode, the target branch, the
 * artifact-type lens, the in-tree text search, and the collapsed folder keys
 * (CHG-FR-07, PSS-FR-15, PSS-FR-MXLU).
 *
 * The record is read once when the panel mounts and is written whole. The
 * panel is mounted again by a surface switch and by a worktree switch
 * (CHG-FR-25), so each mount restores the record of the active worktree.
 *
 * Check state is not part of the record and is never written (CHG-FR-32).
 */
import { useEffect, useMemo, useRef, useState } from "react";
import * as api from "../../api";
import {
  DEFAULT_TYPE_LENS,
  filterToLens,
  lensToFilter,
  type TypeLens,
} from "../../artifactTypes";
import { logWarn } from "../../logging";
import type { ChangesMode } from "../../types";

/**
 * How long a burst of view changes waits before one write: a run of
 * keystrokes in the text search, or folders collapsed one after another.
 */
export const PANEL_RECORD_DEBOUNCE_MS = 300;

type CollapsedUpdate = (prev: Set<string>) => Set<string>;

export interface ChangesPanelRecord {
  mode: ChangesMode;
  setMode: (mode: ChangesMode) => void;
  targetBranch: string | null;
  setTargetBranch: (branch: string | null) => void;
  /** CHG-FR-15: All artifacts where nothing is saved. */
  typeFilter: TypeLens;
  setTypeFilter: (lens: TypeLens) => void;
  text: string;
  setText: (text: string) => void;
  /** CHG-FR-17: the folder keys the panel renders collapsed. */
  collapsed: Set<string>;
  updateCollapsed: (update: CollapsedUpdate) => void;
  /** The record has landed, so the panel can read its change set. */
  restored: boolean;
}

/** The part of the record that chooses the comparison. A change to it is written at once. */
function headOf(mode: ChangesMode, target: string | null): string {
  return JSON.stringify([mode, target ?? ""]);
}

/**
 * A stable identity of the whole record, so a value that only arrived from
 * the backend is not written back. The collapsed keys are sorted, so one set
 * has one identity.
 */
function signatureOf(
  mode: ChangesMode,
  target: string | null,
  lens: TypeLens,
  text: string,
  collapsed: string[],
): string {
  return JSON.stringify([mode, target ?? "", lens, text, collapsed]);
}

export function useChangesPanelRecord(): ChangesPanelRecord {
  const [mode, setModeState] = useState<ChangesMode>("uncommitted");
  const [targetBranch, setTargetState] = useState<string | null>(null);
  const [typeFilter, setLensState] = useState<TypeLens>(DEFAULT_TYPE_LENS);
  const [text, setTextState] = useState("");
  const [collapsed, setCollapsedState] = useState<Set<string>>(new Set());
  // The record has to land before the first list call, or the panel would
  // fetch for the wrong mode and then fetch again. Nothing is written before
  // it lands, or the defaults would replace what was stored.
  const [restored, setRestored] = useState(false);

  /** The signature of the last write that landed, or of the restore. */
  const persisted = useRef<string | null>(null);
  /** The comparison part of the last write sent, to tell a mode change from a view change. */
  const dispatchedHead = useRef<string | null>(null);
  /** The number of the newest write, so an older write that lands later does not claim `persisted`. */
  const writeSeq = useRef(0);

  /**
   * The fields the author changed before the restore landed. The lens and the
   * text search are live from the first paint, so the restore keeps a change
   * the author already made and fills in only the rest.
   */
  const touched = useRef({ mode: false, target: false, lens: false, text: false });
  /**
   * The current values, written before the state, so the restore sees what the
   * author already did without waiting for a render.
   */
  const current = useRef({
    mode: "uncommitted" as ChangesMode,
    target: null as string | null,
    lens: DEFAULT_TYPE_LENS as TypeLens,
    text: "",
    collapsed: new Set<string>(),
  });

  // CHG-FR-07 / CHG-FR-25: restore the record of the active worktree. Where
  // no target is saved, CHG-FR-06 takes the repository's default branch.
  useEffect(() => {
    let cancelled = false;
    void (async () => {
      let state: Awaited<ReturnType<typeof api.loadChangesPanelState>> | null = null;
      try {
        state = await api.loadChangesPanelState();
      } catch (error) {
        // A record that cannot be read leaves the panel on its defaults. It
        // does not block the panel.
        logWarn(["frontend"], "changes panel state could not be read", {
          error: String(error),
        });
      }
      if (cancelled) return;
      let restoredTarget = state?.targetBranch;
      if (!restoredTarget && !touched.current.target) {
        try {
          restoredTarget = await api.getDefaultBranch();
        } catch {
          // Not a repository, or no branches yet. The list call shows the
          // real reason in the panel.
        }
      }
      if (cancelled) return;

      const c = current.current;
      if (!touched.current.mode && state) c.mode = state.mode;
      if (!touched.current.target && restoredTarget) c.target = restoredTarget;
      if (!touched.current.lens) c.lens = filterToLens(state?.artifactTypeFilter);
      if (!touched.current.text) c.text = state?.textFilter ?? "";
      // Nothing can collapse before the tree renders, and the tree waits for
      // the restore. A union still keeps both halves if that changes.
      c.collapsed = new Set([...c.collapsed, ...(state?.collapsedPaths ?? [])]);

      setModeState(c.mode);
      setTargetState(c.target);
      setLensState(c.lens);
      setTextState(c.text);
      setCollapsedState(c.collapsed);
      // The guard holds what the store holds, so the restore itself writes
      // nothing, and a change the author made before it landed is written. A
      // target taken from the default branch is derived again on the next open
      // (CHG-FR-06), so it counts as stored.
      persisted.current = signatureOf(
        touched.current.mode ? (state?.mode ?? "uncommitted") : c.mode,
        touched.current.target ? (state?.targetBranch ?? null) : c.target,
        filterToLens(state?.artifactTypeFilter),
        state?.textFilter ?? "",
        [...new Set(state?.collapsedPaths ?? [])].sort(),
      );
      // The comparison the store holds. A mode or target the author chose
      // before the restore differs from it, so it is written at once.
      dispatchedHead.current = headOf(
        touched.current.mode ? (state?.mode ?? "uncommitted") : c.mode,
        touched.current.target ? (state?.targetBranch ?? null) : c.target,
      );
      setRestored(true);
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  // CHG-FR-07: write the record whole after a change. A change of mode or
  // target is written at once; a change of the view waits for the burst to
  // end. A failed write is not assumed to have landed, so the next change
  // writes again.
  useEffect(() => {
    if (!restored) return;
    const paths = [...collapsed].sort();
    const next = signatureOf(mode, targetBranch, typeFilter, text, paths);
    if (persisted.current === next) return;
    const head = headOf(mode, targetBranch);
    const write = () => {
      const ticket = ++writeSeq.current;
      dispatchedHead.current = head;
      void api
        .saveChangesPanelState({
          mode,
          targetBranch: targetBranch ?? undefined,
          artifactTypeFilter: lensToFilter(typeFilter),
          textFilter: text,
          collapsedPaths: paths,
        })
        .then(() => {
          if (ticket === writeSeq.current) persisted.current = next;
        })
        .catch((error) => {
          // The mode is a closed set; the text, the paths and the branch name
          // are the author's and are not logged.
          logWarn(["frontend"], "changes panel state could not be saved", {
            mode,
            error: String(error),
          });
        });
    };
    if (dispatchedHead.current !== head) {
      write();
      return;
    }
    const timer = setTimeout(write, PANEL_RECORD_DEBOUNCE_MS);
    // A pending write is cancelled, not flushed, on unmount. A worktree switch
    // unmounts the panel after the backend already points at the new worktree
    // (PSS-FR-16), so a flush would write this record into that worktree.
    return () => clearTimeout(timer);
  }, [mode, targetBranch, typeFilter, text, collapsed, restored]);

  // Each setter marks its field touched and updates the mirror before the
  // state, so a restore that lands between the two still sees the change. The
  // setters read only refs, so they keep one identity for the life of the
  // panel.
  const setters = useMemo(
    () => ({
      setMode: (next: ChangesMode) => {
        touched.current.mode = true;
        current.current.mode = next;
        setModeState(next);
      },
      setTargetBranch: (next: string | null) => {
        touched.current.target = true;
        current.current.target = next;
        setTargetState(next);
      },
      setTypeFilter: (lens: TypeLens) => {
        touched.current.lens = true;
        current.current.lens = lens;
        setLensState(lens);
      },
      setText: (value: string) => {
        touched.current.text = true;
        current.current.text = value;
        setTextState(value);
      },
      updateCollapsed: (update: CollapsedUpdate) => {
        const next = update(current.current.collapsed);
        if (next === current.current.collapsed) return;
        current.current.collapsed = next;
        setCollapsedState(next);
      },
    }),
    [],
  );

  return {
    ...setters,
    mode,
    targetBranch,
    typeFilter,
    text,
    collapsed,
    restored,
  };
}
