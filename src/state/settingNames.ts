/**
 * The name and the place of each shared setting (`CFP-conflict-panel.md`
 * CFP-FR-FNXT, CFP-FR-STJB): the stored key of `project.toml`, and the setting of
 * the catalog that shows it. A key that is not here shows its own words.
 */
import { SETTINGS_TOPICS } from "../settingsCatalog";

/** A stored key, the longest first where one starts another, and its section and item. */
const KEYS: readonly [key: string, section: string, item: string | null][] = [
  ["lineEndings", "general", "line-endings"],
  ["draftTemplate", "template", null],
  ["buildFolders", "graduation", null],
  ["aiImageChecks", "docker", null],
  ["dockerImages", "docker", null],
  ["openspecMode", "openspec", "openspec-mode"],
  ["graduationConcurrencyLimit", "graduation", "concurrency"],
  ["graduationPassBudget", "graduation", "pass-budget"],
  ["graduationStageTimeLimitMs", "graduation", "stage-time-limit"],
  ["graduationTotalTimeLimitMs", "graduation", "total-time-limit"],
  ["graduationQuestionWaitMs", "graduation", "question-wait"],
  ["executionTimeoutMs", "graduation", "execution-time-limit"],
  ["assistedWork", "graduation", "assisted-work"],
  ["assistAttempts", "graduation", "assist-attempts"],
  ["githubPolling.projectNodeId", "github", "github-project"],
  ["githubPolling.readyStatus", "github", "ready-status"],
  ["githubPolling.inProgressStatus", "github", "in-progress-status"],
  ["githubPolling.blockedStatus", "github", "blocked-status"],
  ["githubPolling.intervalMinutes", "github", "polling-interval"],
  ["githubPublication.parentIssueTypes", "github", "parent-types"],
  ["githubPublication.subIssueType", "github", "sub-issue-type"],
  ["githubPublication.subIssueMilestonePolicy", "github", "milestone-policy"],
  ["githubPublication.rootIssueType", "github", "root-issue-type"],
  ["githubPublication.noteIssueType", "github", "note-issue-type"],
  ["delivery.source", "delivery", "source"],
  ["delivery.createTypes", "delivery", "create-types"],
  ["delivery.readEntries", "delivery", "read-entries"],
  ["factory.autonomy", "factory", "autonomy"],
  ["factory.itemAutonomy", "factory", "autonomy"],
  ["factory.mergeRule", "factory", "merge"],
  ["factory.featureMergeRules", "factory", "merge"],
  ["factory.hldPaths", "factory", "hld-files"],
  ["factory.components", "factory", "components"],
  ["factory.roles", "factory", "role-slots"],
  ["factory.proofOfDelivery", "factory", "proof"],
  ["factory.maintainerActs", "factory", "maintainer"],
];

export interface SettingName {
  label: string;
  /** SWN-FR-WADR: `Settings → Runs → Implementation`, from the labels of the window. */
  place: string;
}

/** `graduationPassBudget` as words. */
const asWords = (key: string): string => {
  const words = key.replace(/([a-z])([A-Z])/g, "$1 $2").replace(/[_-]+/g, " ").toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
};

const SECTIONS = SETTINGS_TOPICS.flatMap((topic) =>
  topic.sections.filter((s) => s.scope === "project").map((section) => ({ topic, section })),
);

/** The section of the Settings window that has the setting. */
export function settingSectionOf(key: readonly string[]): string | null {
  const known = knownKey(key.join("."));
  return known ? (sectionOf(known)?.section.section ?? null) : null;
}

const knownKey = (path: string) => KEYS.find(([stored]) => path === stored || path.startsWith(`${stored}.`));

/** The item names its section. A setting with no item of its own stands in the named one. */
const sectionOf = ([, sectionKey, item]: (typeof KEYS)[number]) =>
  SECTIONS.find(({ section }) => item !== null && section.settings.some((s) => s.item === item)) ??
  SECTIONS.find(({ section }) => section.section === sectionKey);

export function settingName(key: readonly string[]): SettingName {
  const path = key.join(".");
  const known = knownKey(path);
  if (!known) return { label: asWords(key[key.length - 1] ?? "setting"), place: "Settings" };
  const [stored, , item] = known;
  const at = sectionOf(known);
  const label =
    at?.section.settings.find((s) => s.item === item)?.label ?? asWords(stored.split(".").pop() ?? path);
  const rest = key.slice(stored.split(".").length);
  return {
    label: rest.length > 0 ? `${label}, ${rest.map(asWords).join(", ").toLowerCase()}` : label,
    place: at ? ["Settings", at.topic.label, at.section.label].join(" → ") : "Settings",
  };
}
