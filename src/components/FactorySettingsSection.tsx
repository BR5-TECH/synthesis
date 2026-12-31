/**
 * The Factory section of Project settings (`SET-project-settings.md`
 * SET-FR-XYRT, SET-FR-TSGN, SET-FR-CJXN, SET-FR-QCAQ, SET-FR-YPVJ, SET-FR-KEHU,
 * SET-FR-IGPE, served by `../../specifications/core/FOR-factory-orchestrator.md`
 * FOR-FR-KQRA and FOR-FR-MSQP).
 *
 * Each change persists at once, outside the section dirty state (SET-FR-08).
 * A refused write keeps the previous value on screen and shows the error
 * inline with the name of the key.
 */
import { SettingsCard, SettingsChoices, SettingsRow } from "./settings/SettingsRow";
import { useCallback, useEffect, useState } from "react";
import { pickProjectPath } from "../state/hostPicker";

import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import { pickerStart, projectRelativePath } from "../projectPaths";
import { defaultAgentNameOf } from "../state/defaultAgentName";
import { factoryErrorCode, factoryErrorKey, factoryErrorMessage } from "../state/factoryErrors";
import type {
  FactoryComponent,
  FactoryLevel,
  MergeRule,
  FactoryRoleSlot,
  FactorySettings,
  ProjectAgent,
} from "../types";

/** SET-FR-TSGN: the three levels, in order. */
const LEVELS: { level: FactoryLevel; label: string }[] = [
  { level: "step", label: "Step by step" },
  { level: "batch", label: "Batch" },
  { level: "next_gate", label: "Run to next gate" },
];

/** SET-FR-YPVJ: the four role slots, in order. */
const ROLES: { slot: FactoryRoleSlot; label: string }[] = [
  { slot: "floor", label: "Dashboard" },
  { slot: "planning", label: "Planning" },
  { slot: "reconcile", label: "Reconcile" },
  { slot: "architecture", label: "Architecture" },
];

/** The setting a write changed, so its error shows beside it (SET-FR-IGPE). */
type Key = "autonomy" | "mergeRule" | "hldPaths" | "components" | "roles" | "maintainerActs" | "proofOfDelivery";

/** SET-FR-CJXN: a picked file outside the project is refused inline. */
export const HLD_OUTSIDE_PROJECT = "The file is outside the project. Pick a file in the project.";

const DEFAULT_AGENT = "";
/**
 * The default agent is the first option already, unless a slot stores its id. A
 * remote agent has no role (AGT-FR-ELJX).
 */
const isOther = (a: ProjectAgent, stored: string | null | undefined) =>
  a.scope !== "remote" && (a.scope !== "builtin" || a.agent.id === stored);

interface Props {
  /** The project folder the picker opens in (SET-FR-22). */
  contentRoot?: string;
}

export function FactorySettingsSection({ contentRoot = "" }: Props) {
  const [settings, setSettings] = useState<FactorySettings | null>(null);
  const [readError, setReadError] = useState<string | null>(null);
  const [agents, setAgents] = useState<ProjectAgent[]>([]);
  const [error, setError] = useState<{ key: Key; message: string } | null>(null);
  const [saving, setSaving] = useState(false);
  const [draft, setDraft] = useState<{ index: number | null; name: string; path: string } | null>(null);

  // SET-FR-XYRT: the section reads the settings when it mounts.
  useEffect(() => {
    let live = true;
    api.getFactorySettings().then(
      (s) => {
        if (!live) return;
        setSettings(s);
        setReadError(null);
      },
      (e: unknown) => {
        if (!live) return;
        logWarn(["frontend"], "factory settings could not be read", { code: factoryErrorCode(e) });
        setReadError(factoryErrorMessage(e));
      },
    );
    // SET-FR-YPVJ: the project agents and the personal agents, by nickname.
    void Promise.allSettled([api.listProjectAgents(), api.listPersonalAgents()]).then((answers) => {
      if (!live) return;
      setAgents(answers.flatMap((a) => (a.status === "fulfilled" ? a.value : [])));
    });
    return () => {
      live = false;
    };
  }, []);

  /** SET-FR-IGPE: one write. A refusal keeps the previous value on screen. */
  const write = useCallback(
    async (key: Key, next: FactorySettings) => {
      setSaving(true);
      try {
        const stored = await api.setFactorySettings(next);
        logInfo(["frontend"], "factory settings stored", { key });
        setSettings(stored);
        setError(null);
        return true;
      } catch (e) {
        logWarn(["frontend"], "factory settings refused", { key, code: factoryErrorCode(e) });
        setError({ key, message: `${factoryErrorKey(e) ?? key}: ${factoryErrorMessage(e)}` });
        return false;
      } finally {
        setSaving(false);
      }
    },
    [],
  );

  // SET-FR-TSGN: the project level persists through `set_factory_autonomy`.
  const setLevel = async (level: FactoryLevel) => {
    if (!settings) return;
    setSaving(true);
    try {
      const state = await api.setFactoryAutonomy({ kind: "project" }, level);
      logInfo(["frontend"], "factory autonomy set", { scope: "project", level: state.autonomy.project });
      setSettings({ ...settings, autonomy: state.autonomy.project });
      setError(null);
    } catch (e) {
      logWarn(["frontend"], "factory autonomy refused", { scope: "project", code: factoryErrorCode(e) });
      setError({ key: "autonomy", message: `autonomy: ${factoryErrorMessage(e)}` });
    } finally {
      setSaving(false);
    }
  };

  // SET-FR-PIPZ: the rule of the project persists through `set_factory_merge_rule`.
  const setMergeRule = async (rule: MergeRule) => {
    if (!settings) return;
    setSaving(true);
    try {
      const state = await api.setFactoryMergeRule({ kind: "project" }, rule);
      logInfo(["frontend"], "factory merge rule set", { rule: state.mergeRule.project });
      setSettings({ ...settings, mergeRule: state.mergeRule.project });
      setError(null);
    } catch (e) {
      logWarn(["frontend"], "factory merge rule refused", { code: factoryErrorCode(e) });
      setError({ key: "mergeRule", message: `merge: ${factoryErrorMessage(e)}` });
    } finally {
      setSaving(false);
    }
  };

  // SET-FR-CJXN: Add offers the project's Markdown files in the native picker.
  const addHld = async () => {
    if (!settings) return;
    try {
      const picked = await pickProjectPath({
        directory: false,
        defaultPath: pickerStart(contentRoot, ""),
        title: "Select an HLD file",
        filters: [{ name: "Markdown", extensions: ["md", "markdown"] }],
      });
      if (typeof picked !== "string") return;
      const relative = projectRelativePath(contentRoot, picked);
      if (relative === null || relative === ".") {
        setError({ key: "hldPaths", message: HLD_OUTSIDE_PROJECT });
        return;
      }
      const current = settings.hldPaths ?? [];
      if (current.includes(relative)) return;
      await write("hldPaths", { ...settings, hldPaths: [...current, relative] });
    } catch (e) {
      logWarn(["frontend"], "hld file picker failed", { error: e instanceof Error ? e.name : "unknown" });
    }
  };

  const removeHld = (path: string) => {
    if (!settings) return;
    void write("hldPaths", { ...settings, hldPaths: (settings.hldPaths ?? []).filter((p) => p !== path) });
  };

  // SET-FR-QCAQ: add, edit, and remove a component.
  const saveComponent = async () => {
    if (!settings || !draft) return;
    const entry: FactoryComponent = { name: draft.name.trim(), path: draft.path.trim() };
    const next =
      draft.index === null
        ? [...settings.components, entry]
        : settings.components.map((c, i) => (i === draft.index ? entry : c));
    if (await write("components", { ...settings, components: next })) setDraft(null);
  };

  const removeComponent = (index: number) => {
    if (!settings) return;
    void write("components", { ...settings, components: settings.components.filter((_, i) => i !== index) });
  };

  const setRole = (slot: FactoryRoleSlot, agentId: string) => {
    if (!settings) return;
    void write("roles", {
      ...settings,
      roles: { ...settings.roles, [slot]: agentId === DEFAULT_AGENT ? null : agentId },
    });
  };

  const errorFor = (key: Key) =>
    error?.key === key ? (
      <span className="picker-error t-ui-sm" role="alert" data-testid={`factory-error-${key}`}>
        {error.message}
      </span>
    ) : null;

  if (readError) {
    return (
      <span className="picker-error" role="alert" style={{ display: "block" }}>
        {readError}
      </span>
    );
  }
  if (!settings) return <div className="t-muted t-ui-sm set-loading">Loading…</div>;

  const hldPaths = settings.hldPaths;
  // SET-FR-EUSY: the agent of the Dashboard is that of its slot, else the default agent.
  const dashboardAgent =
    agents.find((a) => a.agent.id === settings.roles.floor)?.agent.nickname ?? defaultAgentNameOf(agents);
  return (
    <div className="set-section" data-testid="factory-settings">
      <SettingsCard>
        <SettingsRow
          setting="project/factory:autonomy"
          testId="factory-autonomy-group"
          labelId="factory-autonomy-label"
          wide
          below={errorFor("autonomy")}
        >
          <SettingsChoices
            name="factory-autonomy"
            labelledBy="factory-autonomy-label"
            value={settings.autonomy}
            choices={LEVELS.map(({ level, label }) => ({ value: level, label }))}
            disabled={saving}
            onChange={(level) => void setLevel(level)}
          />
        </SettingsRow>
        <SettingsRow
          setting="project/factory:merge"
          testId="factory-merge-group"
          labelId="factory-merge-label"
          wide
          below={errorFor("mergeRule")}
        >
          <SettingsChoices
            name="factory-merge"
            labelledBy="factory-merge-label"
            value={settings.mergeRule}
            choices={[
              { value: "ask" as const, label: "Ask me" },
              { value: "when_green" as const, label: "Merge when green" },
            ]}
            disabled={saving}
            onChange={(rule) => void setMergeRule(rule)}
          />
        </SettingsRow>
        <SettingsRow
          setting="project/factory:hld-files"
          testId="factory-hld-group"
          wide
          note={
            (hldPaths === null || hldPaths.length === 0) && (
              <span data-testid="factory-hld-default">
                {hldPaths === null
                  ? "No HLD file is set. The Factory uses docs/HLD.md where it exists."
                  : "No HLD file is set."}
              </span>
            )
          }
          below={errorFor("hldPaths")}
        >
          {hldPaths !== null && hldPaths.length > 0 && (
            <ol className="fac-set__list">
              {hldPaths.map((path) => (
                <li key={path} className="fac-set__row">
                  <span className="fac-set__path">{path}</span>
                  <button
                    type="button"
                    className="btn btn--ghost btn--sm"
                    disabled={saving}
                    onClick={() => removeHld(path)}
                    aria-label={`Remove ${path}`}
                  >
                    Remove
                  </button>
                </li>
              ))}
            </ol>
          )}
          <button
            type="button"
            className="btn btn--default btn--sm"
            disabled={saving}
            onClick={() => void addHld()}
          >
            Add HLD file…
          </button>
        </SettingsRow>
        <SettingsRow
          setting="project/factory:components"
          testId="factory-components-group"
          wide
          below={errorFor("components")}
        >
          <ol className="fac-set__list">
            {settings.components.map((c, i) => (
              <li key={`${c.name}-${i}`} className="fac-set__row">
                <span className="fac-set__name">{c.name}</span>
                <span className="fac-set__path">{c.path}</span>
                <button
                  type="button"
                  className="btn btn--ghost btn--sm"
                  disabled={saving}
                  onClick={() => setDraft({ index: i, name: c.name, path: c.path })}
                >
                  Edit
                </button>
                <button
                  type="button"
                  className="btn btn--ghost btn--sm"
                  disabled={saving}
                  onClick={() => removeComponent(i)}
                  aria-label={`Remove ${c.name}`}
                >
                  Remove
                </button>
              </li>
            ))}
          </ol>
          {draft ? (
            <div className="fac-set__row" data-testid="factory-component-form">
              <input
                className="input input--sm"
                aria-label="Component name"
                placeholder="Name"
                value={draft.name}
                onChange={(e) => setDraft({ ...draft, name: e.target.value })}
              />
              <input
                className="input input--sm"
                aria-label="Component path"
                placeholder="Folder or submodule path"
                value={draft.path}
                onChange={(e) => setDraft({ ...draft, path: e.target.value })}
              />
              <button
                type="button"
                className="btn btn--default btn--sm"
                disabled={saving}
                onClick={() => void saveComponent()}
              >
                Save
              </button>
              <button type="button" className="btn btn--ghost btn--sm" onClick={() => setDraft(null)}>
                Cancel
              </button>
            </div>
          ) : (
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              disabled={saving}
              onClick={() => setDraft({ index: null, name: "", path: "" })}
            >
              Add component
            </button>
          )}
        </SettingsRow>
        <SettingsRow
          setting="project/factory:role-slots"
          testId="factory-roles-group"
          wide
          below={errorFor("roles")}
        >
          <div className="fac-set__grid">
            {ROLES.map(({ slot, label }) => (
              <div key={slot} className="fac-set__cell">
                <label className="t-ui-sm" htmlFor={`factory-role-${slot}`}>
                  {label}
                </label>
                <select
                  id={`factory-role-${slot}`}
                  className="select select--sm"
                  value={settings.roles[slot] ?? DEFAULT_AGENT}
                  disabled={saving}
                  onChange={(e) => setRole(slot, e.target.value)}
                >
                  <option value={DEFAULT_AGENT}>Gerald (default)</option>
                  {agents.filter((a) => isOther(a, settings.roles[slot])).map((a) => (
                    <option key={a.agent.id} value={a.agent.id}>
                      {a.agent.nickname}
                    </option>
                  ))}
                </select>
              </div>
            ))}
          </div>
        </SettingsRow>
        {/* SET-FR-EUSY: one checkbox, with a sentence that names the agent. */}
        <SettingsRow
          setting="project/factory:maintainer"
          testId="factory-maintainer-group"
          wide
          note={`${dashboardAgent} then watches the runs of the Factory. The agent can send a message to a run, restart a turn that is stuck, and hold a task. Its turns cost tokens.`}
          below={errorFor("maintainerActs")}
        >
          <div className="set-checks">
            <label>
              <input
                type="checkbox"
                checked={settings.maintainerActs ?? false}
                disabled={saving}
                onChange={(e) => void write("maintainerActs", { ...settings, maintainerActs: e.target.checked })}
              />
              The agent keeps approved work moving
            </label>
          </div>
        </SettingsRow>
        <SettingsRow
          setting="project/factory:proof"
          testId="factory-proof-group"
          htmlFor="factory-proof"
          below={errorFor("proofOfDelivery")}
        >
          <input
            id="factory-proof"
            className="set-switch"
            type="checkbox"
            checked={settings.proofOfDelivery}
            disabled={saving}
            onChange={(e) =>
              void write("proofOfDelivery", { ...settings, proofOfDelivery: e.target.checked })
            }
          />
        </SettingsRow>
      </SettingsCard>
    </div>
  );
}
