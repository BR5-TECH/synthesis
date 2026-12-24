/**
 * The first connection to an environment with no settings
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-FRST,
 * RNU-FR-KEEP), and the choice of the key that the settings show later.
 */
import { useId, useState } from "react";

import * as api from "../../api";
import type { Environment, SecretMode, SettingsGroup, SettingsLeft } from "../../types";
import { leftText, sentenceOf, SETTINGS_GROUPS } from "./environmentText";

interface SecretModeChoiceProps {
  value: SecretMode;
  disabled?: boolean;
  onChange: (mode: SecretMode) => void;
}

const MODES: readonly [SecretMode, string, string][] = [
  [
    "locked",
    "Only on my computers",
    "After a restart of the host, runs wait until one of your computers connects.",
  ],
  [
    "kept",
    "Also on the host",
    "Runs continue by themselves after a restart. Each person who can use this account or administer the host can read the secrets.",
  ],
];

export function SecretModeChoice({ value, disabled, onChange }: SecretModeChoiceProps) {
  const id = useId();
  return (
    <div className="env-choice" role="radiogroup" aria-label="Where the key of the secrets is kept">
      {MODES.map(([mode, name, note]) => (
        <label key={mode} className="env-choice__item">
          <input
            type="radio"
            name={`${id}-mode`}
            checked={value === mode}
            disabled={disabled}
            onChange={() => onChange(mode)}
          />
          <span>
            <span className="env-choice__name">{name}</span>
            <span className="env-choice__note">{note}</span>
          </span>
        </label>
      ))}
    </div>
  );
}

interface SettingsGroupsProps {
  chosen: ReadonlySet<SettingsGroup>;
  onToggle: (group: SettingsGroup) => void;
}

export function SettingsGroups({ chosen, onToggle }: SettingsGroupsProps) {
  return (
    <div className="env-choice env-choice--grid" role="group" aria-label="What to copy">
      {SETTINGS_GROUPS.map(([group, name, note]) => (
        <label key={group} className="env-choice__item">
          <input type="checkbox" checked={chosen.has(group)} onChange={() => onToggle(group)} />
          <span>
            <span className="env-choice__name">{name}</span>
            <span className="env-choice__note">{note}</span>
          </span>
        </label>
      ))}
    </div>
  );
}

export function useSettingsGroups() {
  const [chosen, setChosen] = useState<ReadonlySet<SettingsGroup>>(
    () => new Set(SETTINGS_GROUPS.map(([group]) => group)),
  );
  const toggle = (group: SettingsGroup) =>
    setChosen((prev) => {
      const next = new Set(prev);
      if (!next.delete(group)) next.add(group);
      return next;
    });
  return { chosen, toggle };
}

interface FirstSetupProps {
  environment: Environment;
  onDone: () => void;
}

export function FirstSetup({ environment, onDone }: FirstSetupProps) {
  const { chosen, toggle } = useSettingsGroups();
  const [mode, setMode] = useState<SecretMode>("locked");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  /** What did not go along; the author reads it before the next step. */
  const [left, setLeft] = useState<readonly SettingsLeft[] | null>(null);

  const apply = async () => {
    setBusy(true);
    setError("");
    try {
      // The mode comes first, so the secrets are never stored in the other one.
      if (mode === "kept") await api.setEnvironmentSecretMode(environment.id, mode);
      const rest =
        chosen.size > 0 ? await api.copySettingsToEnvironment(environment.id, [...chosen]) : [];
      if (rest.length > 0) setLeft(rest);
      else onDone();
    } catch (reason) {
      setError(sentenceOf(reason));
    } finally {
      setBusy(false);
    }
  };

  if (left) {
    return (
      <>
        <div className="modal__body env-dialog__scroll">
          <p className="env-lead">Your settings are on {environment.name} now. Some things need you:</p>
          <ul className="env-left">
            {left.map((one) => (
              <li key={`${one.name}:${one.reason}`}>{leftText(one)}</li>
            ))}
          </ul>
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--primary btn--sm" onClick={onDone}>
            Continue
          </button>
        </div>
      </>
    );
  }

  return (
    <>
      <div className="modal__body env-dialog__scroll">
        <p className="env-lead">
          {environment.name} has no settings yet. An environment has its own, so that work goes on
          there without this computer.
        </p>
        <section>
          <h3 className="env-heading">Copy from this computer</h3>
          <SettingsGroups chosen={chosen} onToggle={toggle} />
        </section>
        <section>
          <h3 className="env-heading">Where the key of the secrets is kept</h3>
          <SecretModeChoice value={mode} disabled={busy} onChange={setMode} />
        </section>
        {error && (
          <p className="env-note env-note--error" role="alert">
            {error}
          </p>
        )}
      </div>
      <div className="modal__actions">
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={onDone}>
          Skip
        </button>
        <button
          type="button"
          className="btn btn--primary btn--sm"
          disabled={busy}
          onClick={() => void apply()}
        >
          {busy ? "Copying…" : "Copy and continue"}
        </button>
      </div>
    </>
  );
}
