# AI integrations

**Spec code:** `AII`
**HLD:** DR-2, GR-6

## Intent
AI integrations is where the author tells Synthesis which AI it may use on their behalf, together with the project-scoped controls that let one project depart from those choices. Synthesis reaches for AI in two fundamentally different ways, and each is its own section of the Settings window: **AI API** holds the API endpoints the application calls itself — a base URL, a key, a model, and the reasoning that model can be asked for — and **Agentic AI** holds the agent backends it hands work to, whether a coding-agent CLI or a protocol agent backend reached through A2A or ACP (per `PAS-protocol-agent-settings.md`). They are two sections rather than two halves of one because they present the same shape and would otherwise read as a single undifferentiated list of fields; the author navigates to the kind of AI they mean, and sees only that. Each level configures every integration it supports independently under its own tab, so an author can keep several ready and move between them without re-entering anything; exactly one integration is active within each level, and a project may override either choice with any integration of that level already configured and verified. The two levels are what let the application call a model over HTTP for one feature while driving an agent for another, without either choice disturbing the other. The AI API level's endpoints and keys carry every call the application makes for itself, but the model and the reasoning chosen in it are the graduation loop's alone (`../ai/GRL-graduation-loop.md` GRL-FR-EKXT). The one exception is the Custom tab's reasoning effort, which is also the default of every agent that runs on the Custom provider. The Custom tab also serves a developer who runs a local OpenAI-compatible host, such as Ollama, so it holds the output limit and the context size that a local model needs and shows what an Ollama host reports about each model. A conversational agent carries its own model and reasoning as part of the persona it is, and those are described in the Global settings **Agents** section (`AGT-agents.md`); the agent is served by the endpoint and key of the AI API provider the open project resolves to — so a model chosen here never speaks for an agent, an agent's model is never chosen here, and activating a different provider moves every agent to that provider's endpoint. Out of scope: the model and the reasoning a conversational agent runs on, which belong to that agent's own description (`AGT-agents.md` AGT-FR-01), and the wire format of any completion call, which belongs to the framework adapter (`../ai/CVL-conversation-loop.md` CVL-FR-ZPGW); modalities other than conversation — no voice, embedding, or image endpoint is configurable here, and the API level's providers are conversational endpoints and nothing else, while speech endpoints have a section of their own (`VAI-voice-ai-settings.md`) that is no level of this spec; a reasoning budget expressed as a count of tokens, which no selector here offers, because reasoning is chosen as a level the selected model itself declares; and the agent adapters of `../core/ADP-adapters.md`, which transform Synthesis artifacts into an external agent's workspace layout.

## User stories
- As an author who pays for more than one AI provider, I want each one configured once so that switching the application between them is a single click rather than re-entering a URL, a key, and a model.
- As an author, I want to point the application at the company LLM Gateway with one host and one secret, and to see the models the gateway serves, so that I can use them without learning its routes.
- As a developer who runs Ollama on my machine, I want to see the context size of each local model and to set the reasoning effort, the output limit, and the context size once for the provider, so that my agents use the local model well.
- As an author on any provider, I want to set the context size of its models when the provider reports none or a wrong one, so that the size limit and the history budget fit the model I use.
- As an author who keeps more than one coding agent installed, I want each configured once, and I want a remote agent I reach through a protocol to sit beside the ones I run locally rather than in some separate place.
- As an author, I want to know an endpoint or a binary actually works before I depend on it, rather than discovering it is wrong in the middle of a task.
- As an author, I want my API keys to be as safe here as the tokens I have already given the application, and never to see one displayed back to me.
- As an author who runs Claude Code inside an isolated container with no session of its own, I want to hand the application the token it will need once, and to be told before I press Verify if what I pasted is not a token at all.
- As an author in a ChatGPT Business or Enterprise workspace, I want to give the application a Codex access token instead of a login folder, so that Codex runs where I never ran `codex login`.
- As an author with a Mistral account, I want to give the application one Mistral API key, so that Mistral Vibe can do the turns of a run in a container.
- As an author whose company routes Claude Code through its own gateway, I want to give the application the gateway URL and token instead of a subscription token, to see that the gateway answers before I depend on it, and to pass extra environment variables to the container.
- As an author whose work project has to use a different agent, or a different endpoint, from my personal default, I want to override that one project and leave every other project alone.
- As an author whose provider offers hundreds of models, I want to reach the one I mean by typing part of its name, rather than scrolling a list to find it.
- As an author, I want to say how hard the model should think, and to be offered only the depths the model I actually picked can honour, so that a setting I choose here is never one the model quietly ignores.
- As an author, I want the section to tell me what the model and the reasoning I choose in it are used for, so that I do not set them expecting my agents to follow them.
- As an author who wants one kind of work in a run to use a different model or a different depth from the rest, I want that kind of work named once with both of its selections beside it, so that I read and set what a turn will run on in one place rather than matching a task to itself in two lists.

## Wireframes

The AI API section of the Settings window:

```
┌─ Global settings ────────────────────────────────────────────────────────┐
│ Appearance          │  AI API                                            │
│ Recent projects     │  The endpoints Synthesis calls itself.             │
│ Notifications       │  The model and reasoning here serve Gerald while   │
│ Documents           │  he has none of his own, and small tasks. Every    │
│ GitHub              │  other agent uses its own, set in its editor.      │
│ AI API            ◂ │                                                    │
│ Agentic AI          │  ┌─ OpenRouter ─┬─ Anthropic ─┬─ OpenAI ─┬ Custom ┐│
│                     │  │  ● Active                                      ││
│                     │  │  Base URL [https://openrouter.ai/api/v1      ] ││
│                     │  │  API key  [ ••••3f9a                ] [Verify] ││
│                     │  │           verified · 2 minutes ago             ││
│                     │  │  Model    [ Claude Opus 5                   ▾] ││
│                     │  │           from the endpoint                    ││
│                     │  │  Reasoning[ high                            ▾] ││
│                     │  │  Max context size [          ] 1000000         ││
│                     │  │           wins over the size the model         ││
│                     │  │           reports; the window for the size     ││
│                     │  │           limit and the history budget; never  ││
│                     │  │           sent to the host                     ││
│                     │  │  Timeout  [ 300                            ] s ││
│                     │  │           bounds each agent turn here          ││
│                     │  │                                     [ Clear ]  ││
│                     │  └────────────────────────────────────────────────┘│
└──────────────────────────────────────────────────────────────────────────┘
```

The Anthropic and OpenAI tabs carry the same rows as the OpenRouter tab, the Max context size field among them, and no Max output tokens field.

An open model selector, which is how a model is found among the hundreds a
provider may offer:

```
┌─ OpenRouter ────────────────────────────────────────────────
│
│   Model    [ Claude Opus 5                            ▾]
│           ┌────────────────────────────────────────────┐
│           │ 🔍 opus                                    │
│           ├────────────────────────────────────────────┤
│           │   Claude Opus 5                          ● │
│           │   Claude Opus 5 (fast)                     │
│           │   Claude Opus 4.6                          │
│           └────────────────────────────────────────────┘
│             from the endpoint · 3 of 365 shown
│
│   Reasoning[ model default                            ▾]
│             this model reasons at medium unless asked
└─────────────────────────────────────────────────────────────
```

A model that reasons but offers no levels of its own, and one that cannot be
asked to stop reasoning at all:

```
│   Reasoning[ on                                       ▾]     ← off · on
│
│   Reasoning[ high                                     ▾]     ← high · medium · low
│             this model always reasons
```

The Agentic AI section, reached from the same navigation. Only one of the two
sections is on screen at a time:

```
┌─ Global settings ────────────────────────────────────────────────────────┐
│ Appearance          │  Agentic AI                                        │
│ Recent projects     │  The agent backends Synthesis hands work to.       │
│ Notifications       │                                                    │
│ Documents           │  ┌─ Claude Code ─┬ Codex ─┬ Mistral Vibe ─┬ Open… ┐│
│ GitHub              │  │                                                ││
│ AI API              │  │  ● Active                                      ││
│                     │  │  [Subscription] [Custom Gateway]               ││
│ Agentic AI        ◂ │  │  Binary   [/opt/homebrew/bin/claude ]          ││
│                     │  │  OAuth    [ ••••ygAA                ] [Verify] ││
│                     │  │           empty re-verifies with the stored    ││
│                     │  │           token                                ││
│                     │  │  Env vars [                       ]            ││
│                     │  │           detected · verified · 2.1.4          ││
│                     │  │  Model    [ Opus 5                          ▾] ││
│                     │  │           from the installed CLI               ││
│                     │  │  Effort   [ high                            ▾] ││
│                     │  │  ▸ per task · 5 follow the defaults            ││
│                     │  │                                     [ Clear ]  ││
│                     │  └────────────────────────────────────────────────┘│
└──────────────────────────────────────────────────────────────────────────┘
```

The OpenCode tab, whose vendor is not implemented yet, selected. Every row
under the statement is grayed and disabled:

```
┌─ Claude Code ─┬ Codex ─┬ Mistral Vibe ─┬ OpenCode ─────────────────────┐
│                                                                        │
│  To Be Implemented...                                                  │
│  Only Claude Code, Codex, and Mistral Vibe are tested. This            │
│  integration cannot be configured yet.                                 │
│                                                                        │
│  Binary   [                              ] [Browse…] [Verify]          │
│  Model    [ backend default                                     ▾]     │
│  Effort   [ backend default                                     ▾]     │
│  ▸ per task                                                            │
│                                    [ Use this integration ] [ Clear ]  │
└────────────────────────────────────────────────────────────────────────┘
```

The per-task section, open. It holds one row per kind of work a run hands to
this backend, and each row carries that kind's model and that kind's effort
side by side, each following the default selector above until it is given a
value of its own:

```
│   Model    [ Opus 5                                   ▾]
│             from the installed CLI
│   Effort   [ high                                     ▾]
│
│  ▾ per task · 2 of 5 differ from the defaults
│                       Model                  Effort
│    Work            [ Sonnet 5         ▾]  [ same as default  ▾]
│    Review          [ same as default  ▾]  [ medium           ▾]
│    Reconciliation  [ same as default  ▾]  [ same as default  ▾]
│    PR maintenance  [ same as default  ▾]  [ same as default  ▾]
│    Drift check     [ same as default  ▾]  [ same as default  ▾]
└─────────────────────────────────────────────────────────────
```

The same section in a tab whose vendor declares no reasoning-effort levels.
The Effort default selector and the effort column are both absent, and the
rows close up rather than carrying a control that can hold nothing:

```
│   Model    [ Opus 5                                   ▾]
│             from the installed CLI
│
│  ▾ per task · 5 follow the defaults
│                       Model
│    Work            [ same as default  ▾]
│    Review          [ same as default  ▾]
│    Reconciliation  [ same as default  ▾]
│    PR maintenance  [ same as default  ▾]
│    Drift check     [ same as default  ▾]
└─────────────────────────────────────────────────────────────
```

Layout notes:

- The per-task section is one disclosure holding both dimensions, and it sits
  below both default selectors rather than under either one of them. The two
  defaults read as the pair of values the backend runs on, and the section
  beneath them is where a single kind of work departs from that pair.
- The section is closed until the author opens it, and its summary line counts
  the rows that differ from the defaults rather than naming them. A row counts
  once whether it overrides its model, its effort, or both, so the count is a
  count of the kinds of work configured apart and never of the selectors
  changed.
- A row is one task label followed by that task's two selectors on one line,
  in the order the defaults above them are in: model first, effort second. The
  columns are aligned across the four rows and headed by the name of the
  default each follows, so a column reads down as one dimension and a row
  reads across as one kind of work.
- Each selector's first entry is "same as default", which is what a selector
  with no value of its own shows. The entries after it are the same list the
  default selector at the head of that column offers — the record's models
  under Model and the levels offered for the row's model under Effort — and a model selector
  opens the same filterable panel the Model default selector opens.
- A vendor that declares no effort levels renders neither the Effort default
  selector nor the effort column, and no disabled or empty control stands in
  their place. Every agentic tab renders the Model default selector and the
  per-task section's model column.
- The five rows are labelled for the author rather than by the identifier each
  carries: Work, Review, Reconciliation, PR maintenance, and Drift check.
  Reconciliation is the semantic-rebase turn under the name the rest of the
  application gives it, PR maintenance is the turn that writes pull request
  text, and Drift check is the turn that compares the HLD, the specifications,
  and the code.

The Claude Code tab with nothing stored and a value that is not a token, which
is the one CLI tab carrying a credential:

```
┌─ Claude Code ───────────────────────────────────────────────
│
│   [Subscription]  [Custom Gateway]
│   Binary   [ /opt/homebrew/bin/claude       ] [ Browse… ]
│   OAuth    [ ••••••••••••••••••••           ] [ Verify ]
│    token   ⚠ a token starts with sk-ant-oat01- followed by
│              letters, digits, hyphens, or underscores
│              required — Claude Code runs where it cannot
│              sign in for itself
│
│   Model    [ backend default                          ▾]
│
│   [ Use this integration ]   (disabled until verified)
└─────────────────────────────────────────────────────────────
```

The Custom Gateway sub-tab of the Claude Code tab, which is how a company gateway
is given to the CLI:

```
┌─ Claude Code ───────────────────────────────────────────────
│
│   [Subscription]  [Custom Gateway]
│   Base URL  [ https://llm-gateway.example.com/bedrock ]
│   Token     [ ANTHROPIC_AUTH_TOKEN │= ••••k2Qz ] [ Verify ]
│              empty re-verifies with the stored token
│   Env vars  [ HTTPS_PROXY=http://proxy:3128          ]
│             [ NODE_EXTRA_CA_CERTS=/etc/ca.pem        ]
│              stored in the settings file — put credentials
│              in the token field
│              Bedrock gateway · token stored · verified
└─────────────────────────────────────────────────────────────
```

The Login folder sub-tab of the Codex tab, which uses the login that Codex's
own CLI wrote on this machine:

```
┌─ Codex ─────────────────────────────────────────────────────
│
│   [Login folder]  [Access token]
│   Binary   [ /opt/homebrew/bin/codex        ] [ Browse… ] [ Verify ]
│             `codex login` writes ~/.codex; a run mounts that folder
│             detected · verified · 0.172.0
│
│   Model    [ GPT-6.2-Sol                              ▾]
│             from the installed CLI
│   Effort   [ high                                     ▾]
│  ▸ per task · 4 follow the defaults
│
│   [ Use this integration ]                    [ Clear ]
└─────────────────────────────────────────────────────────────
```

The Access token sub-tab of the Codex tab, which is how a ChatGPT Business or
Enterprise workspace token is given to the CLI:

```
┌─ Codex ─────────────────────────────────────────────────────
│
│   [Login folder]  [Access token]
│   Binary   [ /opt/homebrew/bin/codex        ] [ Browse… ]
│   Access   [ ••••Q7xk                       ] [ Verify ]
│    token    empty re-verifies with the stored token
│             from your ChatGPT workspace's access-token settings
│             verified · 0.172.0
│
│   Model    [ GPT-6-Luna                               ▾]
│   Effort   [ max                                      ▾]   ← Low … Max; no Ultra
└─────────────────────────────────────────────────────────────
```

The Mistral Vibe tab, which has one credential and no sub-tabs:

```
┌─ Mistral Vibe ──────────────────────────────────────────────
│
│   Binary   [ /Users/ana/.local/bin/vibe     ] [ Browse… ]
│   API key  [ ••••x4Tb                       ] [ Verify ]
│             empty re-verifies with the stored key
│             make one on your Mistral extensions page ↗
│             detected · verified · 3.2.9
│
│   Model    [ Mistral 5 Flash                          ▾]
│   Effort   [ max                                      ▾]   ← Low, High, Max
│  ▸ per task · 4 follow the defaults
│
│   [ Use this integration ]                    [ Clear ]
└─────────────────────────────────────────────────────────────
```

The Protocol backends part of `PAS-protocol-agent-settings.md` follows the tab strip of the Agentic AI section, below the open tab's panel.

The Custom tab of the AI API level, which is how the company LLM Gateway or a local host such as Ollama is configured:

```
┌─ Custom ────────────────────────────────────────────────────
│
│   Gateway URL [ http://localhost:11434                 ]
│                host and optional path prefix; /v1 is added
│   Secret      [ ••••3f9a                   ] [ Verify ]
│                required — sent as a bearer token; a local
│                host such as Ollama accepts any value
│                verified · 2 minutes ago
│
│   Model    [ qwen3:32b                                ▾]
│             from the Custom gateway · chat + responses
│             detected · context 40960 tokens ·
│             completion, tools, thinking
│   Images   supported · checked 2 minutes ago   [ Check images ]
│            [x] Send images
│   Reasoning[ model default                            ▾]   ← none · low · medium · high
│             default for every Custom model; an agent's
│             own reasoning wins
│   Max output tokens [                    ] placeholder 128000
│   Max context size  [ 32768              ] placeholder 1000000
│             wins over the size the model reports; the
│             window for the size limit and the history
│             budget; never sent to the host
│   Timeout  [ 300                                     ] s
│
│   [ Use this integration ]   (disabled until verified)
└─────────────────────────────────────────────────────────────
```

The AI integration controls in the Project section of Project settings:

```
┌─ Project settings ──────────────────────────────────────────────┐
│ Project           ◂ │  Agentic integration                      │
│ OpenSpec            │  Codex · overrides the global choice      │
│ Factory             │                              [ Change ]   │
│ MCP servers         │                                           │
│ Plugins             │  AI API integration                       │
│                     │  OpenRouter · inherited from the global   │
│                     │  choice                     [ Change ]    │
└─────────────────────────────────────────────────────────────────┘
```

Layout notes:
- Each level is a whole Global settings section, named in the tab's own section navigation — AI API and Agentic AI — and only the selected one is on screen. The two levels present the same shape (a tab strip, a status line, a model selector, an activation control), so side by side they read as one continuous list of fields whose second half happens to be about agents; the navigation is what tells them apart before the author reads a word of either.
- A level renders no heading of its own: the section heading above it names it, and a second heading would name the same thing twice. Below that heading each level carries a short explanation of what it configures, then its tab strip. The Agentic AI level's explanation is one sentence naming the kind of AI it configures; the AI API level's also says who uses the model and the reasoning it holds (AII-FR-54), because that is the one thing about this section an author cannot work out from the fields in front of them.
- Within a level, every tab renders the same rows in the same order, so moving between tabs does not move the controls. The binary field sits directly above the verification status line in every agentic tab.
- The Claude Code tab carries rows the other CLI tabs do not: a sub-tab strip above its binary field, the credential fields of the open sub-tab between the binary field and the verification status line, and the Environment variables field beneath them. The token row takes the Verify action, so the credential and the path are submitted as one act. The Codex tab carries a sub-tab strip above its binary field too. Its Access token sub-tab puts the token row in the same position, and that row takes Verify. Its Login folder sub-tab puts the login-folder statement there, and its binary field takes Verify. The Mistral Vibe tab has no sub-tab strip, puts its API key row in the same position, and that row takes Verify. OpenCode renders nothing in that position and its binary field takes Verify as it otherwise would.
- A tab whose vendor is not implemented yet (AII-FR-OTQY) keeps its place in the strip with a grayed label. Its panel opens with the "To Be Implemented..." statement, and the rows beneath it keep their normal layout, grayed and disabled, so the author sees what the integration will configure.
- The verification status line sits directly beneath the field or fields it describes and is where every configuration error attaches; no such error is rendered as a modal or a transient notification.
- A token that does not look like a token is reported by the token field itself rather than by the verification status line, because nothing has been submitted yet; the two never render at once for the same tab.
- The token rows sit beneath the reasoning row, or beneath the model's status line where no reasoning row renders. The turn timeout row follows them. A unit label `s` follows its field, and its explanation line sits beneath it.
- The activation control is the last thing in a tab, and the active tab of a level renders an active marker in place of it.
- A model selector opens into a panel carrying a filter box at its top and the matching options beneath it. The box takes focus on open, and a count beneath the panel says how many of the provider's models are showing. It is the same control in both levels: a list of five and a list of hundreds are the same problem once one of them grows.
- The reasoning row sits directly beneath the model selector and its status line, so the depth being asked for reads as a property of the model named above it. A model or a vendor that declares no reasoning renders no row at all, and the rows beneath close the gap rather than leaving one. In an agentic tab the per-task section follows both of those rows, because it departs from the two of them together.
- An API key field renders a masked hint and never a key. It is a password-style field, and the value the author types is never echoed anywhere in the section.
- The Project settings controls are two single lines, each naming the resolved integration of its level and how it was resolved, plus one action; neither renders a URL, a key, a path, a model list, or a verification state.

## UI contract boundary
- **Owned by the UI**: the section's division into two levels and their navigation; each level's tabs and their layout; the base URL, API key, gateway token, and binary path fields with their prefilling, masking, and file picker; the Subscription and Custom Gateway sub-tabs of the Claude Code tab, the token variable name field, and the Environment variables field with their local checks; the Login folder and Access token sub-tabs of the Codex tab, with the access token field and its local check; the API key field of the Mistral Vibe tab with its local check; the Verify action; the rendering of verification status and of every typed verification failure; the model selector including its filter box, the client-side matching that narrows it, its count of shown options, and its keyboard handling; the reasoning selector of the API level and the reasoning-effort selector of the agentic level, each including its default entry and the shape it takes from what the selected model or the vendor declares, and the agentic effort list that follows the selector's effective model; the per-task section of an agentic tab, with its open state, its summary count, the two-selector shape of each of its rows, the withdrawal of its effort column for a vendor that declares no effort levels, and the "same as default" entry of each of its selectors; the turn timeout field, its bounding, and its explanation line; the max context size field of every AI API tab and the Custom tab's max output tokens field, their inline validation, and their explanation lines; the Custom tab's line of detected values and its images row with its status, its check action, and its checkbox; the activation control and its enablement; the Clear action; the section's empty and unconfigured states; the immediate-apply behaviour that keeps the section free of dirty state; and — in the Project section of Project settings — the two lines naming the project's resolved integrations, how each was resolved, and the actions that change them.
- **Delegated to backend (abstract)**: "list ai api integrations", "verify ai api integration", "set ai api model", "set ai api reasoning", "set ai api turn timeout", "set ai api max output tokens", "set ai api max context size", "check ai api model images", "list ai api model image checks", "set ai api model images enabled", "set active ai api integration", "clear ai api integration", "get project ai api integration", "set project ai api integration", and the event "ai api models changed", every one owned by `../core/AAP-ai-api-integrations.md`; and "list agentic integrations", "detect agentic cli binary", "verify agentic integration", "set agentic integration model", "set agentic integration effort", "set active agentic integration", "clear agentic integration", "get project agentic integration", "set project agentic integration", every one owned by `../core/AIC-agentic-integrations.md`.

## Functional requirements
1. **AII-FR-01** The AI is configured across exactly two levels, each presented as its own section of the Settings window (per `GLS-global-settings.md` GLS-FR-03): **AI API**, the level of API endpoints the application calls itself, populated from "list ai api integrations"; and **Agentic AI**, the agentic level, populated from "list agentic integrations". A level issues its own list operation when its section is opened, and neither level's operations are issued on account of the other. Voice AI is a separate section and is not a level (per `VAI-voice-ai-settings.md` VAI-FR-CEJC).
2. **AII-FR-02** The two levels share no control: no field, selector, status line, or activation marker in one level renders or reflects anything belonging to the other. Only the selected section is presented, so the two are never on screen together, and neither renders a heading of its own — the section heading names it.
3. **AII-FR-03** Each level presents one tab per integration it supports — OpenRouter, Anthropic, OpenAI, and Custom in that order in the AI API level, OpenRouter first and selected when the section opens; Claude Code, Codex, Mistral Vibe, and OpenCode in the Agentic level — each carrying that integration's complete configuration. A level orders its own tabs, independently of the order its list operation returns records in. No field is shared between tabs, and moving between tabs neither discards nor applies anything. A tab whose vendor is not implemented yet stays in the strip (AII-FR-OTQY).
4. **AII-FR-04** Exactly one integration is active within each level, and activating one in either level leaves the other level's active choice untouched, so the application can hold a conversation through one provider while driving an agent through an unrelated backend.
5. **AII-FR-05** Every AI API tab renders, in this order: the base URL field, the API key field, Verify, the status line, the model selector, the reasoning selector where rendered (AII-FR-41), the token fields (AII-FR-UQLF), the turn timeout field (AII-FR-QSOR), and the activation control. The Custom tab adds the detected values (AII-FR-ZIEG) and the images row (AII-FR-GBTN) below the model selector.
6. **AII-FR-06** An API-level tab's base URL field is prefilled with that provider's default and remains editable; the Custom tab renders it empty, labels it as the gateway URL, and states that `/v1` is added to the host and optional path prefix. It is the only Custom tab: the section has no second gateway tab and no authentication-mode selector.
7. **AII-FR-07** An API key field is a password-style field that is never populated with a stored key. A tab whose key is stored renders the record's masked hint beside the field, says that leaving the field empty re-verifies with the key already held, and does exactly that (per `../core/AAP-ai-api-integrations.md` AAP-FR-32) — so a configured provider is checked again without the author holding their key a second time. A key the author types replaces the stored one only on the next successful verification.
8. **AII-FR-08** Every API-level tab states that its key is required. The Custom tab labels the field as the gateway secret, sent as a bearer token; on Custom, a local host such as Ollama accepts any value. Verifying with the field empty while no key is stored renders the `key_missing` failure in the status line, and no request is sent.
9. **AII-FR-09** Verification is explicit: activating Verify in an API-level tab invokes "verify ai api integration" with the tab's provider, the base URL currently in the field, and the key currently in the field. The status line renders the outcome — verified with the reported time on success, or the typed failure the operation returned, named in terms the author can act on. A `tls_untrusted` failure renders the host and the cause — unknown issuer, expired certificate, or host name mismatch, or a general certificate failure for `other` — in the same line, and it never reads as an unreachable host.
10. **AII-FR-10** A successful verification is what commits an API-level configuration; the fields hold candidates until then, and a base URL or key that has never verified successfully is not stored. Reopening the section shows the last configuration that verified, not an abandoned candidate.
11. **AII-FR-11** Editing an API-level tab's base URL or key away from what last verified returns the tab to an unverified presentation, without invoking any operation.
12. **AII-FR-12** An API-level tab's model selector is the filterable selector of AII-FR-36. It offers the options carried by the provider's record, preceded by an entry meaning the provider's own default, which is what an unset selection renders as. The status line beneath it states whether the options came from the endpoint or from the application's bundled list, and choosing one invokes "set ai api model" at once. On the Custom tab the status line states that the list came from the Custom gateway, and each option may name the route or routes its model supports: "chat", "responses", or both where the model's `mode` is null or absent (per `../core/AAP-ai-api-integrations.md` AAP-FR-RTMZ). Filtering and keyboard behaviour are those of AII-FR-36 through AII-FR-40.
13. **AII-FR-13** An API-level tab's activation control is enabled only while that integration is verified. Activating it invokes "set active ai api integration" for that provider; on success that tab renders the active marker and every other tab in the level renders its activation control again. The marker follows the `active` flag of each record rather than the author's last click, so the sole verified provider on a machine renders as active without ever having been activated (per `../core/AAP-ai-api-integrations.md` AAP-FR-14).
14. **AII-FR-14** Clear in an API-level tab invokes "clear ai api integration" for that provider, returning it to its unconfigured presentation: the provider's default base URL, no stored key, no masked hint, no model selection, no discovered model list, and no activation.
15. **AII-FR-15** An API integration whose stored key can no longer be read renders as such in its status line and keeps its stored base URL and model selection; it is neither cleared nor silently re-verified, and it cannot be activated until it verifies again.
16. **AII-FR-16** The Agentic level's tab strip holds the CLI integrations. A tab renders the configuration fields its own integration has and no others — a binary path field with detection and a file picker for a CLI, that same field plus a Subscription and Custom Gateway sub-tab strip with the credential fields of each for Claude Code (AII-FR-IUUM, AII-FR-49), that same field plus a Login folder and Access token sub-tab strip for Codex (AII-FR-LOYM), that same field plus an API key field for Mistral Vibe (AII-FR-BZYD) — while the Verify action, the verification status line, the model selector, the reasoning-effort selector, the per-task section, and the activation control are common to every tab and occupy the same positions in every tab. A tab whose vendor is not implemented yet renders them disabled (AII-FR-OTQY).
17. **AII-FR-17** When an implemented (AII-FR-OTQY) CLI-kind tab renders with no stored path, and for Claude Code while its Subscription sub-tab is open, the section invokes "detect agentic cli binary" for that vendor and fills the field with what it returns, marking the value as detected. A detection that finds nothing leaves the field empty and says so in the status line.
18. **AII-FR-OTQY** In the Agentic level, the Claude Code, Codex, and Mistral Vibe integrations are implemented. Every other tab stays selectable and renders its label grayed. Its panel starts with the statement "To Be Implemented...", and every field, selector, and action below it is grayed and disabled. The section invokes no operation for such a tab. An active record still renders its active marker.
    - *Why:* Only Claude Code, Codex, and Mistral Vibe are tested, and a vendor that looks configurable leads the author to depend on a backend that does not work.
18. **AII-FR-18** The author may replace a CLI-kind tab's path with one of their own, typed into the field or chosen through a file picker. A path the author supplied is marked as such and is never overwritten by a later detection.
20. **AII-FR-20** Activating Verify in an implemented (AII-FR-OTQY) agentic tab invokes "verify agentic integration" with the tab's vendor and the configuration that integration carries — the path for OpenCode, the path together with the fields of the open sub-tab for Codex (AII-FR-RNSO, AII-FR-NXAV), the path together with the API key for Mistral Vibe (AII-FR-MXZF), and the path together with the credential fields of the selected sub-tab and the environment variables for Claude Code (AII-FR-51, AII-FR-HOKG). The status line renders the outcome: the reported version on success, or the typed failure the operation returned, named in terms the author can act on.
21. **AII-FR-21** A successful verification is what commits an agentic configuration; the fields hold candidates until then, and a configuration that has never verified successfully is not stored. Reopening the section shows the last configuration that verified, not an abandoned candidate.
22. **AII-FR-22** Editing an agentic tab's configuration away from what last verified returns the tab to an unverified presentation and clears the displayed version, without invoking any operation.
23. **AII-FR-23** An agentic tab's model selector is the same filterable selector as an API-level tab's (AII-FR-36). It offers the options carried by the vendor's record, preceded by an entry meaning the backend's own default. The status line beneath it states whether the options came from the installed CLI or from the application's bundled list, and choosing one invokes "set agentic integration model" at once with no task named, which is what sets the backend's default model.
    The **model selector of a per-task row** (AII-FR-QDLW) selects the model that row's kind of work uses. It offers a "same as default" entry first, followed by the same options the default selector offers, in the same filterable panel; choosing an option invokes "set agentic integration model" naming that row's canonical task kind, and choosing "same as default" invokes it naming that same kind with no model, which returns the row to the default. Every agentic tab renders the default selector and the per-task section's model column, whichever vendor the tab is for.
24. **AII-FR-24** An agentic tab's reasoning-effort selector offers the levels `../core/AIC-agentic-integrations.md` AIC-FR-SFMS offers for the default model, preceded by the same backend-default entry, and choosing one invokes "set agentic integration effort" at once with no task named, which is what sets the backend's default effort. A vendor that declares no effort levels renders no effort selector at all.
    The **effort selector of a per-task row** (AII-FR-QDLW) selects the effort that row's kind of work uses. It offers a "same as default" entry first, followed by the levels AIC-FR-SFMS offers for that row's effective model; choosing a level invokes "set agentic integration effort" naming that row's canonical task kind, and choosing "same as default" invokes it naming that same kind with no effort, which returns the row to the default. A vendor that renders no effort selector renders no effort column in the per-task section either, and no disabled control stands in its place.
25. **AII-FR-QDLW** An agentic tab holds **one per-task section**, a single disclosure sitting below both default selectors and holding one row for each kind of work a run hands to this backend — Work, Review, Reconciliation, PR maintenance, and Drift check, in that order. A row is that kind's label followed by its own model selector and its own effort selector on one line, aligned into a model column and an effort column headed by the name of the default each follows. Each selector's accessible name carries both the row's task label and the dimension it selects, so the two are told apart by anybody who cannot see which column they stand in. The two selectors of a row are independent of each other and of every other row: a kind of work may take a model of its own and the default effort, an effort of its own and the default model, both, or neither, and returning one selector to "same as default" returns that kind to one default and never to two. The section holds one open state, so the author opens the five kinds of work once and sees every selection a run resolves in a single reading.
    **A row is labelled for the author and identified by its canonical task kind**, and the two are fixed against each other: the Work row is `work`, the Review row is `review`, the **Reconciliation row is `semantic_rebase`**, the **PR maintenance row is `pr_maintenance`**, and the **Drift check row is `drift_check`** — the five kinds the execution boundary resolves selections for (per `../tools/EAC-execute-agent-cli.md` EAC-FR-IRRD), the label being what the run surfaces of this application already call that work, and the canonical kind being the one the backend holds its selections under (per `../core/AIC-agentic-integrations.md` AIC-FR-10). The section sends the canonical kind and never the label: every "set agentic integration model" and "set agentic integration effort" a row invokes names that row's canonical kind, and each of a row's two selectors reads its own value from the record's entry under that same kind. What a row shows is therefore what a turn of that kind resolves when the run reaches it (per `../core/AIC-agentic-integrations.md` AIC-FR-19), and the Reconciliation row is what a semantic-rebase turn runs on.
26. **AII-FR-25** An agentic tab's activation control is enabled only while that integration is verified. Activating it invokes "set active agentic integration" for that vendor; on success that tab renders the active marker and every other tab in the level renders its activation control again. The marker follows the `active` flag of each record, so the sole verified backend on a machine renders as active without ever having been activated (per `../core/AIC-agentic-integrations.md` AIC-FR-13).
27. **AII-FR-PMZK** The per-task section is closed until the author opens it, and its summary counts the rows that differ from the defaults rather than naming them. A row counts once whether it overrides its model, its effort, or both, so the summary is a count of the kinds of work configured apart from the defaults and never of the selectors changed, and it reads out of five whichever vendor the tab is for. A tab whose backend is configured one way for everything therefore reads as the two default selectors and one closed line.
    **The summary counts what the section renders**, so it and the rows beneath it always agree. A record can hold an override in a dimension the tab has no column for — the backend keys its two maps on the turn kind alone and keeps a stored selection through a degradation (per `../core/AIC-agentic-integrations.md` AIC-FR-10, and AII-FR-27) — and an override the author is shown no selector for is counted by neither the summary nor the row. It is held, not lost: the section neither clears it nor writes on its account, and it is the value the row reads again if the vendor comes to declare that dimension. What the summary therefore reports is the number of kinds of work the author can see configured apart, which is the number they can act on.
28. **AII-FR-26** Clear in an agentic tab invokes "clear agentic integration" for that vendor, returning it to its unconfigured presentation: no path or base URL, no stored credential and no masked hint (for Claude Code, no gateway field and no environment variable, with its Subscription sub-tab open; for Codex, with its Login folder sub-tab open), no version, no selections, and no activation. Detection does not re-run for the rest of that visit to the section, because refilling the field the author just emptied would undo the action they took. Leaving the section ends that suppression: on a later visit the tab renders with no stored path like any other, so AII-FR-17 applies again and a detected path is offered afresh — an offer, never a stored value, and identical to what the tab shows after a relaunch.
28. **AII-FR-27** An agentic integration the backend reports as degraded renders as such in its status line and keeps its stored configuration and selections — a tab whose binary no longer exists on disk, and a tab whose stored credential can no longer be read, which the Claude Code, Codex, and Mistral Vibe tabs can report. None is cleared nor silently re-detected, and none can be activated until it verifies again.
29. **AII-FR-28** Every action in this section applies immediately rather than through a section save, so the section holds no dirty state and contributes nothing to the Settings window's save-before-close sweep (per `GLS-global-settings.md` GLS-FR-13 and GLS-FR-16). A selection the backend refuses changes nothing the section shows: the control keeps the value it held before the choice, every summary count keeps the number it held, and the typed error the operation returned is rendered inline beside that control rather than as a modal or a transient notification.
30. **AII-FR-29** A tab whose integration is unconfigured renders a first-class empty state naming what is needed rather than an error, and both levels render and are navigable with every integration in the section unconfigured.
31. **AII-FR-30** No credential is displayed anywhere in this section beyond its record's masked hint, in either level and whether it is an API key, Claude Code's OAuth token, Claude Code's gateway token, Codex's access token, or Mistral Vibe's API key. A credential the author types is not echoed back into the field's rendered value, into a status line, into a validation message, into an error message, or into any URL the section displays.
32. **AII-FR-31** The Project section of Project settings names both the agentic integration and the AI API integration the open project resolves to and how each resolved, read from "get project agentic integration" and "get project ai api integration" when the section mounts (per `SET-project-settings.md` SET-FR-13 and SET-FR-14): as inherited from that level's global choice, as an override belonging to this project, or as nothing resolved at all.
33. **AII-FR-32** Each control's Change action offers the integrations of its own level that are configured and verified, plus an entry meaning "inherit the global choice". Confirming an integration invokes that level's "set project agentic integration" or "set project ai api integration" with it, and confirming the inherit entry invokes the same operation with none, clearing that level's override. The agentic control offers only implemented integrations (AII-FR-OTQY). A recorded override to an integration that is not implemented still renders as the project's choice, so the author can change it. Either applies at once, so both controls sit outside the Project section's dirty state (per `SET-project-settings.md` SET-FR-08).
34. **AII-FR-33** When a get operation reports that a recorded override no longer resolves — its integration was cleared or has stopped verifying — that level's control says so and names what is in effect instead, rather than presenting the dead override as the project's choice.
35. **AII-FR-34** When a level has no integration configured at all, its control says so and names that level's own Global settings section — AI API or Agentic AI — as where one is configured, exactly as the GitHub token control names its own section (per `SET-project-settings.md` SET-FR-12).
36. **AII-FR-35** Neither Project settings control renders a base URL, an API key, a masked hint, a binary path, a model list, or a verification state; each is a single line naming the resolved integration and how it resolved, plus one action.
36. **AII-FR-BGCM** The agentic integration of the Project section runs every turn of the project except a stage that has its own override. The Implementation section of Project settings sets those overrides (per `SET-project-settings.md` SET-FR-EHKP), and it offers verified integrations on the terms of AII-FR-32, together with the protocol agent backends that serve the stage (per `PAS-protocol-agent-settings.md`).
36. **AII-FR-RVKD** The Agentic AI section renders the Protocol backends part of `PAS-protocol-agent-settings.md` below its tab strip and the open tab's panel. The part does not change which tab is open, and no tab changes the part.
37. **AII-FR-36** A model selector in either level is a selector the section renders itself rather than a native one, and it opens into a panel carrying a filter box above its options. The box takes focus when the panel opens, so a model is reached by typing rather than by scrolling a list that may run to hundreds of entries. What the author typed is discarded when the panel closes, so the selector always reopens showing everything the record offers.
38. **AII-FR-37** The filter narrows the panel to the options whose label or whose model identifier contains what the author typed, matched without regard to case and without requiring the match to begin either string. Matching applies to every entry in the panel, including the default entry, and an empty box offers all of them.
39. **AII-FR-38** The selector states how many options the filter is showing out of how many the record carries, so a filter narrowing hundreds of models to a handful reports what it did rather than leaving the author to guess whether the rest exist.
40. **AII-FR-39** A filter matching nothing renders a first-class row in the panel saying so rather than an empty panel, nothing in that state is selectable, and the current selection is left as it was.
41. **AII-FR-40** The selector is operable from the keyboard alone: the arrow keys move a highlight through the options the filter is showing, Enter commits the highlighted option exactly as clicking it would, and Escape closes the panel leaving the selection untouched. Closing by either route returns focus to the selector.
41. **AII-FR-SSVL** The highlight belongs to an option identifier and not to a position in the list. When the options change while the panel is open, the highlight stays on the option with the same identifier, so Enter commits that option. When that option leaves the list or becomes not selectable, the highlight moves to the first selectable option. A change of the filter also moves the highlight to the first selectable option that the filter shows. The pointer moves the highlight only when the pointer moves: a list that changes below a pointer at rest does not move the highlight. This requirement applies to each surface that renders this selector, also where that surface cites only some of AII-FR-36 to AII-FR-40.
42. **AII-FR-41** The OpenRouter tab renders a reasoning selector only while a model is selected whose record declares reasoning. The Custom tab always renders the reasoning selector of AII-FR-XGIM, with or without a selected model. The Anthropic and OpenAI tabs render none, although their models declare reasoning (`../core/AAP-ai-api-integrations.md` AAP-FR-HTRQ): the reasoning of those models is chosen in the agent editor alone.
43. **AII-FR-42** Where the selected model declares levels of its own, the reasoning selector offers exactly those levels, in the order the record carries them and no others, so the author is never offered a depth the selected model cannot honour.
44. **AII-FR-43** Where the selected model declares reasoning but no levels, the reasoning selector offers only off and on. A model whose reasoning is mandatory offers no off entry in either shape, and the selector says that the model always reasons rather than presenting a disabled control.
45. **AII-FR-44** The reasoning selector is preceded by an entry meaning the model's own default, which is what an unset choice renders as, and which states what the model does when nothing is asked of it.
46. **AII-FR-45** Choosing a reasoning entry invokes "set ai api reasoning" at once, and choosing the model-default entry invokes it with none.
47. **AII-FR-46** Changing the selected model re-renders the reasoning selector against what the newly selected model declares, and a choice the new model does not offer is not carried across — the selector returns to the model-default entry, matching the choice the record now holds (per `../core/AAP-ai-api-integrations.md` AAP-FR-29).
48. **AII-FR-47** A level the record carries that the application ships no knowledge of is offered like any other, labelled with the identifier the record gives it, because the record's levels are the whole of what the selector presents.
49. **AII-FR-48** When the OpenRouter tab holds a model list in which no model declares reasoning at all, the tab says the endpoint must be verified again before reasoning can be offered. A list that predates the application's knowledge of reasoning is indistinguishable, from the selector's side, from a list of models that simply cannot reason, and in both cases AII-FR-41 renders no reasoning row — so without this the author is left with a control that is absent for no stated reason.
50. **AII-FR-49** The Subscription sub-tab of the Claude Code tab renders an OAuth token field, and no other tab or sub-tab in either level renders one — the only other credential fields in the section are the API key fields of AII-FR-07, the gateway token field of AII-FR-PHFX, the access token field of AII-FR-XXSQ, and the API key field of AII-FR-BZYD. The OpenCode tab renders no token field and holds no token value, and nothing an author types into the Claude Code, Codex, or Mistral Vibe fields is carried into any other tab of either level. The field is a password-style field that is never populated with a stored token, and it states that Claude Code requires one because that CLI is expected to run where it cannot sign in for itself.
51. **AII-FR-50** The Subscription sub-tab validates a token the author types against `^sk-ant-oat01-[A-Za-z0-9_-]+$` and against nothing else, locally and on every keystroke, invoking no operation and reaching no service to do it. A value that is non-empty and does not match renders an inline validation message on the field naming the shape a token takes; that message quotes no part of what was entered, and an empty field renders no such message.
52. **AII-FR-51** Verify is available in the Subscription sub-tab only where the tab can produce a complete configuration: a token that satisfies AII-FR-50 is entered, or the field is empty and the record reports a stored token. An empty field with no stored token leaves Verify unavailable, and a non-matching value leaves it unavailable whatever the record holds, so the section never submits a configuration the backend would refuse as `token_missing` or `token_malformed`.
53. **AII-FR-52** A Subscription sub-tab whose token is stored renders the record's masked hint beside the empty field, says that leaving the field empty re-verifies with the token already held, and does exactly that — invoking "verify agentic integration" with the path alone, which the frontend can do without ever reading the token. A token the author types replaces the stored one only on the next successful verification, and the same masked hint is rendered afterwards whichever route verified.
54. **AII-FR-53** A token the author types, into either sub-tab, exists in the section only as the value of the field it was typed into, and only until the submission carrying it resolves: it is not retained in any persisted UI state, not carried across a tab change or a visit to another section, and not restored when the tab is reopened. A tab reopened after a successful verification renders an empty field and a masked hint, which is indistinguishable from what it renders after a relaunch.
55. **AII-FR-54** The AI API level explains, above its tab strip and before any field, what it configures and who uses it: the endpoints the application calls for itself, whose model and reasoning selections serve the driver classifier of an agent group, the progress update of voice mode, and the default agent while it has no model of its own, while every other conversational agent runs on the model and reasoning its own description carries in the Agents section, served by the endpoint and key of the AI API provider the open project resolves to (`AGT-agents.md` AGT-FR-01, and `GLS-global-settings.md` GLS-FR-24 for where that section sits) and an agent turn a graduation hands out runs on the model and the reasoning effort the Agentic AI section holds for that kind of task. The explanation says that every other agent uses the model in its own description, and no text in this level says or implies that a selection made here changes what another agent runs on, except the Custom tab's reasoning effort line (AII-FR-XGIM). It also says that agents are served by the provider active for the project, so activating a provider here changes the endpoint every agent uses. The selections themselves are unaffected by it: the model selector and the reasoning selector behave exactly as AII-FR-12 and AII-FR-41 through AII-FR-46 state.
56. **AII-FR-QSOR** Every tab in the AI API level renders a **Turn timeout** field that holds whole seconds. It shows the provider's stored turn timeout, or is empty with the placeholder `300` where none is stored. A whole number from 30 to 3600 is committed at once (AII-FR-28), an empty field clears the stored value, and any other entry is not committed.
57. **AII-FR-QTZF** One line beneath the turn timeout field says that it bounds each agent conversation turn on this provider, and that an empty field uses the project's execution timeout or five minutes. On blur, an entry that was not committed is replaced by the stored value.

58. **AII-FR-IUUM** The Claude Code tab renders a sub-tab strip with two sub-tabs, Subscription and Custom Gateway, at its top. The Subscription sub-tab renders the binary field below the strip. The Custom Gateway sub-tab renders no binary field, because its verification runs no binary (`../core/AIC-agentic-integrations.md` AIC-FR-QHLN). The sub-tab that opens is the one that matches the record's authentication mode. Choosing a sub-tab invokes no operation and commits nothing. Verify submits the fields of the sub-tab that is open and the fields of no other.
59. **AII-FR-PHFX** The Custom Gateway sub-tab renders a base URL row and a token row, in that order. The base URL is the Amazon Bedrock base URL of the gateway, with any path prefix the gateway gives. The token row holds the token variable name field and the gateway token field in one joined frame, written as `NAME = token`, with the name field first. It has the same form as the joined image name and tag fields of the Docker section (`SET-project-settings.md` SET-FR-21). The name field has a fixed width and the token field takes the rest of the frame. The name field shows the stored name, or `ANTHROPIC_AUTH_TOKEN`, and is editable. The token field is a password-style field that is never populated, and it shows the gateway masked hint. Verify sits on the token row, after the frame.
60. **AII-FR-EJMG** Both sub-tabs render the same Environment variables field below the credential row. It holds one `NAME=value` entry on each line, is optional, and shows the stored entries. It says that the entries are stored in the settings file and that credentials belong in the token field. In the Custom Gateway sub-tab it also names `AWS_REGION` and `ANTHROPIC_DEFAULT_OPUS_MODEL`, `ANTHROPIC_DEFAULT_SONNET_MODEL`, and `ANTHROPIC_DEFAULT_HAIKU_MODEL` as optional entries for the gateway's region and model IDs. A blank line is ignored. An edit returns the tab to an unverified presentation.
61. **AII-FR-DKDC** Verify in the Custom Gateway sub-tab invokes "verify agentic integration" with `auth_mode = "custom_gateway"`, the base URL, the token variable name, a newly typed token only, and the environment variables when they differ from the stored ones, and with no path. It needs no binary path. On success the status line states that the Bedrock gateway token is stored and that the configuration is verified, and it names no model count and no version (`../core/AIC-agentic-integrations.md` AIC-FR-QHLN). On failure it states the typed failure.
62. **AII-FR-HOKG** The Custom Gateway sub-tab checks its fields locally on every keystroke and invokes no operation. Verify is available only when the base URL is not empty, the token variable name matches `^[A-Za-z_][A-Za-z0-9_]*$`, every non-blank environment line is a valid entry, and a token is typed or stored. An inline message names the failing field and quotes no entered value.
63. **AII-FR-ZIEG** Below the model selector's status line, the Custom tab shows the selected model's **detected values**: the context size in tokens and the capabilities, in the order the record holds them (per `../core/AAP-ai-api-integrations.md` AAP-FR-JQIJ). A null value is not shown. The line is absent when no model is selected or the model has no detected value.
63. **AII-FR-GBTN** Below the detected values, the Custom tab shows an **Images** row for the selected model, with its status, a **Check images** action, and a **Send images** checkbox. The status is `supported` or `not supported` with the check time, else `declared by gateway`, `text only, declared by gateway`, or `not checked`. The row is absent when no model is selected.
63. **AII-FR-RYPC** Check images invokes "check ai api model images" for the selected model and is disabled while the check runs. A typed failure renders inline in the row and keeps the earlier status. The tab reads "list ai api model image checks" when it opens and after each verification.
63. **AII-FR-NHZD** When "list ai api model image checks" is refused with `no_project_open`, the images row states that images are checked per project, and it shows no action and no checkbox.
63. **AII-FR-QJTA** Send images is checked where the model gets images: by the stored `images_enabled`, else by the `accepts_image_input` of the model, so it is checked for a model that nobody checked. A change invokes "set ai api model images enabled" at once. It is unchecked and disabled for `not supported` and for `text only, declared by gateway`.
64. **AII-FR-XGIM** The Custom tab's **Reasoning effort** selector offers the model-default entry, then `none`, `low`, `medium`, and `high`. Choosing an entry invokes "set ai api reasoning" at once, and the model-default entry invokes it with none. One line beneath it states that the value is the default for every Custom model and that an agent's own reasoning wins over it.
65. **AII-FR-UQLF** Every AI API tab renders a **Max context size** field. Only the Custom tab also renders a **Max output tokens** field, above it. Each field shows the stored value, or is empty. On Enter or on blur, a valid entry commits through its own set operation, and an empty field commits a clear.
66. **AII-FR-TWIR** A token field holding any entry other than empty or a whole number from 1 to 4,294,967,295 shows an inline message that names the rule, quotes no entered value, and commits nothing. On blur such an entry is replaced by the stored value. A refusal from the backend renders inline beside the field (AII-FR-28).
67. **AII-FR-FBVE** The max output tokens field has the placeholder `128000` and states that an empty field uses that limit. The max context size field has the placeholder `1000000`. It states that its value wins over the reported size, that it is the window for the size limit and the history budget (per `../core/AGC-agent-conversations.md` AGC-FR-GMSF), and that the host never gets it.
68. **AII-FR-ALMT** The model and reasoning that the AI API section stores serve the driver classifier of an agent group, the progress update of voice mode (`../core/AGC-agent-conversations.md` AGC-FR-YMFC), and the default agent while it has no model of its own. The section states each reader. Every other conversational agent runs on its own model.
69. **AII-FR-LOYM** The Codex tab renders a sub-tab strip with two sub-tabs, Login folder and Access token, at its top, in the form of AII-FR-IUUM. Both sub-tabs render the binary field below the strip. The sub-tab that opens is the one that matches the record's Codex authentication mode. Choosing a sub-tab invokes no operation and commits nothing.
70. **AII-FR-RNSO** The Login folder sub-tab renders, below the binary field, one statement that Codex's own `codex login` writes `~/.codex` and that a run mounts that folder. It renders no credential field. Verify sits on the binary row and invokes "verify agentic integration" with the path and `auth_mode = "login_folder"`.
71. **AII-FR-XXSQ** The Access token sub-tab renders an access token row below the binary field, and Verify sits on that row. The field is password-style and never holds a stored token. It shows the masked hint of a stored token, and says that the token comes from the access-token settings of the ChatGPT workspace. AII-FR-53 holds a typed token.
72. **AII-FR-NXAV** The Access token sub-tab checks a typed token on every keystroke: trimmed, it is non-empty, at most 16384 bytes, and free of whitespace and control characters. An inline message reports a failing value and quotes none of it. Verify needs a valid typed token or a stored one, and sends the path, `auth_mode = "access_token"`, and any typed token.
72. **AII-FR-BZYD** The Mistral Vibe tab renders an API key row below the binary field, and Verify sits on that row. The field is password-style and never holds a stored key. It shows the masked hint of a stored key. Its note names the page of the Mistral account where the author makes the key, `https://chat.mistral.ai/code/extensions`, as a link that opens in the browser of the system. AII-FR-53 holds a typed key.
72. **AII-FR-MXZF** The Mistral Vibe tab checks a typed API key on every keystroke with the rules of AII-FR-NXAV. An inline message reports a failing value and quotes none of it. Verify needs a valid typed key or a stored one, and sends the path and any typed key.
73. **AII-FR-BMGM** The effort list of a selector follows its effective model. When the default model or a row's model changes, the effort selectors that model governs list the levels AIC-FR-SFMS offers for the new model at once. A stored effort that the new model does not offer renders as the default entry of its selector, as the record reports it.
74. **AII-FR-FMRF** On the event "ai api models changed", an open AI API section invokes "list ai api integrations" again and shows the new model lists and selections, with no reopen. It keeps the open tab, the typed base URL and key, and each shown error.

## Non-functional requirements
- Each section renders, navigates, and reports every integration's stored configuration without network access and without running any binary. Nothing in either section contacts a provider or an endpoint until the author activates Verify or Check images. The model list refresh at application start belongs to the backend (`../core/AAP-ai-api-integrations.md` AAP-FR-EHSG).
- Verify and Check images are the only actions in either section that leave the machine or run another program, and the section stays interactive while one is in flight — the action reports that it is working and every other control remains usable.
- The only credential-derived text either section ever renders is a masked hint. A key or a token is entered in its own field and nowhere else, and is not written to any log, error surface, or persisted UI state.
- Validating Claude Code's token, the fields of its Custom Gateway sub-tab, Codex's access token, and Mistral Vibe's API key is structural and entirely local: it decides whether a value is shaped like a token and nothing more, so the field answers on every keystroke on a machine with no network, and a token that is well-formed but revoked is indistinguishable here from one that works.
- Both sections are usable with no CLI installed, no endpoint reachable, and no key held: every control in both levels renders, and the only thing the author cannot do is activate.
- Both levels present the same shape — tabs, a verification status line, a model selector, an activation control — so that the difference between calling a model and driving an agent is a matter of which level the author is in, not of learning a second surface.
- Filtering a model list is entirely local: typing narrows options the record already carries and issues no operation and no request, so a provider offering hundreds of models stays responsive to every keystroke on a machine with no network.
- The reasoning the section offers for a model is only ever what that model's record declares. The section holds no list of level names of its own, so a provider adding, renaming, or withdrawing a level changes what the author sees without any change here. The Custom set is the one that the backend declares for every Custom model (per `../core/AAP-ai-api-integrations.md` AAP-FR-WSIC).
- The model selector is reachable and operable from the keyboard alone, and it is the same control in both levels, so nothing about choosing a model has to be learned twice.

## Open questions
- Whether two selections made in quick succession should be ordered, refused, or left to settle as they arrive. Every action in this section applies at once (AII-FR-28) and none of them sequences against another: a model, a reasoning level, an activation, and a Clear each replace the level's copy of a record when the backend answers, so overlapping actions settle in the order the answers arrive rather than the order the author made them. The case that matters is a reasoning choice sent while a model change is still in flight, because the backend validates a reasoning choice against the model it has already stored (per `../core/AAP-ai-api-integrations.md` AAP-FR-27) rather than the one the author was looking at.
- Whether an action in flight should be visible. The verification status line reports that Verify is working (AII-FR-09), and no selector reports anything of the kind, so a selection against a slow backend looks like a selector that did not take.
