/**
 * The preselection of a draft that follows a run
 * (`../../../specifications/ui/GSD-graduation-start-dialog.md` GSD-FR-RAFP to
 * GSD-FR-HRBJ).
 */

import { useEffect, useRef, useState } from "react";

import { logInfo } from "../../logging";
import { followPreselection, type FollowPreselection, type Listing } from "../../state/graduation";
import type { GraduationRun, WorkStreamSummary } from "../../types";

export interface FollowedRunInput {
  followsRunId: string | null | undefined;
  runs: Listing<GraduationRun>;
  streams: Listing<WorkStreamSummary>;
  activeWorktreePath: string | "reading" | "failed";
  /** GSD-FR-DCLQ: the preselection waits for the OpenSpec mode read. */
  modeSettled: boolean;
  onStream: (streamId: string) => void;
  onDirect: () => void;
  onImplement: () => void;
}

export interface FollowedRun {
  /** GSD-FR-HRBJ: false while the confirm has to wait. */
  settled: boolean;
  /** The words about the followed run, or null for a draft that follows none. */
  statement: string | null;
  /** GSD-FR-HRBJ: the author chose a destination or a stream, which stands. */
  chosePlace: () => void;
  /** GSD-FR-HRBJ: the author chose what the run makes, which stands. */
  choseMode: (implement: boolean) => void;
}

export function useFollowedRun(input: FollowedRunInput): FollowedRun {
  const [result, setResult] = useState<FollowPreselection | null>(null);
  const placeChosen = useRef(false);
  const modeChosen = useRef<boolean | null>(null);
  const { followsRunId, runs, streams, activeWorktreePath, modeSettled } = input;

  useEffect(() => {
    if (!followsRunId || !modeSettled || result) return;
    const found = followPreselection(followsRunId, runs, streams, activeWorktreePath);
    if (!found) return;
    setResult(found);
    const choice = found.choice;
    logInfo(["frontend"], "graduation start settled the followed run", {
      runId: followsRunId,
      destination: choice?.destination ?? "default",
    });
    if (!choice || placeChosen.current) return;
    if (choice.destination === "stream") {
      input.onStream(choice.streamId);
      return;
    }
    // GSD-FR-AGPL: Work directly makes no change proposal, so a choice of
    // Propose that the author made keeps the dialog where it rests.
    if (modeChosen.current === false) return;
    input.onDirect();
    input.onImplement();
    // The callbacks are read at the moment the preselection settles.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [followsRunId, modeSettled, runs, streams, activeWorktreePath, result]);

  return {
    settled: !followsRunId || result !== null,
    statement: !followsRunId
      ? null
      : (result?.statement ?? "Reading the run this change follows…"),
    chosePlace: () => {
      placeChosen.current = true;
    },
    choseMode: (implement) => {
      modeChosen.current = implement;
    },
  };
}
