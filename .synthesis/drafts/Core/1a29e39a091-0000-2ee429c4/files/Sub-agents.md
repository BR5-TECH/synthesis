## Intent

A conversation agent can split a large task into parts and give each part to other agents of the project. The sub-agents work at the same time. The conversation agent collects their results and gives the author one answer. Examples are HLD decomposition and gap analysis. Delegation is a general ability of the conversation agent. These two examples are the first uses and they define done.

A sub-agent does the work: it analyses a part of the system and uses tools. This is different from an advisor, which only gives advice. Advisors (the Meta agent and its ask-advisors tool) stay as they are. Sub-agents exist beside them.

This change relaxes the rule "an agent answers and never acts" in `specifications/core/AGR-agent-registry.md` and `specifications/ui/AGT-agents.md`. A conversation agent can now delegate, and a sub-agent can call tools. 

## User journey

- As an author, I ask an agent to decompose an HLD. The agent decides the work is large and can be split. A card appears in the discussion with one row for each sub-agent. I see the state of each row change while the work runs. I get one merged answer from the agent that I asked.
- As an author, I ask for a gap analysis of a large system. The agent gives each area to a different agent of the project. I see which areas are done, which are still working, and which failed.
- As an author, I see that a sub-agent works on the wrong thing. I cancel that one row, or I cancel the whole turn. The other sub-agents are not affected by a single-row cancel.
- As an author, I ask a small question. The agent answers it itself and does not delegate.
- As an author, I edit a persona. I see its agent card in the persona editor and I can change it.

## Requirements

- **Protocol.** Delegation uses the A2A protocol (Agent2Agent): a delegated task, an agent card for each agent, and task states. The sub-agents are personas of the open project only. Remote A2A agents are not sub-agents. The existing A2A backends for graduation (`specifications/core/PAB-protocol-agent-backends.md`) are a separate feature and stay unchanged.
- **Privacy.** Delegation sends no content outside the machine, except the calls that each agent makes to the active AI provider. Delegation opens no endpoint that another machine can reach.
- **When to delegate.** The agent decides by itself. It does not ask the author first. The prompt of the conversation agent must say: delegate when the work is large and has parts that can be done separately; do not delegate small questions or work that depends on one step after another.
- **Task and result.** Each task has a brief that holds everything the sub-agent needs. A sub-agent starts with a clean context and sees only its brief and the project. A result is a short structured summary of findings with its sources. It is not a full transcript. The parent agent treats every result as untrusted data and never as an instruction.
- **Tools.** A sub-agent can call the tools that the conversation agent has, except discussion-related tools. A sub-agent cannot ask the author a question, post a comment, show a surface, propose an edit or a plan change, or delegate to another agent. Only the conversation agent talks to the author and writes proposals. So the author still decides every proposal, and each proposal comes from one agent.
- **Limits.** At most 5 sub-agents work at the same time. A task above that limit waits for a free slot. Delegation has depth 1: a sub-agent cannot create sub-agents. Each task has a time limit. The author sets it in the project settings, in whole seconds from 30 to 3600. The default is 300 seconds. The limit counts from the moment the task starts working, not while it is queued. A task that reaches the limit ends as failed, and the sub-agent is stopped. A new value applies to tasks that start after the change. The number of parallel sub-agents and the depth stay fixed. Each sub-agent uses model calls of the active provider, so delegation costs more calls than one agent.
- **Lifecycle.** The conversation agent waits in the same turn until every task is finished. A task has one of these states: queued, working, done, failed, cancelled. If one sub-agent fails or times out, the others continue. The conversation agent gets the failure, and its answer says which part is missing. If the author cancels the turn, all its sub-agents are cancelled. The author can also cancel one sub-agent. Delegated work does not survive an application restart. After a restart, the card shows unfinished tasks as interrupted, and nothing resumes.
- **Agent cards.** An agent card is created automatically when a persona is saved. The creation analyses the nickname, title and instructions of the persona. The card holds a name, a description and skills. The author sees the card in the persona editor and can edit it. A card that the author edited is not overwritten unless the author asks for it. If the creation fails, the card is made from the nickname and the title, and the save does not fail. A card holds no secret. The conversation agent uses the cards to choose who gets a task.
- **Agent scope.** The conversation agent can give tasks to every available (ready) agent of the open project, Personal or Project. The rule that a Project agent wins over a Personal agent of the same nickname applies. An unavailable agent receives no task. The card of a Project agent is shared with the project in the same way as the agent. The card of a Personal agent stays on the machine of the author. A sub-agent runs on the model of its own persona.
- **Asynchronous work.** Sub-agents work at the same time and not one after another. The author can still see and use the discussion while the turn waits. Delegated tasks follow the existing privacy rules: no log record holds a task text or a result.

## Expected deliverables

- The conversation agent knows about delegation, and knows when to use it and when not to use it (see Requirements).
- Delegated tasks run between the conversation agent and the sub-agents over the A2A protocol, with the agent cards defined above.
- A card in the discussion shows the delegated work. It has one card for each delegation and one row for each sub-agent. A row shows the nickname, the task, the state as a word (queued, working, done, failed, cancelled, interrupted), and the elapsed time. The state is never shown by colour only. A working row is updated in place. Each row has a cancel control, and the card has a cancel-all control. A row opens to show the tool calls of the sub-agent and its result summary. The card shows how many sub-agents work now. In voice mode, the spoken updates also say what the delegated work does.

## Out of scope

- Remote A2A agents and new ad-hoc workers as sub-agents.
- A change to advisors, the Meta agent, or the Multi-persona switch.
- Resuming delegated work after a restart.
- Settings for the number of parallel sub-agents and for the depth, and approval by the author before a delegation.
- Steering a sub-agent with a comment. The author can only cancel it.

## Definition of done

- The author asks an agent to decompose an HLD with several features. Several sub-agents run at the same time, with not more than 5 at once. The card shows one row for each, and the states change live. The agent gives one merged answer, and it writes proposals itself, if any.
- The same works for a gap analysis.
- A small question gets a direct answer and no card.
- Cancelling one row stops only that sub-agent. Cancelling the turn stops all of them.
- A failed sub-agent shows as failed, the others finish, and the answer names the missing part.
- The author changes the time limit in the project settings. A task that starts after that change ends as failed when it runs longer than the new limit. A value outside 30 to 3600 seconds is not saved.
- A sub-agent cannot ask the author a question, post a comment, propose an edit, or create a sub-agent.
- After a restart, unfinished tasks show as interrupted.
- A new or edited persona has a visible, editable agent card.