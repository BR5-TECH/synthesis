import { useEffect, useState } from "react";
import * as api from "../api";
import { Icon } from "./icons";
import { TokenIdentityLine, tokenErrorMessage } from "./GithubTokens";
import { ProjectAiIntegrations } from "./AiIntegrations";
import { ProjectAgents, type AgentEditorRequest } from "./Agents";
import { DefaultAgentProjectModel } from "./DefaultAgentSettings";
import { MemorySettings, type MemoryEntryRequest } from "./MemorySettings";
import {
  SettingsCard,
  SettingsError,
  SettingsRow,
  SettingsSegments,
} from "./settings/SettingsRow";
import { SettingsSection } from "./settings/SettingsSection";
import { ProjectAgentGroupSettings } from "./ProjectAgentGroupSettings";
import { ProjectDelegationSettings } from "./ProjectDelegationSettings";
import { DraftTemplateSection } from "./DraftTemplateSection";
import { OpenSpecImageRequirement, OpenSpecSection } from "./OpenSpecSection";
import { GithubPollingSection } from "./GithubPollingSection";
import { DeliverySettingsSection } from "./DeliverySettingsSection";
import { FactorySettingsSection } from "./FactorySettingsSection";
import { GithubPublicationSettingsGroup } from "./GithubPublicationSettings";
import { AssistedWorkSettings } from "./AssistedWorkSettings";
import { GraduationSettingsSection } from "./GraduationSettingsSection";
import { GraduationStageClis } from "./GraduationStageClis";
import { GraduationLoopSliders } from "./GraduationLoopSliders";
import { ProjectAgentEnvironment } from "./ProjectAgentEnvironment";
import { ProjectExecution } from "./compute/ProjectExecution";
import { GraduationSettings } from "./GraduationSettings";
import { ProjectIndexingSettings } from "./ProjectIndexingSettings";
import { ExternalAgentsSettings } from "./ExternalAgentsSettings";
import { McpServersSettings } from "./McpServersSettings";
import { LINE_ENDING_CHOICES } from "../hooks/useLineEndings";
import { useGraduationConcurrencySetting } from "../state/graduationConcurrency";
import type { ProjectSectionKey } from "../settingsWindow";
import type { GithubTokenBinding, GithubTokenRecord, LineEndings } from "../types";

export type { ProjectSectionKey };

const plugins: [string, string, boolean][] = [
  ["markdown-toolbar", "Built-in Tiptap markdown toolbar", true],
  ["git-pr", "Git pull-request integration", true],
  ["mcp-bridge", "MCP bridge — expose artifacts to remote agents", false],
  ["scenario-coverage", "Spec-to-scenario coverage canvas (preview)", true],
];

/**
 * SET-FR-10 / SET-FR-11: the line-ending convention is a *shared* project
 * preference, not this tab's own state — the status bar edits the very same
 * value (STB-FR-16). Both are handed the value and the setter from one owner
 * (`useLineEndings`), which is what makes each reflect a change made from the
 * other without a reload.
 */
export interface SettingsProps {
  /**
   * The sections on screen, in order: one, or each group of a search. The
   * Settings window chooses them (`SWN-settings-windows.md` SWN-FR-QXTV). The
   * list is empty while the window shows only the Global group. This component
   * stays mounted then, because the Implementation limit it holds is a pending
   * change that the save sweep reaches (SWN-FR-08).
   */
  sections: ReadonlyArray<ProjectSectionKey>;
  /**
   * SET-FR-20: the open project and its active worktree, as one key. The Draft
   * template section reads again whenever it changes, so it never shows — or
   * overwrites — a template that is not the active worktree's own.
   */
  contentRoot: string;
  lineEndings: LineEndings | null;
  onSelectLineEndings: (value: LineEndings) => void;
  /**
   * SET-FR-12: open the token picker with nothing waiting on it (GHA-FR-20).
   * The callback fires once a selection has been persisted, so this tab can
   * re-read the binding it just changed.
   */
  onOpenGithubTokenPicker?: (
    currentTokenId: string | null,
    onConfirmed: () => void,
  ) => void;
  /**
   * AGT-FR-06 / AGT-FR-07: the chrome roster asking this group to open an editor
   * on its Project Agents section — a Project agent's when its row was
   * activated, a fresh one when **Add an agent** was.
   */
  agentEditorRequest?: AgentEditorRequest | null;
  /** MMU-FR-PSDP: the entry that a memory line asked for. */
  memoryEntryRequest?: MemoryEntryRequest | null;
  /** Called once the request has been honoured, so it is not honoured twice. */
  onAgentEditorRequestHandled?: () => void;
}

export function Settings({
  sections,
  contentRoot,
  lineEndings,
  onSelectLineEndings,
  onOpenGithubTokenPicker,
  agentEditorRequest,
  memoryEntryRequest,
  onAgentEditorRequestHandled,
}: SettingsProps) {
  // SET-FR-HQKK / SET-FR-IHQE: the Graduation limit lives here, with the window,
  // so a choice survives a visit to another section and the close sweep reaches
  // it whichever section is on screen.
  const graduation = useGraduationConcurrencySetting(contentRoot);

  // SET-FR-12: which GitHub token this project's authenticated operations use.
  // Read on mount; the picker is what changes it, and the change persists at
  // once — so this control sits outside the section's dirty state (SET-FR-08).
  const [binding, setBinding] = useState<GithubTokenBinding | null>(null);
  const [tokens, setTokens] = useState<GithubTokenRecord[]>([]);
  const [tokenError, setTokenError] = useState("");

  const loadBinding = () =>
    Promise.all([api.getProjectGithubTokenBinding(), api.listGithubTokens()])
      .then(([b, list]) => {
        setBinding(b ?? null);
        // Defensive: the section must not crash on a backend (or a test double)
        // that answers with nothing where a list was promised.
        setTokens(Array.isArray(list) ? list : []);
        setTokenError("");
      })
      .catch((e) => {
        setBinding(null);
        setTokenError(tokenErrorMessage(e));
      });

  useEffect(() => {
    void loadBinding();
    // Mount-only: the picker's confirm callback is what re-reads afterwards.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const boundToken = tokens.find((t) => t.id === binding?.tokenId) ?? null;

  if (sections.length === 0) return null;

  const body = (section: ProjectSectionKey) => (
    <>
      {/* SET-FR-16 … SET-FR-20: the Draft template section. Keyed on the
          content root so a project or worktree change gives it a fresh mount
          rather than one holding the outgoing project's buffer. */}
      {section === "template" && (
        <DraftTemplateSection contentRoot={contentRoot} />
      )}

      {/* SET-FR-FZKL through SET-FR-ABXE: the OpenSpec section. Keyed on the
          content root so a project or worktree change reads its status again. */}
      {section === "openspec" && <OpenSpecSection key={contentRoot} />}

      {section === "plugins" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          {plugins.map(([id, label, on]) => (
            <div
              key={id}
              className="card"
              style={{
                display: "flex",
                alignItems: "center",
                gap: 12,
                padding: "12px 14px",
              }}
            >
              <div style={{ flex: 1 }}>
                <div
                  style={{
                    fontSize: "var(--fs-ui-md)",
                    fontWeight: 600,
                    color: "var(--fg-1)",
                  }}
                >
                  {id}
                </div>
                <div className="t-ui-sm t-muted">{label}</div>
              </div>
              <button className="btn btn--ghost btn--sm">Configure</button>
              <div className="toggle" data-on={on}></div>
            </div>
          ))}
          <button
            className="btn btn--default btn--sm"
            style={{ alignSelf: "flex-start", marginTop: 8 }}
          >
            <Icon.Plus size={12} /> Install plugin…
          </button>
        </div>
      )}

      {section === "project" && (
        <SettingsCard>
          {/* SET-FR-10: exactly two mutually-exclusive choices, persisted the
              moment one is selected rather than on a section save — so this
              control sits outside the section's dirty state (SET-FR-08) and
              behaves identically to the status bar's (SET-FR-11). Every artifact
              written from then on uses it (PST-FR-23). */}
          {lineEndings && (
            <SettingsRow setting="project/project:line-endings">
              <SettingsSegments
                name="line-endings"
                label="Line endings"
                testId="settings-line-endings"
                value={lineEndings}
                choices={LINE_ENDING_CHOICES.map(([value, label]) => ({ value, label }))}
                onChange={onSelectLineEndings}
              />
            </SettingsRow>
          )}
          {/* SET-FR-12: which GitHub token this project authenticates with. The
              token is described, never rendered beyond its masked hint
              (GHA-FR-03), and changing it goes through the same picker modal the
              Git panel opens (GHA-FR-20). */}
          <SettingsRow
            setting="project/project:github-token"
            testId="settings-github-token"
            below={
              <>
                {binding === null && !tokenError && <span className="t-muted">Loading…</span>}
                {binding?.resolution === "none_stored" && (
                  <span data-testid="github-token-none">
                    No token is stored. Add one in Global settings → GitHub.
                  </span>
                )}
                {binding?.resolution === "selection_required" && (
                  <span data-testid="github-token-unbound">
                    No token chosen for this project yet.
                  </span>
                )}
                {boundToken &&
                  (binding?.resolution === "bound" || binding?.resolution === "implicit") && (
                    <div data-testid="github-token-bound">
                      <div className="set-row__value">{boundToken.label}</div>
                      <TokenIdentityLine token={boundToken} />
                      {binding.resolution === "implicit" && (
                        <div className="t-ui-xs t-muted">
                          Used automatically — it is the only token stored.
                        </div>
                      )}
                    </div>
                  )}
                {tokenError && <SettingsError>✗ {tokenError}</SettingsError>}
              </>
            }
          >
            {/* Nothing to choose between until at least one token exists. */}
            {binding && binding.resolution !== "none_stored" && (
              <button
                type="button"
                className="btn btn--default btn--sm"
                onClick={() =>
                  onOpenGithubTokenPicker?.(binding.tokenId, () => void loadBinding())
                }
              >
                Change…
              </button>
            )}
          </SettingsRow>
        </SettingsCard>
      )}

      {/* SET-FR-13: which AI CLI integration this project uses and how it
          resolved. The control's content and behaviour are owned by
          `AII-ai-integrations.md` (AII-FR-17..20); the integrations
          themselves are configured and verified in Global settings
          (GLS-FR-16), never here. It applies at once, so it sits outside the
          section's dirty state (SET-FR-08). */}
      {section === "project" && <ProjectAiIntegrations />}

      {/* SET-FR-15: every action applies at once through its own operation, so
          this section holds no dirty state and never contributes to the tab's
          save-before-close sweep (SET-FR-08, SWN-FR-08). */}
      {section === "agents" && (
        <>
          {/* SET-FR-WOSJ, SET-FR-AGRZ, SET-FR-VUHW: the agent group switch and
              the join timeout. They persist at once like everything else here. */}
          <DefaultAgentProjectModel />
          <ProjectAgentGroupSettings />
          {/* SET-FR-GHNK: the delegation time limit, saved at once too. */}
          <ProjectDelegationSettings />
          <ProjectAgents
            editorRequest={agentEditorRequest}
            onEditorRequestHandled={onAgentEditorRequestHandled}
          />
        </>
      )}

      {/* SET-FR-21 through SET-FR-27, SET-FR-KDRP, SET-FR-FPCX, SET-FR-HYTR: the Docker section. Every field in it
          persists at once, so it holds no dirty state and takes no part in
          the tab's save-before-close sweep (SET-FR-08, SWN-FR-08). */}
      {/* SET-FR-GFHV: the OpenSpec line stands above the Docker section's own
          controls. */}
      {/* SET-FR-SVBS: the agent environment opens the section and decides
          whether the vendor images or the dev container panel follow. */}
      {section === "docker" && (
        <>
          <OpenSpecImageRequirement />
          <ProjectAgentEnvironment contentRoot={contentRoot} />
        </>
      )}

      {/* SET-FR-06: the MCP servers section of MSS-mcp-servers-settings.md.
          Each action writes at once, so it takes no part in the
          save-before-close sweep (MSS-FR-GMHC). */}
      {/* SET-FR-IAFA */}
      {section === "memory" && (
        <MemorySettings key={contentRoot} scope="project" request={memoryEntryRequest} />
      )}
      {section === "mcp" && <McpServersSettings />}
      {/* SET-FR-AECJ: the External agents section writes at once too. */}
      {section === "external-agents" && <ExternalAgentsSettings key={contentRoot} />}
      {section === "execution" && <ProjectExecution key={contentRoot} />}

      {/* SET-FR-QCUJ through SET-FR-VGQB: the Indexing section persists at
          once, so it takes no part in the save-before-close sweep. */}
      {section === "indexing" && <ProjectIndexingSettings />}

      {/* SET-FR-QKKQ through SET-FR-IHQE: the concurrency limit. SET-FR-PSLD
          through SET-FR-OVTW: the pass and time limit sliders. SET-FR-DHFS /
          SET-FR-YMRV: the execution time limit row. The sliders and the row
          persist at once, so they take no part in the save-before-close sweep
          (SET-FR-08, SWN-FR-08). */}

      {section === "graduation" && (
        <>
          <SettingsCard>
            <GraduationSettings setting={graduation} />
            <GraduationLoopSliders />
            {/* SET-FR-EHKP through SET-FR-HJJV: the Work CLI and Review CLI
                rows. They persist at once, outside the sweep (SET-FR-NCSF). */}
            <GraduationStageClis />
            <GraduationSettingsSection />
          </SettingsCard>
          {/* SET-FR-QDJW through SET-FR-BZEV: assisted work. It persists at
              once, outside the sweep. */}
          <AssistedWorkSettings />
        </>
      )}

      {/* SET-FR-TTTB through SET-FR-GXJU, SET-FR-BLQN through SET-FR-LJYT: the
          GitHub Project settings section. */}
      {section === "github-polling" && (
        <>
          <GithubPollingSection />
          <GithubPublicationSettingsGroup />
        </>
      )}

      {/* SET-FR-WDYJ through SET-FR-RUPL: the Delivery section persists at
          once, so it takes no part in the save-before-close sweep. */}
      {section === "delivery" && <DeliverySettingsSection />}

      {/* SET-FR-XYRT through SET-FR-IGPE: the Factory section persists at
          once, so it takes no part in the save-before-close sweep. */}
      {section === "factory" && <FactorySettingsSection key={contentRoot} contentRoot={contentRoot} />}

      {/* The placeholder for the sections that are still stubs. */}
      {(section === "bindings" || section === "adapters") && (
        <div className="card set-empty">
          <div>Section forms are stubbed in this UI kit.</div>
          <div className="t-ui-xs">
            See specifications/ui/SET-project-settings.md SET-FR-04 through SET-FR-08 for the full
            surface.
          </div>
        </div>
      )}
    </>
  );

  return (
    <div className="set-stack" data-testid="project-settings">
      {sections.map((section) => (
        // The Draft template's editing surface takes the height of the window.
        <SettingsSection
          key={section}
          scope="project"
          section={section}
          fill={section === "template"}
        >
          {body(section)}
        </SettingsSection>
      ))}
    </div>
  );
}
