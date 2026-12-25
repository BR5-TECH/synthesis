/**
 * What the Settings window tells its sections and their rows: whether the
 * window shows one section or the results of a search, and which setting takes
 * the focus (`../../../specifications/ui/SES-settings-search.md`).
 *
 * Both contexts have a default, so a section rendered alone shows all its rows.
 */
import { createContext, useContext } from "react";

import type { SearchGroup } from "../../settingsSearch";
import type { SettingsScope } from "../../settingsWindow";

/** SES-FR-YVEZ: the setting that a route or a result asked for. */
export interface SettingFocus {
  scope: SettingsScope;
  section: string;
  item: string;
  nonce: number;
}

export interface SettingsView {
  /** The groups of the search on screen, or null while there is no search. */
  results: ReadonlyArray<SearchGroup> | null;
  /** SES-FR-TXUQ: the words of the query. */
  words: ReadonlyArray<string>;
  focus: SettingFocus | null;
  onFocusHandled: () => void;
  /** Leave the search and present a section, and optionally one setting of it. */
  open: (scope: SettingsScope, section: string, item?: string) => void;
  /** RNU-FR-SETT: whose settings a section edits, or null for this computer. */
  environmentNote: (scope: SettingsScope, section: string) => string | null;
}

export const SettingsViewContext = createContext<SettingsView>({
  results: null,
  words: [],
  focus: null,
  onFocusHandled: () => {},
  open: () => {},
  environmentNote: () => null,
});

export const useSettingsView = () => useContext(SettingsViewContext);

/** What one section on screen tells its rows. */
export interface SectionFrame {
  /** The items to show, or null to show every row. */
  shown: ReadonlySet<string> | null;
  /** SES-FR-MYIA: a row says that its section holds it. Returns the undo. */
  register: (item: string) => () => void;
  isPresent: (item: string) => boolean;
}

export const SectionFrameContext = createContext<SectionFrame>({
  shown: null,
  register: () => () => {},
  isPresent: () => true,
});

export const useSectionFrame = () => useContext(SectionFrameContext);
