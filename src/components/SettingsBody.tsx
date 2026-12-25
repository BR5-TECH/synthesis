import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";

import { logInfo } from "../logging";
import {
  SETTINGS_TOPICS,
  sectionDef,
  settingDef,
  topicOf,
  type SectionDef,
  type TopicDef,
} from "../settingsCatalog";
import { queryWords, searchSettings } from "../settingsSearch";
import {
  firstSectionOf,
  isSectionOf,
  parseSectionAddress,
  type GlobalSectionKey,
  type ProjectSectionKey,
  type SettingsScope,
} from "../settingsWindow";
import type { SectionRequest } from "../state/settingsSweep";
import { GlobalSettings, type GlobalSettingsProps } from "./GlobalSettings";
import { Settings, type SettingsProps } from "./Settings";
import {
  SectionTabs,
  TopicNav,
  settingsPanelId,
} from "./settings/SettingsNav";
import { SettingsSearchField } from "./settings/SettingsSearchField";
import { ScopeIcon } from "./settings/SettingsSection";
import {
  SettingsViewContext,
  type SettingFocus,
  type SettingsView,
} from "./settings/settingsView";

/**
 * The body of the Settings window: the search field, the nav of topics, and the
 * section on screen or the results of a search
 * (`../../specifications/ui/SWN-settings-windows.md` SWN-FR-QXTV, SWN-FR-CQRQ,
 * SWN-FR-MRNB, SWN-FR-HZWD, and `SES-settings-search.md`).
 *
 * `GlobalSettings` (`GLS-global-settings.md`) and `Settings`
 * (`SET-project-settings.md`) render the content of the sections they are told
 * to present. **Both stay mounted** whatever is on screen: what they hold is a
 * pending change the window's save sweep reaches from every section of both
 * groups (SWN-FR-08, SES-FR-RCXJ), and a group that unmounted would take its
 * pending change with it.
 */

/** RNU-FR-SETT: the Global sections that stay on this computer. */
const LAPTOP_SECTIONS: ReadonlySet<string> = new Set([
  "appearance",
  "navigation",
  "notifications",
  "recents",
  "remote",
  "environments",
]);

export interface SettingsSelection {
  scope: SettingsScope;
  section: string;
}

/**
 * The section an address names, if the window offers it (SWN-FR-HZWD,
 * SWN-FR-16). An address naming a scope the window does not offer — the Project
 * group while no project is open — or a section it does not have names nothing.
 */
export function resolveSelection(
  address: string | null,
  scopes: ReadonlyArray<SettingsScope>,
): SettingsSelection | null {
  if (!address) return null;
  const parsed = parseSectionAddress(address);
  if (!parsed || !scopes.includes(parsed.scope)) return null;
  return isSectionOf(parsed.scope, parsed.section)
    ? { scope: parsed.scope, section: parsed.section }
    : null;
}

/**
 * SES-FR-YVEZ, GRU-FR-QLRQ, GRU-FR-TTLR: the setting an address names, for
 * example `project/graduation:total-time-limit`, or null where the address names
 * no setting, or the window does not offer it.
 */
export function settingFocusOf(
  request: SectionRequest | null,
  scopes: ReadonlyArray<SettingsScope>,
): SettingFocus | null {
  if (!request) return null;
  const parsed = parseSectionAddress(request.section);
  if (!parsed || parsed.item === null || !scopes.includes(parsed.scope)) return null;
  if (!settingDef(parsed.scope, parsed.section, parsed.item)) return null;
  return {
    scope: parsed.scope,
    section: parsed.section,
    item: parsed.item,
    nonce: request.nonce,
  };
}

/** SWN-FR-MRNB: Appearance, or the first Project section where only that group is offered. */
function firstSelection(scopes: ReadonlyArray<SettingsScope>): SettingsSelection {
  const scope = scopes[0] ?? "global";
  return { scope, section: firstSectionOf(scope) };
}

/** SWN-FR-16: the topics, each with the sections of the groups on offer. */
function topicsFor(scopes: ReadonlyArray<SettingsScope>): TopicDef[] {
  return SETTINGS_TOPICS.map((topic) => ({
    ...topic,
    sections: topic.sections.filter((s) => scopes.includes(s.scope)),
  })).filter((topic) => topic.sections.length > 0);
}

export interface SettingsBodyProps {
  /** The groups on offer, in order; the Project group is absent without a project. */
  scopes: ReadonlyArray<SettingsScope>;
  /**
   * SWN-FR-06 / SWN-FR-11 / SWN-FR-HZWD: present a named section — the one a
   * request routed to, or the one whose save failed. The same address asked for
   * twice presents twice (the nonce), and one that names nothing on offer
   * changes nothing.
   */
  sectionRequest: SectionRequest | null;
  global: Omit<GlobalSettingsProps, "sections">;
  /** RNU-FR-SETT: the environment that the window edits, or absent for this computer. */
  environmentName?: string | null;
  /** SWN-FR-SGYB: the open project, which the legend names. */
  projectName?: string;
  /** SES-FR-AJEA: counts the times the application menu relayed Find. */
  findRequest?: number;
  /** SWN-FR-FCRT: put the keyboard focus inside the window when it mounts. */
  autoFocus?: boolean;
  /** Needed only where `scopes` holds the Project group. */
  project?: Omit<SettingsProps, "sections">;
}

export function SettingsBody({
  scopes,
  sectionRequest,
  global,
  environmentName = null,
  projectName = "",
  project,
  findRequest,
  autoFocus = false,
}: SettingsBodyProps) {
  // SWN-FR-MRNB: a request that names no section opens on Appearance. The first
  // request is read before the first paint, so the window is never seen on one
  // section and moved to another.
  const [selected, setSelected] = useState<SettingsSelection>(
    () => resolveSelection(sectionRequest?.section ?? null, scopes) ?? firstSelection(scopes),
  );
  const [query, setQuery] = useState("");
  // SES-FR-YVEZ: the setting a request named, held until its row has taken the
  // focus once.
  const [focus, setFocus] = useState<SettingFocus | null>(() =>
    settingFocusOf(sectionRequest, scopes),
  );
  /** SWN-FR-QOMI: the section that each topic presented last. */
  const lastOf = useRef(new Map<string, SettingsSelection>());
  const nonce = useRef(0);

  /** SES-FR-DXPD: more than zero while the tab of the section takes the focus. */
  const [tabFocus, setTabFocus] = useState(0);

  const present = useCallback((next: SettingsSelection, item?: SettingFocus | null) => {
    setQuery("");
    setSelected(next);
    setFocus(item ?? null);
    setTabFocus(0);
  }, []);

  const handledNonce = useRef(sectionRequest?.nonce ?? null);
  useEffect(() => {
    if (!sectionRequest || sectionRequest.nonce === handledNonce.current) return;
    handledNonce.current = sectionRequest.nonce;
    const wanted = resolveSelection(sectionRequest.section, scopes);
    if (wanted) present(wanted, settingFocusOf(sectionRequest, scopes));
  }, [sectionRequest, scopes, present]);

  const topics = useMemo(() => topicsFor(scopes), [scopes]);
  const topicKey = topicOf(selected.scope, selected.section)?.key;
  const topic = topics.find((t) => t.key === topicKey) ?? topics[0];
  const section = sectionDef(selected.scope, selected.section) ?? topic.sections[0];
  lastOf.current.set(topic.key, selected);

  const words = useMemo(() => queryWords(query), [query]);
  const results = useMemo(
    () => (words.length > 0 ? searchSettings(query, scopes) : null),
    [words, query, scopes],
  );
  const count = (results ?? []).reduce((sum, g) => sum + Math.max(1, g.items.length), 0);

  const open = useCallback(
    (scope: SettingsScope, key: string, item?: string) => {
      nonce.current += 1;
      // The query is what the author typed, so the record leaves it out.
      logInfo(["frontend"], "a settings search result was opened", {
        section: `${scope}/${key}`,
        item: item ?? null,
      });
      present(
        { scope, section: key },
        item ? { scope, section: key, item, nonce: -nonce.current } : null,
      );
      if (!item) setTabFocus(nonce.current);
    },
    [present],
  );

  const view = useMemo<SettingsView>(
    () => ({
      results,
      words,
      focus,
      onFocusHandled: () => setFocus(null),
      open,
      environmentNote: (scope, key) =>
        environmentName === null
          ? null
          : scope === "global" && LAPTOP_SECTIONS.has(key)
            ? "These settings are of this computer."
            : `These settings are of ${environmentName}.`,
    }),
    [results, words, focus, open, environmentName],
  );

  const onScreen = (scope: SettingsScope): string[] =>
    results
      ? results.filter((g) => g.section.scope === scope).map((g) => g.section.section)
      : selected.scope === scope
        ? [selected.section]
        : [];
  // SES-FR-OXRD: the group with the best match stands first. Both keep their
  // key, so the order changes without a new mount.
  const order: SettingsScope[] =
    results?.[0]?.section.scope === "project" ? ["project", "global"] : ["global", "project"];

  // SES-FR-RMKC: another section and another query start at the top. Before the
  // paint, and before a row of the section scrolls itself into view.
  const region = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (region.current) region.current.scrollTop = 0;
  }, [selected, query]);

  const idBase = useId();
  return (
    <div
      className="set-window"
      onKeyDownCapture={(event) => {
        // SES-FR-KHMW: the Enter that opened a setting can still be down when
        // the focus arrives on its button.
        if (event.key === "Enter" && event.repeat && event.target instanceof HTMLButtonElement) {
          event.preventDefault();
        }
      }}
    >
      <div className="set-bar">
        <SettingsSearchField
          value={query}
          findRequest={findRequest}
          onChange={setQuery}
          onSubmit={() => {
            const first = results?.[0];
            if (first) open(first.section.scope, first.section.section, first.items[0]);
          }}
        />
        {/* SWN-FR-SGYB: what the two scope marks of the tabs mean. */}
        <div className="set-legend" data-testid="settings-legend">
          {scopes.map((scope) => (
            <span key={scope}>
              <ScopeIcon scope={scope} />
              {scope === "global" ? "Global" : `Project ${projectName}`.trim()}
            </span>
          ))}
        </div>
      </div>
      <TopicNav
        topics={topics}
        current={topic}
        searching={results !== null}
        autoFocus={autoFocus}
        onSelect={(next) => {
          const first: SectionDef = next.sections[0];
          present(
            lastOf.current.get(next.key) ?? { scope: first.scope, section: first.section },
          );
        }}
      />
      <div className="set-content">
        {results === null && (
          <SectionTabs
            idBase={idBase}
            topic={topic}
            sections={topic.sections}
            selected={section}
            focusRequest={tabFocus}
            onSelect={(next) => present({ scope: next.scope, section: next.section })}
          />
        )}
        <SettingsViewContext.Provider value={view}>
          {/* SWN-FR-XXUG: one region, named by the group and the section on
              screen, so a section that both groups have is told apart. */}
          <div
            ref={region}
            className="set-region"
            id={settingsPanelId(idBase)}
            data-results={results !== null || undefined}
            {...(results === null
              ? {
                  role: "tabpanel",
                  "aria-label": `${selected.scope === "global" ? "Global" : "Project"} ${section.label}`,
                }
              : { role: "region", "aria-label": "Search results" })}
          >
            {/* SES-FR-MXBG: always mounted, so a screen reader hears each change. */}
            <p className="set-results__count" role="status">
              {results !== null &&
                (count === 0
                  ? `No setting matches “${query.trim()}”.`
                  : `${count} ${count === 1 ? "result" : "results"} for “${query.trim()}”`)}
            </p>
            {order.map((scope) =>
              scope === "global" ? (
                scopes.includes("global") && (
                  <GlobalSettings
                    key="global"
                    {...global}
                    sections={onScreen("global") as GlobalSectionKey[]}
                  />
                )
              ) : (
                scopes.includes("project") &&
                project && (
                  <Settings
                    key="project"
                    {...project}
                    sections={onScreen("project") as ProjectSectionKey[]}
                  />
                )
              ),
            )}
          </div>
        </SettingsViewContext.Provider>
      </div>
    </div>
  );
}
