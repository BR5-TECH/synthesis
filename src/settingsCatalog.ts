/**
 * What the Settings window holds: its topics, its sections, and the settings
 * that a section shows as rows (`specifications/ui/SWN-settings-windows.md`
 * SWN-FR-CQRQ, `specifications/ui/SES-settings-search.md` SES-FR-RFNC).
 *
 * One list, so that the nav, the row on screen, and the search never name one
 * setting in two ways: a `SettingsRow` takes its label from here. Data only,
 * with no React, so the search is a unit test.
 */
import type {
  GlobalSectionKey,
  ProjectSectionKey,
  SettingsScope,
} from "./settingsWindow";

/** SES-FR-MYIA: what shows a hidden setting, and the condition in words. */
export interface SettingCondition {
  /** The setting of the same section that shows it. */
  item?: string;
  /** The other section that decides, where no setting of its own section does. */
  opens?: { scope: SettingsScope; section: GlobalSectionKey | ProjectSectionKey };
  text: string;
}

export interface SettingDef {
  /** What names the setting in a section address (SWN-FR-HZWD). */
  item: string;
  label: string;
  /** The text under the label, unless the row gives one of its own. */
  note?: string;
  /** SES-FR-ZNYB: synonyms, in lower case. */
  words?: string;
  when?: SettingCondition;
}

export interface SectionDef {
  scope: SettingsScope;
  section: GlobalSectionKey | ProjectSectionKey;
  label: string;
  /** The one sentence of the section, beside its scope. */
  sentence: string;
  words?: string;
  settings: readonly SettingDef[];
}

export type TopicIcon =
  | "Palette"
  | "Home"
  | "Api"
  | "Agents"
  | "Branch"
  | "Graduate"
  | "Boxes"
  | "Search"
  | "Layers";

export interface TopicDef {
  key: string;
  label: string;
  icon: TopicIcon;
  sections: readonly SectionDef[];
}

const g = (
  section: GlobalSectionKey,
  label: string,
  sentence: string,
  words: string,
  settings: readonly SettingDef[] = [],
): SectionDef => ({ scope: "global", section, label, sentence, words, settings });

const p = (
  section: ProjectSectionKey,
  label: string,
  sentence: string,
  words: string,
  settings: readonly SettingDef[] = [],
): SectionDef => ({ scope: "project", section, label, sentence, words, settings });

const MICROSANDBOX: SettingCondition = {
  item: "mode",
  text: "Shown while Isolation mode is Microsandbox.",
};
const PROJECT_SELECTED: SettingCondition = {
  item: "github-project",
  text: "Shown while a GitHub Project is selected.",
};
const ANOTHER_AGENT: SettingCondition = {
  opens: { scope: "global", section: "ai-agentic" },
  text: "Shown while Agentic AI has another agent that a run can use.",
};
const DIND_ON: SettingCondition = {
  item: "docker-in-docker",
  text: "Shown while Docker-in-Docker is on and uses the host Docker socket.",
};

/** SWN-FR-CQRQ: the topics, in nav order, and their sections, in tab order. */
export const SETTINGS_TOPICS: readonly TopicDef[] = [
  {
    key: "look",
    label: "Look and behavior",
    icon: "Palette",
    sections: [
      g("appearance", "Appearance", "How Synthesis looks. Changes apply at once.", "", [
        { item: "theme", label: "App theme", words: "dark mode light mode night colour color system" },
        {
          item: "terminal-theme",
          label: "Terminal theme",
          note: "The colours of terminal tabs. A terminal can also have a theme of its own, from its menu.",
          words: "dark light colour color console shell",
        },
        {
          item: "font-ui",
          label: "UI font",
          note: "Panels, tabs, modals, the status bar, and comment and note bodies.",
          words: "typography typeface text size line height family zoom",
        },
        {
          item: "font-rich",
          label: "Rich Markdown font",
          note: "The text of a rendered Markdown document, in the editor and in a diff.",
          words: "typography typeface text size line height family document editor",
        },
        {
          item: "font-source",
          label: "Source code font",
          note: "Source text and code, in the editor, in code blocks, and in a diff.",
          words: "typography typeface text size line height family monospace",
        },
      ]),
      g("navigation", "Navigation", "How the side panel and the project switcher follow your work.", "", [
        {
          item: "selection-follows-tab",
          label: "Selection follows tab",
          note: "A switch to another tab also selects its file or task in the side panel.",
          words: "sync reveal panel tree active",
        },
        {
          item: "open-project-in",
          label: "Open another project in",
          note: "What the project switcher does with the project you choose. File → New Tab always opens a new tab.",
          words: "window new tab ask switch",
        },
      ]),
      g("documents", "Documents", "The document page, and the pages of a DOCX export.", "word export print", [
        {
          item: "page-width",
          label: "Page width",
          note: "The largest width of the text at 100% zoom. The ruler below the editor also sets it.",
          words: "ruler column editor wide narrow",
        },
        {
          item: "landscape",
          label: "Landscape pages for wide diagrams",
          note: "A diagram that a portrait page shows too small goes on a landscape page of its own.",
          words: "orientation docx word mermaid",
        },
        {
          item: "landscape-below",
          label: "Landscape below",
          note: "A diagram shown at less than this share of its size goes on a landscape page. A tall diagram stays on a portrait page.",
          words: "percent threshold orientation docx",
        },
        {
          item: "margins",
          label: "Page margins",
          note: "For every page of a DOCX export, and for the pages in the editor: smaller margins show pictures larger. A PDF export keeps its own margins.",
          words: "top bottom left right docx millimetres",
        },
      ]),
      g("notifications", "Notifications", "When Synthesis tells you that something finished or needs you.", "", [
        {
          item: "os-notifications",
          label: "Enable notifications",
          note: "Your operating system shows them while you look elsewhere. A click brings you back to where it happened.",
          words: "alerts banner permission sound",
        },
        {
          item: "rehearsal",
          label: "Test notification",
          note: "Enough time to switch to another window. A click on it brings you back here.",
          words: "try rehearsal send",
        },
      ]),
    ],
  },
  {
    key: "project",
    label: "Project basics",
    icon: "Home",
    sections: [
      p("project", "Project", "How this project writes, and who it works through.", "", [
        {
          item: "line-endings",
          label: "Line endings",
          note: "Every artifact this project writes uses this convention.",
          words: "lf crlf newline windows unix eol",
        },
        {
          item: "github-token",
          label: "GitHub token",
          note: "Used when this project opens pull requests or pushes over HTTPS.",
          words: "credential access authentication pat",
        },
        {
          item: "ai-api",
          label: "AI API integration",
          note: "The API endpoint this project calls.",
          words: "provider model override",
        },
        {
          item: "ai-agentic",
          label: "Agentic integration",
          note: "The agent backend this project hands work to.",
          words: "ai claude code codex mistral vibe cli override",
        },
      ]),
      p(
        "template",
        "Task template",
        "The text every new task in this project starts with.",
        "task default headings",
      ),
      p(
        "openspec",
        "OpenSpec",
        "Whether agents work with this project in OpenSpec mode. The setting is committed with the project.",
        "",
        [
          {
            item: "openspec-mode",
            label: "Use OpenSpec mode",
            note: "Agents in discussions can then read the capabilities and the OpenSpec changes of the project.",
            words: "specification capability",
          },
        ],
      ),
      g(
        "recents",
        "Recent projects",
        "The projects in the picker. Removing one never deletes it on disk.",
        "history pin clear",
      ),
    ],
  },
  {
    key: "ai",
    label: "AI providers",
    icon: "Api",
    sections: [
      g(
        "ai-api",
        "AI API",
        "The endpoints Synthesis calls itself. One is active at a time, and a project can use another.",
        "provider api key base url model reasoning tokens openrouter openai anthropic custom",
        [
          {
            item: "document-limit",
            label: "Document size limit",
            note: "How much of the model's context window the discussed document may fill. The agent gets a part of a larger one.",
            words: "context window percent tokens",
          },
          {
            item: "history-limit",
            label: "History size limit",
            note: "How much of the model's context window the discussion may fill. Older comments are left out first.",
            words: "context window percent tokens conversation",
          },
          {
            item: "extracted-text-limit",
            label: "Extracted text limit",
            note: "The most text one attached PDF, DOCX, Markdown, or text file may give. A larger file is refused.",
            words: "attachment pdf docx markdown txt log kilobytes",
          },
        ],
      ),
      g(
        "ai-agentic",
        "Agentic AI",
        "The coding agents Synthesis hands work to. One is active at a time.",
        "claude code codex mistral vibe cli gateway bedrock login api key model effort timeout",
      ),
      g(
        "voice-ai",
        "Voice AI",
        "The service that turns speech into text and text into speech, and how voice mode listens.",
        "speech stt tts transcription key realtime provider",
        [
          {
            item: "ptt-behaviour",
            label: "Push-to-Talk behaviour",
            words: "hold toggle record talk",
          },
          { item: "ptt-hotkey", label: "Push-to-Talk hotkey", words: "shortcut key keyboard talk" },
          {
            item: "vad-silence",
            label: "Silence timeout",
            note: "How long you are quiet before your turn ends. For VAD only.",
            words: "pause voice activity detection",
          },
          {
            item: "vad-sensitivity",
            label: "Sensitivity",
            note: "How easily VAD hears speech. For VAD only.",
            words: "voice activity detection noise",
          },
          { item: "spoken-language", label: "Spoken language", words: "locale transcription" },
          { item: "microphone", label: "Microphone", words: "audio input device" },
          { item: "speaker", label: "Speaker", words: "audio output device headphones sound" },
          {
            item: "echo",
            label: "Echo cancellation",
            note: "Turn off when you use headphones and the agent's voice is too quiet. With speakers, the agent can hear itself.",
            words: "audio headphones feedback",
          },
        ],
      ),
    ],
  },
  {
    key: "agents",
    label: "Agents and tools",
    icon: "Agents",
    sections: [
      g(
        "gerald",
        "Gerald",
        "Answers each comment that names nobody. Type another nickname with @ to ask somebody else.",
        "default agent persona model instructions voice skills",
        [
          {
            item: "background-model",
            label: "Model for background work",
            note: "Gerald uses it when he goes over his memory and when he checks an event of the Factory. A smaller model costs less.",
            words: "default agent cheap cost memory factory event",
          },
        ],
      ),
      g("memory", "Memory", "What Gerald remembers about you, in each project on this computer.", "remember forget preference erase", [
        {
          item: "remember",
          label: "Gerald remembers",
          note: "Gerald keeps your preferences and decisions, and uses them in later discussions. Off, it reads and saves nothing.",
          words: "memory on off",
        },
        {
          item: "review",
          label: "Gerald learns while nobody works with him",
          note: "Gerald goes over your talks, your decisions, and the results of his work, and puts his memory in order. This makes at most 24 model calls at a time, with the model for background work.",
          words: "memory dream learn practice cost background",
        },
      ]),
      g(
        "agents",
        "Personal Agents",
        "The agents you can talk to in every project on this machine.",
        "persona nickname model instructions",
      ),
      p(
        "agents",
        "Project Agents",
        "The agents every contributor to this project can talk to.",
        "persona nickname model instructions",
        [
          {
            item: "default-model",
            label: "Gerald in this project",
            note: "The model that Gerald uses here. The choice is stored on this computer.",
            words: "default agent model",
          },
          {
            item: "multi-persona",
            label: "Multi-persona conversations",
            note: "The other agents advise the one you tag, and with several tags or @all, one agent writes a Synthesis. The choice is yours: it is stored on this machine and never committed.",
            words: "advisors group synthesis",
          },
          {
            item: "join-timeout",
            label: "Join timeout",
            note: "The wait starts when most of the agents have answered. An agent that has not answered when it ends is skipped.",
            words: "seconds group wait time limit",
          },
          {
            item: "delegation-time-limit",
            label: "Time limit for delegated work",
            note: "For each part that a sub-agent starts after you change it. The time in the queue does not count.",
            words: "delegation sub-agent seconds timeout",
          },
        ],
      ),
      p(
        "memory",
        "Project memory",
        "What Gerald remembers about this project.",
        "remember forget decision fact erase",
      ),
      p(
        "mcp",
        "MCP servers",
        "The MCP servers whose tools the agents of this project can use.",
        "tool model context protocol connector",
      ),
      p(
        "remote-agents",
        "Remote agents",
        "Agents outside Synthesis: agents that send requests to this project, and agents that Synthesis calls.",
        "a2a agui ag-ui catalog oasf delegation conversation nickname permission token trust approval",
        [
          {
            item: "connect",
            label: "Connect an agent to this project",
            note: "Connect an agent outside Synthesis, such as Claude Code, to this project. It can send requests for new work, answer questions about them, and read the brief. You give each Go in Synthesis.",
            words: "external agents incoming connection token terminal mcp request",
          },
          {
            item: "address",
            label: "Address of an agent or a catalog",
            note: "An http or https address. It gives one agent card, one OASF record, or a list of them. Each computer trusts it and keeps its token.",
            words: "url add a2a oasf card refresh http https bearer token authentication",
          },
        ],
      ),
    ],
  },
  {
    key: "github",
    label: "GitHub and delivery",
    icon: "Branch",
    sections: [
      g(
        "github",
        "GitHub",
        "The GitHub tokens and GitHub Apps on this machine. A project chooses which one it uses.",
        "token credential pat app authentication",
      ),
      p(
        "github-polling",
        "GitHub Project settings",
        "Which GitHub Project the Git panel reads ready issues from, how often, and how tasks are published as issues.",
        "board",
        [
          { item: "github-project", label: "GitHub Project", words: "board ready issues" },
          { item: "ready-status", label: "Ready status", words: "board column", when: PROJECT_SELECTED },
          {
            item: "in-progress-status",
            label: "In Progress status",
            words: "board column",
            when: PROJECT_SELECTED,
          },
          {
            item: "blocked-status",
            label: "Blocked status",
            words: "board column",
            when: PROJECT_SELECTED,
          },
          {
            item: "polling-interval",
            label: "Polling interval",
            words: "refresh minutes how often",
          },
          {
            item: "parent-types",
            label: "Parent issue Types",
            words: "publication publish issue",
          },
          { item: "sub-issue-type", label: "Sub-issue Type", words: "publication publish issue" },
          { item: "milestone-policy", label: "Sub-issue milestone", words: "publication publish issue" },
          { item: "root-issue-type", label: "Root issue Type", words: "publication publish issue" },
          { item: "note-issue-type", label: "Note issue Type", words: "publication publish issue" },
        ],
      ),
      p(
        "delivery",
        "Delivery",
        "Where the project's delivery plan lives, and how GitHub issue Types map to plan kinds.",
        "roadmap map plan",
        [
          {
            item: "source",
            label: "Source",
            note: "Where the project's delivery plan lives. The Map tab shows it, and agents read it.",
            words: "plan flow file github project",
          },
          {
            item: "create-types",
            label: "Create Types",
            note: "The GitHub issue Type each plan kind is created with.",
            words: "mapping issue epic feature task",
          },
          {
            item: "read-entries",
            label: "Read entries",
            note: "The plan kind an issue of another Type takes when the plan is read.",
            words: "mapping issue type",
          },
          { item: "untyped", label: "Issues with no Type", words: "mapping leave out" },
        ],
      ),
    ],
  },
  {
    key: "runs",
    label: "Runs",
    icon: "Graduate",
    sections: [
      g(
        "isolation",
        "Isolation",
        "How the agents of implementation runs are contained on this machine.",
        "sandbox security vm",
        [
          { item: "mode", label: "Isolation mode", words: "sandbox microsandbox vm virtual machine none" },
          {
            item: "cpus",
            label: "CPU cores",
            words: "processor sandbox vm size",
            when: MICROSANDBOX,
          },
          { item: "ram", label: "RAM", words: "memory gigabytes sandbox vm size", when: MICROSANDBOX },
          {
            item: "disk",
            label: "Disk",
            note: "Grows only as it is used. It also caps what an agent writes into each writable folder.",
            words: "storage space gigabytes sandbox vm size",
            when: MICROSANDBOX,
          },
          {
            item: "block-local-network",
            label: "Block local network access",
            note: "Blocks loopback, private and link-local addresses, and this machine. Internet access stays on, because the agent needs it.",
            words: "firewall lan localhost internet",
            when: MICROSANDBOX,
          },
          {
            item: "allowed-hosts",
            label: "Allowed local hosts",
            words: "ip address gateway lan network exception",
            when: MICROSANDBOX,
          },
        ],
      ),
      p(
        "graduation",
        "Implementation",
        "How many runs this project works at the same time, and how much time each run can use.",
        "graduation",
        [
          {
            item: "concurrency",
            label: "Concurrent implementation runs",
            note: "Stream runs and direct runs count together. Each stream or worktree still works one run at a time.",
            words: "parallel maximum number",
          },
          { item: "pass-budget", label: "Passes per run", words: "review iterations rounds limit" },
          { item: "stage-time-limit", label: "Time per turn", words: "timeout hours limit" },
          { item: "total-time-limit", label: "Total time per run", words: "timeout hours limit" },
          { item: "question-wait", label: "Wait for an answer", words: "timeout question escalation" },
          {
            item: "work-agent",
            label: "Work agent",
            words: "cli claude codex mistral vibe backend",
            when: ANOTHER_AGENT,
          },
          {
            item: "review-agent",
            label: "Review agent",
            words: "cli claude codex mistral vibe backend",
            when: ANOTHER_AGENT,
          },
          {
            item: "reconciliation-agent",
            label: "Reconciliation agent",
            words: "cli claude codex mistral vibe stream update rebase conflict",
            when: ANOTHER_AGENT,
          },
          {
            item: "pr-maintenance-agent",
            label: "PR maintenance agent",
            words: "cli claude codex mistral vibe pull request text summary",
            when: ANOTHER_AGENT,
          },
          {
            item: "drift-check-agent",
            label: "Drift check agent",
            words: "cli claude codex mistral vibe hld specifications code compare difference",
            when: ANOTHER_AGENT,
          },
          {
            item: "execution-time-limit",
            label: "Execution time limit",
            note: "Bounds each conversation turn whose provider sets no turn timeout. It does not bound implementation turns, and empty uses 2 hours.",
            words: "timeout minutes",
          },
          {
            item: "assisted-work",
            label: "Assisted work",
            words: "pull request checks fix automatic",
          },
          {
            item: "assist-attempts",
            label: "Attempts per PR",
            words: "pull request retries assisted work",
          },
        ],
      ),
      p(
        "factory",
        "Factory",
        "How approved work starts, which HLD files the Factory reads, and which agent fills each Factory role.",
        "autonomy",
        [
          { item: "autonomy", label: "Autonomy", note: "How approved work starts.", words: "automatic level start" },
          {
            item: "merge",
            label: "Merge",
            note: "Merge when green merges a pull request after its review is ready, each check passes, each behavior is clear, and nobody asks for changes. In a repository with no checks, you merge each pull request yourself. A feature can have its own rule.",
            words: "pull request automatic auto-merge rule green checks",
          },
          { item: "hld-files", label: "HLD files", words: "high level design document architecture" },
          {
            item: "components",
            label: "Components",
            note: "A component only filters the Factory. It changes no rule.",
            words: "folder submodule filter",
          },
          { item: "role-slots", label: "Role slots", words: "agent dashboard planning reconcile architecture floor maintainer" },
          {
            item: "maintainer",
            label: "Work without you",
            // The section writes the note, because it names the agent (SET-FR-EUSY).
            words: "maintainer agent keeps approved work moving watch stuck hang restart message hold factory floor",
          },
          {
            item: "proof",
            label: "Proof of delivery",
            note: "Each run then makes one page that shows what changed, with pictures of the before and the after.",
            words: "report brief evidence",
          },
        ],
      ),
      p(
        "execution",
        "Execution",
        "Where the implementation runs of this project work: on the computer that holds the project, or on other machines.",
        "remote ssh executor pool",
        [
          {
            item: "executors",
            label: "Executors",
            note: "A run goes to the first executor in this list that has room. The runs of one stream stay on one executor.",
            words: "add a machine remote ssh host hetzner aws amazon vm cloud server pool tailscale",
          },
          {
            item: "image-delivery",
            label: "Vendor image on other machines",
            words: "docker ship build remote",
            when: { item: "executors", text: "Shown while an executor is on another machine." },
          },
        ],
      ),
    ],
  },
  {
    key: "machines",
    label: "Machines",
    icon: "Boxes",
    sections: [
      g(
        "docker",
        "Docker",
        "How this machine reaches Docker, for the containers your agents run in.",
        "container daemon",
        [
          { item: "backend", label: "Backend", words: "bollard engine cli mode" },
          {
            item: "endpoint",
            label: "Docker endpoint",
            note: "Where the Docker Engine listens on this machine.",
            words: "socket pipe tcp host",
            when: { item: "backend", text: "Shown while the backend is Bollard / Docker Engine." },
          },
          {
            item: "cli-path",
            label: "Docker CLI path",
            words: "binary executable",
            when: { item: "backend", text: "Shown while the backend is Docker CLI." },
          },
          {
            item: "docker-status",
            label: "Docker status",
            words: "verify version check connection",
          },
          {
            item: "devcontainer-cli",
            label: "Dev container CLI path",
            note: "Only a project whose agent environment is a dev container needs it.",
            words: "binary executable devcontainer verify",
          },
        ],
      ),
      p(
        "docker",
        "Docker",
        "The container each agent of this project works in.",
        "container image dockerfile build context vendor",
        [
          {
            item: "agent-environment",
            label: "Agent environment",
            words: "dev container devcontainer vendor image",
          },
          {
            item: "docker-in-docker",
            label: "Docker-in-Docker",
            words: "dind testcontainers socket daemon sibling",
            when: { item: "agent-environment", text: "Shown while the agent environment is Vendor images." },
          },
          {
            item: "docker-socket",
            label: "Docker socket path",
            words: "dind testcontainers",
            when: DIND_ON,
          },
          {
            item: "host-gateway",
            label: "Host gateway",
            note: "Maps host.docker.internal to the host and sets TESTCONTAINERS_HOST_OVERRIDE for Testcontainers.",
            words: "dind testcontainers",
            when: DIND_ON,
          },
        ],
      ),
      g(
        "environments",
        "Environments",
        "The remote environments this computer connects to.",
        "remote host server ssh laptop",
        [
          {
            item: "connect",
            label: "New environment",
            note: "A computer that you reach over SSH, Tailscale, or a pairing code, or a new VM.",
            words: "connect to a remote environment add host server ssh tailscale pair vm machine",
          },
        ],
      ),
      g(
        "remote",
        "Remote connectivity",
        "The address of a relay for a client on another device. No such client exists yet: Synthesis only checks the address.",
        "phone mobile",
        [
          {
            item: "relay",
            label: "Relay address",
            words: "url endpoint phone mobile server verify",
          },
        ],
      ),
      g(
        "compute",
        "Compute",
        "The machines that implementation runs can use besides the computer that holds the project.",
        "ssh host hetzner aws vm virtual machine cloud provider",
        [
          {
            item: "add-machine",
            label: "Add a machine",
            note: "A computer that you have, or virtual machines at Hetzner or AWS.",
            words: "new ssh host hetzner aws amazon vm cloud server provider executor tailscale",
          },
        ],
      ),
    ],
  },
  {
    key: "indexing",
    label: "Search index",
    icon: "Search",
    sections: [
      g(
        "indexing",
        "Indexing",
        "Search always ranks with BM25. Embeddings improve how specifications and documents rank.",
        "",
        [
          {
            item: "embeddings",
            label: "Use embeddings",
            note: "Downloads the model once, then embeds the open project in the background.",
            words: "semantic vector search",
          },
          {
            item: "embeddings-model",
            label: "Embeddings model",
            note: "The model runs on this machine.",
            words: "bge semantic vector download",
          },
        ],
      ),
      p(
        "indexing",
        "Indexing",
        "Embeddings and ticket search for this project, and how far its indexes are.",
        "",
        [
          {
            item: "project-embeddings",
            label: "Embeddings",
            note: "The choice is yours: it is stored on this machine and is never committed.",
            words: "semantic vector search",
          },
          { item: "reindex", label: "Index", words: "reindex rebuild embeddings status" },
          {
            item: "ticket-search",
            label: "Ticket search",
            note: "Agents and the search bar find the GitHub issues of this project by meaning.",
            words: "tickets issues github index",
          },
        ],
      ),
    ],
  },
];

/** Every section, in nav order and then in tab order. */
export const SETTINGS_SECTIONS: readonly SectionDef[] = SETTINGS_TOPICS.flatMap(
  (topic) => topic.sections,
);

export function sectionDef(scope: SettingsScope, section: string): SectionDef | null {
  return (
    SETTINGS_SECTIONS.find((s) => s.scope === scope && s.section === section) ?? null
  );
}

export function topicOf(scope: SettingsScope, section: string): TopicDef | null {
  return (
    SETTINGS_TOPICS.find((topic) =>
      topic.sections.some((s) => s.scope === scope && s.section === section),
    ) ?? null
  );
}

/**
 * SES-FR-MYIA: the setting that is on screen and leads to `item`: itself, or the
 * first one up the chain of conditions that its section holds now.
 */
export function leadingSetting(
  scope: SettingsScope,
  section: string,
  item: string,
  isPresent: (item: string) => boolean,
): string | null {
  for (let at: string | undefined = item; at !== undefined; ) {
    if (isPresent(at)) return at;
    at = settingDef(scope, section, at)?.when?.item;
  }
  return null;
}

export function settingDef(
  scope: SettingsScope,
  section: string,
  item: string,
): SettingDef | null {
  return sectionDef(scope, section)?.settings.find((s) => s.item === item) ?? null;
}
