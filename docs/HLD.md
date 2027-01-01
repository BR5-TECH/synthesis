<!-- center -->
# Synthesis IDE

This document is the north star of Synthesis. It states what the product is for, why each capability has value for the customer, and which parts of the architecture supply it. It describes the target state only. It holds design decisions, not detailed requirements. The specifications define the detailed behavior. It does not track what is built. The delivery state of each feature comes from the plan, the runs, and the issues of the project.

Synthesis is an IDE for HLD-driven development. The author and agents write the HLD first. The Factory then turns it into released work, and the author stays at the helm.

<!-- %%% -->
## Vision

An engineer turns an idea into reviewed, committed work with AI, and stays the person who makes each decision. The engineer can do this at the desk, in several projects at the same time, or from a phone. A team shares one view of the projects, the plans, and the access rules.

The main way to work is HLD-driven development. The author and agents write the high-level design (HLD) together. The HLD states the target state of the system. The Factory then decomposes the HLD into a roadmap of releases, milestones, and features. The author and agents decompose each feature into tasks. The tasks go to coding agents, which implement them in runs, one after another or in parallel where the plan allows. The author stays at the helm and decides at each gate. The other capabilities of Synthesis (tasks, discussions, runs, work streams, the delivery plan, GitHub, OpenSpec, and remote control) are the building blocks of the Factory. They also work alone, and a task that is not in the plan can go straight to a run.

The product follows these principles:

- **The author makes each decision.** The author sets the goal and the limits, and accepts or rejects each edit, each feature, and each task. An agent asks and proposes. Inside those limits, one agent can take a few small actions that are easy to undo (FA-20). For a write to a main branch, the author decides each one or sets the rule for it (FA-18).
- **The author gets few decisions, and each one is prepared.** One action can cover all the work that the author sees on one page. The Factory carries the work between two decisions. It keeps the state and the goals of the project, so the author does not have to remember them.
- **The Factory works from a defined job.** No agent starts work that the author has not defined and approved. The author approves each feature and each task before a run can start.
- **The author sets the autonomy.** The author selects how runs start: step by step, in batches, or up to the next gate. The default is step by step.
- **The author selects the AI.** The author selects the AI providers, the models, and the coding agent. Synthesis contains no model and sells no tokens.
- **The IDE and the Factory are modular.** Each capability sits behind one contract. The author can use a different implementation agent, review agent, tracker, or sandbox with no change to the workflow. The rules that protect the author are the same for each module (see Extension points).
- **One orchestrator drives delivery.** The Factory orchestrator is deterministic code. It decides when approved work may start. Agents plan, implement, and review, but they never orchestrate.
- **AI is isolated during the discussion.** A discussion agent has no access to the source code, the raw files, or a shell. It uses only the tools that the application supplies. The planning agents of the Factory follow the same rule.
- **Execution is unattended, but reviewed.** A coding agent works in an isolated sandbox. A second agent session reviews the work before the application commits it. After the review, a proof of delivery shows what changed.
- **All work stays in Git.** The HLD, tasks, notes, and results are committed to the repository. A plan in the project is committed to the `synthesis` branch, and a plan in a tracker stays in the tracker. The team gets the work with a normal checkout.
- **The work continues when the author is away.** In a remote environment, runs continue while the laptop is closed (RE-2). The author sees, decides, and controls the work of the IDE from a phone. The relay that carries this traffic cannot read it.

<!-- %%% -->
## Users and roles

- **Author.** An engineer who turns an idea into a correct prompt, and then into committed work. The author works in the Dashboard, the New Artifact tab, the discussions, the Runs panel, and the Tasks panel.
- **Architect.** Writes the HLD with agents, approves the roadmap and its features, and keeps the specifications and the architecture complete. The architect works in the Dashboard, the Map tab, the Flow canvas, and the CALM diagrams.
- **Reviewer.** Examines what an agent changed before the work reaches the base branch. The reviewer uses the Diff viewer, the run region, and the pull request window.
- **Remote author.** The author away from the desk. The remote author follows the work, decides in the decision inbox, answers agents, and starts implementation runs from a phone.
- **Team member.** A person in a team or an organization on the team server. A team member gets access to a project through a grant to them, to their team, or to their organization.
- **Team administrator.** Manages the teams, the organizations, the invitations, and the access to projects.

One person can hold several roles. On a small project, one person is the author, the architect, and the reviewer.

<!-- %%% -->
## Architecture

### Components

Synthesis has three main parts:

- **The desktop application.** A Tauri 2 application with two processes. The **Synthesis UI** (React 19, TypeScript) runs in the webview. It has no direct access to the disk, to Git, or to the network. The **Synthesis core** (Rust) does all the work: files, Git, secrets, AI calls, agent sandboxes, and GitHub. The UI sends each request to the core as a command, and the core sends updates back as events.
- **The agent sandbox.** A Docker container, a Microsandbox microVM, or the dev container of the project, on the computer of the author or remotely. A coding agent CLI runs in it and can write only to the working copy of its run.
- **The Synthesis server.** A Rust service in a Linux container image. It has two halves. The **relay** connects IDE workers and remote clients, and routes encrypted traffic that it cannot read. The **application service** owns identity, teams, organizations, project access, and the project data that a remote client reads.
- **The environment service.** An optional copy of the core with no window, on a computer of the author. The desktop shell connects to it and shows its projects (RE-1).

### Architecture principles

These decisions stay true in the target state:

- The core owns all disk, network, and process access. The UI and the remote clients only send requests to it.
- All disk access of the core goes through `FsAccess`. It refuses each path outside its allowed roots.
- All secrets are in one entry of the OS keyring. No secret goes to a file, a log, or the UI.
- Each external system is behind a trait in the core. Tests replace it with a fake. A new vendor needs only one new adapter.
- Git is the store of all shared work. The application commits tasks, notes, and results to the repository.
- Each remote message is encrypted from end to end. The relay reads only the routing data.
- The Factory adds no second source of truth. It reads and writes the HLD, the plan, the tasks, and the runs through the existing modules of the core.
- The server uses a hexagonal design. The application service keeps its records in a durable store behind a port, so the API does not depend on the store.
- Each requirement in `specifications/` has an identifier. Code and tests cite it, and a check in CI finds each broken citation.

### Extension points

Synthesis is modular. Each capability area sits behind one contract, and an area can be absent. For example, a project can work with no voice, no OpenSpec, and no remote worker. The author chooses among the adapters in Settings. The UI shows each choice in the same places, with no special screen for one vendor. Synthesis loads no third-party code into the core. An adapter is built into the application, or it is a protocol agent that runs outside the core.

These are the extension points:

- **Implementation agent.** A CLI backend (Claude Code, Codex, or Mistral Vibe) or a protocol agent (A2A or ACP).
- **Review agent.** The same contract as the implementation agent, with a different role. One run can use several review agents in parallel.
- **Planning agent and AI provider.** An agent with a model, on OpenRouter, Anthropic, OpenAI, or a custom gateway.
- **Plan tracker.** A GitHub Project, the plan in the project, or another tracker through one adapter.
- **Task text format.** A Markdown task or an OpenSpec change.
- **Sandbox runtime.** Docker, Microsandbox, or the dev container of the project.
- **Voice provider and MCP tools.**

These rules are fixed. No adapter can change them:

- The author approves each feature and each task. The author decides each write to a main branch, or sets the rule for it. Only code of the core applies that rule.
- A backend writes only in the working copy of its run. The host makes all commits.
- Planning and discussion agents have no access to the source code and no shell.
- A secret reaches only the executor, at launch.
- A review runs in a new session, with no context of the work turn.
- An agent cannot approve, start a run, raise the autonomy level, or merge.
- Each backend returns the same normalized result, and the same events, logs, and cost records. Cost limits and activity views work for each backend.
- Each backend declares what it can do: the kinds of turn, resume from a checkpoint, a structured verdict, and cost reporting. The Factory refuses a role that a backend cannot fill, and it tells the author why.

### System context

The diagram shows the target state.

```calm
{
  "$schema": "https://calm.finos.org/release/1.3/meta/calm.json",
  "metadata": {
    "title": "Synthesis system context, target state",
    "version": "0.1.0"
  },
  "nodes": [
    {
      "unique-id": "author",
      "node-type": "actor",
      "name": "Author",
      "description": "The engineer who writes the HLD and the prompts and decides each proposal, at the desk or on a phone."
    },
    {
      "unique-id": "team-member",
      "node-type": "actor",
      "name": "Team member",
      "description": "A person who gets access to a project through the team server."
    },
    {
      "unique-id": "authors-computer",
      "node-type": "ecosystem",
      "name": "Author's computer",
      "description": "The machine that runs the desktop application."
    },
    {
      "unique-id": "synthesis-ui",
      "node-type": "webclient",
      "name": "Synthesis UI",
      "description": "React and TypeScript in the Tauri webview. One OS window for each open project.",
      "metadata": { "customer-value": "One workspace for the HLD, prompts, discussions, runs, plans, and Git." }
    },
    {
      "unique-id": "synthesis-core",
      "node-type": "service",
      "name": "Synthesis core",
      "description": "The Rust backend. It owns all files, Git, secrets, AI calls, and agent sandboxes. It runs the Factory orchestrator. It is also the relay worker of the IDE.",
      "metadata": { "customer-value": "One trusted place that enforces the limits of each agent." }
    },
    {
      "unique-id": "project-repository",
      "node-type": "data-asset",
      "name": "Project repository",
      "description": "The Git repository of the project, with its HLD and its .synthesis folder of tasks, notes, and settings."
    },
    {
      "unique-id": "graduation-store",
      "node-type": "database",
      "name": "Implementation store",
      "description": "The run queues, run records, run logs, stream worktrees, and Factory state in the ~/.synthesis folder."
    },
    {
      "unique-id": "os-keyring",
      "node-type": "database",
      "name": "OS keyring",
      "description": "One keyring entry that holds every secret of the application."
    },
    {
      "unique-id": "container-runtime",
      "node-type": "network",
      "name": "Sandbox runtime",
      "description": "Docker, a Microsandbox microVM, or the dev container of the project, on the computer of the author."
    },
    {
      "unique-id": "agent-sandbox",
      "node-type": "service",
      "name": "Agent sandbox",
      "description": "A hardened Docker container for each turn, a process in the microVM of the queue, or one exec in the dev container of the queue. It runs the coding agent CLI of the role, for example Claude Code or Codex, on the working copy of the run.",
      "metadata": { "customer-value": "Unattended work that cannot write outside its working copy." }
    },
    {
      "unique-id": "phone",
      "node-type": "webclient",
      "name": "Remote client",
      "description": "The app on the phone of the author. It pairs with one IDE by a QR code.",
      "metadata": { "customer-value": "The author follows, decides, and controls the work when away from the desk." }
    },
    {
      "unique-id": "server-host",
      "node-type": "network",
      "name": "Server host",
      "description": "The container platform where the team runs the Synthesis server."
    },
    {
      "unique-id": "synthesis-server",
      "node-type": "system",
      "name": "Synthesis server",
      "description": "One Rust service with two halves: the relay and the application service. It can also host an optional headless Factory worker."
    },
    {
      "unique-id": "relay",
      "node-type": "service",
      "name": "Relay",
      "description": "Connects IDE workers and remote clients. It routes encrypted messages and cannot read them."
    },
    {
      "unique-id": "application-service",
      "node-type": "service",
      "name": "Application service",
      "description": "Users, teams, organizations, invitations, devices, project access, tasks, and conversations.",
      "metadata": { "customer-value": "One access model for each project, team, and device." }
    },
    {
      "unique-id": "factory-worker",
      "node-type": "service",
      "name": "Headless Factory worker",
      "description": "Optional. It hosts the same Factory orchestrator as the IDE, with the same gates and rules, for the projects that the author hands to it. It keeps the work going while the IDE is closed.",
      "metadata": { "customer-value": "The Factory continues when the author is away and the IDE is closed." }
    },
    {
      "unique-id": "server-store",
      "node-type": "database",
      "name": "Server store",
      "description": "The durable store of the application service."
    },
    {
      "unique-id": "identity-provider",
      "node-type": "system",
      "name": "Identity provider",
      "description": "The OIDC provider of the team."
    },
    {
      "unique-id": "cloud-services",
      "node-type": "ecosystem",
      "name": "Cloud services",
      "description": "The services that the author selects and pays for."
    },
    {
      "unique-id": "ai-api-providers",
      "node-type": "system",
      "name": "AI API providers",
      "description": "OpenRouter, Anthropic, OpenAI, or a custom gateway. They answer the discussion and planning turns."
    },
    {
      "unique-id": "agent-vendors",
      "node-type": "system",
      "name": "Agent vendor services",
      "description": "The services that the agent CLIs, such as Claude Code and Codex, call from the sandbox."
    },
    {
      "unique-id": "voice-providers",
      "node-type": "system",
      "name": "Voice AI providers",
      "description": "Speech-to-text and text-to-speech, Realtime first. A local server is also possible."
    },
    {
      "unique-id": "github",
      "node-type": "system",
      "name": "GitHub",
      "description": "Issues, GitHub Projects, pull requests, and Git over HTTPS. Another tracker, such as Jira or Linear, can hold the plan in its place."
    },
    {
      "unique-id": "mcp-servers",
      "node-type": "system",
      "name": "MCP servers",
      "description": "Local or remote tools of the team, for example a tracker or a database."
    }
  ],
  "relationships": [
    {
      "unique-id": "local-parts",
      "description": "Runs on",
      "relationship-type": {
        "deployed-in": {
          "container": "authors-computer",
          "nodes": ["synthesis-ui", "synthesis-core", "project-repository", "graduation-store", "os-keyring", "container-runtime"]
        }
      }
    },
    {
      "unique-id": "agent-in-runtime",
      "description": "Runs in",
      "relationship-type": {
        "deployed-in": { "container": "container-runtime", "nodes": ["agent-sandbox"] }
      }
    },
    {
      "unique-id": "server-parts",
      "description": "Runs on",
      "relationship-type": {
        "deployed-in": { "container": "server-host", "nodes": ["synthesis-server", "server-store"] }
      }
    },
    {
      "unique-id": "server-halves",
      "description": "Contains",
      "relationship-type": {
        "composed-of": { "container": "synthesis-server", "nodes": ["relay", "application-service", "factory-worker"] }
      }
    },
    {
      "unique-id": "remote-parts",
      "description": "Hosted by vendors",
      "relationship-type": {
        "deployed-in": {
          "container": "cloud-services",
          "nodes": ["ai-api-providers", "agent-vendors", "voice-providers", "github"]
        }
      }
    },
    {
      "unique-id": "author-uses-ui",
      "description": "Writes, discusses, and decides",
      "relationship-type": {
        "interacts": { "actor": "author", "nodes": ["synthesis-ui"] }
      }
    },
    {
      "unique-id": "author-uses-phone",
      "description": "Follows and controls the work",
      "relationship-type": {
        "interacts": { "actor": "author", "nodes": ["phone"] }
      }
    },
    {
      "unique-id": "team-member-signs-in",
      "description": "Signs in and gets access",
      "relationship-type": {
        "interacts": { "actor": "team-member", "nodes": ["application-service"] }
      }
    },
    {
      "unique-id": "ui-to-core",
      "description": "Commands and events over Tauri IPC",
      "relationship-type": {
        "connects": { "source": { "node": "synthesis-ui" }, "destination": { "node": "synthesis-core" } }
      }
    },
    {
      "unique-id": "core-to-repository",
      "description": "Files through FsAccess, Git through libgit2",
      "relationship-type": {
        "connects": { "source": { "node": "synthesis-core" }, "destination": { "node": "project-repository" } }
      }
    },
    {
      "unique-id": "core-to-store",
      "description": "Keeps runs, stream worktrees, and Factory state",
      "relationship-type": {
        "connects": { "source": { "node": "synthesis-core" }, "destination": { "node": "graduation-store" } }
      }
    },
    {
      "unique-id": "core-to-keyring",
      "description": "Reads and writes secrets",
      "relationship-type": {
        "connects": { "source": { "node": "synthesis-core" }, "destination": { "node": "os-keyring" } }
      }
    },
    {
      "unique-id": "core-to-sandbox",
      "description": "Starts one sandbox turn at a time",
      "relationship-type": {
        "connects": { "source": { "node": "synthesis-core" }, "destination": { "node": "agent-sandbox" } }
      }
    },
    {
      "unique-id": "sandbox-to-vendors",
      "description": "Model calls of the agent CLI",
      "protocol": "HTTPS",
      "relationship-type": {
        "connects": { "source": { "node": "agent-sandbox" }, "destination": { "node": "agent-vendors" } }
      }
    },
    {
      "unique-id": "core-to-ai-api",
      "description": "Discussion and planning turns",
      "protocol": "HTTPS",
      "relationship-type": {
        "connects": { "source": { "node": "synthesis-core" }, "destination": { "node": "ai-api-providers" } }
      }
    },
    {
      "unique-id": "core-to-voice",
      "description": "Speech in and speech out",
      "protocol": "WebSocket",
      "relationship-type": {
        "connects": { "source": { "node": "synthesis-core" }, "destination": { "node": "voice-providers" } }
      }
    },
    {
      "unique-id": "core-to-github",
      "description": "Issues, plans, pull requests, push",
      "protocol": "HTTPS",
      "relationship-type": {
        "connects": { "source": { "node": "synthesis-core" }, "destination": { "node": "github" } }
      }
    },
    {
      "unique-id": "core-to-mcp",
      "description": "Tools for discussion agents",
      "relationship-type": {
        "connects": { "source": { "node": "synthesis-core" }, "destination": { "node": "mcp-servers" } }
      }
    },
    {
      "unique-id": "core-to-relay",
      "description": "Worker connection, encrypted messages",
      "protocol": "WebSocket",
      "relationship-type": {
        "connects": { "source": { "node": "synthesis-core" }, "destination": { "node": "relay" } }
      }
    },
    {
      "unique-id": "phone-to-relay",
      "description": "Client connection, encrypted messages",
      "protocol": "WebSocket",
      "relationship-type": {
        "connects": { "source": { "node": "phone" }, "destination": { "node": "relay" } }
      }
    },
    {
      "unique-id": "phone-to-application-service",
      "description": "REST API for projects, tasks, and conversations",
      "protocol": "HTTPS",
      "relationship-type": {
        "connects": { "source": { "node": "phone" }, "destination": { "node": "application-service" } }
      }
    },
    {
      "unique-id": "application-service-to-store",
      "description": "Keeps all records",
      "relationship-type": {
        "connects": { "source": { "node": "application-service" }, "destination": { "node": "server-store" } }
      }
    },
    {
      "unique-id": "application-service-to-identity",
      "description": "OIDC sign-in",
      "protocol": "HTTPS",
      "relationship-type": {
        "connects": { "source": { "node": "application-service" }, "destination": { "node": "identity-provider" } }
      }
    }
  ],
  "flows": [
    {
      "unique-id": "task-to-committed-work",
      "name": "Task to committed work",
      "description": "The author refines a task with AI, and an agent turns it into a reviewed commit.",
      "transitions": [
        { "relationship-unique-id": "author-uses-ui", "sequence-number": 1, "description": "The author writes a task and asks the agent." },
        { "relationship-unique-id": "ui-to-core", "sequence-number": 2, "description": "The UI sends the comment to the core." },
        { "relationship-unique-id": "core-to-ai-api", "sequence-number": 3, "description": "The agent answers and proposes edits." },
        { "relationship-unique-id": "core-to-repository", "sequence-number": 4, "description": "The author accepts edits, and the core saves the task." },
        { "relationship-unique-id": "core-to-store", "sequence-number": 5, "description": "The author starts the implementation of the task, and the core queues a run." },
        { "relationship-unique-id": "core-to-sandbox", "sequence-number": 6, "description": "The core starts the work turn and then the review turn." },
        { "relationship-unique-id": "sandbox-to-vendors", "sequence-number": 7, "description": "The agent does the work with its own model." },
        { "relationship-unique-id": "core-to-repository", "sequence-number": 8, "description": "After a ready review, the core commits on the stream branch." },
        { "relationship-unique-id": "core-to-github", "sequence-number": 9, "description": "The author pushes and opens a pull request." }
      ]
    },
    {
      "unique-id": "control-a-run-from-a-phone",
      "name": "Control a run from a phone",
      "description": "The author answers a run that waits for them, from the phone.",
      "transitions": [
        { "relationship-unique-id": "core-to-relay", "sequence-number": 1, "description": "The IDE sends the question of the run as an encrypted message." },
        { "relationship-unique-id": "phone-to-relay", "sequence-number": 2, "description": "The relay gives the message to the phone.", "direction": "destination-to-source" },
        { "relationship-unique-id": "author-uses-phone", "sequence-number": 3, "description": "The author reads the question and answers." },
        { "relationship-unique-id": "phone-to-relay", "sequence-number": 4, "description": "The phone sends the answer as an encrypted message." },
        { "relationship-unique-id": "core-to-relay", "sequence-number": 5, "description": "The relay gives the answer to the IDE.", "direction": "destination-to-source" },
        { "relationship-unique-id": "core-to-sandbox", "sequence-number": 6, "description": "The run continues from its checkpoint." }
      ]
    }
  ]
}
```

### Capability components

The diagram shows the capability areas inside the desktop application, in the target state. Each area is a group of backend modules with its own surfaces in the UI. Select the flow "Discuss a task with an agent" to see how the areas work together.

```calm
{
  "$schema": "https://calm.finos.org/release/1.3/meta/calm.json",
  "metadata": {
    "title": "Synthesis capability components, target state",
    "version": "0.1.0"
  },
  "nodes": [
    {
      "unique-id": "author",
      "node-type": "actor",
      "name": "Author",
      "description": "The engineer who uses the application."
    },
    {
      "unique-id": "frontend",
      "node-type": "system",
      "name": "Synthesis UI",
      "description": "The project windows and the Settings window."
    },
    {
      "unique-id": "workspace-surfaces",
      "node-type": "webclient",
      "name": "Workspace surfaces",
      "description": "Dashboard with the Factory, editor, New Artifact tab, discussions, Map tab, Runs panel, Tasks panel, Git panel."
    },
    {
      "unique-id": "backend",
      "node-type": "system",
      "name": "Synthesis core",
      "description": "The Rust crate synthesis_lib."
    },
    {
      "unique-id": "project-sessions",
      "node-type": "service",
      "name": "Project sessions",
      "description": "One isolated session for each open project.",
      "metadata": { "customer-value": "Several projects work at the same time and never mix." }
    },
    {
      "unique-id": "factory",
      "node-type": "service",
      "name": "Factory orchestrator",
      "description": "Turns the HLD into released work. It links each HLD feature to its roadmap item, its tasks, their runs, and their branches. It keeps the autonomy settings, the cost limits, the decision inbox, and the work queue. It starts only approved work.",
      "metadata": { "customer-value": "One design drives the whole product, and the author decides at each gate." }
    },
    {
      "unique-id": "authoring",
      "node-type": "service",
      "name": "Authoring",
      "description": "The HLD, tasks, artifacts, notes, comments, proposals, version history, and statistics.",
      "metadata": { "customer-value": "Prompts that the author refines safely and can compare with earlier versions." }
    },
    {
      "unique-id": "discussion-engine",
      "node-type": "service",
      "name": "Discussion engine",
      "description": "Agent personas, agent groups, planning agents, the conversation loop, and the model tools.",
      "metadata": { "customer-value": "AI collaborators that ask, advise, and propose, but never decide." }
    },
    {
      "unique-id": "knowledge",
      "node-type": "service",
      "name": "Knowledge indexes",
      "description": "BM25 indexes, optional embeddings, skills, the Documents collection, and MCP connections."
    },
    {
      "unique-id": "voice",
      "node-type": "service",
      "name": "Voice",
      "description": "Speech-to-text and text-to-speech for discussions."
    },
    {
      "unique-id": "graduation-engine",
      "node-type": "service",
      "name": "Implementation engine",
      "description": "The run queue, the state machine, the executor, escalation, and run logs.",
      "metadata": { "customer-value": "Reviewed work with no supervision, which survives a restart." }
    },
    {
      "unique-id": "streams-git",
      "node-type": "service",
      "name": "Work streams and Git",
      "description": "Streams, update and merge runs, changes, commits, push, pull, and history."
    },
    {
      "unique-id": "delivery",
      "node-type": "service",
      "name": "Delivery planning",
      "description": "Flow documents, the tracker delivery plan, overlap analysis, and the specification index."
    },
    {
      "unique-id": "github-integration",
      "node-type": "service",
      "name": "GitHub integration",
      "description": "Issue publication, ready issues, pull requests, and tokens."
    },
    {
      "unique-id": "openspec",
      "node-type": "service",
      "name": "OpenSpec mode",
      "description": "The OpenSpec CLI seam, change runs, plan updates, and archive."
    },
    {
      "unique-id": "remote-worker",
      "node-type": "service",
      "name": "Remote worker",
      "description": "Connects the IDE to the relay, exposes the open projects, and runs each remote request through the same operations as the UI.",
      "metadata": { "customer-value": "The phone uses the same rules as the desktop." }
    },
    {
      "unique-id": "foundation",
      "node-type": "service",
      "name": "Security foundation",
      "description": "FsAccess, the secret vault, logging, progress, and notifications."
    },
    {
      "unique-id": "repository",
      "node-type": "data-asset",
      "name": "Project repository",
      "description": "The files and the .synthesis folder of the project."
    },
    {
      "unique-id": "ai-provider",
      "node-type": "system",
      "name": "AI API provider",
      "description": "The provider that the project uses for discussions and planning."
    },
    {
      "unique-id": "relay",
      "node-type": "service",
      "name": "Relay",
      "description": "The relay half of the Synthesis server."
    }
  ],
  "relationships": [
    {
      "unique-id": "frontend-parts",
      "description": "Contains",
      "relationship-type": {
        "composed-of": { "container": "frontend", "nodes": ["workspace-surfaces"] }
      }
    },
    {
      "unique-id": "backend-parts",
      "description": "Contains",
      "relationship-type": {
        "composed-of": {
          "container": "backend",
          "nodes": ["project-sessions", "factory", "authoring", "discussion-engine", "knowledge", "voice", "graduation-engine", "streams-git", "delivery", "github-integration", "openspec", "remote-worker", "foundation"]
        }
      }
    },
    {
      "unique-id": "author-uses-surfaces",
      "description": "Works in",
      "relationship-type": {
        "interacts": { "actor": "author", "nodes": ["workspace-surfaces"] }
      }
    },
    {
      "unique-id": "surfaces-to-sessions",
      "description": "Commands of one project window",
      "relationship-type": {
        "connects": { "source": { "node": "workspace-surfaces" }, "destination": { "node": "project-sessions" } }
      }
    },
    {
      "unique-id": "sessions-to-authoring",
      "description": "Comments and decisions",
      "relationship-type": {
        "connects": { "source": { "node": "project-sessions" }, "destination": { "node": "authoring" } }
      }
    },
    {
      "unique-id": "sessions-to-factory",
      "description": "Factory commands and decisions of one project",
      "relationship-type": {
        "connects": { "source": { "node": "project-sessions" }, "destination": { "node": "factory" } }
      }
    },
    {
      "unique-id": "factory-to-discussion",
      "description": "Starts planning agent turns and the turns of the Dashboard conversation",
      "relationship-type": {
        "connects": { "source": { "node": "factory" }, "destination": { "node": "discussion-engine" } }
      }
    },
    {
      "unique-id": "factory-to-delivery",
      "description": "Reads and writes the roadmap",
      "relationship-type": {
        "connects": { "source": { "node": "factory" }, "destination": { "node": "delivery" } }
      }
    },
    {
      "unique-id": "factory-to-openspec",
      "description": "Creates tasks as OpenSpec changes",
      "relationship-type": {
        "connects": { "source": { "node": "factory" }, "destination": { "node": "openspec" } }
      }
    },
    {
      "unique-id": "factory-to-graduation",
      "description": "Starts approved runs",
      "relationship-type": {
        "connects": { "source": { "node": "factory" }, "destination": { "node": "graduation-engine" } }
      }
    },
    {
      "unique-id": "authoring-to-discussion",
      "description": "Starts an agent turn",
      "relationship-type": {
        "connects": { "source": { "node": "authoring" }, "destination": { "node": "discussion-engine" } }
      }
    },
    {
      "unique-id": "discussion-to-knowledge",
      "description": "Searches and reads",
      "relationship-type": {
        "connects": { "source": { "node": "discussion-engine" }, "destination": { "node": "knowledge" } }
      }
    },
    {
      "unique-id": "discussion-to-provider",
      "description": "Model calls",
      "protocol": "HTTPS",
      "relationship-type": {
        "connects": { "source": { "node": "discussion-engine" }, "destination": { "node": "ai-provider" } }
      }
    },
    {
      "unique-id": "voice-to-discussion",
      "description": "Speech as comments",
      "relationship-type": {
        "connects": { "source": { "node": "voice" }, "destination": { "node": "discussion-engine" } }
      }
    },
    {
      "unique-id": "authoring-to-graduation",
      "description": "Implements a task",
      "relationship-type": {
        "connects": { "source": { "node": "authoring" }, "destination": { "node": "graduation-engine" } }
      }
    },
    {
      "unique-id": "graduation-to-streams",
      "description": "Commits results",
      "relationship-type": {
        "connects": { "source": { "node": "graduation-engine" }, "destination": { "node": "streams-git" } }
      }
    },
    {
      "unique-id": "openspec-to-graduation",
      "description": "Apply and rework runs",
      "relationship-type": {
        "connects": { "source": { "node": "openspec" }, "destination": { "node": "graduation-engine" } }
      }
    },
    {
      "unique-id": "delivery-to-authoring",
      "description": "Links plan items to tasks",
      "relationship-type": {
        "connects": { "source": { "node": "delivery" }, "destination": { "node": "authoring" } }
      }
    },
    {
      "unique-id": "github-to-delivery",
      "description": "Plan and ready issues",
      "relationship-type": {
        "connects": { "source": { "node": "github-integration" }, "destination": { "node": "delivery" } }
      }
    },
    {
      "unique-id": "streams-to-github",
      "description": "Push and pull requests",
      "relationship-type": {
        "connects": { "source": { "node": "streams-git" }, "destination": { "node": "github-integration" } }
      }
    },
    {
      "unique-id": "remote-to-sessions",
      "description": "Remote requests of one project",
      "relationship-type": {
        "connects": { "source": { "node": "remote-worker" }, "destination": { "node": "project-sessions" } }
      }
    },
    {
      "unique-id": "remote-to-relay",
      "description": "Worker connection",
      "protocol": "WebSocket",
      "relationship-type": {
        "connects": { "source": { "node": "remote-worker" }, "destination": { "node": "relay" } }
      }
    },
    {
      "unique-id": "foundation-to-repository",
      "description": "All disk access",
      "relationship-type": {
        "connects": { "source": { "node": "foundation" }, "destination": { "node": "repository" } }
      }
    },
    {
      "unique-id": "authoring-to-foundation",
      "description": "Saves tasks and proposals",
      "relationship-type": {
        "connects": { "source": { "node": "authoring" }, "destination": { "node": "foundation" } }
      }
    }
  ],
  "flows": [
    {
      "unique-id": "discuss-a-task",
      "name": "Discuss a task with an agent",
      "description": "The author asks the agent about a task, and accepts the edits that the agent proposes.",
      "transitions": [
        { "relationship-unique-id": "author-uses-surfaces", "sequence-number": 1, "description": "The author types @critic in a comment." },
        { "relationship-unique-id": "surfaces-to-sessions", "sequence-number": 2, "description": "The window sends the comment to the session of its project." },
        { "relationship-unique-id": "sessions-to-authoring", "sequence-number": 3, "description": "The comment is added to the discussion." },
        { "relationship-unique-id": "authoring-to-discussion", "sequence-number": 4, "description": "The discussion engine starts a turn for the agent." },
        { "relationship-unique-id": "discussion-to-knowledge", "sequence-number": 5, "description": "The agent reads its memory, and searches the specifications and skills." },
        { "relationship-unique-id": "discussion-to-provider", "sequence-number": 6, "description": "The model writes the answer and a proposal." },
        { "relationship-unique-id": "authoring-to-discussion", "sequence-number": 7, "description": "The proposal returns to the task.", "direction": "destination-to-source" },
        { "relationship-unique-id": "authoring-to-foundation", "sequence-number": 8, "description": "The author accepts a hunk, and the task and its history are saved." }
      ]
    },
    {
      "unique-id": "hld-to-released-work",
      "name": "HLD to released work",
      "description": "The author and agents turn the HLD into approved tasks, and coding agents build them. The author decides at each gate.",
      "transitions": [
        { "relationship-unique-id": "author-uses-surfaces", "sequence-number": 1, "description": "The author opens the Dashboard and asks a planning agent to decompose the HLD." },
        { "relationship-unique-id": "surfaces-to-sessions", "sequence-number": 2, "description": "The window sends the request to the session of its project." },
        { "relationship-unique-id": "sessions-to-factory", "sequence-number": 3, "description": "The Factory orchestrator takes the request." },
        { "relationship-unique-id": "factory-to-discussion", "sequence-number": 4, "description": "A planning agent proposes releases, milestones, and features from the HLD. The author approves each feature." },
        { "relationship-unique-id": "factory-to-delivery", "sequence-number": 5, "description": "The approved roadmap is saved in the plan of the project." },
        { "relationship-unique-id": "factory-to-openspec", "sequence-number": 6, "description": "An agent and the author shape the tasks of each feature. One action of the author adds them to the plan and approves them." },
        { "relationship-unique-id": "factory-to-graduation", "sequence-number": 7, "description": "The Factory starts the approved runs as the autonomy level allows." },
        { "relationship-unique-id": "graduation-to-streams", "sequence-number": 8, "description": "After a ready review, the core commits on the task branch. The author decides the merge." }
      ]
    },
    {
      "unique-id": "drive-the-factory-with-the-agent",
      "name": "Drive the Factory with the agent",
      "description": "The author asks Gerald on the Dashboard to add a defect to the work queue. The agent only proposes, and the author decides.",
      "transitions": [
        { "relationship-unique-id": "author-uses-surfaces", "sequence-number": 1, "description": "The author asks Gerald on the Dashboard to add a defect." },
        { "relationship-unique-id": "surfaces-to-sessions", "sequence-number": 2, "description": "The window sends the request to the session of its project." },
        { "relationship-unique-id": "sessions-to-factory", "sequence-number": 3, "description": "The Factory orchestrator takes the request." },
        { "relationship-unique-id": "factory-to-discussion", "sequence-number": 4, "description": "Gerald proposes the new item and its place in the queue. It has no tool to approve or to start a run." },
        { "relationship-unique-id": "factory-to-delivery", "sequence-number": 5, "description": "The author accepts the proposal. The item enters the plan as proposed, with its edges and priority, and it still needs approval before a run." }
      ]
    }
  ]
}
```

### The main path of value

All the capabilities serve two connected paths. The Factory path goes from the HLD to released work (see the Factory capability). The single-task path, shown here, goes from one idea to a pull request. The Factory repeats the single-task path for each task. Each stage keeps its data, so the author can stop and continue later.

```mermaid
flowchart TD
    task["1. Task<br/>one Markdown text"]
    discuss["2. Discussion<br/>the agent asks and proposes"]
    run["3. Implementation run<br/>work turn, review turn, then proof"]
    stream["4. Work stream<br/>branch and working copy"]
    merge{"5. Merge into<br/>the base branch"}
    mergerun["Merge run<br/>an agent resolves conflicts"]
    base["Base branch"]
    pr["Pull request"]
    issue["GitHub issue<br/>for an agent outside Synthesis"]

    task --> discuss
    discuss -- "author accepts or rejects" --> task
    task -- "Implement" --> run
    run -- "revise" --> run
    run -- "ready: commit" --> stream
    stream --> merge
    merge -- "no conflict" --> base
    merge -- "conflict" --> mergerun
    mergerun -- "ready: apply" --> base
    base -. "update the stream" .-> stream
    base --> pr
    task -. "Publish" .-> issue
```

<!-- %% -->
## Capabilities

Each capability starts with its value for the customer. Then it lists its features. Each feature states one design decision. The detailed behavior, the rules of the UI, and the acceptance criteria belong to the specifications. The architecture notes name the main parts.

### Factory

**Value:** the author drives a whole product from one design. The author and agents write the HLD, which states the target state. The Factory decomposes the HLD into features, and each feature into tasks. Coding agents turn the tasks into reviewed commits. The author approves the work before agents start, and decides at each gate. The Factory works as a conveyor that can run for months: work can enter from anywhere, wait on the shelf, or go at once. The author gets the speed of unattended agents and keeps control.

The Factory is the lead capability. It is built on the other capabilities. It adds no second source of truth and no separate way to work. It uses the same tasks, discussions, plans, runs, and work streams, with the same rules.

**The work hierarchy:**

- A **release** is a logical unit of delivery. It holds one or more milestones. It can also hold defects.
- A **milestone** holds one or more features. It can also hold defects.
- A **feature** holds one or more tasks.
- A **task** is one job for a coding agent. Its text says what the system must do.
- A **defect** is a fix that belongs to a release or to a milestone. It is planned and run like a task.

**The stages:**

1. **Define.** The author and agents write the HLD.
2. **Decompose.** A planning agent proposes releases, milestones, and features. The author approves each feature.
3. **Plan.** An agent and the author shape the tasks of each feature. When the author agrees with the scope, one action adds them to the plan and approves them.
4. **Build.** Coding agents implement the approved tasks in runs, in parallel where the plan allows.
5. **Integrate.** The task branches merge into the base branch. The author decides each merge, or lets the Factory merge what is green (FA-18).
6. **Release.** A release is complete when all its milestones and defects are done.
7. **Reconcile.** After a merge, an agent compares the delivered work with the HLD and proposes updates to the HLD or to the plan. The author decides.

- **FA-1 HLD.** The HLD is one or more documents in the repository, for example one for each component. The author and agents edit it in a discussion, and the agent makes a document that does not exist yet. An agent proposes hunks, and the author decides each one, as in any discussion. Each feature of the HLD has a stable ID. The author chooses it, or Synthesis gives the next free one when the author asks to plan the text.
  - **Hidden IDs.** The ID can stand in the title, or in a Markdown comment that the IDE does not show. The text then reads as plain prose, and the outline of the HLD shows the ID.
  - **HLD tree.** The author names the HLD files of a project in the project settings. A small project has one file. A larger project can have one program HLD and one HLD for each component. The author decides how to frame the work. A feature ID is unique in all the HLD files of the project.
- **FA-2 Roadmap from the HLD.** A planning agent proposes releases, milestones, and features from the HLD. Each item cites the HLD feature that it delivers. The author decides each item. A planning agent reads the HLD, the specifications, and the plan. It has no access to the source code, and it only proposes.
  - **Release.** A release is a group of milestones in the plan. The UI shows it as a label above its milestones. It adds no new kind of plan item.
  - **Stories.** A feature ticket can hold stories, scenarios, and acceptance criteria. The planning agent writes them when it proposes a feature. The author can use any other form that is understandable. The text stays where the tracker keeps the text of the feature: in a file in Git for a Flow plan, and in the issue body for a GitHub Project.
- **FA-3 Feature approval.** The author approves each feature, before its tasks are in the plan or in the action that adds them (FA-4). On a GitHub plan, the Ready status that the author sets in Synthesis is that approval, and an approval sets the Ready status. A feature that is not approved gets no runs. One **Go** can approve a feature together with its tasks (FA-5).
- **FA-4 Tasks of a feature.** For each feature, an agent and the author plan the tasks, usually one to three. The agent proposes as few as the work allows. The author and the agent shape them, one by one and as a set, before they are in the plan. When the author agrees with the scope, one action adds the tasks to the plan, sets their order, and approves them. It also approves a feature that is not approved yet, and it says so first. The text of a task is an OpenSpec change when OpenSpec mode is on, and a Markdown text otherwise. In a tracker, the plan item of the task is, for example, a GitHub issue. A task states what the system must do and which qualities it must have, not how to build it. The implementation agent plans the low-level work in its work turn. The author approves each task, also by the Ready status as in FA-3. No run starts without an approved task. An agent can check that the tasks of a feature cover its whole ticket (FA-19).
  - **Package.** An agent can propose a new feature and its tasks, with their order, as one package. A defect and its one task are a package too. The author reads it on one page, changes any part, and decides it as a whole or part by part.
- **FA-5 Autonomy levels.** The author sets the autonomy level for a project, and can set it for a milestone, a feature, or a task. The nearest level applies. At each level, the author approves each feature and each task, and answers the questions of agents. The level controls only how approved work starts:
  - **Step by step.** The author starts each run. This is the default.
  - **Batch.** The author starts a group of approved tasks with one decision. The decision shows the spend so far, the limit, the concurrency, the pass budget, and the overlaps.
  - **Run to the next gate.** An approved task starts when the work that blocks it is done. The Factory stops at the next gate.
  - **Go.** One decision of the author on a package, a feature, a milestone, a release, or a selection. It approves exactly the items that the author sees, adds their tasks to the plan, and runs them to the next gate. An item that enters the scope later is not approved. The separate approvals stay available.
- **FA-6 Parallel implementation.** The Factory runs approved tasks as implementation runs. Tasks that no edge orders and that change different areas run in parallel, each on its own branch. A task waits for the tasks that block it. The overlap analysis shows file conflicts before the author starts a batch. Each run keeps its work and review passes.
- **FA-7 Decision inbox.** One list shows everything that waits for the author: HLD hunks, features with their tasks, queue proposals of the agent, follow-ups, the differences of a drift check (FA-22), run questions, failed runs, the cost gate, and merges. The list puts first what blocks work. One feature is one item, from its approval to its start. Each item is a card in the Dashboard conversation (FA-14) with the facts that the decision needs, and the author decides on it with a click. A decision that needs more room opens the place where the work is. A reminder is not a decision, so it is not in the list.
  - **Recommendations.** A small decision that the author can undo shows a recommended answer and its reason. The author can accept all recommendations at once and take out the exceptions. The approval of work, a merge, a run question, a failure, and the cost gate are never in this set.
  - **Where.** The author decides from the desktop or from the phone.
- **FA-8 Failures.** When a run fails, or its review does not end inside the pass budget, the run stops and asks the author. The failed task goes to the decision inbox. Tasks that depend on it wait. Other runs continue. The author can answer, restart the run, re-plan the task, or amend the HLD.
- **FA-9 Traceability and reconciliation.** Each HLD feature links to its roadmap items, tasks, runs, and commits. The HLD changes often, so the Factory keeps a gap analysis up to date: the HLD features that have no plan item and no specification, the features whose text changed after their plan items were made, and the specifications that name no HLD feature. A specification names the HLD features that it states. The gap analysis is a reminder on the Dashboard. An HLD change does not pause the work and does not block an item. The author decides what to re-plan. The Reconcile stage keeps the HLD true to the delivered work. A drift check finds what moved apart all the same (FA-22).
- **FA-10 Cost and limits.** The Factory shows no forecast. It reports the spend that is known: tokens always, and money where the vendor reports it. A live view shows the spend against the limit. The run limits of the project apply. The author can set a cost limit for a milestone or a release, in money, in tokens, or in both. The Factory checks the limit after each turn. At the first limit that is reached, it pauses new runs and asks the author. Runs in flight continue. The author can also pause all new runs at any time.
- **FA-11 Factory on the Dashboard.** The Factory has no tab of its own. The Dashboard is the first tab of a project, and its page is the conversation of the author with the default agent (FA-14). One line on top shows the way from the HLD through each milestone to the last release, with one mark for each task: merged, with the author, with an agent, waiting, failed, or not started. The goal of the author stands above it. A document, a feature, a milestone, or the list of what waits opens beside the conversation when it is needed. The autonomy level, the spend with its limit, and the pause are in the menu of the line. The Map tab, the Runs panel, and the Tasks panel show the same work in more detail. A Factory in a background project keeps working, like each background project.
  - **Brief.** The brief answers the question "where are we?". It shows what changed since the last visit of the author, what runs, what waits for the author, what is stuck and why, and what comes next. The core makes it from data, with no AI. It also shows the work that merged outside the Factory, so the plan can follow it, and what the agent did alone (FA-20). The Dashboard shows it after each pause of the author. An external agent reads the same brief (KN-6).
  - **Focus.** The author keeps the short-term goals of the project in one short text. An agent can propose a new text. Each Factory agent reads it. The focus changes no order and blocks nothing.
- **FA-12 Roadmap in the tracker of the project.** The roadmap is the delivery plan. The author chooses its home for each project: a GitHub Project, or the project itself. A plan in the project lives on the `synthesis` branch, and each change of it is committed there with no act of the author and with no change of a code branch. A tracker such as Jira or Linear needs only one adapter. The Factory works in the same way with each tracker.
- **FA-13 Work queue.** Each milestone on the Dashboard opens its work queue: the features, tasks, and defects, with their state. One view shows who has each task: the author, an agent, or other work that must end first. The other view shows the order. The queue is a view of the delivery plan. It is not a second list. An agent proposes the order from the requirements of the features, and the author decides each dependency edge.
  - **Order.** Dependency edges set the order. A priority breaks ties. Edges and priorities are in the shared plan, so each member of the team sees the same queue. A plan in the project stores the priority as a field of the item. A GitHub Project stores it in its `Priority` field where the Project has one, and in a `priority:` label otherwise; the edges are blocked-by relations.
  - **Rearrange.** The author moves items, edges, and priorities. The queue shows the effect of a move before the author confirms it, including new overlaps. A change of order keeps the approval of an item. A change of scope resets it.
  - **Views.** Compact lanes are the default view. The full Flow graph is optional. The lanes are also the phone view.
  - **Shelf.** The author can put a plan item or an HLD feature on the shelf, with a note and a date to look at it again. An item on the shelf starts nothing, asks for nothing, and is not a gap. It keeps its approval. The team shares the shelf.
  - **Other projects.** An item can wait for an issue of another repository. The queue shows that issue, and the item starts only when the issue is closed.
  - **Consistency.** An edit names the revision of the plan that the author saw. A stale edit is refused.
- **FA-14 One conversation.** The Dashboard is one conversation of the author with the default agent, for the full life of the project. The author shapes the design, plans, drives the Factory, and decides there, in text or by voice. Each Factory surface and each document also has threads of its own (DR-3). The same agent answers in them, and they are a part of its memory (KN-7).
  - **Topics.** The agent gives each part of the conversation a topic, and keeps the topic open until the expected decision is made. It brings an open topic back when the work needs it. A topic is a label and no thread. The author never manages topics.
  - **Memory line.** Marks beside the conversation show each day, each decision of the author on any surface, and each open question. A click goes back to that moment. After a pause of some hours, the earlier messages stand behind one line until the author opens them.
  - **Documents.** The author asks for a change of a document in the conversation. The edits show in the document beside it, text and diagrams together, and as a list in the conversation. A comment changes the same edit. After the author accepts, the agent says what does not fit any more.
  - **Role slots.** The Dashboard, planning, reconcile, and architecture are role slots. The default agent (DR-2) fills each slot. The author can assign another agent persona to a slot later. One agent is enough. The IDE loads the skill of each surface for the agent. It supports agent groups and skills (KN-2), like each other agent.
  - **Limits.** The agent follows the tools-only rules. It has no access to the source code and no shell. It reads the HLD, the specifications, the plan, the state of the runs, and the spend.
  - **Tools.** The tools of the agent are the Factory operations that the desktop and the phone use. A write tool only makes a proposal. One exception is pause: pause only lowers risk, so the agent can pause new runs with no confirmation. A second one is a drift check that the author asked for: it changes nothing (FA-22). The other exceptions are the actions of FA-20. Only the author can resume. The agent has no tool to approve, to give a Go, to start a run, to set the autonomy level or the merge rule, to raise a limit, to merge, or to write to a main branch.
  - **Decisions.** The author accepts, rejects, or discusses each proposal, as for a hunk (DR-4). A command such as "start the batch" needs the confirmation of the author, by click or by voice (VO-2). The agent never decides on scope, a start, or a merge.
  - **Data.** The conversation stays on the machine. The team sees only the results in the plan. The tokens of the agent count in the spend view (FA-10). Text from a tracker is not trusted.
- **FA-15 Ad-hoc work.** The author can add a feature, a task, or a defect at any time and from any place: the queue, the conversation, a note, a task, an external agent, or the HLD. For example, the author adds a sentence to the HLD and asks an agent to plan it. The agent answers with one package (FA-4). The author can also give the agent a ticket that exists on GitHub: a feature, a defect, or a task. The agent reads it, asks what is open, and takes the ticket itself into the plan, so no second ticket is made. It settles the expected behavior of a defect before it proposes the repair. The pull request of the work closes the ticket. Work from outside the application enters as a request (FA-21). A new item enters as proposed. It passes the same gates as other work (FA-3, FA-4). A defect names a release or a milestone. An item that cites no HLD feature is marked **off-HLD**, and the Reconcile stage checks it (FA-9).
- **FA-16 Who orchestrates.** One Factory orchestrator drives delivery. It is deterministic code in the core. It is not an AI agent.
  - **Eligibility.** The orchestrator owns eligibility. Approval, dependency edges, the autonomy level, and the cost gate decide which approved task may start, and when. It never runs an agent.
  - **Execution.** The implementation engine owns how a run executes: the run queue, the state machine, the passes, and the checkpoints. The executor is the only part that starts an agent and the only owner of isolation. The orchestrator makes a run eligible when a run can work at once, and the queue starts it. So an item that waits for a free slot can still change its place, its text, or its hold.
  - **State.** The orchestrator keeps its state on disk. After a restart, it reads the state of the runs and continues. Each action is a core operation, so the desktop, the phone, and the agent call the same operations (FA-14).
  - **Where it runs.** The orchestrator runs in the core of the IDE. Each project has one orchestrator and one decision maker at a time. While the IDE is closed, no new run starts, and the Factory waits. A headless worker on the Synthesis server can host the same orchestrator, so the work continues while the author is away. The worker takes the project over from the IDE. It does not run beside the IDE. It uses the same gates, the same operations, and the same rules.
- **FA-17 Agents for each role.** The Factory uses five roles: planning, implementation, review, proof, and merge. The proof role makes the proof of delivery (GR-7). By default, it uses the implementation profile. An agent profile fills a role. A profile names the backend, the model, and the effort level.
  - **Choice.** The author sets the default profiles for a project. The author can override them for a milestone and for one task. A new project gets a default pairing, so the author makes no choice to start. A change of profile after approval keeps the approval and adds no gate.
  - **Backends.** A profile can name a CLI backend or a protocol agent (GR-6). Credentials stay in the global settings. The project stores only the choice.
  - **Warnings.** The review role can use the same vendor and model as the implementation role. The UI then shows a visible warning. A backend that cannot fill a role is shown as unavailable, with a fix action.
  - **Visibility.** Each queue item and each run shows its implementation agent and its review agents. The decision inbox shows which agent asked. The Go window shows the mix of profiles and the spend so far (FA-10).
- **FA-18 Branch for each task.** In the Factory, each task runs on its own branch and its own worktree. A task starts from the base branch after the tasks that block it are merged. When the task is done, the Factory merges its branch into the base branch, and then it moves on. This keeps the number of open branches small. A conflict starts a merge run (ST-3). Work streams (ST-1) serve single-task work outside the Factory, and the Factory does not use them.
  - **Merge rule.** The author sets the rule for a project, and can set another one for a feature. **Ask me** is the default: the author decides each merge. With **Merge when green**, code of the core merges a pull request that is green. An agent never merges.
  - **Green.** The review is ready, the checks exist and pass, no behavior is unclear, no reviewer asks for changes, and the head is the commit that Synthesis pushed. A pull request that is not green goes to the author with the reason.
- **FA-19 Task coverage check.** A planning agent compares the tasks of a feature with the whole feature ticket, and tells the author if the tasks are enough.
  - **Input.** The agent reads the whole feature ticket where the tracker keeps it (FA-2), and uses all of its text. It also reads the text of each task of the feature, in the plan and not in the plan. It has no access to the source code.
  - **Result.** The Factory makes a list of requirements from the ticket, for example its scenarios and its acceptance criteria, and the agent adds the ones that it finds in free text. The agent answers each one: a task covers it, a specification states it already, or nothing covers it. The Factory computes the result, so a requirement with no answer is never reported as covered. The result lists each requirement that is not covered, and each task that serves none of them. For each gap, it proposes a new task or a change to a task. The author decides each proposal, as for any other proposal (DR-4).
  - **When it runs.** The author asks for it, or asks the agent (FA-14). The Factory marks the result as old when the text of the feature or a task changes, so the author sees that a new check is needed.
  - **Not a gate.** The result is advice. It does not block an approval, and it does not approve or start anything. The author can approve a feature with open gaps.
  - **Any form of ticket.** The author writes a ticket in any form. A ticket is good when it is understandable and agrees with the HLD. Stories, scenarios, and acceptance criteria help, and nothing requires them. The agent can offer to improve a ticket. The author takes the offer or not, and the check works in both cases.
  - **Where the author sees it.** The result shows on the feature view and on the task approval tab of the feature, and as a reminder on the Dashboard. It adds no blocking item to the decision inbox.
- **FA-20 Maintainer.** The agent of the Dashboard conversation (FA-14) also keeps the approved work moving. Maintainer is the name of this work, and no text of the application uses it. This is a part of its work and not an agent of its own: the default agent does it, unless the author chose another one. It watches the whole floor and each run of the Factory. It looks at how the work goes, and not at the quality of the code: the review role does that. It is no gate, and no work waits for it.
  - **Wake-up.** The Maintainer answers the author, and it also wakes on events: a run that makes no progress, repeats a failure, does not converge, costs far more than other runs, or stops; a merge while approved work waits; and an item that is stuck. Code of the core finds the events from data. The author switches this on for a project.
  - **Actions.** It can send a message to a running agent, restart a turn that is stuck, hold a task until another one merges, and pause new runs. Each action is easy to undo. Everything else is a proposal: the order, a new or changed task, an HLD hunk, and a start.
  - **Limits.** Code sets the limits, not the prompt. A run gets a small number of actions, and then the Maintainer asks the author. It never approves, gives a Go, starts, discards, merges, resumes, raises a limit, answers a run question, or grants a permission. A running agent sees that a message comes from the Maintainer and is no decision of the author.
  - **Record.** The brief and the run show each action with its reason. The author can release a hold at any time. The tokens count in the spend view (FA-10).
- **FA-21 Intake.** Work can start outside the application and still take the way of the Factory. A person describes a job in another tool, for example to Claude Code, and that tool sends it as a request. The job is then designed, planned, reviewed, and traced as each other one, and not built at once with no plan.
  - **Request.** A request is free text, like a ticket: what must change, and why. The planning agent compares it with the HLD, the specifications, and the plan, and answers with one package (FA-4). Where the work exists already, it says so.
  - **Questions.** The agent asks what the project does not answer. The person answers in the tool that sent the request, or the author answers in the application. An answer is no approval.
  - **Decision.** The author gives the Go in the application, as for all work. The tool that sent the request reads the state, up to the merge.
  - **Sources.** An external agent is the first source (KN-6). A ticket of a tracker, such as Jira, GitHub, or Linear, can be a source with one adapter: the author selects the ticket. A comment on a ticket starts nothing and reaches no agent.
- **FA-22 Drift check.** The HLD holds the vision of the author. It becomes features with requirements and scenarios, and an implementation agent then writes the specifications, the code, and the tests. With time these move apart. The author asks in plain words if something is still true, for one subject or for the whole project. The check finds the differences, and the author decides which side is right. Then the text or the code follows. The check also says what nobody is going to do: a promise of a closed feature that was never built, a promise that no task holds, and an important behavior with no test.
  - **Two areas.** The default agent compares the HLD and the features with the specifications itself, and gives parts of a large comparison to sub-agents. A coding agent compares the HLD and the specifications with the code and the tests, as a job of its own. Both give the same kind of result, and the author decides it in the same place.
  - **Request and result.** The default agent (FA-14) writes the request in natural language, so a check can have each scope. The result is structured, so that the application can check it, sort it, and bring it to the author. Each difference quotes what each side says.
  - **What it needs.** The differences are sorted by what they need from the author. Old text: the author decided something newer, and one act confirms all of it. Missing work: the HLD or a feature promises it, and the author builds it or drops it. A missing test stands with it, as a suggestion. Your call: no decision explains the difference, and the author answers one question at a time, with what follows from each answer. Small corrections: they touch no text of the design and do no harm, and the author confirms them together. The application proves that a newer decision exists before it calls a text old.
  - **A limited set.** One check gives at most 100 differences and starts with what can do the most harm. A follow-up check goes on where it stopped, against the corrected HLD. What was not checked is always visible.
  - **After the decision.** An edit of the HLD is written with the decision. The work of all decisions becomes one proposal with as few tasks as possible, and the author gives one Go (FA-5).
  - **Limits.** A check changes nothing, blocks nothing, and is no gate. It waits for other runs. The check of the code reads it in the sandbox of a run (GR-3), and the agent of the conversation does not. The author chooses the agent, the model, and the effort for this job.
- **FA-23 Onboarding of an existing project.** A project can have a document that states its target state, and tickets, before it uses the Factory. The HLD outline is then empty, and no ticket cites an HLD feature. The agent sees this case, also when the author does not name it, and leads the author through it.
  - **Features.** The author selects for each document how much the agent can change: structure and IDs only, or a rewrite into the full HLD form. With structure and IDs only, the meaning and the sentences stay, and the agent names each part that it cannot make a feature. The author decides each edit. An existing ID never changes.
  - **Tickets.** After the author accepts the features, the agent offers to connect the tickets to them. The author decides each link. A ticket that is not in the plan enters it from the ticket, so no second ticket is made. The agent reports the features with no ticket and the tickets with no feature.
  - **Built work.** A feature with no ticket can be built already. Before the agent proposes it as new work, it says so and offers a drift check of the code (FA-22).

**Architecture:** a Factory orchestrator in the core, above the implementation engine and the delivery, authoring, OpenSpec, and discussion modules. It keeps the link between each HLD feature, roadmap item, task, run, and task branch, and it keeps the autonomy settings. Its state is on disk and survives a restart, like the state of a run. Each Factory operation is a core operation, so the phone calls the same operation as the desktop. Planning agents use the discussion engine with the same tools-only rules. The work queue is a view of the plan, and the Dashboard conversation is a project-level discussion with Factory operations as its tools.

```mermaid
flowchart LR
    define["1. Define<br/>author and agents write the HLD"]
    decompose["2. Decompose<br/>releases, milestones, features"]
    gateF{"Author approves<br/>each feature"}
    plan["3. Plan<br/>tasks of each feature"]
    gateC{"Author approves<br/>each task"}
    build["4. Build<br/>runs, in parallel where possible"]
    integrate{"5. Integrate<br/>author decides, or the merge rule"}
    release["6. Release<br/>all milestones and defects done"]
    reconcile["7. Reconcile<br/>compare the work with the HLD"]
    inbox["Decision inbox<br/>answer, restart, re-plan, or amend the HLD"]

    define --> decompose
    decompose --> gateF
    gateF --> plan
    plan --> gateC
    gateC --> build
    build --> integrate
    integrate --> release
    release --> reconcile
    reconcile -. "proposes updates" .-> define
    build -- "run fails or review does not end" --> inbox
    inbox --> build
```

### WS: Project workspace

**Value:** the author opens a repository, moves between its worktrees, and finds each artifact by its type. With several projects open, each project keeps its own state and its work continues in the background.

- **WS-1 Open a project.** The author opens a recent project, a folder on disk, a Git URL, or a new project. The application clones a Git URL into a new folder.
- **WS-2 Worktrees and branches.** One worktree of the repository is the content root at a time. The author changes the worktree or the branch from the top chrome.
- **WS-3 Typed artifacts.** The Project panel shows the files of the project as a tree. Each file has a type: Skill, Agent, Prompt, Spec, Flow, Architecture, Instructions, Scenario, Scratchpad, or Document. The author can change the type.
- **WS-4 Editor.** One editor for Markdown and source files, with a rich mode and a source mode, Mermaid and CALM diagrams, find and replace, and protection against a change on disk.
- **WS-5 Universal search.** One search box on each screen. The Semantic mode ranks specifications, documents, and tasks by relevance, and the GitHub tickets when the author turned ticket search on. The literal modes match the text of each file.
- **WS-6 Dashboard.** The Dashboard is the first tab of a project, and it is always there. It is the conversation with the default agent, with the state of the project on top (FA-11, FA-14). For a new project with no HLD, the same page helps the author to write the first one. After a pause it shows what changed, what is still open, and the due reminders. Recent edits, tasks, runs, and Git work have their own panels.
- **WS-7 Several projects open.** Each open project is one OS window, and a project opens in one window only. When the author selects another project, the application asks whether to use this window or a new one.
- **WS-8 Background projects.** A project in a window that is not in front continues its agent turns, runs, file watching, and indexing. When it needs the author, it tells the author through its tab and an OS notification.
- **WS-9 Close one project.** The author closes one project at a time. The application saves pending changes first, and it asks for confirmation if a run is active.

**Architecture:** project storage, worktree context, artifact scanning, and search in the core. Each open project has its own session in the core, and each event goes only to the window of its project (WS-7 to WS-9). Settings stay one child window, and its Project group edits the project of the window that opened it.

```mermaid
flowchart TD
    pick["Author selects project B<br/>in the switcher"] --> open{"Is B open<br/>in a window?"}
    open -- "yes" --> focus["Show the window of B"]
    open -- "no" --> ask{"This tab<br/>or New tab?"}
    ask -- "This tab" --> save["Save pending changes of A"]
    save --> replace["B replaces A<br/>in this window"]
    ask -- "New tab" --> new["Open B in a new window<br/>A keeps working"]
```

### DR: Tasks and discussions

**Value:** the author makes a task correct before any code exists. Agents ask questions and propose edits. Only the author changes the text.

- **DR-1 Tasks.** The text of a task is one Markdown document in `.synthesis/drafts/` of the `synthesis` branch, with its images. The author files tasks in folders. A task stays on the machine until the author accepts an edit of an agent, publishes it, starts a run from it, changes its status, or shares it. Then the application commits it to that branch and pushes it. It makes no commit on a code branch for a task. Where two people change the same thing on the `synthesis` branch, the shared version stays in use, the other one waits, and the author decides in the conflict panel. Gerald suggests an answer with a reason. This covers everything that the branch holds.
- **DR-2 Agents.** One agent is always there: **Gerald**, the default agent. It answers each comment that names nobody, on every surface, and it is the same agent everywhere: it knows the project, loads the skills that the work needs (KN-2), and remembers (KN-7). The author can add more agent personas and call one with its nickname. An agent has a nickname, a title, a model, and optional instructions. A Project agent is shared through the repository. A Personal agent is on the machine of the author and works in each project. With the agent group switch on, a message to `@all` or to several agents is answered as a group.
- **DR-3 Discussions.** A discussion is about a passage, a file, a task, a note, a surface of the Factory, or the project as a whole (FA-14). The default agent answers each comment. The author can call another agent with its nickname, or send a comment that asks for no answer. The Comments panel lists each active and resolved discussion.
- **DR-4 Proposals in the text.** An agent proposes hunks to a task, a prompt, or a project document. The author accepts, rejects, corrects, or discusses each hunk in the text that it changes. Synthesis says where an accepted hunk goes, for example to the branch of the task that needs it, and the author can select another branch. An agent also proposes changes to the fields of a plan item, and the author decides them in the discussion of that item.
- **DR-5 Question sets.** An agent asks a set of multiple-choice questions at once. The author answers them one by one.
- **DR-6 Decompose a task.** An agent proposes new tasks that replace a large task, one at a time. The application makes nothing until the author accepts.
- **DR-7 History and cost.** Each accepted proposal saves a version of the task. The Information view shows the time, the agent turns, and the tokens that the task used.
- **DR-8 Notes.** A short note on an artifact, a Flow, or the project. Notes are committed, and agents can search them.

**Architecture:** task storage, comments storage, agent registry, agent conversations, and the conversation loop in the core. The conversation loop calls the AI API provider directly and lends the model a fixed set of tools.

```mermaid
sequenceDiagram
    actor A as Author
    participant UI as Synthesis UI
    participant C as Discussion engine
    participant T as Model tools
    participant P as AI API provider

    A->>UI: Comment with @critic or @all
    UI->>C: Dispatch agent turn
    C->>P: Prompt, task, and conversation
    loop Until the model answers
        P-->>C: Tool call
        C->>T: Search specs, tasks, notes, skills, documents, MCP
        T-->>C: Result
        C->>P: Tool result
    end
    P-->>C: Answer and proposed hunks
    C-->>UI: Agent comment and proposal
    UI-->>A: Hunks shown in the text of the task
    A->>UI: Accept, reject, or discuss each hunk
    UI->>C: Decision
    Note over C: An accepted hunk saves a new version<br/>of the task in its history
```

### KN: Knowledge for agents

**Value:** agents answer from the decisions of the project and from current sources, not from what the model remembers.

- **KN-1 Ranked search.** Agents rank the specifications, tasks, notes, skills, and documents of the project. With ticket search on, they also rank all GitHub tickets of the repository. BM25 indexes work offline. An optional vector index makes the ranking better.
- **KN-2 Skills.** Agents find and load built-in skills, the skills of `.synthesis/skills/`, and the skills of the agent ecosystems in the project. The application loads the skill of the surface where the author works, and shows the agent a list of the others.
- **KN-3 Reference documents.** The author selects PDF, Markdown, and text files from any place on the machine. Agents search and read them. The application never changes them.
- **KN-4 Web search and fetch.** On OpenRouter, agents search the web and read pages through the tools of the provider.
- **KN-5 MCP servers.** A project connects to MCP servers, and each discussion agent of the project can use their tools. A local command must be trusted before it runs.
- **KN-6 One tool server.** The application serves its own tools and skills through one MCP server. Each agent uses this one integration point: the discussion agents, the agents of the runs, and an external harness such as Claude Code.
  - **External agents.** The author connects an external harness to one project and can remove the connection at any time. The harness runs on the same machine, and the project must be open.
  - **Limits.** An external agent is a way in for work and no agent of the project. It can send a request, answer the questions about it, read its state (FA-21), and read the brief (FA-11). It has no other tool of the application: it proposes nothing, decides nothing, and acts on no run.
- **KN-7 Memory.** The default agent remembers what must outlive a discussion: what the author prefers, what the author decided, and facts that no document states. It also knows the recent work in other discussions, and it learns how to work better.
  - **Add and forget.** The agent adds an entry when the author asks for it, corrects it, or decides something that matters later. A new entry replaces the ones that it makes untrue. An entry whose source changed is checked before it is used, and an entry that is out of date is retired. "Forget this" erases an entry for good.
  - **Dreaming.** When nobody works with it, the agent goes over what happened since the last time: talks, decisions of the author, and the results of its own actions. It saves, merges, and corrects entries, and it gives itself rules for its own work. It does this alone, at a time that it sets, with a cheaper model where the author selects one. It can change only its own memory. A rule needs words of the author, a decision, or a result as its evidence, and never a document alone.
  - **Control.** A discussion shows each change of memory, with an undo. The Dashboard shows what a dream changed and why. The settings show the whole memory. Memory stays on the machine, except for a file that the author exports.
  - **Names.** The memory is not anonymous. Each entry names the people who said or decided it, the agent that saved it, and who checked it. A person is a GitHub account, and an agent has its own unique identity. An entry that a person checked counts more than one that nobody checked.
  - **Exchange.** The author can export the memory to a file in the Open Knowledge Format (OKF) and import one, with a preview and an undo. The names of an imported file are shown as claims of that file.
  - **One owner.** Each memory belongs to one agent, which a unique identity names and not its nickname. No agent reads the memory of another one. Gerald is the only agent with a memory, and an external harness reads none. A project that moves gives its memory to the Gerald of its new place.
  - **Modular.** Memory stands behind one contract, so another store or another way to rank can replace the one that is built in.

**Architecture:** BM25 indexes, the embeddings index, the skills registry, the memory with its local store, the Documents collection, the MCP connections, and the MCP server of the application in the core.

### VO: Voice

**Value:** the author speaks and decides on proposals with no keyboard. Each speech is a normal comment, so the discussion stays the record of the work.

- **VO-1 Talk in a discussion.** Push-to-talk or voice activity detection. The agent answers aloud.
- **VO-2 Decide by voice.** "Accept the second edit" makes the agent decide the hunk with the same rules as a click.
- **VO-3 Speech providers.** Realtime routes come first. HTTP routes serve the other servers. Local servers such as llama.cpp, vLLM, and Ollama also work.

**Architecture:** the WebView captures the microphone. The voice module of the core calls the provider.

### GR: Implementation

**Value:** a finished prompt becomes committed and reviewed work, with no supervision. A restart or a long question loses no work.

- **GR-1 Work and review passes.** An execution agent does the work. Then the review phase starts. One or more review agents can review in parallel. Each one runs in a new session. The review is `ready` only when each reviewer says `ready`. A `ready` review commits the result. A `revise` review starts the next pass, up to the pass budget of the project. A reviewer with the same vendor and model as the work agent shows a visible warning. The author can allow it.
  - **Behaviors.** A review can also list the behaviors that the task asks for, and say for each one if the work confirms it or if it is not clear. The author sees this list before the merge. The list is information. It changes no verdict and blocks nothing, and a task needs no special form for it.
- **GR-2 Questions to the author.** An agent that cannot decide stops the run in `awaiting_author`. The author answers in the run region, and the run continues from its checkpoint.
- **GR-3 Isolation.** Each agent turn runs in an isolated sandbox with minimum rights: a new Docker container for each turn, a Microsandbox microVM for a queue, or the dev container of the project. Git metadata is read-only. The host makes all commits.
- **GR-4 Watch a run.** The author sees the stage, the condition, and the passes of each run, the live agent output, and the log of each phase.
- **GR-5 Control a run.** Pause, continue, discard, and restart. Each project sets its concurrency limit, its time limits, and its pass budget.
- **GR-6 Agent backends.** Claude Code, Codex, and Mistral Vibe are the built-in backends, each in the image that the project names. A protocol agent (A2A or ACP) can fill a role too. Each backend is an adapter of one port, the implementation agent, and returns the same normalized result, so the run treats each backend in the same way (FA-17). A local place, such as a container or a microVM, matters only to a backend that runs locally. A new coding-agent CLI is one small adapter.
- **GR-7 Proof of delivery.** After a `ready` review, the run of a task, or the apply run of an OpenSpec change that came from a task, starts one more agent step: the proof step. The agent makes one self-contained HTML page that shows what changed and how the product behaves now. A person who does not read code understands it, and reads it in 5 to 7 minutes. Pictures of the before and the after carry the page: screenshots where the work changed the UI, and flowcharts or sequence diagrams where it changed a behavior. The page shows no diff and no code, because the diff view has them. The page needs no other file to open and loads no script. A dedicated skill guides the agent (KN-2). The step follows the rules of each other turn: it runs in the sandbox, it writes only in the working copy of its run, and the host stores the page. A run with no task, such as a direct run, has no proof step.
- **GR-8 Executors.** A project has a pool of executors: the machine that holds the project, SSH hosts, and virtual machines of a cloud provider. A run goes to the first executor that has room, so more runs work at the same time than one machine can carry. The runs of one stream stay on one executor. A provider of virtual machines has cost limits, and the application ends each machine that it made.
  - **Where it is kept.** The page is stored beside its task on the `synthesis` branch and is shared with the task, so it outlives the branch of the run and each teammate with that branch can open it. The task keeps the proof of its final successful run. When the project has GitHub Pages, the author can publish the page there. The author decides the publication, as for each write to a branch.
  - **Where the author sees it.** The task tab, the tab of the OpenSpec change, the run region, and the merge item of the decision inbox (FA-7) open the proof. The IDE shows the page in a restricted viewer that runs no script, because the page is agent output.
  - **For the author alone.** No agent receives the page. A reviewer forms its verdict from the work.
  - **Not a gate.** The proof is evidence for the author. It does not replace the review, and the verdict of the review does not depend on it. If the step fails, the work stays committed, the run shows that the proof is missing, and the author can start the step again.

**Architecture:** the run queue and state machine, the driver, and the executor in the core. The executor is the only part that starts an agent CLI.

```mermaid
sequenceDiagram
    actor A as Author
    participant Q as Run queue
    participant D as Run driver
    participant X as Executor
    participant W as Work sandbox
    participant R as Review sandbox
    participant P as Proof sandbox
    participant G as Git

    A->>Q: Implement (select a work stream)
    Q->>D: Start the earliest eligible run
    loop Each pass, up to the pass budget
        D->>X: Work turn
        X->>W: Start the agent, task on stdin
        W-->>X: Work finished
        D->>X: Review turn in a new session
        X->>R: Start the agent
        R-->>X: Verdict: ready or revise
        alt ready
            D->>G: Commit on the stream branch
        else revise
            D->>D: Start the next pass
        end
    end
    Note over D,P: After a ready review, one more step
    D->>X: Proof turn, guided by a skill
    X->>P: Start the agent
    P-->>X: One HTML page with the brief and the diff
    D->>G: Store the page beside its task on the synthesis branch
    D-->>A: OS notification: run completed
```

```mermaid
stateDiagram-v2
    [*] --> queued
    queued --> working: the queue starts the run
    working --> reviewing: the work is finished
    reviewing --> proving: ready, commit
    proving --> completed: the proof is saved, or the step fails
    reviewing --> working: revise, next pass
    working --> awaiting_author: the agent asks a question
    reviewing --> awaiting_author: the pass budget is spent
    awaiting_author --> working: the author answers
    working --> blocked: a condition stops the run
    blocked --> working: Continue
    working --> interrupted: pause, timeout, or shutdown
    proving --> interrupted: pause, timeout, or shutdown
    interrupted --> working: Continue
    completed --> [*]
```

The state diagram is simplified. A stopped run keeps its place in the queue. When it continues, it starts again at once from its checkpoint, in the phase where it stopped. The author can discard a run in each state except `completed` and `discarded`. A merge run, a pull run, or a PR summary run can also end in `failed`. A run that stops in `proving` continues at the proof step, not at the work step. A proof step that fails still ends in `completed`, and the run shows that the proof is missing (GR-7).

### ST: Work streams and Git

**Value:** many runs share one branch and never diverge. The author updates, merges, and opens a pull request with no terminal.

- **ST-1 Work streams.** A stream is a branch and a working copy that the application owns. Each run of a stream starts from the commit of the run before it. A temporary stream is merged and removed when its work is done.
- **ST-2 Update from the base.** The author brings a stream up to its base branch. An agent settles what Git cannot.
- **ST-3 Merge.** Git merges first. A conflict starts a merge run. After a `ready` review, the author selects a merge commit or uncommitted changes in the base worktree.
- **ST-4 Changes and history.** The Commits panel shows uncommitted and branch changes by artifact type. The Diff viewer and the History viewer show each change. The author restores an earlier version as a new commit.
- **ST-5 Remote work.** Push, fetch, and pull. A pull request window uses the run summary as the title and the description.
- **ST-6 Main branch guard.** The application asks one time for each branch and session before it writes to a main branch. Before that, it offers another place for the change: the branch of a task, a work stream, or another worktree.

**Architecture:** work streams, implementation rebase, changes, and Git in the core. All Git operations use libgit2. The application never starts the `git` command.

```mermaid
flowchart TD
    start["Author: Merge stream"] --> clean{"Both sides have<br/>no uncommitted changes?"}
    clean -- "no" --> stop["Refuse, and tell the author"]
    clean -- "yes" --> empty{"The stream has<br/>work to merge?"}
    empty -- "no" --> nothing["Nothing to merge"]
    empty -- "yes" --> openspec{"The stream holds an<br/>OpenSpec change to archive?"}
    openspec -- "yes" --> archive["Archive each change<br/>on the stream branch"]
    openspec -- "no" --> git
    archive -- "a change is not ready<br/>or the archive fails" --> stop
    archive --> git{"Git merge<br/>has conflicts?"}
    git -- "no" --> done["Merge completes at once"]
    git -- "yes" --> mrun["Merge run in an<br/>isolated worktree"]
    mrun --> review{"Review verdict"}
    review -- "revise" --> mrun
    review -- "ready" --> apply{"Author's choice"}
    apply --> commit["Merge commit"]
    apply --> tree["Changes in the base<br/>worktree, no commit"]
```

### DL: Delivery planning

**Value:** the architect sees what the project delivers, in which order, how far each part is, and which tasks can conflict. The plan and the specifications link to each other.

- **DL-1 One delivery plan.** The Map tab shows the plan of milestones, epics, features, tasks, and defects. The plan comes from the tracker that the project selects: a GitHub Project or the plan in the project. Another tracker, such as Jira or Linear, needs only one adapter. Each edit on a tracker plan goes to the tracker at once.
- **DL-2 State of the plan.** Each item shows its state from its task, its runs, and its issue. The plan shows what is blocked.
- **DL-3 Overlap analysis.** Two tasks that no edge orders and that change the same files are an overlap. Before the work starts, the plan estimates overlaps from the areas that the requirements name. After a run, the real changed files make the result exact.
- **DL-4 Specifications lens.** The specification map shows each area of the specifications and how complete it is. It links each specification to the plan items that deliver it.

**Architecture:** delivery source, Flow validation, flow delivery, GitHub delivery plan, and overlap analysis in the core.

### GH: GitHub collaboration

**Value:** the team plans in GitHub. The author gives work to agents outside the application, and takes ready work in.

- **GH-1 Publish as an issue.** The author publishes a task or a note as an issue or a sub-issue, with a type, a milestone, and labels.
- **GH-2 Claim ready issues.** The Git panel lists the issues with the Ready status in a GitHub Project. A Ready status that a person sets on GitHub makes an issue claimable and approves nothing in the Factory (FA-3). A claim moves the issue to In Progress and makes a task that the author implements.
- **GH-3 Tokens.** The author keeps several tokens, for example for a personal account and an organization. Each project uses one token.

**Architecture:** GitHub publication, GitHub polling, and token storage in the core.

```mermaid
sequenceDiagram
    actor A as Author
    participant UI as Git panel
    participant C as GitHub integration
    participant GH as GitHub
    participant S as Implementation start dialog

    loop Each poll interval
        C->>GH: Issues with the Ready status
        GH-->>C: Issues
    end
    C-->>UI: Ready issues
    A->>UI: Claim an issue
    UI->>C: Claim
    C->>GH: Move the issue to In Progress
    C->>C: Make a task from the issue
    C-->>S: Open with the new task
    A->>S: Select a work stream and confirm
```

### OS: OpenSpec mode

**Value:** a team that uses OpenSpec keeps its files and its commands, and gets the same discussions and reviewed runs.

- **OS-1 Read OpenSpec.** The application finds the OpenSpec CLI and reads the capabilities, the requirements, and the changes of the project.
- **OS-2 Change workspace.** One tab shows a change as one document: proposal, deltas against the live specifications, design, and tasks. Agents propose edits across the files of the change.
- **OS-3 Apply and rework runs.** An agent asks to apply or rework the change. Only the author starts the run. An apply run that finds the plan wrong asks the author for a plan update.
- **OS-4 Split a change.** An agent proposes new changes that take parts of a large change.
- **OS-5 Archive at merge.** The merge of a stream archives each completed change first, so the specifications become live in the same merge.

**Architecture:** the OpenSpec seam and the failure policy in the core.

```mermaid
flowchart LR
    task["Task"] --> propose["Propose run<br/>writes the OpenSpec change<br/>on a stream"]
    propose --> ws["Change workspace<br/>proposal, deltas,<br/>design, tasks"]
    ws --> disc["Discussion<br/>agents propose edits"]
    disc -- "author accepts hunks" --> ws
    disc -- "agent requests apply" --> confirm{"Author confirms?"}
    confirm -- "yes" --> apply["Apply run<br/>implements the tasks"]
    apply -- "plan is wrong" --> update["Plan update<br/>author decides"]
    update --> apply
    apply -- "ready" --> merge["Merge the stream"]
    merge --> archive["openspec archive<br/>specs become live"]
```

### DC: Architecture and documents

**Value:** the architecture stays as code next to the prose. People who do not use the IDE get the documents in a usual format.

- **DC-1 Diagrams as code.** Mermaid and CALM fences show as diagrams. A `*.calm.json` file is an Architecture artifact with a diagram view. A CALM flow shows its steps on the diagram.
- **DC-2 Export.** The author exports a document to PDF or DOCX, with its diagrams as pictures. An agent can ask for an export, and the author confirms it.
- **DC-3 PDF viewer.** The author reads a PDF of the Documents collection in a tab, with search and zoom.

**Architecture:** the CALM read and the diagram canvas in the UI. The export in the core.

### RM: Remote control

**Value:** the author follows and controls the work of the IDE from a phone. The relay carries the traffic but cannot read it.

- **RM-1 Relay.** The server has endpoints for a worker, a client, and a registration. It routes each encrypted message between an IDE and its clients, and reads only the routing data. A static bearer token protects each endpoint except health. The relay keeps its routing state in memory only, by design.
- **RM-2 The IDE connects to the relay.** The core connects to the relay as a worker and exposes the projects that the author selects.
- **RM-3 Pair a phone.** The IDE shows a QR code. The phone registers through the relay one time and gets a connection handle. The author can revoke the handle in the IDE.
- **RM-4 Work from the phone.** The author follows runs and discussions, answers agents and run questions, decides in the decision inbox, makes tasks, and starts or controls implementation runs. Each request uses the same core operation and the same rules as the desktop.
- **RM-5 End-to-end encryption.** The IDE and the phone encrypt and authenticate each application message. The relay cannot read a message or change it.
- **RM-6 Reconnect.** A phone reconnects with its handle after a network loss or a relay restart. A new IDE instance replaces the old one.

**Architecture:** a remote worker module in the core, the relay half of the server, and a remote client app.

```mermaid
sequenceDiagram
    actor A as Author
    participant IDE as Synthesis core
    participant R as Relay
    participant P as Phone

    IDE->>R: Connect as worker, expose projects
    A->>IDE: Pair a phone
    IDE-->>A: QR code with the registration data
    A->>P: Scan the QR code
    P->>R: Register
    R->>IDE: Registration request
    IDE-->>R: Accept
    R-->>P: Connection handle
    P->>R: Connect with the handle
    Note over IDE,P: From here, each application message<br/>is encrypted from end to end
    P->>R: Encrypted request: answer the run
    R->>IDE: Same message, not read
    IDE->>IDE: Answer the run, continue from the checkpoint
    IDE->>R: Encrypted event: run continues
    R->>P: Same message, not read
```

### RE: Remote environments

**Value:** the author keeps the code, the tools, and the work of agents on a strong computer that is always on, and uses the IDE of a laptop as a window onto it. The work continues in full while the laptop is closed.

- **RE-1 Work in an environment.** The author connects the IDE to a remote environment and opens a project there. The files, Git, tasks, discussions, runs, terminals, and settings of the project are on that computer, the host. Each screen works as for a local project.
- **RE-2 Work with no laptop.** Runs, reviews, questions, and proofs continue on the host with no connected laptop. When the author comes back, the IDE connects by itself, shows the current state and the full logs, and says what ended in the meantime.
- **RE-3 Several laptops.** The environment owns its settings and its secrets, so the author can use it from different laptops. The secrets are encrypted on the host. The author chooses if only the laptops hold the key, or the host too.
- **RE-4 Two ways to connect.** A laptop connects through an SSH tunnel, or directly over TLS on the same network. A direct connection needs a pairing, and it is off by default. Both ways work through the network that the author has: a local network, Tailscale, another VPN, a jump host, or a proxy program for SSH.
- **RE-5 The environment service.** The service is the core of the IDE with no window. The laptop installs it, updates it, and connects with one protocol for both ways. It runs on Linux and macOS. The laptop can run macOS, Linux, or Windows.
- **RE-6 Move a project.** The author moves an open project to another computer with one act, and back. Its branches, tasks, discussions, work streams, and run history go along. Git is the only source of the code. The copy on the first computer stays, and work in progress stops the move before it starts.
- **RE-7 Cloud hosts.** The author says what a machine must have, and each compute provider answers with a machine and its price. The application makes the machine and the environment on it. The machine stops when it is idle, where that saves money, and only the author deletes it.

An environment is not an executor (GR-8). An environment is the place where a project lives. An executor only runs the turns of a project. A project in an environment can use a pool of executors too. An environment serves one author and is not the team server (TM).

**Architecture:** the core of the IDE built with no window system, a connection module with one protocol over two transports, and a router in the desktop shell.

```mermaid
sequenceDiagram
    actor A as Author
    participant L as IDE on the laptop
    participant E as Environment service

    A->>L: Open a project of the environment
    L->>E: Connect (SSH or direct), open the project
    A->>L: Start a run
    L->>E: Start the run
    E->>E: Work turn, checks
    A--xL: Close the laptop
    E->>E: Review, next pass, proof, commit, pull request
    A->>L: Open the laptop
    L->>E: Connect again
    E-->>L: Current state, logs, and what ended
```

<!-- %% -->
### TM: Team server

**Value:** a team has one model of people, devices, and project access. A project is shared with a person, a team, or an organization.

- **TM-1 Users.** Each user has a stable ID. Each user signs in with their own identity (TM-2).
- **TM-2 OIDC sign-in.** A user signs in with the identity provider of the team. The server maps the issuer and the subject to one user. The email is only a profile value.
- **TM-3 Teams and organizations.** A team holds users. An organization holds teams and users. Memberships have roles: owner, administrator, member, and viewer. Invitations are single-use.
- **TM-4 Project access.** A grant to a user, a team, or an organization gives access to a project. The server checks each request against the grants.
- **TM-5 Devices.** Each IDE and each phone is a device of a user. A device can be revoked. Each device has its own credentials.
- **TM-6 Durable store.** A durable store keeps all records of the application service. The REST API does not depend on the kind of store.
- **TM-7 The IDE uses the team server.** The author signs in from the IDE. The IDE exposes only the projects that the author can access, and each remote request goes through the access check.

**Architecture:** the application service half of the server, with a hexagonal design: domain, ports, and a durable adapter. An in-memory adapter serves the tests. The REST API is in `api/openapi.yaml`.

```mermaid
sequenceDiagram
    actor U as Team member
    participant C as IDE or phone
    participant S as Application service
    participant I as Identity provider
    participant D as Server store

    U->>C: Sign in
    C->>I: OIDC sign-in
    I-->>C: Token
    C->>S: Request with the token
    S->>S: Map issuer and subject to a user
    S->>D: Read the grants of the user, the teams, and the organizations
    D-->>S: Grants
    alt access is granted
        S-->>C: Projects, tasks, conversations
    else no grant
        S-->>C: Refused
    end
```

### TR: Trust and operations

**Value:** secrets stay safe, agents stay inside their limits, and the author knows when the work needs them.

- **TR-1 Secret vault.** All secrets are in one OS keyring entry. The OS asks for authentication one time. The UI gets only a masked hint.
- **TR-2 Filesystem limits.** `FsAccess` accepts only absolute paths below its allowed roots, refuses symbolic links, and replaces files atomically.
- **TR-3 Notifications.** OS notifications and toasts tell the author when a run or an agent needs them. A click opens the right place.
- **TR-4 Logs and progress.** The Logs panel shows the structured records of the session. The status bar shows each long operation. Logs hold no user content and no secrets.
- **TR-5 Content security policy.** The webview gets a content security policy.

**Architecture:** the foundation modules of the core and the Tauri capabilities of each window.

<!-- %% -->
## Data ownership

**Shared with the team through Git:**

- Tasks with their text, images, and record, after the author shared them, in `.synthesis/drafts/` of the `synthesis` branch. A teammate opens the same tasks.
- Notes in `.synthesis/notes/` of the `synthesis` branch.
- The proof of delivery of each task, beside the task on the `synthesis` branch.
- Project settings, agent images, team MCP servers, the autonomy level, and the cost limits in `.synthesis/project.toml` of the `synthesis` branch. Each contributor runs agents in the same image.
- Artifact type overrides in `.synthesis/library.toml` of the `synthesis` branch.
- The HLD, the tasks, and the OpenSpec changes, as files in the repository. The delivery plan, on the `synthesis` branch. A plan in a tracker, such as a GitHub Project, is shared through the tracker. Changes of different items of a plan join with no act of a person. Two changes of one field are a conflict, which a person resolves. The plan also holds the dependency edges and the priorities of the work queue.

**Private to the machine:**

- Tasks that are not shared yet, task history, proposals, conversation logs (also the Dashboard conversation, its topics, and the record of decisions), and statistics, in the repository store of the application data folder. Work in progress stays private until the author commits it.
- The layout of the plan canvas and the overlay of a GitHub plan.
- The embeddings, in a SQLite store.
- The ticket index, in a SQLite store, when the author turned ticket search on for the project.
- Global settings, Personal agents, and AI providers, in `synthesis.toml`.
- The implementation store in `~/.synthesis/`: queues, runs, logs, and stream worktrees. Runs survive a restart of the application.
- The Factory state: the link between each roadmap item and its task, run, and task branch, and the cost records. It lives next to the implementation store and survives a restart.
- All secrets, in one OS keyring entry.

**Held by the team server:**

- Users, teams, organizations, memberships, invitations, devices, and project grants.
- The tasks and conversations that a remote client reads. See the open decisions.
- No content of a remote message. The relay holds only the routing state.

## External integrations

**Required for discussions:** one AI API provider: OpenRouter, Anthropic, OpenAI, or a custom gateway. The author selects the model and pays the vendor directly.

**Required for implementation:**

- A coding agent: Claude Code, Codex, or Mistral Vibe as a CLI, or a protocol agent (A2A or ACP). The author uses the subscription that they already have.
- Docker or Microsandbox. The agent cannot change the host.

**Optional:**

- GitHub, for push, pull requests, issues, and GitHub Projects.
- A Voice AI provider, in the cloud or local.
- MCP servers, for the tools of the team.
- The OpenSpec CLI, for OpenSpec mode.
- The Synthesis server, for remote control and the team server.
- An OIDC identity provider, for team sign-in.

## Quality attributes

- **Author control.** Agents propose, the author decides. The Maintainer acts alone only as FA-20 states. A run is queued only for an approved task, and only after the author starts it: in the start dialog, in a batch decision, or under the autonomy level that the author set (FA-5). A write to a main branch always needs the author. A remote request uses the same rules as a click on the desktop.
- **Privacy.** The UI has no direct disk or network access. A discussion agent and a planning agent have no source code access. The relay cannot read a remote message.
- **Isolation.** An agent cannot write outside its working copy. One project never sees the state or the events of another project.
- **Durability.** The run state, the checkpoint, and the questions of a run are on disk. A restart or a long question loses no work. The Factory keeps its links and its wait points on disk. The team server keeps its records in a durable store.
- **Transparency.** Activity streams, run logs, observability records, and cost statistics show what an agent did and what it cost.
- **Offline work.** The indexes, the CALM diagrams, and the GitHub plan cache work with no network.
- **Vendor neutrality.** Each AI provider, agent CLI, voice provider, and tracker is behind one adapter. The author changes a vendor with no change to the workflow.
- **Traceability.** Each requirement has an identifier, and each feature of this document has an ID. Issues, tasks, specifications, code, and tests cite them. Each roadmap item cites the HLD feature that it delivers.
- **Testability.** Each external system is behind a trait. A mock agent CLI plays recorded scenarios, so the tests spend no real tokens.

## Open decisions

These questions must have an answer before the related features can start:

- **The home of remote tasks and conversations (RM-4, TM-7).** The application service owns tasks and conversations for remote clients, but Git is the store of shared work. Is the server a copy of the IDE data, or is it the owner?
- **The remote client app (RM-3, RM-4).** Which platform and technology does the phone app use?
- **Sign-in without a team server (TM-7).** Does a single author need a sign-in, or does the IDE work with no server?
- **Exposed projects with several windows (RM-2, WS-7).** Does the IDE expose each open project window, or each project that the author selects in the settings?
- **Relay availability (RM-1).** Version 1 has one relay instance with no shared state. When does the product need more than one?
- **The headless worker (FA-16).** A worker on the Synthesis server can run the orchestrator. The orchestrator also runs in a remote environment of the author (RE-2). Which repository access, secrets, and sandbox does it use? Which projects does the author hand to it?
- **Size of proofs (GR-7).** A page with inline screenshots can be large, and each stored proof stays in the history of the `synthesis` branch. Does the project set a size limit or remove old proofs?
- **Publication of proofs (GR-7).** GitHub Pages needs a write to a publication branch. Does the author publish each proof, or can the project publish all proofs after a merge?
- **The tool check of an implementation agent (GR-6, OS-3).** Before the work of an OpenSpec run, the application checks that the agent's image holds the `openspec` CLI. The port of the implementation agent has an operation for this check, but only a local CLI agent can use it. A remote agent has no image that Synthesis can check. Where does this check belong, so that the port does not show a detail of one agent type? One option: the turn names the tools that it needs, and each agent type checks them in its own way.

<!-- %% -->
## Glossary

- **Factory:** the way of working in which the author and agents write the HLD, decompose it into features and tasks, and give the approved tasks to agents. The author decides at each gate.
- **HLD:** the high-level design. It states the target state of the system.
- **Release:** a logical unit of delivery, stored as a group of milestones in the plan. It holds one or more milestones and can hold defects.
- **Milestone:** a group of one or more features. It can also hold defects.
- **Feature:** a group of one or more tasks that give one value to the customer.
- **Task:** one job for a coding agent. Its text says what the system must do. The text is an OpenSpec change when OpenSpec mode is on, and a Markdown text otherwise. A task can be in the plan, or stand alone.
- **Plan item:** one entry of the delivery plan, in a Flow file or a tracker, for example a GitHub issue. The plan item of a task links to its text.
- **Task coverage check:** the advice of a planning agent on whether the tasks of a feature cover its stories and scenarios. It is not a gate.
- **Gate:** a point where the Factory waits for the author.
- **Autonomy level:** the setting that controls how approved work starts: step by step, batch, or run to the next gate.
- **Brief:** the summary of the state of the Factory, made from data: what changed, what runs, what waits, and what comes next.
- **Decision inbox:** the one list of everything that waits for the author.
- **Work queue:** the view of one milestone of the delivery plan on the Dashboard. Dependency edges and priorities set its order.
- **Dashboard conversation:** the one conversation of the author with the default agent, for the full life of a project.
- **Topic:** a label that the agent gives to a part of a conversation, with its state: open, decided, or no decision needed.
- **Maintainer:** the work of watching the Factory and its runs, which the agent of the Dashboard conversation does. It proposes changes, and it takes a few small actions that are easy to undo.
- **Role slot:** a Factory role that an agent persona fills: Dashboard, planning, reconcile, or architecture. One agent can fill each slot.
- **HLD gap analysis:** the list of HLD features that have no plan item and no specification, or whose text changed after their plan items were made, and of the specifications that name no HLD feature.
- **Drift check:** the comparison of the design with what was made from it. The default agent compares the HLD and the features with the specifications. A coding agent compares the HLD and the specifications with the code and the tests.
- **Difference:** one result of a drift check: a question, what each side says, and two answers with what follows from them.
- **Factory orchestrator:** the deterministic code in the core that decides when approved work may start. It is not an AI agent.
- **Agent profile:** the choice of a backend, a model, and an effort level for one role: planning, implementation, review, proof, or merge.
- **Protocol agent:** a remote agent that Synthesis reaches through A2A or ACP.
- **Ad-hoc item:** a feature, a task, or a defect that the author adds outside the roadmap from the HLD.
- **Off-HLD:** the mark of an item that cites no HLD feature.
- **Artifact:** a file with a type: Skill, Agent, Prompt, Spec, Flow, Architecture, Instructions, Scenario, Scratchpad, or Document.
- **Discussion:** one conversation about a passage, a file, a task, a note, or the Factory of a project.
- **Default agent:** Gerald, the built-in agent that answers where the author names no other one. It keeps the memory.
- **Memory:** what the default agent keeps between discussions, on the machine of the author.
- **Agent persona:** an AI agent with a nickname, a title, a model, and optional instructions.
- **Package:** one proposal that holds a feature, its tasks, and their order, or a defect with its task.
- **Request:** a wish for a change, in free text, that comes from outside the application. The planning agent turns it into a package.
- **Proposal:** edits that an agent proposes. The author decides each hunk.
- **Implementation run:** the queued job that turns a task into committed work.
- **Pass:** one work turn and one review turn of a run.
- **Proof of delivery:** one self-contained HTML page that a run makes after a `ready` review. It shows what changed for the user of the product, with pictures of the before and the after, and with no diff.
- **Work stream:** a branch and a working copy that the application owns and that many runs share. It serves single-task work. The Factory uses one branch for each task.
- **Merge run:** a run that resolves the conflicts of a stream merge.
- **Flow:** a delivery plan of milestones, epics, features, tasks, and defects, with the edges between them.
- **OpenSpec change:** a planned change in `openspec/changes/<name>/`, with a proposal, deltas, a design, and tasks.
- **Project window:** one open project in its own OS window.
- **Remote environment:** a computer that holds projects of the author and runs the environment service. The IDE of a laptop is a window onto it.
- **Executor:** a machine that runs the agent turns of a project. A project has a pool of them.
- **Relay:** the part of the server that routes encrypted messages between an IDE and its remote clients.
- **Worker:** an IDE that is connected to the relay.
- **Connection handle:** the opaque value that a paired phone uses to connect to its IDE.
- **CALM:** FINOS Common Architecture Language Model. An architecture as JSON, which Synthesis shows as a diagram.

## References

- `README.md`: the product.
- `website/`: the user documentation, published at `https://br5-tech.github.io/synthesis/`.
- `specifications/`: the detailed behavior, persistence, and security boundaries.
- `CLAUDE.md` and `Taskfile.yaml`: the build, test, and check commands.
- `server/README.md` and `api/openapi.yaml`: the server.
- `specifications/`: the detailed behavior of each feature.