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
import { useCallback, useEffect, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";

import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import { pickerStart, projectRelativePath } from "../projectPaths";
import { factoryErrorCode, factoryErrorKey, factoryErrorMessage } from "../state/factoryErrors";
import type {
  FactoryComponent,
  FactoryLevel,
  FactoryRoleSlot,
  FactorySettings,
  ProjectAgent,
} from "../types";

/** SET-FR-TSGN: the three levels, in order. */
const LEVELS: { level: FactoryLevel; label: string }[] = [
  { level: "step", label: "Step by step" },
  { level: "batch", label: "Batch" },
  { level: "next_gate", label: "Run to the next gate" },
];

/** SET-FR-YPVJ: the four role slots, in order. */
const ROLES: { slot: FactoryRoleSlot; label: string }[] = [
  { slot: "planning", label: "Planning" },
  { slot: "floor", label: "Factory Floor" },
  { slot: "reconcile", label: "Reconcile" },
  { slot: "architecture", label: "Architecture" },
];

/** The setting a write changed, so its error shows beside it (SET-FR-IGPE). */
type Key = "autonomy" | "hldPaths" | "components" | "roles" | "proofOfDelivery";

/** SET-FR-CJXN: a picked file outside the project is refused inline. */
export const HLD_OUTSIDE_PROJECT = "The file is outside the project. Pick a file in the project.";

const DEFAULT_AGENT = "";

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

  // SET-FR-CJXN: Add offers the project's Markdown files in the native picker.
  const addHld = async () => {
    if (!settings) return;
    try {
      const picked = await openDialog({
        directory: false,
        multiple: false,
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
  if (!settings) return <div className="t-muted t-ui-sm">Loading…</div>;

  const hldPaths = settings.hldPaths;
  return (
    <div data-testid="factory-settings">
      <div className="card fac-set" data-testid="factory-autonomy-group">
        <div className="fac-set__title" id="factory-autonomy-label">
          Autonomy
        </div>
        <div className="t-ui-sm t-muted fac-set__lead">How approved work starts.</div>
        <div role="radiogroup" aria-labelledby="factory-autonomy-label" className="fac-set__stack">
          {LEVELS.map(({ level, label }) => (
            <label key={level} className="t-ui-sm fac-set__option">
              <input
                type="radio"
                name="factory-autonomy"
                checked={settings.autonomy === level}
                disabled={saving}
                onChange={() => void setLevel(level)}
              />
              {label}
            </label>
          ))}
        </div>
        {errorFor("autonomy")}
      </div>

      <div className="card fac-set" data-testid="factory-hld-group">
        <div className="fac-set__title">HLD files</div>
        {hldPaths === null || hldPaths.length === 0 ? (
          <p className="t-ui-sm t-muted fac-set__lead" data-testid="factory-hld-default">
            {hldPaths === null
              ? "No HLD file is set. The Factory uses docs/HLD.md where it exists."
              : "No HLD file is set."}
          </p>
        ) : (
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
        <button type="button" className="btn btn--ghost btn--sm" disabled={saving} onClick={() => void addHld()}>
          Add HLD file…
        </button>
        {errorFor("hldPaths")}
      </div>

      <div className="card fac-set" data-testid="factory-components-group">
        <div className="fac-set__title">Components</div>
        <p className="t-ui-sm t-muted fac-set__lead">
          A component only filters the Factory. It changes no rule.
        </p>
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
        {errorFor("components")}
      </div>

      <div className="card fac-set" data-testid="factory-roles-group">
        <div className="fac-set__title">Role slots</div>
        <div className="fac-set__grid">
          {ROLES.map(({ slot, label }) => (
            <div key={slot} className="fac-set__cell">
              <label className="t-ui-sm" htmlFor={`factory-role-${slot}`}>
                {label}
              </label>
              <select
                id={`factory-role-${slot}`}
                className="input input--sm"
                value={settings.roles[slot] ?? DEFAULT_AGENT}
                disabled={saving}
                onChange={(e) => setRole(slot, e.target.value)}
              >
                <option value={DEFAULT_AGENT}>Default agent</option>
                {agents.map((a) => (
                  <option key={a.agent.id} value={a.agent.id}>
                    {a.agent.nickname}
                  </option>
                ))}
              </select>
            </div>
          ))}
        </div>
        {errorFor("roles")}
      </div>

      <div className="card fac-set" data-testid="factory-proof-group">
        <label className="t-ui-sm fac-set__option">
          <input
            type="checkbox"
            checked={settings.proofOfDelivery}
            disabled={saving}
            onChange={(e) => void write("proofOfDelivery", { ...settings, proofOfDelivery: e.target.checked })}
          />
          <span>
            <span className="fac-set__title">Proof of delivery</span>
            <span className="t-ui-xs t-muted fac-set__hint">
              Each run then makes one HTML brief of its change.
            </span>
          </span>
        </label>
        {errorFor("proofOfDelivery")}
      </div>
    </div>
  );
}
