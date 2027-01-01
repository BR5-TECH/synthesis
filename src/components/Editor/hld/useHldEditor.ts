/**
 * The HLD parts of the Editor tab of an HLD file (`HLE-hld-editor.md`): the
 * outline, the Gaps view, the trace band, the selection that follows the caret,
 * the hunk note, the addressee of a new discussion, and the requests of
 * Decompose, Analyze gaps, and Plan this.
 *
 * The hook reads the HLD index from the shared store, and the gaps, the
 * Factory state, the plan, and the trace of the selected part with loaders of
 * their own. It writes nothing to the file (HLE non-functional requirements).
 */
import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import type { Editor as TiptapEditor } from "@tiptap/react";

import * as api from "../../../api";
import { logDebug, logInfo } from "../../../logging";
import type { EditSessionStore } from "../../../state/editSessions";
import { loadFactoryPlan, type FactoryPlan } from "../../../state/factoryPlan";
import { openHldFile, openRoadmapProposal, takeHldRequest, useHldRequestVersion } from "../../../state/factoryTabs";
import { isHldPath, useHldIndex } from "../../../state/hldIndex";
import type { FactoryState, HldFile, HldGaps, HldIndex, HldTrace, ProjectAgent } from "../../../types";
import { useFactoryLoad, type FactoryLoad } from "../../Factory/useFactoryLoad";
import type { EditorReview } from "../props";
import type { DocumentOutline } from "../useDocumentOutline";
import {
  analyzeDraft,
  decomposeDraft,
  linkedItems,
  linkNote,
  partRanges,
  partsAt,
  sourceCandidates,
  type PartRange,
} from "./hldModel";
import { caretOf, revealRange, selectedText, surfaceRanges, type Surface } from "./hldSurface";
import { planHld } from "./planHld";

/** HLE-FR-WLMF: the hidden state of the outline, per file, for the session. */
const hiddenOutlines = new Set<string>();
const outlineListeners = new Set<() => void>();
let outlineVersion = 0;

function setOutlineHidden(path: string, hidden: boolean): void {
  if (hidden) hiddenOutlines.add(path);
  else hiddenOutlines.delete(path);
  outlineVersion += 1;
  for (const listener of outlineListeners) listener();
}

function useOutlineVersion(): number {
  return useSyncExternalStore(
    (listener) => {
      outlineListeners.add(listener);
      return () => outlineListeners.delete(listener);
    },
    () => outlineVersion,
  );
}

/** Forget the hidden outlines. Tests only. */
export function resetHldOutlinesForTest(): void {
  hiddenOutlines.clear();
  outlineVersion = 0;
}

/** HLE-FR-ESMW: the two views of the outline pane. */
export type HldView = "outline" | "gaps";

/** Everything the Editor view needs of an HLD file. */
export interface HldEditor {
  path: string;
  file: HldFile;
  index: HldIndex;
  gaps: FactoryLoad<HldGaps>;
  state: FactoryLoad<FactoryState>;
  plan: FactoryLoad<FactoryPlan | null>;
  trace: FactoryLoad<HldTrace>;
  /** HLE-FR-WXMB: the headings of the buffer, as the table of contents reads them. */
  headings: DocumentOutline;
  /** Where each part of the file stands on the editing surface. */
  ranges: () => PartRange[];
  /** The name of the selected part. */
  selected: string | null;
  select: (part: string | null) => void;
  /** HLE-FR-HCWD, HLE-FR-MKCV: go to a part, in this file or in another one. */
  activate: (path: string, part: string) => void;
  view: HldView;
  setView: (view: HldView) => void;
  outlineHidden: boolean;
  toggleOutline: () => void;
  /** HLE-FR-MJHZ: the nickname of the agent of a slot, or null. */
  planner: string | null;
  architect: string | null;
  decompose: () => void;
  /** HLE-FR-TVLF: plan a part of an HLD file, or the text of no part. */
  planPart: (path: string, part: string | null, text?: string) => void;
  /** HLE-FR-TVLF: what plans the selected text, or null where nothing is selected. */
  selectionPlan: () => { text: string; plan: () => void } | null;
  /** HLE-FR-UDGS: ask the planner for a gap analysis. */
  analyzeGaps: () => void;
  /** HLE-FR-BUSC: the line of the action chip of one hunk. */
  chipNote: (hunkId: string) => string | null;
}

/**
 * FDS-FR-DIKX: the nickname of the agent of a slot. A slot that holds null
 * resolves to the default agent.
 */
export function nicknameOf(agents: readonly ProjectAgent[], id: string | null): string | null {
  const entry = id
    ? agents.find((a) => a.agent.id === id)
    : agents.find((a) => a.scope === "builtin");
  return entry?.agent.nickname ?? null;
}

export function useHldEditor(input: {
  artifactId: string;
  enabled: boolean;
  editor: TiptapEditor | null;
  mode: "wysiwyg" | "text";
  source: string;
  sourceRef: React.RefObject<HTMLTextAreaElement | null>;
  headings: DocumentOutline;
  review: EditorReview | undefined;
  agents: readonly ProjectAgent[];
  sessions: EditSessionStore;
}): HldEditor | null {
  const { artifactId, enabled, editor, mode, source, sourceRef, headings, review, agents, sessions } = input;
  const index = useHldIndex(enabled);
  const file = enabled && isHldPath(index, artifactId)
    ? (index.files.find((f) => f.path === artifactId) ?? null)
    : null;
  const on = file !== null;
  const parts = file?.parts;
  const gaps = useFactoryLoad("hld_gaps", api.loadHldGaps, { enabled: on, events: ["hld", "factory"] });
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: on, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: on, events: ["factory"] });
  const [selected, setSelected] = useState<string | null>(null);
  const [view, setView] = useState<HldView>("outline");
  const selectedPart = parts?.find((p) => p.key === selected) ?? null;
  // HLE-FR-ZQZR: the band shows for a requirement and for a part that a ticket links.
  const traced = selectedPart !== null &&
    (selectedPart.kind === "requirement" || linkedItems(gaps.data, selectedPart.key).length > 0);
  const loadTrace = useCallback(() => api.loadHldTrace(selected ?? ""), [selected]);
  const trace = useFactoryLoad("hld_trace", loadTrace, {
    enabled: on && traced,
    key: selected ?? "",
    events: ["hld", "factory"],
  });
  useOutlineVersion();
  const outlineHidden = hiddenOutlines.has(artifactId);

  // `live` reads the textarea, which is ahead of the buffer during an event. A
  // render reads the buffer, because the textarea takes it only at the commit.
  const surface = useCallback(
    (live: boolean): Surface => ({
      editor,
      textarea: sourceRef.current,
      mode,
      source: live && mode === "text" ? (sourceRef.current?.value ?? source) : source,
    }),
    [editor, mode, source, sourceRef],
  );
  const ranges = useCallback(() => (parts ? surfaceRanges(surface(false), parts) : []), [surface, parts]);
  const liveRanges = useCallback(() => (parts ? surfaceRanges(surface(true), parts) : []), [surface, parts]);
  const partAt = useCallback((offset: number) => partsAt(liveRanges(), offset)[0]?.key ?? null, [liveRanges]);

  useEffect(() => setSelected(null), [artifactId]);
  // HLE-FR-FJSB: a selected part that no longer exists clears the selection.
  useEffect(() => {
    if (selected !== null && parts && !parts.some((p) => p.key === selected)) setSelected(null);
  }, [parts, selected]);

  // HLE-FR-PNUW: the caret selects the innermost part that holds it.
  useEffect(() => {
    if (!on) return;
    const follow = () => {
      const caret = caretOf(surface(true));
      if (caret !== null) setSelected(partAt(caret));
    };
    if (mode === "wysiwyg" && editor) {
      editor.on("selectionUpdate", follow);
      return () => {
        editor.off("selectionUpdate", follow);
      };
    }
    const el = sourceRef.current;
    if (mode !== "text" || !el) return;
    el.addEventListener("click", follow);
    el.addEventListener("keyup", follow);
    return () => {
      el.removeEventListener("click", follow);
      el.removeEventListener("keyup", follow);
    };
  }, [on, mode, editor, sourceRef, surface, partAt]);

  const reveal = useCallback(
    (part: string) => {
      const range = liveRanges().find((r) => r.key === part);
      const moved = range ? revealRange(surface(true), range) : false;
      // After the move, which selects by the caret.
      setSelected(part);
      logDebug(["frontend"], "hld part selected", { moved });
    },
    [liveRanges, surface],
  );

  // HLE-FR-ESMW / HLE-FR-MKCV: the request that opened this file. It waits for
  // the text of the file.
  const requests = useHldRequestVersion();
  const loaded = source !== "" && (mode === "text" ? sourceRef.current !== null : editor !== null);
  useEffect(() => {
    if (!on || !loaded) return;
    const request = takeHldRequest(artifactId);
    if (!request) return;
    if (request.gapFilter) {
      setView("gaps");
      setOutlineHidden(artifactId, false);
    }
    if (request.featureId) reveal(request.featureId);
  }, [on, loaded, requests, artifactId, reveal]);

  const activate = useCallback(
    (path: string, part: string) => {
      if (path !== artifactId) openHldFile(path, { featureId: part });
      else reveal(part);
    },
    [artifactId, reveal],
  );

  const hunks = review?.hunks;
  const gapData = gaps.data;
  const chipNote = useCallback(
    (hunkId: string) => {
      const hunk = hunks?.find((h) => h.id === hunkId);
      // A hunk applies to the text of the file, in both modes.
      return hunk && parts ? linkNote(source, partRanges(sourceCandidates(source), parts), gapData, hunk) : null;
    },
    [hunks, parts, source, gapData],
  );

  const factoryState = state.data;
  const factoryPlan = plan.data;
  const roles = factoryState?.roles ?? null;
  const planner = nicknameOf(agents, roles?.planning ?? null);
  const architect = nicknameOf(agents, roles?.architecture ?? null);

  const decompose = useCallback(() => {
    logInfo(["frontend"], "decompose asked from the hld editor", { selected: selected !== null });
    void openRoadmapProposal(null, decomposeDraft(selected, artifactId));
  }, [selected, artifactId]);

  const analyzeGaps = useCallback(() => {
    logInfo(["frontend"], "gap analysis asked from the hld editor", { selected: selected !== null });
    void openRoadmapProposal(null, analyzeDraft(selected, artifactId));
  }, [selected, artifactId]);

  const planText = useCallback(
    (path: string, part: string | null, text = "") => {
      const linked = part === null ? [] : linkedItems(gapData, part);
      void planHld({ path, part, text, linked, sessions, plan: factoryPlan, state: factoryState });
    },
    [gapData, sessions, factoryPlan, factoryState],
  );

  const selectionPlan = useCallback(() => {
    const picked = selectedText(surface(true));
    if (!picked) return null;
    const part = partAt(picked.offset);
    return { text: picked.text, plan: () => planText(artifactId, part, picked.text) };
  }, [surface, partAt, planText, artifactId]);

  if (!file) return null;
  return {
    path: artifactId,
    file,
    index,
    gaps,
    state,
    plan,
    trace,
    headings,
    ranges,
    selected,
    select: setSelected,
    activate,
    view,
    setView,
    outlineHidden,
    toggleOutline: () => setOutlineHidden(artifactId, !outlineHidden),
    planner,
    architect,
    decompose,
    planPart: planText,
    selectionPlan,
    analyzeGaps,
    chipNote,
  };
}
