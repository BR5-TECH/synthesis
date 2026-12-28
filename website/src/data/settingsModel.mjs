/**
 * DOC-FR-SUGC, DOC-FR-PLMX: the topics, the sections, and the settings of the
 * catalog, each setting with its text. Pure. It throws for a setting with no
 * text, and for a text that no setting needs.
 *
 * @typedef {{ label: string, text: string, words: string }} Setting
 * @typedef {{ id: string, label: string, scope: string, sentence: string, words: string, settings: Setting[] }} Section
 * @param {readonly import("../../../src/settingsCatalog.ts").TopicDef[]} topics
 * @param {Record<string, string>} texts
 * @returns {{ id: string, label: string, sections: Section[] }[]}
 */
export function settingsModel(topics, texts) {
  const unused = new Set(Object.keys(texts));
  const missing = [];
  const model = topics.map((topic) => ({
    id: topic.key,
    label: topic.label,
    sections: topic.sections.map((section) => ({
      // The same section name can be in both scopes, so the scope is in the id.
      id: `${section.scope}-${section.section}`,
      label: section.label,
      scope: section.scope === "global" ? "For all projects on this computer" : "For this project",
      sentence: section.sentence,
      words: section.words ?? "",
      settings: section.settings.map((setting) => {
        const key = `${section.scope}/${section.section}/${setting.item}`;
        const own = texts[key];
        if (setting.note === undefined && own === undefined) missing.push(key);
        if (setting.note === undefined) unused.delete(key);
        return {
          label: setting.label,
          text: [setting.note ?? own, setting.when?.text].filter(Boolean).join(" "),
          words: setting.words ?? "",
        };
      }),
    })),
  }));
  if (missing.length > 0) {
    throw new Error(`Add a text to src/data/settingTexts.mjs for: ${missing.join(", ")}`);
  }
  if (unused.size > 0) {
    throw new Error(
      `Remove from src/data/settingTexts.mjs, because the setting does not exist or has a note: ${[...unused].join(", ")}`,
    );
  }
  return model;
}
