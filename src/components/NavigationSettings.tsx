/**
 * Global settings → **Navigation** (GLS-FR-28, GLS-FR-OPNB).
 *
 * A switch: whether a change of the main viewport's active tab moves the
 * vertical panel's selection to the item that tab is a view onto (SNV-FR-64).
 * A selector: where a project opened from the project switcher opens
 * (`PJT-project-tabs.md` PJT-FR-RMBR).
 *
 * The section holds no dirty state and contributes nothing to the discard
 * confirmation of GLS-FR-13 — the switch persists at once, exactly as the theme
 * selector and the notifications switch do. It writes through
 * `patchAppPreferences`, which is what carries every other field of the record
 * through unchanged (GSS-FR-20).
 */
import {
  SettingsCard,
  SettingsError,
  SettingsMore,
  SettingsRow,
} from "./settings/SettingsRow";
import { useCallback, useEffect, useState } from "react";

import {
  loadAppPreferences,
  patchAppPreferences,
} from "../state/appPreferences";
import { setSelectionFollowsTab } from "../state/selectionFollowsTab";
import { logWarn } from "../logging";
import type { OpenProjectBehaviour } from "../types";

/** GLS-FR-OPNB: the three choices, in their order. */
const OPEN_PROJECT_CHOICES: { value: OpenProjectBehaviour; label: string }[] = [
  { value: "ask", label: "Ask every time" },
  { value: "this_tab", label: "This tab" },
  { value: "new_tab", label: "New tab" },
];

export function NavigationSettings() {
  // Null until the stored value has landed, so the switch is never rendered
  // asserting a value nobody chose.
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [openIn, setOpenIn] = useState<OpenProjectBehaviour | null>(null);
  const [openInError, setOpenInError] = useState<string | null>(null);

  // GLS-FR-28: initialised from "load app preferences" on mount.
  useEffect(() => {
    let cancelled = false;
    void loadAppPreferences().then((prefs) => {
      if (cancelled) return;
      // GSS-FR-33: absent means never chosen, and the default is ON. Reading
      // `?? true` rather than `=== true` is what makes the behaviour opt-out for
      // an author mid-upgrade rather than presenting them as opted out.
      const value = prefs.selectionFollowsTab ?? true;
      setEnabled(value);
      // GSS-FR-OPBH: absent means never chosen, which asks.
      setOpenIn(prefs.openProjectBehaviour ?? "ask");
      // SNV-FR-64: the shell reads the gate at activation time, so it learns the
      // stored value here rather than at the next relaunch.
      setSelectionFollowsTab(value);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  const onToggle = useCallback(async (next: boolean) => {
    setError(null);
    setEnabled(next); // optimistic; rolled back if the write fails
    // GLS-FR-28: in force from the next qualifying activation, with no relaunch.
    // Set before the write rather than after it, so a slow disk does not leave
    // the switch saying one thing while the shell still does the other.
    setSelectionFollowsTab(next);
    try {
      await patchAppPreferences({ selectionFollowsTab: next });
    } catch (e) {
      setEnabled(!next);
      setSelectionFollowsTab(!next);
      const message = e instanceof Error ? e.message : "could not save";
      setError(message);
      // A preference the author set and the application then silently dropped is
      // exactly the kind of thing that is only ever explained by a log. The
      // message is a filesystem error, so it carries a path at worst.
      logWarn(["frontend"], "selection-follows-tab preference not saved", {
        requested: next,
        error: message,
      });
    }
  }, []);

  // GLS-FR-OPNB: a change saves at once; the section holds no dirty state.
  const onOpenInChange = useCallback(
    async (next: OpenProjectBehaviour) => {
      const previous = openIn;
      setOpenInError(null);
      setOpenIn(next);
      try {
        await patchAppPreferences({ openProjectBehaviour: next });
      } catch (e) {
        setOpenIn(previous);
        const message = e instanceof Error ? e.message : "could not save";
        setOpenInError(message);
        logWarn(["frontend"], "open project behaviour not saved", {
          requested: next,
          error: message,
        });
      }
    },
    [openIn],
  );

  return (
    <SettingsCard>
      <SettingsRow
        setting="global/navigation:selection-follows-tab"
        htmlFor="navigation-follows-tab"
        below={error && <SettingsError>{error}</SettingsError>}
      >
        <input
          id="navigation-follows-tab"
          className="set-switch"
          type="checkbox"
          checked={enabled ?? true}
          disabled={enabled === null}
          onChange={(e) => void onToggle(e.target.checked)}
        />
      </SettingsRow>
      <SettingsMore summary="Which tabs move the side panel">
        <p>
          The panel that holds the item of the tab becomes the active one and selects it: Project
          for a file or a Flow, Changes for a change, Commits for a diff. Other tabs leave the
          panel alone, and you can always select something else afterwards.
        </p>
      </SettingsMore>
      <SettingsRow
        setting="global/navigation:open-project-in"
        labelId="navigation-open-project-in"
        below={openInError && <SettingsError>{openInError}</SettingsError>}
      >
        <select
          className="select"
          aria-labelledby="navigation-open-project-in"
          value={openIn ?? "ask"}
          disabled={openIn === null}
          onChange={(e) => void onOpenInChange(e.target.value as OpenProjectBehaviour)}
        >
          {OPEN_PROJECT_CHOICES.map((c) => (
            <option key={c.value} value={c.value}>
              {c.label}
            </option>
          ))}
        </select>
      </SettingsRow>
    </SettingsCard>
  );
}
