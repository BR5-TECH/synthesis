/**
 * The commands of assisted work
 * (`../../specifications/core/AWK-assisted-work.md`, contract surface).
 */

import type { AssistedWorkAvailability, GraduationRun } from "../types";
import { invoke } from "./invoke";

/** AWK-FR-XNAG: stop assistance for one run. */
export const stopRunAssistance = (runId: string) =>
  invoke<GraduationRun>("stop_run_assistance", { runId });

/** AWK-FR-ZCUP: let the run start attempts again. */
export const resumeRunAssistance = (runId: string) =>
  invoke<GraduationRun>("resume_run_assistance", { runId });

/** AWK-FR-KRNE: why assisted work cannot run in the open project. */
export const getAssistedWorkAvailability = () =>
  invoke<AssistedWorkAvailability>("get_assisted_work_availability");

/** GPP-FR-RHWE: start the read of the pull requests of the runs. */
export const watchRunPullRequests = () => invoke<void>("watch_run_pull_requests");
