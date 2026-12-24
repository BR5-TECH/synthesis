import { useEffect, useState } from "react";
import * as api from "../api";
import { Icon } from "./icons";
import { TokenIdentityLine, tokenErrorMessage } from "./GithubTokens";
import { ProjectAiIntegrations } from "./AiIntegrations";
import { ProjectAgents, type AgentEditorRequest } from "./Agents";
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
import {
  GraduationLoopSliders,
  type GraduationFocusRequest,
} from "./GraduationLoopSliders";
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

/**
 * A section's nav label and the sentence under its heading. The sentence is
 * written per section rather than derived from the label: "Project" would
 * derive the tautology "Manage project for this project", and lowercasing a
 * label to fit a template destroys an acronym ("Manage mcp servers…").
 */
export const PROJECT_SECTIONS: [ProjectSectionKey, string, string][] = [
  ["project", "Project", "How this project writes, and who it works through."],
  // SET-FR-03 / SET-FR-16: the Draft template section, second in the tab's
  // order. It holds the project's optional Markdown draft template and nothing
  // else — the starting content every draft here is born holding (DRS-FR-39).
  [
    "template",
    "Change template",
    "The text every new change in this project starts with.",
  ],
  // SET-FR-03 / SET-FR-FZKL: the OpenSpec section, after the Draft template.
  // Its checkbox persists at once, outside the section dirty state
  // (SET-FR-QVUP).
  [
    "openspec",
    "OpenSpec",
    "Whether this project uses OpenSpec, and whether agents work with it in OpenSpec mode.",
  ],
  [
    "bindings",
    "Target repo bindings",
    "Where this project's artifacts are published.",
  ],
  // SET-FR-03 / SET-FR-TTTB: the GitHub Project settings section. Its polling
  // controls and its publication group persist at once, outside the section
  // dirty state (SET-FR-VLQJ, SET-FR-MQUE).
  [
    "github-polling",
    "GitHub Project settings",
    "Which GitHub Project the Git panel reads ready tasks from, how often, and how changes are published as issues.",
  ],
  // SET-FR-03 / SET-FR-WDYJ: the Delivery section, after GitHub Project
  // settings. Each change persists at once, outside the section dirty state
  // (SET-FR-XUKD).
  [
    "delivery",
    "Delivery",
    "Where the project's delivery plan lives, and how GitHub issue Types map to plan kinds.",
  ],
  // SET-FR-03 / SET-FR-XYRT: the Factory section, after Delivery. Each change
  // persists at once, outside the section dirty state (SET-FR-IGPE).
  [
    "factory",
    "Factory",
    "How approved work starts, which HLD files the Factory reads, and which agent fills each Factory role.",
  ],
  ["adapters", "Agent adapters", "The agent backends available to this project."],
  // SET-FR-06 / MSS-FR-DZIQ: the MCP servers section. Each action writes at
  // once, so it holds no dirty state (MSS-FR-GMHC).
  ["mcp", "MCP servers", "The MCP servers whose tools the agents of this project can use."],
  // SET-FR-AECJ / EXU-FR-JUZX: the External agents section. Each action writes at
  // once, so it holds no dirty state.
  [
    "external-agents",
    "External agents",
    "Connect an agent outside Synthesis, such as Claude Code, to this project. It can read the project and propose changes. You decide each proposal in Synthesis.",
  ],
  ["plugins", "Plugins", "Manage plugins for this project."],
  // SET-FR-15: the Project Agents section. A Project agent is a file of the
  // project, committed and shared by every contributor (AGT-FR-22).
  ["agents", "Project Agents", "The agents every contributor to this project can talk to."],
  // SET-FR-03 / SET-FR-21: the Docker section. It settles which container image
  // each agentic CLI vendor's work runs in for this project, and nothing about
  // how this machine reaches Docker — that belongs to Global settings
  // (GLS-FR-29). Like the Agents section, everything in it applies at once.
  [
    "docker",
    "Docker",
    "The container image each agent's work runs in here.",
  ],
  // SET-FR-03 / SET-FR-DHFS / SET-FR-QKKQ / SET-FR-PSLD: the Graduation
  // section. Its sliders and its time limit row persist at once, so they hold
  // no dirty state (SET-FR-WTOS, SET-FR-YMRV); its concurrency limit is a
  // pending change the window writes with its other pending changes
  // (SET-FR-HQKK).
  // RXU-FR-TRGT: where the implementation turns run. It persists at once.
  [
    "execution",
    "Execution",
    "Where the implementation runs of this project work: on the computer that holds the project, or on other machines.",
  ],
  [
    "graduation",
    "Implementation",
    "How many implementation runs this project works at the same time, and how many passes and how much time each run can use.",
  ],
  // SET-FR-03 / SET-FR-QCUJ: the Indexing section, last. Its switch is this
  // user's own choice for the project and persists at once (SET-FR-DHIZ).
  [
    "indexing",
    "Indexing",
    "Whether embeddings improve search in this project, and how far its index is.",
  ],
];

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
   * The section on screen. The Settings window chooses it (`SWN-settings-
   * windows.md` SWN-FR-QXTV).
   */
  section: ProjectSectionKey;
  /**
   * Whether the Project group is the one on screen. The group stays mounted
   * while the Global group is on screen, because the Graduation limit it holds
   * is a pending change the window's save sweep reaches whichever group is
   * presented (`SWN-settings-windows.md` SWN-FR-08), and it renders nothing
   * then.
   */
  active?: boolean;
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
  /** Called once the request has been honoured, so it is not honoured twice. */
  onAgentEditorRequestHandled?: () => void;
  /**
   * GRU-FR-QLRQ / GRU-FR-TTLR: a route asked for one Graduation slider to
   * receive the focus. The window derives it from the section address item.
   */
  graduationFocusRequest?: GraduationFocusRequest | null;
  /** Called once the focus request has been honoured. */
  onGraduationFocusHandled?: () => void;
}

export function Settings({
  section,
  active = true,
  contentRoot,
  lineEndings,
  onSelectLineEndings,
  onOpenGithubTokenPicker,
  agentEditorRequest,
  onAgentEditorRequestHandled,
  graduationFocusRequest,
  onGraduationFocusHandled,
}: SettingsProps) {
  const current = PROJECT_SECTIONS.find((s) => s[0] === section)!;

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

  if (!active) return null;

  // The window is bounded, so the content column is a flex column rather than a
  // block that grows — a section that fills the space available (the Draft
  // template's editing surface) can then be sized to it rather than running past
  // a fold. `minHeight: 0` is what lets it shrink inside the grid track.
  return (
    <div
      data-testid="project-settings"
      style={{
        display: "flex",
        flexDirection: "column",
        minHeight: 0,
        padding: "28px 36px",
        maxWidth: 760,
        overflow: "auto",
      }}
    >
      <h2 className="t-h2" style={{ margin: "0 0 4px" }}>
        {current[1]}
      </h2>
      <p className="t-p" style={{ marginBottom: 24 }}>
        {current[2]}
      </p>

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

      {/* SET-FR-10: exactly two mutually-exclusive choices, persisted the
          moment one is selected rather than on a section save — so this
          control sits outside the section's dirty state (SET-FR-08) and
          behaves identically to the status bar's (SET-FR-11). Every artifact
          written from then on uses it (PST-FR-23). */}
      {section === "project" && lineEndings && (
        <div
          className="card"
          style={{ padding: "14px 16px", marginBottom: 16 }}
        >
          <div
            style={{ fontSize: "var(--fs-ui-md)", fontWeight: 600, color: "var(--fg-1)" }}
          >
            Line endings
          </div>
          <div className="t-ui-sm t-muted" style={{ marginBottom: 10 }}>
            Every artifact this project writes uses this convention.
          </div>
          <div
            role="radiogroup"
            aria-label="Line endings"
            data-testid="settings-line-endings"
            style={{ display: "inline-flex", gap: 6 }}
          >
            {LINE_ENDING_CHOICES.map(([value, label]) => (
              <button
                key={value}
                role="radio"
                aria-checked={lineEndings === value}
                aria-label={label}
                className="btn btn--ghost btn--sm"
                data-active={lineEndings === value}
                style={{
                  background:
                    lineEndings === value ? "var(--bg-active)" : undefined,
                  color: lineEndings === value ? "var(--accent)" : undefined,
                }}
                onClick={() => onSelectLineEndings(value)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
      )}

      {/* SET-FR-12: which GitHub token this project authenticates with. The
          token is described, never rendered beyond its masked hint
          (GHA-FR-03), and changing it goes through the same picker modal the
          Git panel opens (GHA-FR-20). */}
      {section === "project" && (
        <div
          className="card"
          style={{ padding: "14px 16px", marginBottom: 16 }}
          data-testid="settings-github-token"
        >
          <div style={{ fontSize: "var(--fs-ui-md)", fontWeight: 600, color: "var(--fg-1)" }}>
            GitHub token
          </div>
          <div className="t-ui-sm t-muted" style={{ marginBottom: 10 }}>
            Used when this project opens pull requests or pushes over HTTPS.
          </div>

          {binding === null && !tokenError && (
            <div className="t-muted t-ui-sm">Loading…</div>
          )}

          {binding?.resolution === "none_stored" && (
            <div className="t-ui-sm" data-testid="github-token-none">
              No token is stored. Add one in Global settings → GitHub.
            </div>
          )}

          {binding?.resolution === "selection_required" && (
            <div className="t-ui-sm" data-testid="github-token-unbound">
              No token chosen for this project yet.
            </div>
          )}

          {boundToken &&
            (binding?.resolution === "bound" ||
              binding?.resolution === "implicit") && (
              <div data-testid="github-token-bound">
                <div style={{ fontSize: "var(--fs-ui-md)", color: "var(--fg-1)" }}>
                  {boundToken.label}
                </div>
                <TokenIdentityLine token={boundToken} />
                {binding.resolution === "implicit" && (
                  <div className="t-ui-xs t-muted" style={{ marginTop: 4 }}>
                    Used automatically — it is the only token stored.
                  </div>
                )}
              </div>
            )}

          {/* Nothing to choose between until at least one token exists. */}
          {binding && binding.resolution !== "none_stored" && (
            <button
              className="btn btn--ghost btn--sm btn--inline-start"
              style={{ marginTop: 10 }}
              onClick={() =>
                onOpenGithubTokenPicker?.(binding.tokenId, () =>
                  void loadBinding(),
                )
              }
            >
              Change…
            </button>
          )}

          {tokenError && (
            <span className="picker-error" style={{ display: "block", marginTop: 8 }}>
              ✗ {tokenError}
            </span>
          )}
        </div>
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
          <GraduationSettings setting={graduation} />
          <GraduationLoopSliders
            focusRequest={graduationFocusRequest}
            onFocusHandled={onGraduationFocusHandled}
          />
          {/* SET-FR-EHKP through SET-FR-HJJV: the Work CLI and Review CLI
              rows. They persist at once, outside the sweep (SET-FR-NCSF). */}
          <GraduationStageClis />
          <GraduationSettingsSection />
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

      {/* The placeholder for the sections that are still stubs. Listed as the
          ones it *excludes*, so a section built later has to be named here —
          the Draft template section is one of them (SET-FR-16), and the stub
          painted under its editor otherwise. */}
      {section !== "plugins" &&
        section !== "project" &&
        section !== "template" &&
        section !== "openspec" &&
        section !== "docker" &&
        section !== "graduation" &&
        section !== "github-polling" &&
        section !== "delivery" &&
        section !== "factory" &&
        section !== "agents" &&
        section !== "mcp" &&
        section !== "external-agents" &&
        section !== "execution" &&
        section !== "indexing" && (
        <div
          className="card"
          style={{
            textAlign: "center",
            padding: "40px 20px",
            color: "var(--fg-3)",
          }}
        >
          <div style={{ fontSize: "var(--fs-ui-md)" }}>
            Section forms are stubbed in this UI kit.
          </div>
          <div className="t-ui-xs" style={{ marginTop: 6 }}>
            See specifications/ui/SET-project-settings.md SET-FR-04 through SET-FR-08 for the
            full surface.
          </div>
        </div>
        )}
    </div>
  );
}
