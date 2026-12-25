import { Fragment, useCallback, useMemo, useRef, useState, type ReactNode } from "react";

import {
  leadingSetting,
  sectionDef,
  topicOf,
  type SectionDef,
  type SettingDef,
} from "../../settingsCatalog";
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

  // A search keeps this one tree, so a section that stays on screen keeps what
  // the author typed in it (SES-FR-RCXJ).
  const listed = !searching || (items !== undefined && items.length > 0);
  // SES-FR-MYIA: the matching settings that the section does not show now. A
  // section that still loads holds no row, and says nothing about them.
  const hidden =
    searching && present.size > 0
      ? def.settings.flatMap((setting) => {
          if (!setting.when || !items?.includes(setting.item) || present.has(setting.item)) {
            return [];
          }
          const lead = leadingSetting(scope, section, setting.item, (item) => present.has(item));
          const shows = lead
            ? def.settings.find((s) => s.when?.item === lead && leadsTo(def, setting, s))
            : setting;
          return shows?.when && (lead || shows.when.opens)
            ? [{ setting, text: shows.when.text, lead, opens: shows.when.opens }]
            : [];
        })
      : [];

  return (
    <section
      className="set-section"
      data-fill={(fill && !searching) || undefined}
      data-group={searching || undefined}
      data-testid={searching ? `settings-result-${scope}-${section}` : undefined}
      aria-label={searching ? `${SCOPE_NAMES[scope]} ${def.label}` : undefined}
    >
      {searching ? (
        <div key="head" className="set-group__head">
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
      ) : (
        <Fragment key="head">
          <h2 className="sr-only">{def.label}</h2>
          <div className="set-section__head">
            <ScopeBadge scope={scope} />
            <p className="set-section__sentence">{def.sentence}</p>
          </div>
        </Fragment>
      )}
      {note && (
        <p key="note" className="env-scope">
          {note}
        </p>
      )}
      {listed ? (
        <div key="body" className="set-section__card">
          <div className="set-section__rows">
            <SectionFrameContext.Provider value={frame}>{children}</SectionFrameContext.Provider>
            {hidden.map(({ setting, text, lead, opens }) => (
              <div key={setting.item} className="set-row" data-setting-hidden={setting.item}>
                <div className="set-row__main">
                  <div className="set-row__text">
                    <span className="set-row__label">
                      <MarkedText text={setting.label} words={view.words} />
                    </span>
                    <span className="set-row__note">{text}</span>
                  </div>
                  <div className="set-row__control">
                    <button
                      type="button"
                      className="btn btn--default btn--sm"
                      aria-label={`Show setting ${setting.label}`}
                      onClick={() =>
                        opens
                          ? view.open(opens.scope, opens.section)
                          : view.open(scope, section, lead ?? undefined)
                      }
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
        <p key="body" className="set-section__sentence">
          {def.sentence}
        </p>
      )}
    </section>
  );
}

/** Whether `step` stands on the chain of conditions of `setting`. */
function leadsTo(def: SectionDef, setting: SettingDef, step: SettingDef): boolean {
  for (let at: SettingDef | undefined = setting; at; ) {
    if (at === step) return true;
    const next: string | undefined = at.when?.item;
    at = def.settings.find((s) => s.item === next);
  }
  return false;
}
