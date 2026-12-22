/**
 * GRU-FR-LRAK: the state of the proof of a draft or of an OpenSpec change. It
 * is read on mount, and again on each event that can change it.
 */
import { useEffect, useState } from "react";

import * as api from "../api";
import { onDraftsChanged, onGraduationRunChanged } from "../events";
import { onSynthesisStatusChanged } from "../eventsSynthesis";
import { logWarn } from "../logging";
import { proofCode } from "../state/proofText";
import type { ProofStatus } from "../types";

/** What a proof is read for. */
export type ProofTarget = { draftId: string } | { streamId: string | null; change: string };

/** One value for each target. A new value drops what was read for the last one. */
export function proofTargetKey(target: ProofTarget): string {
  return "draftId" in target
    ? JSON.stringify(["draft", target.draftId])
    : JSON.stringify(["change", target.streamId, target.change]);
}

/** The status of `target`, or `null` until the first read of it answers. */
export function useProofStatus(target: ProofTarget): ProofStatus | null {
  const key = proofTargetKey(target);
  const [held, setHeld] = useState<{ key: string; status: ProofStatus } | null>(null);

  useEffect(() => {
    let live = true;
    let latest = 0;
    // Async, so a call that throws at once is a refusal too.
    const load = async () => {
      const read = ++latest;
      try {
        const status = await ("draftId" in target
          ? api.getDraftProofStatus(target.draftId)
          : api.getChangeProofStatus(target.streamId, target.change));
        // An answer that a later read overtook is dropped.
        if (live && read === latest && status?.state) setHeld({ key, status });
      } catch (e) {
        // The last status stays. The next event reads again.
        logWarn(["frontend"], "proof status read failed", { code: proofCode(e) });
      }
    };
    void load();
    const subscriptions = [onGraduationRunChanged, onDraftsChanged, onSynthesisStatusChanged].map((on) =>
      Promise.resolve(on(() => void load())).catch(() => null),
    );
    return () => {
      live = false;
      for (const subscription of subscriptions) void subscription.then((unlisten) => unlisten?.());
    };
    // `key` holds each field of `target`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  return held?.key === key ? held.status : null;
}
