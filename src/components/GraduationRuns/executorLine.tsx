/**
 * The executor of a run: its name, what a run waits for, the act that corrects
 * it, and the move to another one (GRU-FR-EXNM, GRU-FR-WAIX, RXU-FR-XJOD,
 * GRU-FR-MVEX).
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import type { GraduationRun } from "../../types";
import type { ExecutorPoolState, ExecutorView } from "../../types/compute";
import { ComputeFix } from "../compute/ComputeFix";
import { computeErrorCode, computeErrorMessage, RUNS_CONTINUE } from "../compute/computeText";
import { useComputeChanged } from "../compute/useComputeData";

/** The states in which a run holds its queue and does no agent work. */
const RESTS: ReadonlyArray<GraduationRun["state"]> = ["interrupted", "blocked", "awaiting_author"];

function usePool(enabled: boolean): [ExecutorPoolState | null, () => void] {
  const [pool, setPool] = useState<ExecutorPoolState | null>(null);
  /** The last read. The answer of an earlier one does not replace a newer one. */
  const latest = useRef(0);
  const load = useCallback(() => {
    if (!enabled) return;
    const turn = ++latest.current;
    api
      .loadExecutorPool()
      .then((loaded) => {
        if (turn === latest.current) setPool(Array.isArray(loaded?.executors) ? loaded : null);
      })
      .catch((reason) =>
        logWarn(["frontend", "remote"], "executor pool could not be read", {
          code: computeErrorCode(reason),
        }),
      );
  }, [enabled]);
  useEffect(() => load(), [load]);
  useComputeChanged(load);
  return [pool, load];
}

export function ExecutorLine({ run, onMoved }: { run: GraduationRun; onMoved: () => void }) {
  const executor = run.executor;
  const [pool, readPool] = usePool(Boolean(executor));
  const [choosing, setChoosing] = useState(false);
  const [busy, setBusy] = useState(false);
  /** RXU-FR-FYIR: the author corrected the executor here. */
  const [fixed, setFixed] = useState(false);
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
  const isStopped =
    run.state === "interrupted" && run.interruption?.reason === "remote_failed";
  const held = members.find(same);
  const waits = isStopped && held?.state === "no_answer";
  const code = isStopped ? held?.code : null;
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
      {own !== null && code && (
        <ComputeFix
          providerId={own}
          label={executor.label}
          code={code}
          onFixed={() => {
            setFixed(true);
            readPool();
            onMoved();
          }}
        />
      )}
      {fixed && isStopped && !code && (
        <p className="run-executor__note" role="status">
          {executor.label} is corrected. {RUNS_CONTINUE}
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
