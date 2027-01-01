/**
 * The HLD parts of the Editor tab of an HLD file (`HLE-hld-editor.md`): the
 * trace band, the selection that follows the caret, the hunk note, the
 * addressee of a new discussion, and the request of Plan this. It gives the
 * open file to the HLD panel (`HPN-hld-panel.md`), which stands outside the tab.
 *
 * It writes nothing to the file (HLE non-functional requirements).
 */
import { useCallback, useEffect, useState } from "react";
import type { Editor as TiptapEditor } from "@tiptap/react";

import * as api from "../../../api";
import { logDebug } from "../../../logging";
import type { EditSessionStore } from "../../../state/editSessions";
import { takeHldRequest, useHldRequestVersion } from "../../../state/factoryTabs";
import { isHldPath } from "../../../state/hldIndex";
import type { HldFile, HldTrace, ProjectAgent } from "../../../types";
import { useFactoryLoad, type FactoryLoad } from "../../Factory/useFactoryLoad";
import type { EditorReview } from "../props";
import type { DocumentOutline } from "../useDocumentOutline";
import { publishHldEditor } from "./activeHldEditor";
import {
  linkedItems,
  linkNote,
  partRanges,
  partsAt,
  sourceCandidates,
} from "./hldModel";
import { caretOf, revealRange, selectedText, surfaceRanges, type Surface } from "./hldSurface";
import { useHldProject, type HldProject } from "./useHldProject";

/** Everything the Editor view needs of an HLD file. */
export interface HldEditor extends HldProject {
  path: string;
  file: HldFile;
  trace: FactoryLoad<HldTrace>;
  /** The name of the selected part. */
  selected: string | null;
  /** HLE-FR-TVLF: what plans the selected text, or null where nothing is selected. */
  selectionPlan: () => { text: string; plan: () => void } | null;
  /** HLE-FR-BUSC: the line of the action chip of one hunk. */
  chipNote: (hunkId: string) => string | null;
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
  const project = useHldProject({
    index: enabled,
    enabled: (index) => enabled && isHldPath(index, artifactId),
    agents,
    sessions,
  });
  const { index, gaps, planPart } = project;
  const file = enabled && isHldPath(index, artifactId)
    ? (index.files.find((f) => f.path === artifactId) ?? null)
    : null;
  const on = file !== null;
  const parts = file?.parts;
  const [selected, setSelected] = useState<string | null>(null);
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

  const [shownId, setShownId] = useState(artifactId);
  if (shownId !== artifactId) {
    setShownId(artifactId);
    setSelected(null);
  }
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

  // HPN-FR-MKCV: the request that opened this file. It waits for the text of
  // the file.
  const requests = useHldRequestVersion();
  const loaded = source !== "" && (mode === "text" ? sourceRef.current !== null : editor !== null);
  useEffect(() => {
    if (!on || !loaded) return;
    // After this round of effects: React can run the effects of a mount two
    // times, and the second time makes the surface again.
    let live = true;
    queueMicrotask(() => {
      const request = live ? takeHldRequest(artifactId) : null;
      if (request) reveal(request.featureId);
    });
    return () => {
      live = false;
    };
  }, [on, loaded, requests, artifactId, reveal]);

  // HPN-FR-WXMB, HPN-FR-ZHWE: the panel follows the file while it is here.
  useEffect(() => {
    if (!on || !loaded) return;
    return publishHldEditor({ path: artifactId, headings, ranges, selected, select: setSelected, reveal });
  }, [on, loaded, artifactId, headings, ranges, selected, reveal]);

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

  const selectionPlan = useCallback(() => {
    const picked = selectedText(surface(true));
    if (!picked) return null;
    const part = partAt(picked.offset);
    return { text: picked.text, plan: () => planPart(artifactId, part, picked.text) };
  }, [surface, partAt, planPart, artifactId]);

  if (!file) return null;
  return { ...project, path: artifactId, file, trace, selected, selectionPlan, chipNote };
}
