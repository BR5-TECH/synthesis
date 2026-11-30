/**
 * The Work CLI and Review CLI rows of the Project settings Implementation
 * section (`../../specifications/ui/SET-project-settings.md` SET-FR-EHKP
 * through SET-FR-HJJV).
 *
 * With two or more verified agentic CLIs, the author can let one CLI do the
 * work of an implementation run and another one review it. Each row follows
 * the project's own agentic CLI until the author picks one. A pick persists
 * at once, so the rows take no part in the save-before-close sweep
 * (SET-FR-NCSF).
 */

import { useEffect, useRef, useState } from "react";

import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import type {
  AgenticVendorId,
  GraduationStage,
  ProjectAgenticStageIntegrations,
  StageIntegration,
} from "../types";
import { aiErrorMessage } from "./aiErrorMessage";
import { isAgenticVendorImplemented } from "./agenticImplemented";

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

/** The value of the "Same as project" entry. No vendor id is empty. */
const SAME_AS_PROJECT = "";

const ROWS: { stage: GraduationStage; label: string; testId: string }[] = [
  { stage: "work", label: "Work CLI", testId: "graduation-stage-work" },
  { stage: "review", label: "Review CLI", testId: "graduation-stage-review" },
];

/** SET-FR-EHKP / AII-FR-BGCM: the vendors a row offers, implemented ones only. */
function choosableOf(stages: ProjectAgenticStageIntegrations): AgenticVendorId[] {
  return stages.choosable.filter(isAgenticVendorImplemented);
}

function StageRow(props: {
  label: string;
  testId: string;
  stage: StageIntegration;
  projectVendor: AgenticVendorId | null;
  choosable: AgenticVendorId[];
  saving: boolean;
  error: string;
  onChoose: (vendor: AgenticVendorId | null) => void;
}) {
  const { stage, choosable } = props;
  const selected = stage.overrideVendor ?? SAME_AS_PROJECT;
  // SET-FR-IBKP: a stored vendor that no longer verifies stays selected, as
  // one more option.
  const options =
    stage.overrideVendor && !choosable.includes(stage.overrideVendor)
      ? [...choosable, stage.overrideVendor]
      : choosable;
  const sameLabel =
    props.projectVendor === null
      ? "Same as project"
      : `Same as project (${vendorName(props.projectVendor)})`;
  const id = `${props.testId}-select`;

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
          props.onChoose(value === SAME_AS_PROJECT ? null : (value as AgenticVendorId));
        }}
        style={{ display: "block", width: "100%", marginTop: 8 }}
      >
        <option value={SAME_AS_PROJECT}>{sameLabel}</option>
        {options.map((vendor) => (
          <option key={vendor} value={vendor}>
            {vendorName(vendor)}
          </option>
        ))}
      </select>
      {stage.resolution === "override_unavailable" && (
        <p
          className="t-ui-xs"
          role="status"
          data-testid={`${props.testId}-unavailable`}
          style={{ marginTop: 6, color: "var(--warn)" }}
        >
          {vendorName(stage.overrideVendor)} is not available. {vendorName(stage.vendor)} runs
          this stage instead.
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

/** SET-FR-EHKP through SET-FR-HJJV. */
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
        logWarn(["frontend", "ai"], "graduation stage CLIs could not be read", {
          error: aiErrorMessage(e),
        });
        if (mounted.current) setLoadError(true);
      });
    return () => {
      mounted.current = false;
    };
  }, []);

  /** SET-FR-NCSF: persist one stage at once. A refusal keeps the old choice. */
  const choose = (stage: GraduationStage, vendor: AgenticVendorId | null) => {
    setSaving(stage);
    setErrors((prev) => ({ ...prev, [stage]: "" }));
    api
      .setProjectAgenticStageIntegration(stage, vendor)
      .then((written) => {
        logInfo(["frontend", "ai"], "graduation stage CLI chosen", { stage, vendor });
        if (mounted.current) setStages(written);
      })
      .catch((e: unknown) => {
        const message = aiErrorMessage(e);
        logWarn(["frontend", "ai"], "graduation stage CLI choice refused", {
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
        ✗ The CLI choice for implementation runs could not be read.
      </p>
    );
  }
  if (stages === undefined) return null;
  const choosable = choosableOf(stages);
  if (choosable.length < 2) return null;

  // SET-FR-EHKP: two more rows of the section, in the look of the sliders
  // above them, and one helper line for both (SET-FR-YERT).
  return (
    <div data-testid="graduation-stage-clis">
      {ROWS.map((row) => (
        <StageRow
          key={row.stage}
          label={row.label}
          testId={row.testId}
          stage={stages[row.stage]}
          projectVendor={project}
          choosable={choosable}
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
        The Work CLI writes the change and the Review CLI reviews it. Each uses its own model and
        effort from Global settings. This choice applies to your own runs only.
      </p>
    </div>
  );
}
