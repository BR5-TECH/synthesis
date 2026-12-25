import { useEffect, useRef, type KeyboardEvent } from "react";

import type { SectionDef, TopicDef } from "../../settingsCatalog";
import type { SettingsScope } from "../../settingsWindow";
import { Icon } from "../icons";
import { ScopeIcon } from "./SettingsSection";

/**
 * The two navs of the Settings window
 * (`../../../specifications/ui/SWN-settings-windows.md` SWN-FR-QXTV,
 * SWN-FR-KBNV, SWN-FR-XXUG): the topics at the left, and the sections of the
 * current topic as tabs above the content.
 *
 * Each is one tab stop, and the arrow keys move inside it.
 */

const GROUP_NAMES: Record<SettingsScope, string> = { global: "Global", project: "Project" };

export const settingsPanelId = (base: string) => `${base}-panel`;
export const settingsTabId = (base: string, section: SectionDef) =>
  `${base}-tab-${section.scope}-${section.section}`;

/** The index a key moves to, or null for a key that moves nothing. */
function moved(
  event: KeyboardEvent,
  index: number,
  count: number,
  back: string,
  forward: string,
): number | null {
  if (event.key === forward) return (index + 1) % count;
  if (event.key === back) return (index - 1 + count) % count;
  if (event.key === "Home") return 0;
  if (event.key === "End") return count - 1;
  return null;
}

export function TopicNav({
  topics,
  current,
  searching,
  autoFocus = false,
  onSelect,
}: {
  topics: ReadonlyArray<TopicDef>;
  current: TopicDef;
  /** SES-FR-RMKC: a search is on screen, so no topic is current. */
  searching: boolean;
  /** SWN-FR-FCRT: the focus enters the window here when it opens. */
  autoFocus?: boolean;
  onSelect: (topic: TopicDef) => void;
}) {
  const rows = useRef(new Map<string, HTMLButtonElement | null>());
  useEffect(() => {
    if (autoFocus) rows.current.get(current.key)?.focus();
    // Mount-only: a later route must not pull the focus back here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <nav className="set-topics" aria-label="Settings topics" data-testid="settings-nav">
      {topics.map((topic, index) => {
        const selected = topic.key === current.key;
        const Glyph = Icon[topic.icon];
        return (
          <button
            key={topic.key}
            ref={(el) => {
              rows.current.set(topic.key, el);
            }}
            type="button"
            className="set-topics__row"
            aria-current={selected && !searching ? "page" : undefined}
            tabIndex={selected ? 0 : -1}
            onClick={() => onSelect(topic)}
            onKeyDown={(event) => {
              const next = moved(event, index, topics.length, "ArrowUp", "ArrowDown");
              if (next === null) return;
              event.preventDefault();
              onSelect(topics[next]);
              rows.current.get(topics[next].key)?.focus();
            }}
          >
            <Glyph size={16} aria-hidden="true" />
            <span>{topic.label}</span>
          </button>
        );
      })}
    </nav>
  );
}

export function SectionTabs({
  idBase,
  topic,
  sections,
  selected,
  focusRequest,
  onSelect,
}: {
  idBase: string;
  topic: TopicDef;
  sections: ReadonlyArray<SectionDef>;
  selected: SectionDef;
  /** SES-FR-DXPD: counts the times the focus was asked onto the selected tab. */
  focusRequest: number;
  onSelect: (section: SectionDef) => void;
}) {
  const tabs = useRef(new Map<SectionDef, HTMLButtonElement | null>());
  const current = useRef<HTMLButtonElement | null>(null);
  // The strip mounts again when a search ends, so the count that it saw last
  // cannot live here: the caller sets it back to zero.
  useEffect(() => {
    if (focusRequest > 0) current.current?.focus();
  }, [focusRequest]);
  return (
    <div className="set-tabs" role="tablist" aria-label={topic.label}>
      {sections.map((section, index) => (
        <button
          key={`${section.scope}/${section.section}`}
          ref={(el) => {
            tabs.current.set(section, el);
            if (section === selected && el) current.current = el;
          }}
          id={settingsTabId(idBase, section)}
          type="button"
          role="tab"
          className="set-tabs__tab"
          aria-label={`${section.label} ${GROUP_NAMES[section.scope]}`}
          aria-selected={section === selected}
          aria-controls={settingsPanelId(idBase)}
          tabIndex={section === selected ? 0 : -1}
          onClick={() => onSelect(section)}
          onKeyDown={(event) => {
            const next = moved(event, index, sections.length, "ArrowLeft", "ArrowRight");
            if (next === null) return;
            event.preventDefault();
            onSelect(sections[next]);
            tabs.current.get(sections[next])?.focus();
          }}
        >
          <span className="set-tabs__label" data-label={section.label}>
            {section.label}
          </span>
          <ScopeIcon scope={section.scope} />
        </button>
      ))}
    </div>
  );
}
