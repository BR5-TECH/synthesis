# Agent registry

**Spec code:** `AGR`
**HLD:** DR-2

## Intent
The backend home for the author's **conversational agents**: the named personas Synthesis may hold a conversation with on their behalf, each carrying a nickname it is addressed by, optionally a title naming the role it is there to take, a model, the reasoning that model can be asked for, and optionally the instructions it works under. An agent names no provider: the model is one that the AI API provider active for the open project serves (`AAP-ai-api-integrations.md` AAP-FR-APRV), so changing the active provider moves every agent to the new provider's endpoint and credential at once. One agent is **built in**: Gerald, the **default agent**, which answers where the author names nobody. It is always present, and it keeps a memory (`MEM-agent-memory.md`). Each other persona has one of two **scopes**. A **Project agent** is stored in the project, is committed to the `synthesis` branch, and is shared by every contributor, so a team argues with the same reviewer under the same instructions. A **Personal agent** is stored on the author's machine and follows the author into every project, because the reviewer an author has taught to argue about specifications is worth having in every repository they open. This module owns both kinds of definition, the uniqueness of a nickname inside a scope, the rule that a Project agent shadows a Personal agent of the same nickname, and the resolution of a typed nickname to the agent a project means by it; the conversations themselves are `AGC-agent-conversations.md`'s. Out of scope: holding a conversation, assembling a request, and calling a model, none of which happens here — this module describes who may be spoken to and never speaks to them; anything an agent could *do* by itself, since a persona here carries no tool, no filesystem reach, and no ability to run a command, which is what separates it from the agent backends of `AIC-agentic-integrations.md` — an agent's two skill lists only change which skills the skill tools every turn already has return, and what a turn does for a persona, delegation to other agents among it, belongs to `AGC-agent-conversations.md` and `DLG-agent-delegation.md`; and any credential, since the key behind the active provider is `AAP-ai-api-integrations.md`'s alone.

## Contract surface
The module owns the Personal agent registry inside the user-global store (`GSS-global-settings-storage.md` GSS-FR-30), the Project agent files inside the project's `.synthesis/` (`PSS-project-settings-storage.md` PSS-FR-AGFL), and the Tauri commands below. Names match `../ui/AGT-agents.md` byte-for-byte.

### The agent record

```
Agent {
  id,                   // opaque, generated at creation, stable for the agent's lifetime
  nickname,             // the handle the agent is addressed by; unique inside its scope
  title:                string,                   // the role it takes, e.g. "UI/UX designer";
                                                  //   trimmed, and "" when the author named none
  model_id:             string,                   // a model of the active AI API provider; no provider id is stored
  reasoning:            ReasoningChoice | null,   // AAP's shape; null means the model's own default
  instructions:         string,                   // free text; empty when the author supplied none
  voice:                string,                   // a plain voice name; "" means the provider's default voice
  voice_speed_percent:  number | null,            // 50..200; null means the provider's speed (AGR-FR-EPYX)
  voice_style:          string,                   // "" means the provider's style
  skills:               string[],                 // paths of the project skills this agent may use
                                                  //   (AGR-FR-IGIL); always [] for a Personal agent
  disabled_skills:      string[],                 // paths of the synthesis skills this agent may not
                                                  //   use (AGR-FR-HMVQ); held by both scopes
  card:                 AgentCard,                // the agent card (AGR-FR-KPNV)
  identity:             string | null,            // the owner of its memory (AGR-FR-KILA); null with no memory
  created_at,           // RFC 3339 UTC; "" for a Project agent
  updated_at            // RFC 3339 UTC; "" for a Project agent
}

AgentCard {
  name:        string,
  description: string,
  skills:      { name: string, description: string }[],
  edited:      boolean           // true when the author wrote this card
}
```

`AgentDraft` is that same record without `id`, `identity`, `created_at`, and `updated_at`, and is what `create_agent` and `update_agent` carry. Its `card` is `{ name, description, skills } | null`, where null keeps the stored card.

### Scope, availability, and the roster record
An agent has one scope. A Project agent is read from the open project; a Personal agent and the default agent are read from the user-global store.

```
AgentScope = "project" | "personal" | "builtin"   // "builtin" is the default agent alone
```

An agent can only be spoken to while an AI API provider resolves for the open project, that provider still serves the model the agent chose, and no Project agent of the same nickname shadows it. The first two are properties of the AI API registry and the third is a property of the open project, so all three are computed at read time and never stored:

```
AgentAvailability =
  | "ready"
  | "provider_unconfigured"      // no AI API provider is configured at all
  | "provider_unverified"        // providers are configured, but none resolves for the project
  | "model_unavailable"          // the active provider does not offer this model
  | "shadowed"                   // a Personal agent hidden by a Project agent of the same nickname

ProjectAgent {
  agent:                Agent,
  scope:                AgentScope,
  availability:         AgentAvailability
}
```

### Tauri commands

Reads:
- `"list project agents"` → `list_project_agents()` → `ProjectAgent[]`, the **roster** of the open project: the default agent first, then every Project agent and every Personal agent, each with its scope and its availability, ordered by nickname case-insensitively, a Project agent before a Personal agent of the same nickname. Errors with a typed `no_project_open` when no project is open.
- `"list personal agents"` → `list_personal_agents()` → `ProjectAgent[]`, every Personal agent ordered by nickname case-insensitively. Answers with no project open. While a project is open, a Personal agent that a Project agent shadows reports `shadowed`.

- `"load default agent"` → `load_default_agent()` → `DefaultAgent`. Answers with no project open, and then `project_model` is null.

```
DefaultAgent {
  agent: Agent,                            // the stored record, with no project model applied
  project_model: { model_id, reasoning } | null,  // of the open project (AGR-FR-HTPR)
  background_model: { model_id, reasoning } | null   // of the machine (AGR-FR-DRVN)
}
```

Writes (the scope names the store the write goes to):
- `"create agent"` → `create_agent(scope, draft)` → `Agent`, or a typed error (`nickname_empty`, `nickname_invalid`, `nickname_reserved`, `nickname_taken`, `provider_unconfigured`, `provider_not_verified`, `unknown_model`, `reasoning_unsupported`, `unknown_effort`, `reasoning_mandatory`, and `no_project_open` for the Project scope).
- `"update agent"` → `update_agent(scope, id, draft)` → `Agent`, or a typed `agent_not_found` alongside every error `create_agent` returns.
- `"delete agent"` → `delete_agent(scope, id)` → `ProjectAgent[]`, the agents of that scope as they stand afterwards, in the order of the matching read.
- `"regenerate agent card"` → `regenerate_agent_card(scope, id)` → `Agent`, or a typed `agent_not_found` or `card_generation_failed` (AGR-FR-NBRZ).

- `"save project default model"` → `save_project_default_model(choice | null)` → `DefaultAgent`, or a typed `no_project_open` alongside the model and reasoning errors of `create_agent`.
- `"save default background model"` → `save_default_background_model(choice | null)` → `DefaultAgent`, or the model and reasoning errors of `create_agent`. Answers with no project open.

`create_agent` and `update_agent` also return `card_invalid` (AGR-FR-HXCD). `create_agent` and `delete_agent` refuse the scope `builtin` with `agent_is_builtin`.

### Events
- `"agents changed"` — carries no payload, emitted after a create, an update, or a delete of an agent of either scope succeeds (AGR-FR-ZRJD). It names no agent and carries no agent content.

### Internal (no UI consumer; not a Tauri command and unreachable from the frontend)
- `default_agent()` — returns the default agent as the open project uses it, with the model of AGR-FR-HTPR applied, and its availability. Called by `FDS-factory-discussions.md`, `MNT-maintainer.md`, `APS-acp-server.md`, and `MEM-agent-memory.md`.
- `memory_identity(agent_id)` — returns the identity of an agent that has a memory, or null (AGR-FR-KILA). Called by `MEM-agent-memory.md` and `AGC-agent-conversations.md`.
- `resolve_project_agent(nickname)` — returns the `Agent` the open project's roster resolves that nickname to, or a typed refusal (`agent_not_found`, `agent_unavailable`). Called by `AGC-agent-conversations.md` when a turn is dispatched, which then resolves the provider through `resolve_agent_provider` (`AAP-ai-api-integrations.md` AAP-FR-APRV).

## Functional requirements
1. **AGR-FR-01** An agent is a conversational persona and nothing more: a nickname, an optional title, a model, a reasoning choice, optional instructions, an optional voice, the synthesis skills it turns off, an agent card, and, for a Project agent, a selection of project skills. No field of it names a tool, a command, or a permission, and the only paths it holds are the two skill lists, which grant no reach beyond the skill tools every turn has (AGR-FR-IGIL, AGR-FR-HMVQ). Nothing defined here can act on a project.
2. **AGR-FR-02** The Personal agents are user-global. A definition lives in `app_data_dir()/synthesis.toml` (`GSS-global-settings-storage.md` GSS-FR-30) beside the AI API providers it is served by, is never written into a project's `.synthesis/`, and is available before any project has been opened, so `list_personal_agents` answers on a machine with no project open.
3. **AGR-FR-03** An agent's `id` is opaque, generated at creation, and stable for its lifetime. A generated id is never `synthesis`, the id of the Synthesis participant (per `CMS-comments-storage.md` CMS-FR-MKEV), and never `gerald`. It is derived from neither the nickname nor any other field, so renaming an agent leaves its id unchanged.
4. **AGR-FR-04** A nickname is non-empty, carries no whitespace and no `@`, is not the reserved handle `all` in any case, and is stored exactly as the author typed it. The constraint applies to both scopes. Every part of it exists because a nickname is typed inline into a message to address the agent (per `../ui/AGT-agents.md` AGT-FR-24): one carrying a space could not be told from the words after it, one carrying an `@` could not be told from the sigil that introduces it, and `all` is the handle that addresses every agent on the project's roster (per `../ui/AGT-agents.md` AGT-FR-35). A nickname carrying whitespace or an `@` is `nickname_invalid`, an empty one is `nickname_empty`, and `all` in any case is `nickname_reserved`.
5. **AGR-FR-05** A nickname is unique inside one scope, compared without regard to case. A create or update that would collide with another agent of the same scope returns `nickname_taken` and writes nothing. An update that leaves the nickname unchanged is never refused for it, so two files merged with the same nickname stay editable. A Project agent and a Personal agent may carry the same nickname (AGR-FR-15). A create or an update of a Project agent that would collide with the nickname of a remote agent of the project is also `nickname_taken` (RAC-FR-JQZC).
6. **AGR-FR-06** An agent names a model that the AI API provider active for the open project currently offers, and names no provider. On every create and update the registry resolves that provider with `resolve_agent_provider` (`AAP-ai-api-integrations.md` AAP-FR-APRV) and validates the model and the reasoning through `validate_ai_api_selection` (AAP-FR-33), which is the same rule that governs the provider's own selection, so an agent can never be saved pointing at a model the active endpoint does not serve. With no provider resolved, a create or update returns `provider_unconfigured` where nothing is configured and `provider_not_verified` otherwise, and writes nothing.
7. **AGR-FR-07** An agent's reasoning choice is validated against its chosen model by those same rules: `reasoning_unsupported` for a model declaring no reasoning, `unknown_effort` for a level absent from that model's ladder, and `reasoning_mandatory` for switching reasoning off on a model that always reasons. A null choice means the model's own default and is always accepted.
8. **AGR-FR-08** Instructions are free text stored verbatim, and an empty value is an ordinary state rather than an unconfigured one. This module never parses, truncates, or interprets them; composing them into the prompt a turn works under is `../ai/CVL-conversation-loop.md`'s (CVL-FR-04).
9. **AGR-FR-09** `create_agent(scope, draft)` validates the whole draft before writing anything and returns the created record with its generated id. A Personal agent also carries its timestamps. A draft failing any validation writes nothing, so a rejected creation leaves the store byte-for-byte as it was.
10. **AGR-FR-10** `update_agent(scope, id, draft)` replaces every field of the draft, the nickname included, under exactly the validation `create_agent` applies. For a Personal agent it refreshes `updated_at` and leaves `created_at` untouched. An id naming no agent of that scope returns `agent_not_found`.
11. **AGR-FR-11** `delete_agent(scope, id)` removes the definition of one agent of that scope. Deleting a Project agent removes its file and cancels every turn in flight for that agent in the open project. Deleting a Personal agent removes it from every project and cancels every turn in flight for that agent in every project (per `AGC-agent-conversations.md` AGC-FR-20). It is idempotent.
12. **AGR-FR-12** A Project agent is stored in the project, in a file of its own under the synthesis root's `.synthesis/` (per `PSS-project-settings-storage.md` PSS-FR-AGFL). It is committed to the `synthesis` branch and shared by every contributor who fetches it. It needs no enrolment: it is addressable in the project at once. It holds persona fields only: nickname, title, model id, reasoning, instructions, voice, the project skill selection, and the synthesis skills it turns off.
12. **AGR-FR-ABCF** An agent's `voice` is a plain voice name and names no provider, so AGR-FR-20 holds. A Personal agent's voice stays on this machine, and a Project agent's voice travels with the project. A voice that the active provider does not offer falls back at speech time (per `VOP-voice-ai-providers.md` VOP-FR-RABZ).
12. **AGR-FR-EPYX** An agent's `voice_speed_percent` is an integer from 50 to 200, or null for the provider's speed. Its `voice_style` is free text of at most 200 characters, or `""` for the provider's style. "create agent" and "update agent" refuse a value out of range with `voice_options_invalid`.
13. **AGR-FR-13** `list_project_agents()` returns the roster of the open project: the default agent first, then every Project agent and every Personal agent, each with its scope and availability. Those are ordered by nickname without regard to case, a Project agent before a Personal agent of the same nickname. A project with no other agent returns the default agent alone. The `"list project agents"` command also holds each remote agent that is turned on for conversations, with scope `remote` (`RAC-remote-agent-conversations.md`). A remote agent is in no other read of the roster.
14. **AGR-FR-14** `list_personal_agents()` returns only the Personal agents, ordered by nickname without regard to case, and answers whether or not a project is open. While a project is open, each Personal agent that is shadowed in it reports `shadowed` (AGR-FR-15). With no project open, none is shadowed.
15. **AGR-FR-15** A Personal agent is **shadowed** in a project that holds a Project agent of the same nickname, compared without regard to case. The Project agent wins. The Personal agent reports availability `shadowed`, resolves to nobody there, and cannot be addressed there. It stays defined, nothing is rewritten, and it is addressable in every project with no Project agent of that nickname.
16. **AGR-FR-16** `availability` is computed at read time from the AI API registry and the provider the open project resolves to on this machine: `provider_unconfigured` when no provider is configured, `provider_unverified` when providers are configured but none resolves, `model_unavailable` when the resolved provider lacks the agent's model, and `ready` otherwise. A shadowed Personal agent reports `shadowed`. The computation makes no network request and reads no key.
17. **AGR-FR-17** An agent whose availability is anything but `ready` stays defined rather than being pruned, on the same principle a degraded integration is retained (per `AAP-ai-api-integrations.md` AAP-FR-09): an author is better served by a row naming what is wrong than by a persona that silently vanished when a key expired. A change of the active provider never rewrites a stored model or reasoning; an agent whose model the new provider does not offer is retained as `model_unavailable` until the author selects an available model.
18. **AGR-FR-18** `resolve_project_agent(nickname)` matches the nickname without regard to case against the open project's Project agents first, and a match is the result whatever its availability. Otherwise it matches the Personal agents that are not shadowed. A nickname matching nothing refuses `agent_not_found`. A match whose availability is not `ready` refuses `agent_unavailable`. It is not a Tauri command, so no frontend call reaches it.
19. **AGR-FR-19** A Personal agent is one definition for the machine. Editing it is felt at once by every project, and no project overrides its model, reasoning, or instructions. A Project agent is one definition for the project, and its edit reaches another contributor when that contributor syncs. A persona that must differ in one project is a Project agent of the same nickname, which shadows the Personal agent there.
20. **AGR-FR-20** No secret is held, returned, or accepted anywhere in this module, and no agent stores a provider id. A Project agent file holds no provider, no URL, no key, and no secret. The key behind the active provider lives in the application secret vault (`AAP-ai-api-integrations.md` AAP-FR-07). A stored record with a `provider` field loads without error, and the field is dropped on the next write.
21. **AGR-FR-21** Every command in the contract surface exists with a typed payload in the walking-skeleton build. A stub may keep both scopes in memory and report every agent `ready`, provided it returns the documented shapes.
22. **AGR-FR-22** Every command that reads or writes the Project scope errors with a typed `no_project_open` when no project is open, while the Personal commands answer regardless, because a Personal definition belongs to the machine and a Project definition belongs to a project.
23. **AGR-FR-23** An agent's **title** is the role it is there to take — `UI/UX designer`, `Developer` — free text carrying no constraint beyond being text, and it is normalized by **trimming**: leading and trailing whitespace is removed under the platform's standard string-trimming semantics before validation and before anything is written, while internal whitespace, casing, and every other character the author typed — braces included — survive byte-for-byte. A title that is unset, empty, or nothing but whitespace normalizes to `""`, which is an ordinary state rather than an unconfigured one: no validation refuses it, no error `create_agent` or `update_agent` returns names the title, and an agent carrying none is created, updated, addressed, and answered exactly as one carrying one. This module neither parses, bounds, nor interprets it — what a title means to a conversation is decided elsewhere, a comment snapshotting the value that stood when it was written (per `CMS-comments-storage.md` CMS-FR-65) and a prompt substituting it (per `../ai/CVL-conversation-loop.md` CVL-FR-04).
24. **AGR-FR-24** A stored record carrying no title at all reads back with a title of `""` (per `GSS-global-settings-storage.md` GSS-FR-30), which is the same value an author who named none stores. Nothing distinguishes the two, and no migration of the store is performed to tell them apart, so a registry written by a build that never held titles is read by this one without a step of its own.
25. **AGR-FR-WQBN** A Project agent whose model the provider resolved on this machine does not offer stays defined and reports `model_unavailable`, or the matching provider state. Nothing is rewritten in its committed file. A contributor whose provider offers the model sees the same agent as `ready`.
26. **AGR-FR-HTKX** Conversations that name an agent by nickname keep working when an agent changes scope or storage. A turn resolves its agent by nickname at dispatch (AGR-FR-18), so an agent that moved from one store to another is reached by the same tag.
27. **AGR-FR-ZRJD** A successful create, update, or delete of an agent of either scope emits `"agents changed"` to every window. A failed write emits nothing. Every window that shows agents reads them again, so a change made in the Settings window reaches the roster of the main window.
28. **AGR-FR-IGIL** A Project agent's `skills` is the list of the project skills it may use, each named by its `path` (`DSL-dynamic-skills-loading.md` DSL-FR-12), because a skill name is not its identity (DSL-FR-QMRX). Each conversational turn of that agent uses this list as the `project_paths` of its skill filter (DSL-FR-VJZD).
29. **AGR-FR-XWVP** The default `skills` of every Project agent is the empty list. A Project agent file with no `skills` key, which every file written before the key existed is, reads back with an empty list, and no migration writes one.
30. **AGR-FR-QKOV** A Personal agent has no project skill selection. Its `skills` is always the empty list on read, a Personal draft that carries entries is stored with an empty list and is not refused, and the Personal agent registry holds no `skills` field.
31. **AGR-FR-GBJL** `create_agent` and `update_agent` store a Project agent's `skills` with each entry trimmed, blank entries removed, and later duplicates removed, in the order given. No entry is checked against the skill registry, because a skill can be absent from one worktree and present in another. An entry that names no project skill has no effect.
32. **AGR-FR-LAQP** `resolve_project_agent` returns the agent with its stored `skills` and `disabled_skills`, so a turn uses both lists as they stand at dispatch. An edit of either list takes effect from the next turn and does not change a turn in flight.
33. **AGR-FR-HMVQ** An agent's `disabled_skills` is the list of the synthesis skills it may not use, each named by its `path` (`DSL-dynamic-skills-loading.md` DSL-FR-12). For the default agent, the list can name project skills too (AGR-FR-RUPU). A Project agent and a Personal agent both hold it. Each conversational turn of that agent uses this list as the `disabled_paths` of its skill filter (DSL-FR-VJZD).
34. **AGR-FR-WDZT** The default `disabled_skills` of every agent is the empty list, so every synthesis skill is available to it. A Project agent file or a Personal agent record with no `disabled_skills` key reads back with an empty list, and no migration writes one.
35. **AGR-FR-CJPB** `create_agent` and `update_agent` store the `disabled_skills` of either scope with the normalisation of AGR-FR-GBJL. No entry is checked against the skill registry, so a Personal agent keeps the paths it turned off in other projects. An entry that names no synthesis skill has no effect.

### The default agent
47. **AGR-FR-EVUC** The roster always holds one built-in agent, the **default agent**. Its id is `gerald`, its nickname is `Gerald`, and its scope is `builtin`. It cannot be created or deleted, and an update that carries another nickname is refused with `nickname_reserved`.
48. **AGR-FR-GALU** `Gerald`, in any case, is reserved. A create, and an update that sets it on another agent, is refused with `nickname_reserved`. A Project agent file with that nickname loads with availability `shadowed` and is not changed.
    - *Why:* a project must not replace the agent that holds the memory of the author.
48. **AGR-FR-KILA** An agent that has a memory has an **identity**: a random UUID (version 4) that is made one time and never changes. It comes from no nickname, no id, and no other field. The default agent is the one agent that has one. Each installation has its own, so a copy of the settings to an environment leaves it out.
48. **AGR-FR-RKST** An installation with no identity in its settings takes the one that the author file of the memory marks as the default agent. With none there, it makes a new one, and writes it to that file before the settings.
    - *Why:* two processes that start together get one identity, and lost settings do not lose the memory.
48. **AGR-FR-EIQA** Where the author file can not be read and the settings hold no identity, none is made, and the memory is unavailable until the file can be read. With the `in_memory` store, a new identity lives as long as the process and is not stored.
49. **AGR-FR-GOFG** The default agent has one record in the user-global store. A store that has none, and that holds a Personal agent with the nickname `Gerald`, makes the record from it when it loads: title, model, reasoning, instructions, voice, and turned-off skills. It removes that Personal agent, and keeps its id as `former_id`.
50. **AGR-FR-IEGK** A default agent whose record holds no model uses the model and the reasoning of the first `ready` agent of the roster, or else of the active AI API provider's selection. With neither, its model is empty and its availability is the matching provider state or `model_unavailable`.
51. **AGR-FR-HTPR** A project can set another model and reasoning for the default agent. They are kept on this machine for that project, are validated as AGR-FR-06 states, and take effect from the next turn. A null choice removes them.
    - *Why:* two projects can use two providers, and one model is seldom on both.
51. **AGR-FR-DRVN** The default agent can have a **background model** with its own reasoning, for all projects of the machine. It is validated as AGR-FR-06 states, and a null choice removes it. The work that no author waits for uses it: the memory work of `MEM-agent-memory.md`, and the triage of `MNT-maintainer.md`.
51. **AGR-FR-IAMA** Where there is no background model, or the provider of the project does not serve it, that work uses the model of the default agent in the project. One log record names the reason of the second case.
52. **AGR-FR-UQOX** An agent id that a stored setting holds and that equals `former_id` names the default agent.
53. **AGR-FR-RUPU** The default agent has every project skill and every synthesis skill, except the ones that its `disabled_skills` names. Its `skills` list is empty and has no effect.

### Agent cards
36. **AGR-FR-KPNV** Every agent has an agent card: a name, a description, and skills. An agent with no stored card reads with the fallback card (AGR-FR-QRUT).
37. **AGR-FR-QRUT** The fallback card has the nickname as its name and the title as its description, or `Conversation agent @<nickname>.` with no title. It has one skill, the title, or no skill with no title.
38. **AGR-FR-WDMA** After a create, and after an update that changes the nickname, the title, or the instructions, or of an agent with no generated card, the registry stores the fallback card and then generates a card. An edited card is never replaced this way.
39. **AGR-FR-TQGE** The save returns without waiting for the generation. When the generation fails for any reason, the fallback card stays and the save is not failed.
40. **AGR-FR-CMVS** A generation is one model call with no tools, on the model of the agent and the AI API provider of the project. Its input is the nickname, the title, and the instructions alone. It has a limit of 60 seconds.
41. **AGR-FR-ZHKP** A generated card is written only when the agent still exists, its card is not edited, and its nickname, title, and instructions are those of the call. The write emits `"agents changed"`.
42. **AGR-FR-JBEY** A draft with a `card` stores that card with `edited` true. A draft with a null `card` keeps the stored card.
43. **AGR-FR-NBRZ** "regenerate agent card" generates a card, waits for it, and stores it with `edited` false, also over an edited card. A failed generation returns `card_generation_failed` and changes nothing.
44. **AGR-FR-HXCD** A card name has 1 to 100 characters and a description up to 600. A card has up to 8 skills, each with a name of 1 to 60 and a description of up to 200 characters. A generated card is cut to these limits.
45. **AGR-FR-SFLA** The card of a Project agent is in its agent file and is shared with the project. The card of a Personal agent is in the user-global store and stays on this machine.
46. **AGR-FR-EOQM** A card holds a name, a description, and skills, and no provider, URL, or key. The generation prompt forbids a credential. No log record holds card text or instructions.


## Non-functional requirements
- Every command completes without network access: both stores and the availability computation are reads of stored state, so an agent roster renders instantly and offline.
- A scope holding no agent is an ordinary state, not an error. Every read answers on a fresh machine before anything has been defined.
- Validation is performed before any write, so a rejected create or update leaves the store byte-for-byte as it was and a failed edit never degrades a working agent.
- A Project agent file and `synthesis.toml` are plain descriptive data, so either can be read, copied, committed, or attached to a bug report without disclosing a credential.
- An agent's instructions may be long; nothing here bounds them, because what a request can carry is a property of the model call rather than of the definition (per `AGC-agent-conversations.md` AGC-FR-11).
