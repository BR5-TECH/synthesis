import { TerminalThemeSetting } from "./TerminalThemeSetting";
import { VoiceAiSettings } from "./VoiceAiSettings";
import { useEffect, useRef, useState } from "react";
import * as api from "../api";
import {
  loadAppPreferences,
  patchAppPreferences,
} from "../state/appPreferences";

import { useDefaultAgentDraft } from "../hooks/useDefaultAgentDraft";
import { registerSettingsSection } from "../state/settingsSweep";
import { logWarn } from "../logging";
import { errorLogCode } from "../errorLogCode";
import type { GlobalSectionKey } from "../settingsWindow";
import { Icon } from "./icons";
import {
  NotificationSettings,
  type RehearsalTarget,
} from "./NotificationSettings";
import { NavigationSettings } from "./NavigationSettings";
import { DocumentSettings } from "./DocumentSettings";
import { DevcontainerCliSettings } from "./DevcontainerCliSettings";
import { DockerSettings } from "./DockerSettings";
import { IsolationSettings } from "./IsolationSettings";
import { IndexingSettings } from "./IndexingSettings";
import { EnvironmentsSettings } from "./environments/EnvironmentsSettings";
import { ComputeSettings, type ProviderEditRequest } from "./compute/ComputeSettings";
import { RemoteConnectivitySettings } from "./RemoteConnectivitySettings";
import { FontRoleControls } from "./FontRoleControls";
import { GithubApps } from "./GithubApps";
import { GithubTokens } from "./GithubTokens";
import { TextEntryDialog } from "./TextEntryDialog";
import { UninstallPluginConfirm } from "./UninstallPluginConfirm";
import {
  AgenticAiIntegrations,
  AiApiIntegrations,
} from "./AiIntegrations";
import { PersonalAgents, type AgentEditorRequest } from "./Agents";
import { DefaultAgentSettings } from "./DefaultAgentSettings";
import { MemorySettings, type MemoryEntryRequest } from "./MemorySettings";
import {
  SettingsCard,
  SettingsError,
  SettingsRow,
  SettingsSegments,
} from "./settings/SettingsRow";
import { SettingsSection } from "./settings/SettingsSection";
import { formatRelative } from "./ProjectPicker";
import type {
  FontFamily,
  FontSettings,
  InstalledAdapter,
  InstalledPlugin,
  RecentProject,
  ThemePreference,
} from "../types";

// Implements specifications/ui/GLS-global-settings.md: the sections of the Global
// group of the Settings window. The window, its topics, and the choice of the
// sections on screen belong to `SWN-settings-windows.md`; this module renders the
// content of the sections it is told to present. Backend is
// specifications/core/GSS-global-settings-storage.md; every operation name
// below matches that spec's contract surface byte-for-byte.

export type { GlobalSectionKey };

// Shared with the shell top-chrome theme selector (SNV-FR-15) so the two
// entry points to the theme preference present the same three choices and
// cannot drift.
export const THEME_CHOICES: [ThemePreference, string][] = [
  ["light", "Light"],
  ["dark", "Dark"],
  ["system", "System"],
];

/// Resolve a theme preference to the concrete appearance applied to the root.
/// "system" follows the OS scheme (OVW-FR-10 owns live tracking; here we only
/// resolve the current value for immediate application per GLS-FR-05).
export function resolveTheme(pref: ThemePreference): "light" | "dark" {
  if (pref === "system") {
    if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
      return window.matchMedia("(prefers-color-scheme: dark)").matches
        ? "dark"
        : "light";
    }
    // No detectable OS preference (e.g. matchMedia unavailable): fall back to
    // light, the conventional default for an undetermined scheme.
    return "light";
  }
  return pref;
}

function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "operation failed";
}

export interface GlobalSettingsProps {
  /**
   * The sections on screen, in order: one, or each group of a search. The
   * Settings window chooses them (`SWN-settings-windows.md` SWN-FR-QXTV). The
   * list is empty while the window shows only the Project group. This component
   * stays mounted then, because what it holds — the Appearance selection among
   * it — is a pending change that the save sweep reaches (SWN-FR-08).
   */
  sections: ReadonlyArray<GlobalSectionKey>;
  /// Report the selected theme *preference* so the app applies it to the root
  /// (GLS-FR-05). The app owns app-wide application and OS-scheme tracking
  /// (OVW-FR-09 / OVW-FR-10), so this surface reports the preference rather than
  /// a resolved value — keeping "system" intact upstream.
  onThemeChange?: (pref: ThemePreference) => void;
  /// The shared user-global theme preference owned by the app (SNV-FR-15). When
  /// the preference is changed elsewhere — the shell top-chrome selector — this
  /// section must reflect it so the two controls never disagree. Undefined when
  /// the section is rendered standalone (it then relies solely on its own load).
  controlledTheme?: ThemePreference;
  /// GLS-FR-17 / OVW-FR-14: the three typographic roles the app root is set
  /// from. Reported up on change (`onFontsChange`) so the root applies the
  /// selection app-wide immediately (GLS-FR-20), and read back down so this
  /// section and the application can never disagree about what is applied —
  /// the same two-way arrangement the theme uses.
  controlledFonts?: FontSettings;
  onFontsChange?: (fonts: FontSettings | undefined) => void;
  /// AGT-FR-06: the chrome roster asking this group to open an editor on its
  /// Personal Agents section — a Personal agent's, when its row was activated.
  /// `null` is every other way this tab is reached.
  agentEditorRequest?: AgentEditorRequest | null;
  /** MMU-FR-PSDP: the entry that a memory line asked for. */
  memoryEntryRequest?: MemoryEntryRequest | null;
  /// GLS-FR-27: the project the Notifications section's rehearsal addresses, so
  /// the notification it sends lands on a tab that actually resolves
  /// (`NTF-notifications.md` NTF-FR-25). Undefined when the tab is rendered
  /// standalone, which disables the rehearsal rather than sending one nothing
  /// could route.
  rehearsalTarget?: RehearsalTarget | null;
  /// Called once the request has been honoured, so revisiting the section does
  /// not reopen the editor.
  onAgentEditorRequestHandled?: () => void;
  /** RXU-FR-XJOD: the provider whose form a request asks for. */
  providerEditRequest?: ProviderEditRequest | null;
  onProviderEditRequestHandled?: () => void;
}

export function GlobalSettings({
  sections,
  onThemeChange,
  controlledTheme,
  controlledFonts,
  onFontsChange,
  agentEditorRequest,
  memoryEntryRequest,
  onAgentEditorRequestHandled,
  providerEditRequest,
  onProviderEditRequestHandled,
  rehearsalTarget,
}: GlobalSettingsProps) {
  // Appearance (GLS-FR-04 / GLS-FR-05). `saved` is the last successfully
  // persisted value; the section is dirty when the selection diverges from it
  // (i.e. a selection was applied to the root but not yet persisted).
  const [theme, setTheme] = useState<ThemePreference | null>(null);
  const [savedTheme, setSavedTheme] = useState<ThemePreference | null>(null);
  const [appearanceError, setAppearanceError] = useState("");

  // Typography (GLS-FR-17..GLS-FR-23). `fonts` mirrors what the app root has
  // applied: the section's own selections go up through `onFontsChange` first
  // and come back down as `controlledFonts`, so there is one applied value
  // rather than two that have to be kept in step. Local state is the fallback
  // for a standalone mount, where nothing above is holding the value.
  const [localFonts, setLocalFonts] = useState<FontSettings | undefined>(
    undefined,
  );
  const fonts = controlledFonts ?? localFonts;
  // GLS-FR-18: the families the family controls offer. `null` while the query
  // is in flight; an empty list is a real answer (FNT-FR-07) and the controls
  // still offer the built-in faces.
  const [families, setFamilies] = useState<FontFamily[] | null>(null);

  // Recent projects (GLS-FR-06 / GLS-FR-07).
  const [recents, setRecents] = useState<RecentProject[] | null>(null);
  const [recentsError, setRecentsError] = useState("");

  // Installed plugins (GLS-FR-08).
  const [plugins, setPlugins] = useState<InstalledPlugin[] | null>(null);
  const [pluginsError, setPluginsError] = useState("");

  // Installed adapters (GLS-FR-09).
  const [adapters, setAdapters] = useState<InstalledAdapter[] | null>(null);
  const [adaptersError, setAdaptersError] = useState("");

  // GLS-FR-FAEZ: which Install dialog is open.
  const [installing, setInstalling] = useState<"plugin" | "adapter" | null>(null);
  // GLS-FR-LTWF: the plugin whose Uninstall is being confirmed, and the one
  // whose request runs.
  const [confirmUninstall, setConfirmUninstall] = useState<InstalledPlugin | null>(null);
  const [uninstallingId, setUninstallingId] = useState<string | null>(null);

  // GLS-FR-10 / GLS-FR-13: the window's pending changes. Appearance can strand
  // one — a selection applied to the root whose persistence failed — and the
  // default agent holds the edits of its form (AGT-FR-ONKO). Every other
  // section persists its mutations immediately and contributes nothing to the
  // save-before-close sweep (SWN-FR-08).
  const appearanceDirty = theme !== null && theme !== savedTheme;
  const defaultAgentDraft = useDefaultAgentDraft();

  /**
   * SWN-FR-08 / SWN-FR-09: publish Appearance's pending change to the window's
   * save-before-close sweep.
   *
   * Read through refs rather than captured, because the registration is made
   * once and the sweep can arrive at any moment: a captured `theme` would offer
   * the sweep whatever the section held when it last registered. The section
   * need not be on screen for this to be spent — that is the whole point of
   * SWN-FR-08 — so what it publishes has to be current rather than rendered.
   */
  const themeRef = useRef(theme);
  themeRef.current = theme;
  const appearanceDirtyRef = useRef(appearanceDirty);
  appearanceDirtyRef.current = appearanceDirty;
  useEffect(
    () =>
      registerSettingsSection({
        section: "global/appearance",
        pending: () => appearanceDirtyRef.current,
        save: async () => {
          const pref = themeRef.current;
          if (pref === null) return true;
          try {
            await patchAppPreferences({ theme: pref });
            setSavedTheme(pref);
            setAppearanceError("");
            return true;
          } catch (e) {
            // SWN-FR-11: the section keeps the author's selection exactly as it
            // was and presents its own error and its own retry — the retry
            // being the selector itself, which persists on every selection.
            setAppearanceError(errorMessage(e));
            logWarn(["frontend"], "Global settings appearance save failed", {
              // The theme is a fixed vocabulary of three words, never author
              // content, so it is what explains the record.
              theme: pref,
            });
            return false;
          }
        },
      }),
    [],
  );

  // GLS-FR-04: initialise the theme selector from "load app preferences" on
  // mount, and apply the persisted value to the root so the selector and the
  // app agree from the first paint.
  //
  // GLS-FR-17: the same read initialises all nine typography controls, in the
  // one round-trip the record is designed to be readable in (GSS-FR-04) rather
  // than a second call for the fonts.
  useEffect(() => {
    loadAppPreferences()
      .then((prefs) => {
        const pref = prefs?.theme ?? "system";
        setTheme(pref);
        setSavedTheme(pref);
        onThemeChange?.(pref);
        setLocalFonts(prefs?.fonts);
        onFontsChange?.(prefs?.fonts);
      })
      .catch((e) => {
        setTheme("system");
        setSavedTheme("system");
        setAppearanceError(errorMessage(e));
      });
    // onThemeChange/onFontsChange intentionally excluded: mount-only
    // initialisation.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // GLS-FR-18 / FNT-FR-01: the installed families, read once for the lifetime
  // of the surface — the enumeration reflects the machine at the moment of the
  // call (FNT-FR-06) and re-querying it per interaction would buy nothing.
  // FNT-FR-07 promises the command never fails; the catch is here because a
  // bridge that is not there at all (a non-Tauri mount) still rejects, and an
  // empty list is what the controls handle anyway.
  useEffect(() => {
    api.listSystemFonts()
      .then((list) => setFamilies(list ?? []))
      .catch(() => setFamilies([]));
  }, []);

  // SNV-FR-15: reflect a preference changed from the shell top-chrome selector.
  // Such a change is already persisted by the app, so adopt it as both the
  // displayed and the saved baseline (keeping this section clean). The guard
  // `controlledTheme === theme` skips this section's *own* selections — those
  // set `theme` locally first, so a failed self-save still strands correctly
  // (theme diverges from savedTheme) per GLS-FR-13.
  useEffect(() => {
    if (controlledTheme == null || controlledTheme === theme) return;
    setTheme(controlledTheme);
    setSavedTheme(controlledTheme);
    // theme/savedTheme are intentionally not deps: this reacts to external
    // (controlledTheme) changes only.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [controlledTheme]);

  const loadRecents = () => {
    api.listRecentProjects()
      .then((list) => {
        setRecents(list);
        setRecentsError("");
      })
      .catch((e) => {
        setRecents([]);
        setRecentsError(errorMessage(e));
      });
  };
  const loadPlugins = () => {
    api.listInstalledPlugins()
      .then((list) => {
        setPlugins(list);
        setPluginsError("");
      })
      .catch((e) => {
        setPlugins([]);
        setPluginsError(errorMessage(e));
      });
  };
  const loadAdapters = () => {
    api.listAgentAdapters()
      .then((list) => {
        setAdapters(list);
        setAdaptersError("");
      })
      .catch((e) => {
        setAdapters([]);
        setAdaptersError(errorMessage(e));
      });
  };

  useEffect(() => {
    loadRecents();
    loadPlugins();
    loadAdapters();
  }, []);

  // GLS-FR-05: selecting a theme applies it to the root immediately and
  // persists it. If persistence fails the section stays dirty (the value is
  // applied but unsaved) and an inline error is shown.
  //
  // GLS-FR-14 / GSS-FR-20: this section edits the theme and nothing else, but
  // `save_app_preferences` writes the record whole — and that record also
  // carries the main window's full-screen state, which the shell owns
  // (SNV-FR-38) and this tab offers no control for. Patching carries it through
  // unchanged; a bare `{ theme }` write would silently clear it.
  const onSelectTheme = async (pref: ThemePreference) => {
    setTheme(pref);
    onThemeChange?.(pref);
    setAppearanceError("");
    try {
      await patchAppPreferences({ theme: pref });
      setSavedTheme(pref);
    } catch (e) {
      setAppearanceError(errorMessage(e));
    }
  };

  // GLS-FR-20: a change to any of the nine controls applies to the whole
  // application immediately and persists at once. The section therefore holds
  // no dirty state and never contributes to GLS-FR-13's confirmation — exactly
  // as the theme selector does not.
  //
  // GLS-FR-14 / GSS-FR-20: patched rather than replaced, because
  // `save_app_preferences` writes the record whole and this record also carries
  // the theme, the window's full-screen state, the search query mode, both diff
  // modes, and the Changes panel's action, none of which this section edits.
  //
  // A failed write rolls the applied value back rather than leaving the app
  // typeset in a choice that will not survive relaunch.
  const onChangeFonts = async (next: FontSettings) => {
    const previous = fonts;
    setLocalFonts(next);
    onFontsChange?.(next);
    setAppearanceError("");
    try {
      await patchAppPreferences({ fonts: next });
    } catch (e) {
      setLocalFonts(previous);
      onFontsChange?.(previous);
      setAppearanceError(errorMessage(e));
    }
  };

  const onRemoveRecent = async (path: string) => {
    try {
      await api.removeRecentProject(path);
      loadRecents();
    } catch (e) {
      setRecentsError(errorMessage(e));
    }
  };
  const onClearRecents = async () => {
    try {
      await api.clearRecentProjects();
      loadRecents();
    } catch (e) {
      setRecentsError(errorMessage(e));
    }
  };
  const onTogglePin = async (r: RecentProject) => {
    try {
      await (r.pinned ? api.unpinRecentProject(r.path) : api.pinRecentProject(r.path));
      loadRecents();
    } catch (e) {
      setRecentsError(errorMessage(e));
    }
  };

  // GLS-FR-FAEZ: the dialog sends the trimmed source. A refusal goes back to
  // the dialog, which stays open with what the author typed. The source is a
  // path or a URL the author typed, so the log carries only the kind of error.
  const onInstall = async (target: "plugin" | "adapter", source: string) => {
    try {
      if (target === "plugin") {
        await api.installPlugin(source);
        loadPlugins();
      } else {
        await api.installAdapter(source);
        loadAdapters();
      }
      setInstalling(null);
    } catch (e) {
      logWarn(["frontend"], `${target} install refused`, { kind: errorLogCode(e) });
      throw errorMessage(e);
    }
  };
  // GLS-FR-LTWF: one request per row at a time.
  const onUninstallPlugin = async (plugin: InstalledPlugin) => {
    if (uninstallingId !== null) return;
    setUninstallingId(plugin.id);
    setPluginsError("");
    try {
      await api.uninstallPlugin(plugin.id);
      loadPlugins();
    } catch (e) {
      logWarn(["frontend"], "plugin uninstall refused", { plugin: plugin.id, kind: errorLogCode(e) });
      setPluginsError(errorMessage(e));
    } finally {
      setUninstallingId(null);
      setConfirmUninstall(null);
    }
  };

  if (sections.length === 0) return null;

  const body = (section: GlobalSectionKey) => (
    <>
      {section === "appearance" && (
        <>
          <SettingsCard title="Theme">
            <SettingsRow
              setting="global/appearance:theme"
              note={appearanceDirty ? "Unsaved theme change." : undefined}
              below={appearanceError && <SettingsError>✗ {appearanceError}</SettingsError>}
            >
              <SettingsSegments
                name="app-theme"
                label="Theme"
                value={theme}
                choices={THEME_CHOICES.map(([value, label]) => ({ value, label }))}
                onChange={(value) => void onSelectTheme(value)}
              />
            </SettingsRow>
            {/* GLS-FR-SOJD: the Terminal theme, below the theme selector. */}
            <TerminalThemeSetting />
          </SettingsCard>
          {/* GLS-FR-17: the three typographic roles. */}
          <FontRoleControls
            fonts={fonts}
            families={families}
            onChange={(next) => void onChangeFonts(next)}
          />
        </>
      )}

      {section === "navigation" && <NavigationSettings />}

      {section === "documents" && <DocumentSettings />}

      {section === "notifications" && (
        <NotificationSettings rehearsalTarget={rehearsalTarget ?? null} />
      )}

      {section === "recents" && (
        <div>
          {recents === null && <div className="t-muted">Loading…</div>}
          {recents !== null && recents.length === 0 && (
            <div
              className="card"
              style={{ padding: "32px 20px", textAlign: "center", color: "var(--fg-3)" }}
            >
              No recent projects yet.
            </div>
          )}
          {recents !== null && recents.length > 0 && (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              {recents.map((r) => (
                <div
                  key={`${r.name}:${r.path}`}
                  className="card"
                  data-testid="recent-row"
                  style={{ display: "flex", alignItems: "center", gap: 12, padding: "10px 14px" }}
                >
                  <Icon.Folder size={14} className="icon" />
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontSize: "var(--fs-ui-md)", fontWeight: 600, color: "var(--fg-1)" }}>
                      {r.name}
                      {r.pinned && (
                        <span className="badge" style={{ marginLeft: 6 }}>
                          pinned
                        </span>
                      )}
                      {r.missing && (
                        <span className="badge badge--warn" style={{ marginLeft: 6 }}>
                          missing
                        </span>
                      )}
                    </div>
                    <div className="t-ui-sm t-muted">{r.path}</div>
                  </div>
                  <span className="t-meta">{formatRelative(r.lastOpenedAt)}</span>
                  <button
                    className="btn btn--ghost btn--sm"
                    onClick={() => onTogglePin(r)}
                  >
                    {r.pinned ? "Unpin" : "Pin"}
                  </button>
                  <button
                    className="btn btn--ghost btn--icon btn--sm"
                    title="Remove from list"
                    aria-label={`Remove ${r.name}`}
                    onClick={() => onRemoveRecent(r.path)}
                  >
                    <Icon.X size={12} />
                  </button>
                </div>
              ))}
              <button
                className="btn btn--default btn--sm"
                style={{ alignSelf: "flex-start", marginTop: 8 }}
                onClick={onClearRecents}
              >
                Clear all
              </button>
            </div>
          )}
          {recentsError && (
            <span className="picker-error" style={{ display: "block", marginTop: 8 }}>
              ✗ {recentsError}
            </span>
          )}
        </div>
      )}

      {section === "plugins" && (
        <div>
          {plugins === null && <div className="t-muted">Loading…</div>}
          {plugins !== null && plugins.length === 0 && (
            <div
              className="card"
              style={{ padding: "32px 20px", textAlign: "center", color: "var(--fg-3)" }}
            >
              No plugins installed.
            </div>
          )}
          {plugins !== null && plugins.length > 0 && (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              {plugins.map((p) => (
                <div
                  key={p.id}
                  className="card"
                  data-testid="plugin-row"
                  style={{ display: "flex", alignItems: "center", gap: 12, padding: "10px 14px" }}
                >
                  <div style={{ flex: 1 }}>
                    <div style={{ fontSize: "var(--fs-ui-md)", fontWeight: 600, color: "var(--fg-1)" }}>
                      {p.name}
                    </div>
                    <div className="t-ui-sm t-muted">{p.source}</div>
                  </div>
                  <button
                    className="btn btn--ghost btn--sm"
                    aria-label={`Uninstall ${p.name}`}
                    disabled={uninstallingId === p.id}
                    onClick={() => setConfirmUninstall(p)}
                  >
                    Uninstall
                  </button>
                </div>
              ))}
            </div>
          )}
          <button
            className="btn btn--default btn--sm"
            style={{ alignSelf: "flex-start", marginTop: 12 }}
            onClick={() => setInstalling("plugin")}
          >
            <Icon.Plus size={12} /> Install plugin…
          </button>
          {pluginsError && (
            <span className="picker-error" style={{ display: "block", marginTop: 8 }}>
              ✗ {pluginsError}
            </span>
          )}
          {confirmUninstall && (
            <UninstallPluginConfirm
              name={confirmUninstall.name}
              busy={uninstallingId !== null}
              onCancel={() => setConfirmUninstall(null)}
              onConfirm={() => void onUninstallPlugin(confirmUninstall)}
            />
          )}
        </div>
      )}

      {section === "adapters" && (
        <div>
          {adapters === null && <div className="t-muted">Loading…</div>}
          {adapters !== null && adapters.length === 0 && (
            <div
              className="card"
              style={{ padding: "32px 20px", textAlign: "center", color: "var(--fg-3)" }}
            >
              No adapters installed.
            </div>
          )}
          {adapters !== null && adapters.length > 0 && (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              {adapters.map((a) => (
                <div
                  key={a.id}
                  className="card"
                  data-testid="adapter-row"
                  style={{ display: "flex", alignItems: "center", gap: 12, padding: "10px 14px" }}
                >
                  <div style={{ flex: 1 }}>
                    <div style={{ fontSize: "var(--fs-ui-md)", fontWeight: 600, color: "var(--fg-1)" }}>
                      {a.name}
                    </div>
                    <div className="t-ui-sm t-muted">{a.source}</div>
                  </div>
                </div>
              ))}
            </div>
          )}
          <button
            className="btn btn--default btn--sm"
            style={{ alignSelf: "flex-start", marginTop: 12 }}
            onClick={() => setInstalling("adapter")}
          >
            <Icon.Plus size={12} /> Install adapter…
          </button>
          {adaptersError && (
            <span className="picker-error" style={{ display: "block", marginTop: 8 }}>
              ✗ {adaptersError}
            </span>
          )}
        </div>
      )}

      {/* GLS-FR-15: every action in this section applies immediately, so it
          reports no dirty state and never contributes to the window's
          save-before-close sweep (GLS-FR-13, SWN-FR-08). */}
      {section === "github" && (
        <>
          <GithubTokens />
          <GithubApps />
        </>
      )}

      {/* GLS-FR-16: every action in either section applies immediately, so
          neither reports a dirty state nor contributes to the window's
          save-before-close sweep (GLS-FR-13). Only the selected one is
          mounted, which is what keeps a level's requests, state, and errors
          wholly its own (AII-FR-02). */}
      {section === "ai-api" && <AiApiIntegrations />}
      {section === "ai-agentic" && <AgenticAiIntegrations />}
      {/* GLS-FR-GMTK, VAI-FR-QARI: each action applies at once. */}
      {section === "voice-ai" && <VoiceAiSettings />}
      {/* GLS-FR-UWFA: every change applies immediately through its own
          operation, so the section never contributes to the window's
          save-before-close sweep (GLS-FR-13, SWN-FR-08). */}
      {section === "indexing" && <IndexingSettings />}

      {/* GLS-FR-24 / AGT-FR-21: every action here applies immediately through
          its own operation, so the section never contributes to the window's
          save-before-close sweep (GLS-FR-13, SWN-FR-08). */}
      {/* GLS-FR-AGPG: the Dev container CLI subsection, below the backend
          controls. */}
      {section === "docker" && (
        <>
          <DockerSettings />
          <DevcontainerCliSettings />
        </>
      )}
      {/* GLS-FR-GHYV: every change applies immediately through its own
          operation, so the section never contributes to the window's
          save-before-close sweep (GLS-FR-13, SWN-FR-08). */}
      {section === "isolation" && <IsolationSettings />}
      {/* GLS-FR-RBLM: every change applies immediately through its own
          operation, so the section never contributes to the window's
          save-before-close sweep (GLS-FR-13, SWN-FR-08). */}
      {section === "remote" && <RemoteConnectivitySettings />}
      {section === "environments" && <EnvironmentsSettings />}
      {section === "compute" && (
        <ComputeSettings
          editRequest={providerEditRequest}
          onEditRequestHandled={onProviderEditRequestHandled}
        />
      )}
      {/* GLS-FR-GNIA: the memory writes at once. The edits of the default
          agent are held above, for the sweep (SWN-FR-08). */}
      {section === "gerald" && <DefaultAgentSettings draft={defaultAgentDraft} />}
      {section === "memory" && <MemorySettings scope="author" request={memoryEntryRequest} />}
      {section === "agents" && (
        <PersonalAgents
          editorRequest={agentEditorRequest}
          onEditorRequestHandled={onAgentEditorRequestHandled}
        />
      )}
    </>
  );

  return (
    <div className="set-stack" data-testid="global-settings">
      {sections.map((section) => (
        <SettingsSection key={section} scope="global" section={section}>
          {body(section)}
        </SettingsSection>
      ))}
      {/* GLS-FR-FAEZ: the application's own dialog, not the browser prompt,
          which the macOS webview does not show. */}
      {installing && (
        <TextEntryDialog
          title={installing === "plugin" ? "Install plugin" : "Install adapter"}
          label="Source (path or git URL)"
          confirmLabel="Install"
          mono
          testId="install-source-dialog"
          onCancel={() => setInstalling(null)}
          onSubmit={(source) => onInstall(installing, source)}
        />
      )}
    </div>
  );
}
