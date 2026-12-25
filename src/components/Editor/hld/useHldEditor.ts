/**
 * The HLD parts of the Editor tab of an HLD file (`HLE-hld-editor.md`): the
 * outline, the trace band, the gap marks, the hunk badges and the hunk note,
 * the Sees line, the addressee of a new discussion, and Decompose.
 *
 * The hook reads the HLD index from the shared store, and the gaps, the
 * Factory state, the plan, and the trace of the selected feature with loaders
 * of their own. It writes nothing to the file (HLE non-functional
 * requirements).
 */
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";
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
import { analyzeDraft, citedNote, decomposeDraft, featureRanges, hunksByFeature } from "./hldModel";
import { revealFeature, richFeatureAtCaret, sourceFeatureAtCaret, titledBlockFinder } from "./hldSurface";
import { planHld, type HldPlanText } from "./planHld";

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

/** Everything the Editor view needs of an HLD file. */
export interface HldEditor {
  path: string;
  file: HldFile;
  index: HldIndex;
  gaps: FactoryLoad<HldGaps>;
  state: FactoryLoad<FactoryState>;
  plan: FactoryLoad<FactoryPlan | null>;
  trace: FactoryLoad<HldTrace>;
  selected: string | null;
  select: (featureId: string | null) => void;
  /** HLE-FR-PNUW: activate a feature of the outline. */
  activate: (path: string, featureId: string) => void;
  gapsOnly: boolean;
  setGapsOnly: (on: boolean) => void;
  outlineHidden: boolean;
  toggleOutline: () => void;
  /** HLE-FR-NYCS: the pending hunks of each feature. */
  hunks: Map<string, string[]>;
  revealHunk: (hunkId: string) => void;
  /** HLE-FR-MJHZ: the nickname of the agent of a slot, or null. */
  planner: string | null;
  architect: string | null;
  decompose: () => void;
  /** HLE-FR-TVLF: plan one feature of an HLD file. */
  planFeature: (file: HldFile, featureId: string) => void;
  /** HLE-FR-TVLF: what plans the selected text, or null where nothing is selected. */
  selectionPlan: () => { text: string; plan: () => void } | null;
  /** HLE-FR-UDGS: ask the planner for a gap analysis. */
  analyzeGaps: () => void;
  /** HLE-FR-BNYR: open a specification of the group **Not in the HLD**. */
  openSpecification: (path: string) => void;
  /** HLE-FR-BUSC: the line of the action chip of one hunk. */
  chipNote: (hunkId: string) => string | null;
}

/**
 * FDS-FR-DIKX: the nickname of the agent of a slot. A slot that holds null
 * resolves to the first available agent of the roster.
 */
export function nicknameOf(agents: readonly ProjectAgent[], id: string | null): string | null {
  const entry = id
    ? agents.find((a) => a.agent.id === id)
    : agents.find((a) => a.availability === "ready");
  return entry?.agent.nickname ?? null;
}

export function useHldEditor(input: {
  artifactId: string;
  enabled: boolean;
  editor: TiptapEditor | null;
  mode: "wysiwyg" | "text";
  source: string;
  sourceRef: React.RefObject<HTMLTextAreaElement | null>;
  review: EditorReview | undefined;
  agents: readonly ProjectAgent[];
  sessions: EditSessionStore;
}): HldEditor | null {
  const { artifactId, enabled, editor, mode, source, sourceRef, review, agents, sessions } = input;
  const index = useHldIndex(enabled);
  const file = enabled && isHldPath(index, artifactId)
    ? (index.files.find((f) => f.path === artifactId) ?? null)
    : null;
  const on = file !== null;
  const gaps = useFactoryLoad("hld_gaps", api.loadHldGaps, { enabled: on, events: ["hld", "factory"] });
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: on, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: on, events: ["factory"] });
  const [selected, setSelected] = useState<string | null>(null);
  const [gapsOnly, setGapsOnly] = useState(false);
  const loadTrace = useCallback(() => api.loadHldTrace(selected ?? ""), [selected]);
  const trace = useFactoryLoad("hld_trace", loadTrace, {
    enabled: on && selected !== null,
    key: selected ?? "",
    events: ["hld", "factory"],
  });
  useOutlineVersion();
  const outlineHidden = hiddenOutlines.has(artifactId);

  const ids = useMemo(() => new Set(file?.features.map((f) => f.id) ?? []), [file]);

  // HLE-FR-FJSB: a selected feature that no longer exists clears the selection.
  useEffect(() => {
    if (selected !== null && on && !ids.has(selected)) setSelected(null);
  }, [ids, selected, on]);

  // HLE-FR-PNUW: the caret selects the feature that holds it.
  useEffect(() => {
    if (!on) return;
    if (mode === "wysiwyg" && editor) {
      const follow = () => {
        const at = richFeatureAtCaret(editor, ids);
        if (at) setSelected(at);
      };
      editor.on("selectionUpdate", follow);
      return () => {
        editor.off("selectionUpdate", follow);
      };
    }
    const el = sourceRef.current;
    if (mode !== "text" || !el) return;
    const follow = () => {
      const at = sourceFeatureAtCaret(el, ids);
      if (at) setSelected(at);
    };
    el.addEventListener("click", follow);
    el.addEventListener("keyup", follow);
    return () => {
      el.removeEventListener("click", follow);
      el.removeEventListener("keyup", follow);
    };
  }, [on, mode, editor, ids, sourceRef]);

  const reveal = useCallback(
    (featureId: string) => {
      setSelected(featureId);
      const moved = revealFeature(editor, sourceRef.current, mode, featureId);
      logDebug(["frontend"], "hld feature selected", { moved });
    },
    [editor, sourceRef, mode],
  );

  // HLE-FR-ESMW / HLE-FR-MKCV: the request that opened this file.
  const requests = useHldRequestVersion();
  const loaded = mode === "text" ? sourceRef.current !== null : editor !== null;
  useEffect(() => {
    if (!on || !loaded) return;
    const request = takeHldRequest(artifactId);
    if (!request) return;
    if (request.gapFilter) setGapsOnly(true);
    if (request.featureId) reveal(request.featureId);
  }, [on, loaded, requests, artifactId, reveal]);

  const activate = useCallback(
    (path: string, featureId: string) => {
      // HLE-FR-MKCV: a feature of another file opens that file and selects it there.
      if (path !== artifactId) openHldFile(path, { featureId });
      else reveal(featureId);
    },
    [artifactId, reveal],
  );

  const hunkList = review?.hunks;
  const hunks = useMemo(
    () => (on && hunkList ? hunksByFeature(source, featureRanges(source, ids), hunkList) : new Map<string, string[]>()),
    [on, hunkList, source, ids],
  );
  const featureOfHunk = useMemo(() => {
    const out = new Map<string, string>();
    for (const [featureId, list] of hunks) for (const id of list) out.set(id, featureId);
    return out;
  }, [hunks]);
  const factoryState = state.data;
  const chipNote = useCallback(
    (hunkId: string) => citedNote(factoryState, featureOfHunk.get(hunkId) ?? null),
    [factoryState, featureOfHunk],
  );
  const onReveal = review?.onReveal;
  const revealHunk = useCallback((hunkId: string) => onReveal?.(hunkId), [onReveal]);

  const roles = factoryState?.roles ?? null;
  const planner = nicknameOf(agents, roles?.planning ?? null);
  const architect = nicknameOf(agents, roles?.architecture ?? null);

  const decompose = useCallback(() => {
    const named = selected ? [selected] : (file?.features ?? []).map((f) => f.id).filter((id) => gaps.data?.unplanned.includes(id));
    logInfo(["frontend"], "decompose asked from the hld editor", { features: named.length });
    void openRoadmapProposal(null, decomposeDraft(named, artifactId));
  }, [selected, file, gaps.data, artifactId]);

  const factoryPlan = plan.data;
  const planText = useCallback(
    (path: string, about: HldPlanText) => {
      void planHld({ path, about, ids, sessions, plan: factoryPlan, state: factoryState });
    },
    [ids, sessions, factoryPlan, factoryState],
  );

  const planFeatureOf = useCallback(
    (at: HldFile, featureId: string) => {
      const feature = at.features.find((f) => f.id === featureId);
      if (feature) planText(at.path, { featureId, text: feature.title, offsetIn: () => null });
    },
    [planText],
  );

  const selectionPlan = useCallback(() => {
    if (mode === "text") {
      const el = sourceRef.current;
      if (!el || el.selectionStart === el.selectionEnd) return null;
      const text = el.value.slice(el.selectionStart, el.selectionEnd);
      const offset = el.selectionStart;
      const featureId = sourceFeatureAtCaret(el, ids);
      if (text.trim() === "") return null;
      return { text, plan: () => planText(artifactId, { featureId, text, offsetIn: () => offset }) };
    }
    if (!editor || editor.state.selection.empty) return null;
    const { from, to } = editor.state.selection;
    const text = editor.state.doc.textBetween(from, to, "\n");
    if (text.trim() === "") return null;
    const featureId = richFeatureAtCaret(editor, ids);
    const offsetIn = titledBlockFinder(editor);
    return { text, plan: () => planText(artifactId, { featureId, text, offsetIn }) };
  }, [mode, sourceRef, editor, ids, planText, artifactId]);

  const analyzeGaps = useCallback(() => {
    logInfo(["frontend"], "gap analysis asked from the hld editor", { feature: selected ?? "" });
    void openRoadmapProposal(null, analyzeDraft(selected, artifactId));
  }, [selected, artifactId]);

  const openSpecification = useCallback((path: string) => {
    logDebug(["frontend"], "specification opened from the hld outline", { path });
    openHldFile(path);
  }, []);

  if (!file) return null;
  return {
    path: artifactId,
    file,
    index,
    gaps,
    state,
    plan,
    trace,
    selected,
    select: setSelected,
    activate,
    gapsOnly,
    setGapsOnly,
    outlineHidden,
    toggleOutline: () => setOutlineHidden(artifactId, !outlineHidden),
    hunks,
    revealHunk,
    planner,
    architect,
    decompose,
    planFeature: planFeatureOf,
    selectionPlan,
    analyzeGaps,
    openSpecification,
    chipNote,
  };
}
