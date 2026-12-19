/**
 * The stage agent lines of the graduation start dialog
 * (`../../../specifications/ui/GSD-graduation-start-dialog.md` GSD-FR-YDJG,
 * GSD-FR-RMIL).
 *
 * One line for each stage names the agent that runs it: a CLI vendor, or a
 * protocol backend with its protocol and transport. A start refused for a
 * protocol backend renders under the line of the stage it names.
 */
import { useEffect, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import {
  isProtocolRef,
  type GraduationStage,
  type ProjectAgenticStageIntegrations,
  type StageAgentRef,
  type StageBackendChoice,
} from "../../types";
import { vendorName } from "../GraduationStageClis";
import { errorCodeOf } from "../protocolBackendForm";
import {
  backendSummary,
  backendStartRefusalMessage,
  stageLabel,
  type BackendStartRefusal,
} from "../protocolBackendText";

const STAGES: GraduationStage[] = ["work", "review"];

/** GSD-FR-YDJG: the agent of one stage in words. */
export function stageAgentText(
  ref: StageAgentRef | null,
  backends: StageBackendChoice[],
): string {
  if (ref === null) return "no agent";
  if (isProtocolRef(ref)) {
    const backend = backends.find((b) => b.ref === ref);
    return backend ? backendSummary(backend) : "a removed protocol backend";
  }
  return vendorName(ref);
}

/** The read of the stage agents: outstanding, failed, or read. */
type Read =
  | { status: "reading" }
  | { status: "failed" }
  | { status: "read"; stages: ProjectAgenticStageIntegrations };

/**
 * GSD-FR-YDJG / GSD-FR-RMIL: one line for each stage, read when the dialog
 * opens, and the refusal of a start under the stage it names.
 */
export function StageAgentLines({ refusal }: { refusal: BackendStartRefusal | null }) {
  const [read, setRead] = useState<Read>({ status: "reading" });

  useEffect(() => {
    let alive = true;
    api
      .getProjectAgenticStageIntegrations()
      .then((stages) => {
        if (!alive) return;
        // An answer without both stages is a failed read, not a crash.
        if (!stages || !stages.work || !stages.review) throw new Error("malformed");
        setRead({ status: "read", stages });
      })
      .catch((e: unknown) => {
        logWarn(["frontend", "ai"], "graduation start could not read the stage agents", {
          error: errorCodeOf(e),
        });
        if (alive) setRead({ status: "failed" });
      });
    return () => {
      alive = false;
    };
  }, []);

  if (read.status === "failed") {
    return (
      <div className="graduation-start__agents" data-testid="graduation-start-agents">
        <p className="t-ui-sm t-muted" data-testid="graduation-start-agents-failed">
          The agents of the Work and Review stages could not be read.
        </p>
        {refusal && <RefusalLine refusal={refusal} named />}
      </div>
    );
  }
  if (read.status === "reading") {
    return refusal ? (
      <div className="graduation-start__agents" data-testid="graduation-start-agents">
        <RefusalLine refusal={refusal} named />
      </div>
    ) : null;
  }
  const backends = read.stages.backends ?? [];
  return (
    <div className="graduation-start__agents" data-testid="graduation-start-agents">
      {STAGES.map((stage) => (
        <div key={stage} className="graduation-start__agent">
          <p className="t-ui-sm graduation-start__agent-line" data-testid={`graduation-start-agent-${stage}`}>
            {stageLabel(stage)} · {stageAgentText(read.stages[stage].vendor, backends)}
          </p>
          {refusal?.stage === stage && <RefusalLine refusal={refusal} />}
        </div>
      ))}
    </div>
  );
}

/**
 * GSD-FR-RMIL: the refusal and its correction, in words. With no stage line
 * above it, it names its stage itself.
 */
function RefusalLine({ refusal, named }: { refusal: BackendStartRefusal; named?: boolean }) {
  return (
    <p
      className="t-ui-xs graduation-start__agent-refusal"
      role="alert"
      data-testid={`graduation-start-agent-refusal-${refusal.stage}`}
    >
      {named ? `${stageLabel(refusal.stage)}: ` : ""}
      {backendStartRefusalMessage(refusal)}
    </p>
  );
}
