/**
 * The matching of the settings search
 * (`specifications/ui/SES-settings-search.md` SES-FR-ZNYB, SES-FR-QCWQ).
 *
 * Pure: the catalog and a query go in, the groups to show come out.
 */
import { SETTINGS_TOPICS, type SectionDef, type TopicDef } from "./settingsCatalog";
import type { SettingsScope } from "./settingsWindow";

/** SES-FR-QCWQ: how well the best setting of a group matches; lower is better. */
const LABEL_START = 0;
const LABEL_INSIDE = 1;
const OTHER = 2;

export interface SearchGroup {
  topic: TopicDef;
  section: SectionDef;
  /** The items that match, in the order of the section. Empty: the section itself matched. */
  items: string[];
  rank: number;
}

/** SES-FR-KMTG: the words of a query, or none where it is no search. */
export function queryWords(query: string): string[] {
  return query.trim().toLowerCase().split(/\s+/).filter(Boolean);
}

/** SES-FR-ZNYB: every word stands somewhere in one of the texts. */
function hasEvery(words: readonly string[], texts: ReadonlyArray<string | undefined>): boolean {
  const all = texts.filter(Boolean).join("\n").toLowerCase();
  return words.every((word) => all.includes(word));
}

function labelRank(label: string, words: readonly string[]): number {
  const text = label.toLowerCase();
  if (text.startsWith(words.join(" "))) return LABEL_START;
  return hasEvery(words, [label]) ? LABEL_INSIDE : OTHER;
}

/**
 * The groups of a query, best first. Groups of one scope stand together, the
 * scope with the best group first (SES-FR-OXRD), and groups of one rank keep
 * the order of the nav.
 */
export function searchSettings(
  query: string,
  scopes: ReadonlyArray<SettingsScope>,
): SearchGroup[] {
  const words = queryWords(query);
  if (words.length === 0) return [];
  const groups: SearchGroup[] = [];
  for (const topic of SETTINGS_TOPICS) {
    for (const section of topic.sections) {
      // SES-FR-PBOV: no Project section while no project is open.
      if (!scopes.includes(section.scope)) continue;
      const found = section.settings.filter((s) =>
        hasEvery(words, [s.label, s.note, s.words, section.label, topic.label]),
      );
      const itself = hasEvery(words, [section.label, section.words]);
      if (found.length === 0 && !itself) continue;
      groups.push({
        topic,
        section,
        items: found.map((s) => s.item),
        rank: Math.min(
          itself ? labelRank(section.label, words) : OTHER,
          ...found.map((s) => labelRank(s.label, words)),
        ),
      });
    }
  }
  const bestOf = (scope: SettingsScope) =>
    Math.min(...groups.filter((group) => group.section.scope === scope).map((group) => group.rank));
  const scopeOrder = [...scopes].sort((a, b) => bestOf(a) - bestOf(b));
  return scopeOrder.flatMap((scope) =>
    groups
      .filter((group) => group.section.scope === scope)
      .sort((a, b) => a.rank - b.rank),
  );
}

/** SES-FR-TXUQ: a label cut at the parts that match a word of the query. */
export function markedParts(
  label: string,
  words: readonly string[],
): Array<{ text: string; marked: boolean }> {
  const lower = label.toLowerCase();
  const marks = new Array<boolean>(label.length).fill(false);
  for (const word of words) {
    for (let at = lower.indexOf(word); at >= 0; at = lower.indexOf(word, at + word.length)) {
      marks.fill(true, at, at + word.length);
    }
  }
  const parts: Array<{ text: string; marked: boolean }> = [];
  for (let i = 0; i < label.length; i += 1) {
    const last = parts[parts.length - 1];
    if (last && last.marked === marks[i]) last.text += label[i];
    else parts.push({ text: label[i], marked: marks[i] });
  }
  return parts;
}
