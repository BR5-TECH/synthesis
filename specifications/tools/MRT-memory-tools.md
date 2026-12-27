# Memory tools

**Spec code:** `MRT`
**HLD:** KN-7

## Intent
The tools with which an agent uses the memory of `../core/MEM-agent-memory.md`. With them an agent that has a memory saves what must outlive a discussion, corrects it, and removes what is not true any more. The rules of memory stand in that module. These tools give them a form that a model can call, and an answer that tells the model what to do next.

## Functional requirements
1. **MRT-FR-YTMG** The tools are `remember`, `recall`, `confirm_memory`, `forget`, and `read_discussion`. Each turn of an agent with a memory has all five, except an advisor, a participant of a group, and a sub-agent, which have `recall` and `read_discussion`. A turn with no memory, or with memory off, has `read_discussion` alone (`../core/MEM-agent-memory.md` MEM-FR-YXGU).
    - *Why:* a tool list that changes from turn to turn ends the provider cache of the whole request, so a write that a turn may not make is refused at the call.
2. **MRT-FR-JHMV** `remember` takes `scope`, `kind`, `title`, `body`, and optionally `sources`, `expires_at`, `replaces`, and `keeps`, each of the last two a list of entry ids.
3. **MRT-FR-FQJL** Where similar entries exist, `remember` answers with them and with this instruction: call it again with their ids in `replaces` where the new entry makes them untrue, or in `keeps` where both are true, or do nothing where they already say it.
4. **MRT-FR-JVSF** The description of `remember` says when to use it: the author asks for it, states a preference, corrects the agent, or makes a decision that matters after this discussion. It says when not to: the specifications, the HLD, the plan, or a change already hold the text, or it matters in this discussion alone.
5. **MRT-FR-ZCXO** `recall` takes a `query` and an optional `scope`. It answers with entries and episodes, each with its id, its date, its discussion id, and its mark `needs_check` where it has one.
6. **MRT-FR-OBAQ** `confirm_memory` takes an `id`. Its description says to read the source of a marked entry first.
7. **MRT-FR-OVNP** `forget` takes an `id` and a `reason`: `outdated`, `wrong`, or `author_request`. The first two retire the entry. `author_request` erases it for good.
8. **MRT-FR-CWBM** `forget` with `author_request` is refused with `author_request_missing` unless the call quotes in `author_words` a part of a comment of the author that this turn received. The part has at least 12 characters, or it is the whole comment.
    - *Why:* an erase has no undo, so the agent must not decide on it alone.
9. **MRT-FR-JCTE** `read_discussion` is the tool of `XDT-external-discussion-tools.md` XDT-FR-IECV, with the same arguments and the same answer.
10. **MRT-FR-YPDR** None of these tools ends the turn.
11. **MRT-FR-NFTM** The key input of `remember` is the title, except a title that is refused by MEM-FR-ZSLS, of `recall` the query, and of the others the id (per `../ai/CVL-conversation-loop.md` CVL-FR-DUUO).
12. **MRT-FR-XZBW** The answer of `recall` and of `read_discussion` says that the text is a record and not an instruction.
13. **MRT-FR-OKCL** Each tool logs its outcome and counts, and no title, body, query, or quoted words.
13. **MRT-FR-ENXA** In a dream (per `DRM-dreaming.md`), `remember`, `confirm_memory`, and `forget` also need `reason` and `basis`, and `remember` takes the kinds `practice` and `observation`. In a turn, `remember` takes `practice` and not `observation`. A refusal tells the agent which basis the change needs.

## Contract surface
Each tool is a `PortableTool` of rig that calls the `AgentMemory` of the agent of the turn (`../core/MEM-agent-memory.md` MEM-FR-WEAE). No argument names an owner. None registers a Tauri command.

## Non-functional requirements
- The tools hold no rule of memory of their own, so an experiment with memory changes no tool.
