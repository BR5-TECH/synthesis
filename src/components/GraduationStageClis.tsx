/**
 * The Work agent and Review agent rows of the Project settings Implementation
 * section (`../../specifications/ui/SET-project-settings.md` SET-FR-EHKP
 * through SET-FR-HJJV, SET-FR-BUDZ, SET-FR-FCGN).
 *
 * The author can let one agent do the work of an implementation run and
 * another one review it: a local CLI, or a protocol backend of Global
 * settings. Each row follows the project's own agentic CLI until the author
 * picks one. A pick persists at once, so the rows take no part in the
 * save-before-close sweep (SET-FR-NCSF).
 */

import { useEffect, useRef, useState } from "react";

import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import {
  AI_ERRORS,
  isProtocolRef,
  type AgenticVendorId,
  type GraduationStage,
  type ProjectAgenticStageIntegrations,
  type StageAgentRef,
  type StageBackendChoice,
  type StageIntegration,
} from "../types";
import { aiErrorMessage } from "./aiErrorMessage";
import { isAgenticVendorImplemented } from "./agenticImplemented";
import { backendSummary, causeWords } from "./protocolBackendText";

const VENDOR_NAMES: Record<string, string> = {
  claude_code: "Claude Code",
  codex: "Codex",
  opencode: "OpenCode",
};

/** The display name of a vendor, or its id where the name is not known. */
export function vendorName(vendor: AgenticVendorId | null): string {
  if (vendor === null) return "none";
  return VENDOR_NAMES[vendor] ?? vendor;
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

const ROWS: { stage: GraduationStage; label: string; testId: string }[] = [
  { stage: "work", label: "Work agent", testId: "graduation-stage-work" },
  { stage: "review", label: "Review agent", testId: "graduation-stage-review" },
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
  return stages.work.overrideVendor !== null || stages.review.overrideVendor !== null;
}

/** SET-FR-NCSF: a refusal of "set project agentic stage integration" in words. */
export function stageChoiceError(e: unknown): string {
  const raw = typeof e === "string" ? e : e instanceof Error ? e.message : "";
  switch (raw) {
    case AI_ERRORS.unknownBackend:
      return "That protocol backend no longer exists. Choose another agent.";
    case AI_ERRORS.stageNotServed:
      return "That protocol backend does not serve this stage. Bind it in Global settings → Agentic AI.";
    case AI_ERRORS.stageBackendUnavailable:
      return "The protocol backend of this stage does not serve it now. Choose another agent.";
    case AI_ERRORS.notVerified:
      return "That protocol backend is not verified. Verify it in Global settings → Agentic AI.";
    case AI_ERRORS.unknownStage:
      return "This stage is not known to this version.";
    default:
      return aiErrorMessage(e);
  }
}

function StageRow(props: {
  label: string;
  testId: string;
  stageKey: GraduationStage;
  stage: StageIntegration;
  projectVendor: AgenticVendorId | null;
  choosable: AgenticVendorId[];
  backends: StageBackendChoice[];
  saving: boolean;
  error: string;
  onChoose: (vendor: StageAgentRef | null) => void;
}) {
  const { stage, choosable, backends, stageKey } = props;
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
  const id = `${props.testId}-select`;
  const protocolOverride = stored !== null && isProtocolRef(stored);

  return (
    <div data-testid={props.testId} style={{ marginBottom: 20, maxWidth: 520 }}>
      <label className="t-label" htmlFor={id}>
        {props.label}
      </label>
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
        style={{ display: "block", width: "100%", marginTop: 8 }}
      >
        <option value={SAME_AS_PROJECT}>{sameLabel}</option>
        <optgroup label="Local CLIs">
          {vendors.map((vendor) => (
            <option key={vendor} value={vendor}>
              {vendorName(vendor)}
            </option>
          ))}
        </optgroup>
        <optgroup label="Protocol backends">
          {/* SET-FR-BUDZ: a backend that does not serve this stage is
              disabled, with its cause in words. The stored one stays
              selectable, so the drop-down can show it (SET-FR-IBKP). */}
          {backends.map((backend) => {
            const suits = backend[stageKey];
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
              Add backends in Global settings → Agentic AI
            </option>
          )}
        </optgroup>
      </select>
      {stage.resolution === "override_unavailable" && (
        <p
          className="t-ui-xs"
          role="status"
          data-testid={`${props.testId}-unavailable`}
          style={{ marginTop: 6, color: "var(--warn)" }}
        >
          {protocolOverride
            ? `Runs of this stage cannot start until ${agentName(stored, backends)} serves it again or another agent is chosen.`
            : `${agentName(stored, backends)} is not available. ${agentName(stage.vendor, backends)} runs this stage instead.`}
        </p>
      )}
      {props.error && (
        <p className="t-ui-xs" role="alert" style={{ marginTop: 6, color: "var(--danger)" }}>
          {props.error}
        </p>
      )}
    </div>
  );
}

/** SET-FR-EHKP through SET-FR-HJJV, SET-FR-BUDZ, SET-FR-FCGN. */
export function GraduationStageClis() {
  /** `undefined` while the read is outstanding. */
  const [stages, setStages] = useState<ProjectAgenticStageIntegrations | undefined>(undefined);
  /** The project's own CLI, which a stage with no override follows. */
  const [project, setProject] = useState<AgenticVendorId | null>(null);
  const [loadError, setLoadError] = useState(false);
  const [saving, setSaving] = useState<GraduationStage | null>(null);
  const [errors, setErrors] = useState<Record<GraduationStage, string>>({ work: "", review: "" });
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
  const choose = (stage: GraduationStage, vendor: StageAgentRef | null) => {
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

  // SET-FR-EHKP: two more rows of the section, in the look of the sliders
  // above them, and one helper line for both (SET-FR-YERT).
  return (
    <div data-testid="graduation-stage-clis">
      {ROWS.map((row) => (
        <StageRow
          key={row.stage}
          label={row.label}
          testId={row.testId}
          stageKey={row.stage}
          stage={stages[row.stage]}
          projectVendor={project}
          choosable={choosable}
          backends={backends}
          saving={saving !== null}
          error={errors[row.stage]}
          onChoose={(vendor) => choose(row.stage, vendor)}
        />
      ))}
      <p
        id="graduation-stage-clis-note"
        className="t-ui-xs t-muted"
        style={{ marginTop: -14, marginBottom: 20, maxWidth: 520 }}
      >
        The Work agent writes the change and the Review agent reviews it. A protocol backend
        accepts steering while it runs. Each uses its own model and effort from Global settings.
        This choice applies to your own runs only.
      </p>
    </div>
  );
}
