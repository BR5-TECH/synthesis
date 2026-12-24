/**
 * The executor of a run: its name, what a run waits for, and the move to
 * another one (GRU-FR-EXNM, GRU-FR-WAIX, GRU-FR-MVEX).
 */
import { useCallback, useEffect, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import type { GraduationRun } from "../../types";
import type { ExecutorPoolState, ExecutorView } from "../../types/compute";
import { computeErrorCode, computeErrorMessage } from "../compute/computeText";
import { useComputeChanged } from "../compute/useComputeData";

/** The states in which a run holds its queue and does no agent work. */
const RESTS: ReadonlyArray<GraduationRun["state"]> = ["interrupted", "blocked", "awaiting_author"];

function usePool(enabled: boolean): ExecutorPoolState | null {
  const [pool, setPool] = useState<ExecutorPoolState | null>(null);
  const load = useCallback(() => {
    if (!enabled) return;
    api
      .loadExecutorPool()
      .then((loaded) => setPool(Array.isArray(loaded?.executors) ? loaded : null))
      .catch((reason) =>
        logWarn(["frontend", "remote"], "executor pool could not be read", {
          code: computeErrorCode(reason),
        }),
      );
  }, [enabled]);
  useEffect(() => load(), [load]);
  useComputeChanged(load);
  return pool;
}

export function ExecutorLine({ run, onMoved }: { run: GraduationRun; onMoved: () => void }) {
  const executor = run.executor;
  const pool = usePool(Boolean(executor));
  const [choosing, setChoosing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const rests = RESTS.includes(run.state);
  useEffect(() => {
    if (!rests) setChoosing(false);
  }, [rests]);
  if (!executor) return null;

  const own = executor.id ?? null;
  const members = pool?.executors ?? [];
  if (own === null && !members.some((member) => member.providerId !== null)) return null;

  const same = (member: ExecutorView) => member.providerId === own;
  const waits =
    run.state === "interrupted" &&
    run.interruption?.reason === "remote_failed" &&
    members.find(same)?.state === "no_answer";
  const others = members.filter((member) => !same(member) && member.state === "ready");

  const move = async (member: ExecutorView) => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await api.moveGraduationRun(run.id, member.providerId);
      logInfo(["frontend", "remote"], "a run was moved to another executor", { runId: run.id });
      setChoosing(false);
      onMoved();
    } catch (reason) {
      logWarn(["frontend", "remote"], "a run was not moved", {
        runId: run.id,
        code: computeErrorCode(reason),
      });
      setError(computeErrorMessage(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="run-executor" aria-label="Executor">
      <p className="run-executor__name">
        Executor: <strong>{executor.label}</strong>
        {rests && others.length > 0 && (
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            aria-expanded={choosing}
            onClick={() => setChoosing((open) => !open)}
          >
            Move to another executor
          </button>
        )}
      </p>
      {waits && (
        <p className="run-executor__note" role="status">
          {executor.label} does not answer. The run continues by itself when it answers.
        </p>
      )}
      {choosing && rests && (
        <div className="run-executor__choices">
          <p className="run-executor__note">
            Edits that are still on {executor.label} come back first where it answers. Where it does
            not answer, they are lost.
          </p>
          {others.map((member) => (
            <button
              key={member.providerId ?? "this_machine"}
              type="button"
              className="btn btn--default btn--sm"
              aria-disabled={busy}
              onClick={() => void move(member)}
            >
              Move to {member.label}
            </button>
          ))}
        </div>
      )}
      {error && (
        <p className="compute-machine__failure" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
