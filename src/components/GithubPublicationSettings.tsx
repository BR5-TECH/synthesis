/**
 * The Publication group of the GitHub Project settings section
 * (`SET-project-settings.md` SET-FR-BLQN … SET-FR-LJYT, served by
 * `../../specifications/core/GHP-github-publication.md` GHP-FR-KVRH).
 *
 * It holds the Types that may be a parent, the Type of every sub-issue, the
 * sub-issue milestone policy, the Type a root issue is pre-filled with
 * (SET-FR-ZNLF), and the Type the note publish modal opens on (SET-FR-AXEZ). Each change persists at once, outside the
 * section dirty state (SET-FR-MQUE), so the group holds nothing to save.
 *
 * GitHub is consulted for one thing, the list of Types, and only to say which
 * stored Type is still offered. A list that cannot be read changes no stored
 * value (SET-FR-LJYT): the group states what it could not check and leaves the
 * author's choices alone.
 */
import {
  SettingsCard,
  SettingsChoices,
  SettingsError,
  SettingsMore,
  SettingsRow,
} from "./settings/SettingsRow";
import { useCallback, useEffect, useState } from "react";

import * as api from "../api";
import { logWarn } from "../logging";
import { githubPollingErrorMessage, refusalCode } from "../state/githubPolling";
import type {
  GithubPublicationSettings,
  MetadataList,
  MilestonePolicy,
  PublicationIssueType,
} from "../types";

/** SET-FR-ZNLF: the option value of No Type. */
const NO_TYPE = "";

const POLICIES: { value: MilestonePolicy; label: string; hint: string }[] = [
  {
    value: "inherit_parent",
    label: "Inherit parent milestone",
    hint: "The sub-issue takes the milestone of its parent, or none if the parent has none.",
  },
  {
    value: "no_milestone",
    label: "No milestone",
    hint: "The sub-issue is published without a milestone.",
  },
  {
    value: "author_selected",
    label: "Author-selectable milestone",
    hint: "The publication chooser offers the open milestones of the repository.",
  },
];

/** SET-FR-XFNA: what the Type list is doing. */
type TypeRead =
  | { kind: "loading" }
  | { kind: "loaded"; names: string[] }
  | { kind: "unavailable"; error: string };

function sameType(a: string, b: string): boolean {
  return a.toLowerCase() === b.toLowerCase();
}

export function GithubPublicationSettingsGroup() {
  const [settings, setSettings] = useState<GithubPublicationSettings | null>(null);
  const [readError, setReadError] = useState<string | null>(null);
  const [types, setTypes] = useState<TypeRead>({ kind: "loading" });
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  const loadSettings = useCallback(async () => {
    try {
      const stored = await api.getGithubPublicationSettings();
      if (!stored) throw new Error("invalid_publication_settings");
      setSettings(stored);
      setReadError(null);
    } catch (e) {
      logWarn(["frontend"], "github publication settings could not be read", {
        code: refusalCode(e),
      });
      setReadError(githubPollingErrorMessage(e));
    }
  }, []);

  /** SET-FR-XFNA / SET-FR-LJYT: the Types the repository's owner offers. */
  const loadTypes = useCallback(async () => {
    setTypes({ kind: "loading" });
    try {
      const list: MetadataList<PublicationIssueType> | undefined =
        await api.listGithubIssueTypes();
      if (!list || list.state === "failed") {
        setTypes({
          kind: "unavailable",
          error: list?.error ?? "The issue Types could not be read.",
        });
      } else {
        setTypes({ kind: "loaded", names: list.items.map((t) => t.name) });
      }
    } catch (e) {
      logWarn(["frontend", "remote"], "github issue types could not be listed", {
        code: refusalCode(e),
      });
      setTypes({ kind: "unavailable", error: githubPollingErrorMessage(e) });
    }
  }, []);

  useEffect(() => {
    void loadSettings();
    void loadTypes();
  }, [loadSettings, loadTypes]);

  /**
   * SET-FR-MQUE: persist at once. The controls render the stored values, so a
   * refused write leaves them showing the previous ones.
   */
  const save = async (next: GithubPublicationSettings) => {
    setSaving(true);
    setSaveError(null);
    try {
      setSettings(await api.setGithubPublicationSettings(next));
    } catch (e) {
      logWarn(["frontend"], "github publication settings were refused", {
        code: refusalCode(e),
      });
      setSaveError(githubPollingErrorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  const offered = types.kind === "loaded" ? types.names : [];
  // SET-FR-LJYT: a stored Type is unavailable only when the list was read and
  // does not hold it. A list that failed says nothing either way.
  const unavailable = (name: string) =>
    types.kind === "loaded" && !types.names.some((n) => sameType(n, name));

  const parentChoices = settings
    ? [
        ...settings.parentIssueTypes,
        ...offered.filter(
          (n) => !settings.parentIssueTypes.some((stored) => sameType(stored, n)),
        ),
      ]
    : [];
  const subChoices = settings
    ? [
        ...(offered.some((n) => sameType(n, settings.subIssueType))
          ? []
          : [settings.subIssueType]),
        ...offered,
      ]
    : [];

  // SET-FR-ZNLF / SET-FR-LJYT: a stored root Type the list does not hold
  // stays offered, and selected, so it is not replaced by a fallback.
  const rootType = settings?.rootIssueType ?? null;
  const rootChoices = [
    ...(rootType && !offered.some((n) => sameType(n, rootType)) ? [rootType] : []),
    ...offered,
  ];

  // SET-FR-AXEZ / SET-FR-LJYT: the same rule for the note issue Type.
  const noteType = settings?.noteIssueType ?? null;
  const noteChoices = [
    ...(noteType && !offered.some((n) => sameType(n, noteType)) ? [noteType] : []),
    ...offered,
  ];

  const toggleParent = (name: string, checked: boolean) => {
    if (!settings) return;
    const next = checked
      ? [...settings.parentIssueTypes, name]
      : settings.parentIssueTypes.filter((stored) => !sameType(stored, name));
    void save({ ...settings, parentIssueTypes: next });
  };

  const typeOptions = (names: string[]) =>
    names.map((name) => (
      <option key={name} value={name}>
        {unavailable(name) ? `${name} (unavailable)` : name}
      </option>
    ));
  // A stored Type that differs from GitHub's spelling in case alone selects the
  // listed option.
  const storedType = (type: string | null) =>
    type === null ? NO_TYPE : (offered.find((n) => sameType(n, type)) ?? type);

  return (
    <SettingsCard title="Publishing changes as issues" testId="settings-github-publication">
      <SettingsMore summary="What these settings decide">
        <p>
          Publish to GitHub can create a root issue, or a sub-issue of an open issue in the same
          repository. These settings decide which issues can be a parent and how a sub-issue is
          typed and scheduled.
        </p>
      </SettingsMore>

      {settings === null && !readError && <p className="set-card__block t-ui-sm set-loading">Loading…</p>}
      {readError && <SettingsError>✗ {readError}</SettingsError>}

      {types.kind === "loading" && settings && (
        <p
          className="set-card__block t-ui-xs t-muted"
          style={{ margin: 0 }}
          role="status"
          data-testid="github-types-loading"
        >
          Loading issue Types…
        </p>
      )}
      {types.kind === "unavailable" && (
        <div className="set-card__block set-field set-keep" data-testid="github-types-error">
          <span className="picker-error t-ui-sm" role="alert">
            ✗ {types.error} Your saved choices are kept.
          </span>
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => void loadTypes()}>
            Retry
          </button>
        </div>
      )}
      {types.kind === "loaded" && types.names.length === 0 && (
        <div className="set-card__block set-field set-keep" data-testid="github-types-empty">
          <span className="t-ui-sm t-muted" role="status">
            GitHub lists no issue Type for this repository’s owner. Your saved choices are kept.
          </span>
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => void loadTypes()}>
            Retry
          </button>
        </div>
      )}

      {settings && (
        <>
          <SettingsRow
            setting="project/github-polling:parent-types"
            labelId="publication-parent-types-label"
            wide
          >
            <div
              role="group"
              aria-labelledby="publication-parent-types-label"
              className="set-checks"
            >
              {parentChoices.map((name) => {
                const checked = settings.parentIssueTypes.some((stored) => sameType(stored, name));
                const last = checked && settings.parentIssueTypes.length === 1;
                return (
                  <label key={name}>
                    <input
                      type="checkbox"
                      checked={checked}
                      disabled={saving || last}
                      title={last ? "At least one Type must stay selected." : undefined}
                      onChange={(e) => toggleParent(name, e.target.checked)}
                    />
                    <span>{name}</span>
                    {checked && unavailable(name) && (
                      <span className="t-ui-xs t-muted" data-testid="github-type-unavailable">
                        (unavailable)
                      </span>
                    )}
                  </label>
                );
              })}
            </div>
          </SettingsRow>

          <SettingsRow
            setting="project/github-polling:sub-issue-type"
            htmlFor="publication-sub-issue-type"
          >
            <select
              id="publication-sub-issue-type"
              className="select"
              value={settings.subIssueType}
              disabled={saving}
              onChange={(e) => void save({ ...settings, subIssueType: e.target.value })}
            >
              {typeOptions(subChoices)}
            </select>
          </SettingsRow>

          <SettingsRow
            setting="project/github-polling:milestone-policy"
            labelId="publication-milestone-policy-label"
            wide
          >
            <SettingsChoices
              name="publication-milestone-policy"
              labelledBy="publication-milestone-policy-label"
              value={settings.subIssueMilestonePolicy}
              choices={POLICIES.map(({ value, label, hint }) => ({ value, label, note: hint }))}
              disabled={saving}
              onChange={(policy) => void save({ ...settings, subIssueMilestonePolicy: policy })}
            />
          </SettingsRow>

          <SettingsRow
            setting="project/github-polling:root-issue-type"
            htmlFor="publication-root-issue-type"
            note="The Type control of a root issue starts on this Type. You can change it for one publication."
          >
            <select
              id="publication-root-issue-type"
              className="select"
              value={storedType(rootType)}
              disabled={saving}
              onChange={(e) =>
                void save({
                  ...settings,
                  rootIssueType: e.target.value === NO_TYPE ? null : e.target.value,
                })
              }
            >
              <option value={NO_TYPE}>No Type</option>
              {typeOptions(rootChoices)}
            </select>
          </SettingsRow>

          <SettingsRow
            setting="project/github-polling:note-issue-type"
            htmlFor="publication-note-issue-type"
            note="The Type control of Publish to GitHub on a note starts on this Type. It does not change the Types of changes."
          >
            <select
              id="publication-note-issue-type"
              className="select"
              value={storedType(noteType)}
              disabled={saving}
              onChange={(e) =>
                void save({
                  ...settings,
                  noteIssueType: e.target.value === NO_TYPE ? null : e.target.value,
                })
              }
            >
              <option value={NO_TYPE}>No Type</option>
              {typeOptions(noteChoices)}
            </select>
          </SettingsRow>
        </>
      )}

      {saveError && (
        <div className="set-card__block set-keep">
          <SettingsError testId="github-publication-save-error">✗ {saveError}</SettingsError>
        </div>
      )}
    </SettingsCard>
  );
}
