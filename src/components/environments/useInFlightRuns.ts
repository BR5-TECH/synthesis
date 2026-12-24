/** The runs of the project that work now, for the question before they stop. */
import { useEffect, useState } from "react";

import * as api from "../../api";
import { isWorking, runTitle } from "../../state/graduation";

export interface InFlightRun {
  id: string;
  title: string;
}

/** `null` until the queue was read, and where it cannot be read. */
export function useInFlightRuns(): readonly InFlightRun[] | null {
  const [runs, setRuns] = useState<readonly InFlightRun[] | null>(null);
  useEffect(() => {
    let live = true;
    void api
      .listGraduationQueue()
      .then((queue) => {
        if (!live) return;
        const working = (queue?.runs ?? []).filter((run) => isWorking(run.state));
        setRuns(working.map((run) => ({ id: run.id, title: runTitle(run) })));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  return runs;
}
