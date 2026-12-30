/**
 * The agent rows of the Project settings Implementation section
 * (`../../specifications/ui/SET-project-settings.md` SET-FR-EHKP through
 * SET-FR-HJJV, SET-FR-EMBY, SET-FR-GJWG, SET-FR-BUDZ, SET-FR-FCGN).
 *
 * The author can give each kind of work its own agent: a local CLI, or, for
 * the work, the review, and the drift check, a protocol backend of Global settings. Each row
 * follows the project's own agentic CLI until the author
 * picks one. A pick persists at once, so the rows take no part in the
 * save-before-close sweep (SET-FR-NCSF).
 */

import { SettingsError, SettingsRow } from "./settings/SettingsRow";
import { useEffect, useRef, useState } from "react";

import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import {
  AI_ERRORS,
  isProtocolRef,
  type AgentStage,
  type AgenticVendorId,
  type ProjectAgenticStageIntegrations,
  type StageAgentRef,
  type StageBackendChoice,
  type StageIntegration,
} from "../types";
import { aiErrorMessage } from "./aiErrorMessage";
import { isAgenticVendorImplemented } from "./agenticImplemented";
import { backendSummary, causeWords } from "./protocolBackendText";
import { cliVendorName } from "../cliVendors";

/** The display name of a vendor, or its id where the name is not known. */
export function vendorName(vendor: AgenticVendorId | null): string {
  if (vendor === null) return "none";
  return cliVendorName(vendor);
}

/** The display name of a stage agent: a vendor, or a protocol backend. */
export function agentName(ref: StageAgentRef | null, backends: StageBackendChoice[]): string {
  if (ref === null) return "none";
  if (isProtocolRef(ref)) {
    return backends.find((b) => b.ref === ref)?.name ?? "The removed backend";
  }
  return vendorName(ref);
}

/** The value of the "Same as project" entry. No vendor id is empty. */
const SAME_AS_PROJECT = "";

/** SET-FR-FCGN: the value of the disabled entry of an empty group. */
const NO_BACKENDS = "__no_backends";

/** The two stage bindings of a protocol backend (SET-FR-EMBY). */
type ServedStage = "work" | "review";

interface Row {
  stage: AgentStage;
  /** The name of the stage in the answer of the backend. */
  field: ServedStage | "semanticRebase" | "prMaintenance" | "driftCheck";
  /** SET-FR-EMBY: the binding of a protocol backend that serves the stage, or none. */
  served: ServedStage | null;
  /** The name of the row in the settings catalog and in its test id. */
  name: string;
}

const ROWS: Row[] = [
  { stage: "work", field: "work", served: "work", name: "work" },
  { stage: "review", field: "review", served: "review", name: "review" },
  { stage: "semantic_rebase", field: "semanticRebase", served: null, name: "reconciliation" },
  { stage: "pr_maintenance", field: "prMaintenance", served: null, name: "pr-maintenance" },
  { stage: "drift_check", field: "driftCheck", served: "review", name: "drift-check" },
];

/** SET-FR-EHKP / AII-FR-BGCM: the vendors a row offers, implemented ones only. */
function choosableOf(stages: ProjectAgenticStageIntegrations): AgenticVendorId[] {
  return stages.choosable.filter((v): v is AgenticVendorId => isAgenticVendorImplemented(v));
}

/**
 * SET-FR-EHKP: whether the rows render. They do when there is a choice
 * besides the project's own vendor: another local CLI, or a protocol backend
 * that serves a stage. A stored override also keeps them, so the author can
 * see and clear it.
 */
export function offersChoice(
  stages: ProjectAgenticStageIntegrations,
  project: AgenticVendorId | null,
): boolean {
  if (choosableOf(stages).some((v) => v !== project)) return true;
  if ((stages.backends ?? []).some((b) => b.work.serves || b.review.serves)) return true;
  return ROWS.some(({ field }) => (stages[field]?.overrideVendor ?? null) !== null);
}

/** SET-FR-NCSF: a refusal of "set project agentic stage integration" in words. */
export function stageChoiceError(e: unknown): string {
  const raw = typeof e === "string" ? e : e instanceof Error ? e.message : "";
  switch (raw) {
    case AI_ERRORS.unknownBackend:
      return "That protocol backend no longer exists. Choose another agent.";
    case AI_ERRORS.stageNotServed:
      return "That protocol backend does not serve this stage. Bind it in Settings → AI providers → Agentic AI.";
    case AI_ERRORS.stageBackendUnavailable:
      return "The protocol backend of this stage does not serve it now. Choose another agent.";
    case AI_ERRORS.notVerified:
      return "That protocol backend is not verified. Verify it in Settings → AI providers → Agentic AI.";
    case AI_ERRORS.unknownStage:
      return "This stage is not known to this version.";
    default:
      return aiErrorMessage(e);
  }
}

function StageRow(props: {
  name: string;
  served: ServedStage | null;
  stage: StageIntegration;
  projectVendor: AgenticVendorId | null;
  choosable: AgenticVendorId[];
  backends: StageBackendChoice[];
  saving: boolean;
  error: string;
  onChoose: (vendor: StageAgentRef | null) => void;
}) {
  const { stage, choosable, backends, served, name } = props;
  const testId = `graduation-stage-${name}`;
  const selected = stage.overrideVendor ?? SAME_AS_PROJECT;
  const stored = stage.overrideVendor;
  // SET-FR-IBKP: a stored agent that no longer resolves stays selected, as
  // one more option of its group.
  const vendors =
    stored && !isProtocolRef(stored) && !choosable.includes(stored)
      ? [...choosable, stored]
      : choosable;
  const storedBackendGone =
    stored !== null && isProtocolRef(stored) && !backends.some((b) => b.ref === stored);
  const sameLabel =
    props.projectVendor === null
      ? "Same as project"
      : `Same as project (${vendorName(props.projectVendor)})`;
  const id = `${testId}-select`;
  const protocolOverride = stored !== null && isProtocolRef(stored);

  return (
    <SettingsRow
      setting={`project/graduation:${name}-agent`}
      testId={testId}
      htmlFor={id}
      below={
        <>
          {stage.resolution === "override_unavailable" && (
            <p
              className="t-ui-xs"
              role="status"
              data-testid={`${testId}-unavailable`}
              style={{ margin: 0, color: "var(--warn)" }}
            >
              {protocolOverride
                ? `Runs of this stage cannot start until ${agentName(stored, backends)} serves it again or another agent is chosen.`
                : `${agentName(stored, backends)} is not available. ${agentName(stage.vendor, backends)} runs this stage instead.`}
            </p>
          )}
          {props.error && <SettingsError>{props.error}</SettingsError>}
        </>
      }
    >
      <select
        id={id}
        className="select"
        value={selected}
        // Not `disabled`: a focused control that becomes disabled loses the
        // focus. While a write is out, a change is ignored instead, and the
        // controlled value stays where it was.
        aria-disabled={props.saving}
        aria-describedby="graduation-stage-clis-note"
        onChange={(event) => {
          if (props.saving) return;
          const value = event.target.value;
          if (value === NO_BACKENDS) return;
          props.onChoose(value === SAME_AS_PROJECT ? null : (value as StageAgentRef));
        }}
        // One width, because the options of the rows have different lengths.
        style={{ width: 280, maxWidth: "100%" }}
      >
        <option value={SAME_AS_PROJECT}>{sameLabel}</option>
        <optgroup label="Local CLIs">
          {vendors.map((vendor) => (
            <option key={vendor} value={vendor}>
              {vendorName(vendor)}
            </option>
          ))}
        </optgroup>
        {/* SET-FR-EMBY: no protocol backend serves the other stages. */}
        {served !== null && (
          <optgroup label="Protocol backends">
            {/* SET-FR-BUDZ: a backend that does not serve this stage is
                disabled, with its cause in words. The stored one stays
                selectable, so the drop-down can show it (SET-FR-IBKP). */}
            {backends.map((backend) => {
              const suits = backend[served];
              const isStored = backend.ref === stored;
              return (
                <option
                  key={backend.ref}
                  value={backend.ref}
                  disabled={!suits.serves && !isStored}
                >
                  {suits.serves
                    ? backendSummary(backend)
                    : `${backendSummary(backend)} (${causeWords(suits.cause)})`}
                </option>
              );
            })}
            {storedBackendGone && stored && (
              <option value={stored}>{agentName(stored, backends)}</option>
            )}
            {/* SET-FR-FCGN: the empty group says where backends come from. */}
            {backends.length === 0 && !storedBackendGone && (
              <option value={NO_BACKENDS} disabled>
                Add backends in Settings → AI providers → Agentic AI
              </option>
            )}
          </optgroup>
        )}
      </select>
    </SettingsRow>
  );
}

/** SET-FR-EHKP through SET-FR-HJJV, SET-FR-EMBY, SET-FR-BUDZ, SET-FR-FCGN. */
export function GraduationStageClis() {
  /** `undefined` while the read is outstanding. */
  const [stages, setStages] = useState<ProjectAgenticStageIntegrations | undefined>(undefined);
  /** The project's own CLI, which a stage with no override follows. */
  const [project, setProject] = useState<AgenticVendorId | null>(null);
  const [loadError, setLoadError] = useState(false);
  const [saving, setSaving] = useState<AgentStage | null>(null);
  const [errors, setErrors] = useState<Partial<Record<AgentStage, string>>>({});
  const mounted = useRef(true);

  // SET-FR-HJJV: one read when the section mounts.
  useEffect(() => {
    mounted.current = true;
    // The project's own CLI only names the "Same as project" entry, so a
    // failed read of it costs the name and not the rows.
    const own = api.getProjectAgenticIntegration().catch((e: unknown) => {
      logWarn(["frontend", "ai"], "project agentic integration could not be read", {
        error: aiErrorMessage(e),
      });
      return { vendor: null };
    });
    Promise.all([api.getProjectAgenticStageIntegrations(), own])
      .then(([read, own]) => {
        if (!mounted.current) return;
        setProject(own.vendor);
        setStages(read);
      })
      .catch((e: unknown) => {
        logWarn(["frontend", "ai"], "graduation stage agents could not be read", {
          error: aiErrorMessage(e),
        });
        if (mounted.current) setLoadError(true);
      });
    return () => {
      mounted.current = false;
    };
  }, []);

  /** SET-FR-NCSF: persist one stage at once. A refusal keeps the old choice. */
  const choose = (stage: AgentStage, vendor: StageAgentRef | null) => {
    setSaving(stage);
    setErrors((prev) => ({ ...prev, [stage]: "" }));
    api
      .setProjectAgenticStageIntegration(stage, vendor)
      .then((written) => {
        logInfo(["frontend", "ai"], "graduation stage agent chosen", { stage, vendor });
        if (mounted.current) setStages(written);
      })
      .catch((e: unknown) => {
        const message = stageChoiceError(e);
        logWarn(["frontend", "ai"], "graduation stage agent choice refused", {
          stage,
          vendor,
          error: message,
        });
        if (mounted.current) setErrors((prev) => ({ ...prev, [stage]: message }));
      })
      .finally(() => {
        if (mounted.current) setSaving(null);
      });
  };

  if (loadError) {
    return (
      <p className="picker-error" style={{ display: "block", marginBottom: 16 }} data-testid="graduation-stage-load-error">
        ✗ The agent choice for implementation runs could not be read.
      </p>
    );
  }
  if (stages === undefined) return null;
  if (!offersChoice(stages, project)) return null;
  const choosable = choosableOf(stages);
  const backends = stages.backends ?? [];

  // SET-FR-EHKP: five more rows of the section, in the look of the sliders
  // above them, and one helper text for all (SET-FR-YERT).
  return (
    <div className="set-rows" data-testid="graduation-stage-clis">
      {ROWS.map((row) => {
        // A backend of an older version answers with fewer stages.
        const stage = stages[row.field];
        if (!stage) return null;
        return (
          <StageRow
            key={row.stage}
            name={row.name}
            served={row.served}
            stage={stage}
            projectVendor={project}
            choosable={choosable}
            backends={backends}
            saving={saving !== null}
            error={errors[row.stage] ?? ""}
            onChoose={(vendor) => choose(row.stage, vendor)}
          />
        );
      })}
      <p id="graduation-stage-clis-note" className="set-card__block set-row__note" style={{ margin: 0 }}>
        The Work agent writes the change, and corrects conflicts of merges and pull requests. The
        Review agent reviews it. The Reconciliation agent joins a stream update that Git cannot
        join. The PR maintenance agent writes pull request text. The Drift check agent compares the
        HLD, the specifications, and the code, and changes nothing. A protocol backend accepts
        steering while it runs. Each uses its own model and effort from Settings → AI providers → Agentic AI.
        This choice applies to your own runs only.
      </p>
    </div>
  );
}
