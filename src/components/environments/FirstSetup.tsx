/**
 * What goes from this computer to a new environment
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-FRST,
 * RNU-FR-MGNX, RNU-FR-KEEP), and the parts of it that the settings show later.
 */
import { useId, useState } from "react";

import * as api from "../../api";
import type { Environment, SecretMode, SettingsGroup, SettingsLeft } from "../../types";
import { groupNames, SETTINGS_GROUPS } from "./environmentText";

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

export interface CopyChoice {
  groups: ReadonlySet<SettingsGroup>;
  toggle: (group: SettingsGroup) => void;
  mode: SecretMode;
  setMode: (mode: SecretMode) => void;
}

export function useCopyChoice(): CopyChoice {
  const { chosen, toggle } = useSettingsGroups();
  const [mode, setMode] = useState<SecretMode>("locked");
  return { groups: chosen, toggle, mode, setMode };
}

/** Do both parts of the choice. The answer is what did not go along. */
export async function applyCopy(
  environment: string,
  { groups, mode }: CopyChoice,
): Promise<SettingsLeft[]> {
  // The mode comes first, so the secrets are never stored in the other one.
  if (mode === "kept") await api.setEnvironmentSecretMode(environment, mode);
  return groups.size > 0
    ? ((await api.copySettingsToEnvironment(environment, [...groups])) ?? [])
    : [];
}

/** The choice in words, after "Synthesis". `when` says when the copy happens. */
export function copyText({ groups, mode }: CopyChoice, when = ""): string {
  const text =
    groups.size === SETTINGS_GROUPS.length
      ? "copies the settings and the keys of this computer"
      : groups.size === 0
        ? "copies no settings of this computer"
        : `copies these settings and keys of this computer${when}: ${groupNames([...groups])}`;
  const what = groups.size === SETTINGS_GROUPS.length ? `${text}${when}` : text;
  return mode === "kept" ? `${what}, and keeps the key of the secrets on the host too` : what;
}

export function CopyOptions({ choice }: { choice: CopyChoice }) {
  return (
    <>
      <section>
        <h3 className="env-heading">Copy from this computer</h3>
        <SettingsGroups chosen={choice.groups} onToggle={choice.toggle} />
      </section>
      <section>
        <h3 className="env-heading">Where the key of the secrets is kept</h3>
        <SecretModeChoice value={choice.mode} onChange={choice.setMode} />
      </section>
    </>
  );
}

interface FirstSetupProps {
  environment: Environment;
  choice: CopyChoice;
  /** Why the copy that the author chose did not work. */
  error: string;
  onCopy: () => void;
  onSkip: () => void;
}

/** RNU-FR-MGNX: the environment has no settings, and the author did not choose yet. */
export function FirstSetup({ environment, choice, error, onCopy, onSkip }: FirstSetupProps) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <div className="modal__body env-dialog__scroll">
        {error && (
          <p className="env-note env-note--error" role="alert">
            {error}
          </p>
        )}
        <p className="env-lead">
          {environment.name} has no settings yet. Synthesis {copyText(choice)}.{" "}
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            aria-expanded={open}
            onClick={() => setOpen((prev) => !prev)}
          >
            Change…
          </button>
        </p>
        {open && <CopyOptions choice={choice} />}
      </div>
      <div className="modal__actions">
        <button type="button" className="btn btn--ghost btn--sm" onClick={onSkip}>
          Skip
        </button>
        <button type="button" className="btn btn--primary btn--sm" onClick={onCopy}>
          Copy and continue
        </button>
      </div>
    </>
  );
}
