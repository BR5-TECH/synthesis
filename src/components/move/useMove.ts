/**
 * The move of the project of this window
 * (`../../../specifications/core/PMV-project-move.md` PMV-FR-FQKS). It runs in the
 * backend, so a dialog that opens again finds it.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import type { MoveCheck, MoveFailure, ProjectMove } from "../../types";
import { codeOf, sentenceOf } from "../environments/environmentText";

/** A move command answers an object. Each other one answers `code: sentence`. */
export function failureOf(reason: unknown): MoveFailure {
  if (reason && typeof reason === "object" && "code" in reason && "message" in reason)
    return reason as MoveFailure;
  return { code: codeOf(reason), message: sentenceOf(reason) };
}

const runs = (move: ProjectMove | null) => move !== null && !move.failure && !move.opened;

export function useMove(project: string) {
  const [move, setMove] = useState<ProjectMove | null>(null);
  /** The first look for a move that runs already is done. */
  const [ready, setReady] = useState(false);
  const started = useRef(false);

  useEffect(() => {
    let live = true;
    let stop: (() => void) | undefined;
    void api
      .onProjectMoveChanged((change) => {
        if (live && change.project === project) setMove(change);
      })
      .then((fn) => {
        if (live) stop = fn;
        else fn();
      })
      .catch(() => {});
    void api
      .getProjectMove(project)
      .then((found) => {
        // The answer can be older than an event, and a move that ended before is
        // not of this dialog.
        if (live && !started.current && runs(found ?? null)) setMove((now) => now ?? found);
      })
      .catch(() => {})
      .finally(() => live && setReady(true));
    return () => {
      live = false;
      stop?.();
    };
  }, [project]);

  const start = useCallback(
    async (to: string, newFolder = false) => {
      started.current = true;
      setMove({ project, to, step: "connect", waits: false });
      try {
        await api.startProjectMove(project, to, newFolder);
      } catch (reason) {
        const failure = failureOf(reason);
        logWarn(["frontend", "remote"], "a project move did not start", { code: failure.code });
        setMove({ project, to, step: "connect", waits: false, failure });
      }
    },
    [project],
  );

  return {
    move,
    ready,
    isMoving: runs(move),
    start,
    /** `false` where the request did not arrive, so the move goes on. */
    cancel: () =>
      api.cancelProjectMove(project).then(
        () => true,
        (reason: unknown) => {
          logWarn(["frontend", "remote"], "a project move was not cancelled", {
            code: failureOf(reason).code,
          });
          return false;
        },
      ),
    forget: () => setMove(null),
  };
}

const AGAIN_MS = 3000;

/** MPU-FR-IZDQ, MPU-FR-CVUD: what stops the move, read again while something does. */
export function useMoveCheck(project: string, active: boolean, before: () => Promise<boolean>) {
  const [check, setCheck] = useState<MoveCheck | null>(null);
  const [failure, setFailure] = useState<MoveFailure | null>(null);
  const turn = useRef(0);
  const beforeRef = useRef(before);
  beforeRef.current = before;

  const read = useCallback(async (isAgain = false) => {
    const mine = ++turn.current;
    try {
      // MPU-FR-RTHN: a write that cannot proceed shows its reason itself.
      if (!isAgain && !(await beforeRef.current())) return;
      const found = await api.checkProjectMove(project);
      if (mine !== turn.current) return;
      setCheck(found);
      setFailure(null);
    } catch (reason) {
      const why = failureOf(reason);
      logWarn(["frontend", "remote"], "a project move was not checked", { code: why.code });
      if (mine === turn.current) setFailure(why);
    }
  }, [project]);

  useEffect(() => {
    if (active) void read();
    return () => {
      turn.current += 1;
    };
  }, [active, read]);

  const isBlocked = (check?.blockers.length ?? 0) > 0;
  useEffect(() => {
    if (!active || !isBlocked) return;
    const timer = setInterval(() => void read(true), AGAIN_MS);
    return () => clearInterval(timer);
  }, [active, isBlocked, read]);

  return { check, failure, read, isBlocked };
}
