import { useCallback, useMemo, useRef, useState, type ReactNode } from "react";

import { sectionDef, settingDef, topicOf, type SettingDef } from "../../settingsCatalog";
import type { SettingsScope } from "../../settingsWindow";
import { Icon } from "../icons";
import { MarkedText } from "./SettingsRow";
import {
  SectionFrameContext,
  useSettingsView,
  type SectionFrame,
} from "./settingsView";

/**
 * The frame of one section of the Settings window: its scope and its sentence
 * while the section is on screen (`../../../specifications/ui/SWN-settings-
 * windows.md` SWN-FR-SGYB), and its group while a search is
 * (`SES-settings-search.md` SES-FR-OXRD).
 *
 * The section inside is the same component in both, so a result row is the row
 * of the section itself (SES-FR-TTKP). The rows that do not match hide
 * themselves, and the styles hide what is not a row.
 */

const SCOPE_NAMES: Record<SettingsScope, string> = { global: "Global", project: "Project" };

/** SWN-FR-SGYB: the scope of a section, as a word and an icon. */
export function ScopeBadge({ scope }: { scope: SettingsScope }) {
  return (
    <span className="set-scope" data-scope={scope}>
      <ScopeIcon scope={scope} size={10} />
      {SCOPE_NAMES[scope]}
    </span>
  );
}

export function ScopeIcon({ scope, size = 12 }: { scope: SettingsScope; size?: number }) {
  return scope === "global" ? (
    <Icon.Monitor size={size} aria-hidden="true" />
  ) : (
    <Icon.Home size={size} aria-hidden="true" />
  );
}

export function SettingsSection({
  scope,
  section,
  fill = false,
  children,
}: {
  scope: SettingsScope;
  section: string;
  /** The section takes the height of the window, as an editor does. */
  fill?: boolean;
  children: ReactNode;
}) {
  const view = useSettingsView();
  const def = sectionDef(scope, section);
  const topic = topicOf(scope, section);
  const group = view.results?.find(
    (g) => g.section.scope === scope && g.section.section === section,
  );

  // SES-FR-MYIA: which rows the section holds now. A ref for the rows, which
  // ask from an effect, and a state for this frame, which draws the others.
  const held = useRef(new Map<string, number>());
  const [present, setPresent] = useState<ReadonlySet<string>>(new Set());
  const register = useCallback((item: string) => {
    const count = (by: number) => {
      const next = (held.current.get(item) ?? 0) + by;
      if (next > 0) held.current.set(item, next);
      else held.current.delete(item);
      setPresent(new Set(held.current.keys()));
    };
    count(1);
    return () => count(-1);
  }, []);
  const isPresent = useCallback((item: string) => held.current.has(item), []);

  const searching = view.results !== null;
  const items = group?.items;
  const frame = useMemo<SectionFrame>(
    () => ({ shown: searching ? new Set(items ?? []) : null, register, isPresent }),
    [searching, items, register, isPresent],
  );

  if (!def || !topic) return null;
  const note = view.environmentNote(scope, section);

  if (!searching) {
    return (
      <section className="set-section" data-fill={fill || undefined}>
        <h2 className="sr-only">{def.label}</h2>
        <div className="set-section__head">
          <ScopeBadge scope={scope} />
          <p className="set-section__sentence">{def.sentence}</p>
        </div>
        {note && <p className="env-scope">{note}</p>}
        <SectionFrameContext.Provider value={frame}>{children}</SectionFrameContext.Provider>
      </section>
    );
  }

  /** The first setting that is on screen and leads to `setting`, or null. */
  const leader = (setting: SettingDef): SettingDef | null => {
    if (!setting.when) return null;
    if (present.has(setting.when.item)) return setting;
    const next = settingDef(scope, section, setting.when.item);
    return next ? leader(next) : null;
  };
  const hidden = def.settings.filter(
    (s) => items?.includes(s.item) && !present.has(s.item) && leader(s) !== null,
  );

  return (
    <section
      className="set-section set-group"
      data-testid={`settings-result-${scope}-${section}`}
      aria-label={`${SCOPE_NAMES[scope]} ${def.label}`}
    >
      <div className="set-group__head">
        <ScopeBadge scope={scope} />
        <h2 className="set-group__path">
          {topic.label} / <MarkedText text={def.label} words={view.words} />
        </h2>
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          aria-label={`Open section ${SCOPE_NAMES[scope]} ${def.label}`}
          onClick={() => view.open(scope, section)}
        >
          Open section
        </button>
      </div>
      {note && <p className="env-scope">{note}</p>}
      {items && items.length > 0 ? (
        <div className="set-group__card">
          <div className="set-group__rows">
            <SectionFrameContext.Provider value={frame}>{children}</SectionFrameContext.Provider>
            {hidden.map((s) => (
              <div key={s.item} className="set-row" data-setting-hidden={s.item}>
                <div className="set-row__main">
                  <div className="set-row__text">
                    <span className="set-row__label">
                      <MarkedText text={s.label} words={view.words} />
                    </span>
                    <span className="set-row__note">{leader(s)?.when?.text}</span>
                  </div>
                  <div className="set-row__control">
                    <button
                      type="button"
                      className="btn btn--default btn--sm"
                      aria-label={`Show setting ${s.label}`}
                      onClick={() => view.open(scope, section, leader(s)?.when?.item)}
                    >
                      Show setting
                    </button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        </div>
      ) : (
        <p className="set-section__sentence">{def.sentence}</p>
      )}
    </section>
  );
}
