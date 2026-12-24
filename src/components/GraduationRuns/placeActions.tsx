/**
 * **Follow-up task** and **Open terminal** of a run at rest
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-FITU to
 * GRU-FR-TBXR).
 *
 * Neither acts on the run: one creates a draft that remembers it, and one opens
 * the author's own terminal where it worked.
 */

import { useEffect, useId, useRef, useState } from "react";

import { logInfo, logWarn } from "../../logging";
import { projectIsOnWindows } from "../../state/environmentAddress";
import { placeBlocks, runPlaceOf, terminalTargetOf } from "../../state/graduation";
import type { GraduationRun, TerminalSummary } from "../../types";
import { RunTerminalMenu } from "./terminalMenu";
import { usePlaceFacts } from "./usePlaceFacts";

export interface RunPlaceHandlers {
  /** GRU-FR-WTWI: creates the follow-up draft and opens it. */
  onFollowUp: (runId: string) => unknown;
  /** GRU-FR-DQCQ: opens and focuses the tab of a new terminal. */
  onOpenTerminal: (session: TerminalSummary) => void;
}

export function RunPlaceActions({
  run,
  places,
}: {
  run: GraduationRun;
  places: RunPlaceHandlers;
}) {
  const facts = usePlaceFacts(run.id);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const creating = useRef(false);
  const followId = useId();
  const terminalId = useId();
  const place = runPlaceOf(run);
  const blocks = place ? placeBlocks(place, facts) : null;
  // GRU-FR-TBXR: the terminal surface is not offered on Windows.
  const terminal = !projectIsOnWindows();
  const terminalBlock = terminal ? (blocks?.terminal ?? null) : null;
  // GRU-FR-MQKA: a menu whose button becomes disabled closes for good.
  useEffect(() => {
    if (!anchor || !terminalBlock) return;
    anchor.focus();
    setAnchor(null);
  }, [anchor, terminalBlock]);
  if (!place || !blocks) return null;
  const shared = blocks.followUp !== null && blocks.followUp === terminalBlock;

  const followUp = async () => {
    // GRU-FR-WTWI: a second activation while the creation runs is ignored.
    if (blocks.followUp || creating.current) return;
    creating.current = true;
    logInfo(["frontend"], "follow-up task requested", { runId: run.id });
    try {
      await places.onFollowUp(run.id);
    } catch {
      logWarn(["frontend"], "follow-up task failed", { runId: run.id });
    } finally {
      creating.current = false;
    }
  };

  const closeMenu = (restoreFocus: boolean) => {
    if (restoreFocus) anchor?.focus();
    setAnchor(null);
  };

  return (
    <>
      <button
        type="button"
        className="btn btn--sm btn--default"
        data-action="follow-up"
        aria-disabled={blocks.followUp ? true : undefined}
        aria-describedby={blocks.followUp ? followId : undefined}
        onClick={() => void followUp()}
      >
        Follow-up task
      </button>
      {terminal && (
        <button
          type="button"
          className="btn btn--sm btn--default"
          data-action="open-terminal"
          aria-haspopup="menu"
          aria-expanded={anchor !== null}
          aria-disabled={terminalBlock ? true : undefined}
          aria-describedby={terminalBlock ? (shared ? followId : terminalId) : undefined}
          onClick={(e) => {
            if (terminalBlock) return;
            setAnchor(anchor ? null : e.currentTarget);
          }}
        >
          Open terminal
        </button>
      )}
      {/* GRU-FR-SHQM: each reason is visible text. One reason that holds both
          buttons stands one time. */}
      {blocks.followUp && (
        <p className="graduation__place-reason" id={followId}>
          {shared || !terminal ? blocks.followUp : `Follow-up task: ${blocks.followUp}`}
        </p>
      )}
      {terminalBlock && !shared && (
        <p className="graduation__place-reason" id={terminalId}>
          {`Open terminal: ${terminalBlock}`}
        </p>
      )}
      {anchor && !terminalBlock && (
        <RunTerminalMenu
          run={run}
          target={terminalTargetOf(place)}
          anchor={anchor}
          onClose={closeMenu}
          onCreated={(session) => {
            setAnchor(null);
            places.onOpenTerminal(session);
          }}
        />
      )}
    </>
  );
}
