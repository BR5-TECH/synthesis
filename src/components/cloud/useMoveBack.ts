/**
 * Bring the projects of a cloud host to this computer, one after the other
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-JOLB,
 * RNU-FR-EVGR).
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import { addressOf } from "../../state/environmentAddress";
import type { ProjectMove } from "../../types";
import { hostProjects, type HostProject } from "../environments/hostProjects";
import { blockerText, sizeText, stepText } from "../move/moveText";
import { failureOf } from "../move/useMove";

export interface BackRow extends HostProject {
  /** The project id on the host. */
  id: string;
  state: "waits" | "moves" | "done" | "failed";
  /** The step in words, or why it did not move. */
  text: string;
  /** Where it is on this computer. */
  here?: string;
}

const rowOf = (environment: string, { name, path }: HostProject): BackRow => ({
  name,
  path,
  id: addressOf(environment, path),
  state: "waits",
  text: "",
});

const runningText = ({ step, done, total, waits }: ProjectMove): string =>
  waits
    ? "No connection. It continues by itself"
    : `${stepText(step, "this computer")}${total ? `, ${sizeText(done ?? 0)} of ${sizeText(total)}` : ""}`;

const refusal = ({ failure }: ProjectMove): string =>
  [
    failure?.message,
    ...(failure?.diverged?.length ? ["Both copies changed. Move it from its own window."] : []),
    ...(failure?.blockers ?? []).map((one) => `${blockerText(one).title}.`),
  ]
    .filter(Boolean)
    .join(" ");

/** The end of a move. It subscribes before the start, so no event is missed. */
async function moveToLaptop(id: string, tell: (move: ProjectMove) => void): Promise<ProjectMove> {
  let stop: (() => void) | undefined;
  try {
    let end: (move: ProjectMove) => void = () => {};
    const ended = new Promise<ProjectMove>((resolve) => {
      end = resolve;
    });
    stop = await api.onProjectMoveChanged((move) => {
      if (move.project !== id) return;
      tell(move);
      if (move.failure || move.opened) end(move);
    });
    await api.startProjectMove(id, "laptop");
    return await ended;
  } finally {
    stop?.();
  }
}

/** `more` are projects that the host names, and that this laptop possibly does not know. */
export function useMoveBack(environment: string, more: readonly HostProject[] = []) {
  const [rows, setRows] = useState<readonly BackRow[] | null>(null);
  const [busy, setBusy] = useState(false);
  const current = useRef<string | null>(null);
  const stopped = useRef(false);

  useEffect(() => {
    let live = true;
    if (!environment) {
      setRows([]);
      return;
    }
    void hostProjects(environment).then((found) => {
      if (!live) return;
      setRows(
        found.map((one) => rowOf(environment, one)),
      );
    });
    return () => {
      live = false;
    };
  }, [environment]);

  // What the host says of its work can come later than the list of the laptop.
  useEffect(() => {
    setRows((prev) => {
      if (!prev) return prev;
      const news = more.filter(({ path }) => !prev.some((row) => row.path === path));
      return news.length === 0 ? prev : [...prev, ...news.map((one) => rowOf(environment, one))];
    });
  }, [environment, more, rows === null]); // eslint-disable-line react-hooks/exhaustive-deps

  const change = (id: string, next: Partial<BackRow>) =>
    setRows((prev) => prev && prev.map((row) => (row.id === id ? { ...row, ...next } : row)));

  /** `true` where each project is here now. */
  const start = async (): Promise<boolean> => {
    if (busy || !rows) return false;
    setBusy(true);
    stopped.current = false;
    let isWhole = true;
    for (const row of rows) {
      // One that moved and has new work there goes again.
      if (row.state === "done" && !more.some(({ path }) => path === row.path)) continue;
      if (stopped.current) {
        isWhole = false;
        break;
      }
      current.current = row.id;
      change(row.id, { state: "moves", text: "" });
      try {
        const end = await moveToLaptop(row.id, (move) => change(row.id, { text: runningText(move) }));
        if (end.opened) {
          change(row.id, { state: "done", text: "", here: end.opened.project });
          continue;
        }
        isWhole = false;
        change(row.id, { state: "failed", text: refusal(end) });
      } catch (reason) {
        const failure = failureOf(reason);
        logWarn(["frontend", "remote"], "a project did not move back", { code: failure.code });
        isWhole = false;
        change(row.id, { state: "failed", text: failure.message });
      }
    }
    current.current = null;
    setBusy(false);
    // A move can end before the cancel comes to it.
    return isWhole && !stopped.current;
  };

  const cancel = () => {
    stopped.current = true;
    if (current.current) void api.cancelProjectMove(current.current).catch(() => {});
  };

  return { rows, busy, start, cancel };
}
