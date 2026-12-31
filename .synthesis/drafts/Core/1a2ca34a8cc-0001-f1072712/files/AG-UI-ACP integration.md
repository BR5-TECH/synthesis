## Intent

The author can use remote agents as participants in conversations. A **remote agent** runs outside Synthesis, and Synthesis talks to it through AG-UI 1.0 or 1.1. The author calls it with `@nickname`, as a local agent. It can talk, read the project, and propose changes, as far as its permission level permits.

## User journey

- As a project member, I add a remote agent by its address, give it a nickname and a permission level, and my team gets the same definition.
- As a team member who gets the definition with a pull, I trust the address and give my token, and then I can call the agent.
- As an author, I call a remote agent with `@nickname` in any discussion, and I see its answer while it writes, in the same discussion.
- As an author, I call a remote agent with other agents or with `@all`, and I get one group answer that includes its view.
- As an author, I let a remote agent read the project, and it answers with facts from the project.
- As an author, I let a remote agent propose changes, and I accept or reject each one as I do for a local agent.
- As an author, I answer a question or a panel of a remote agent, and it continues its work.

## Requirements

### Definition and trust
- A remote agent is part of the project definition and is shared with the team. There are no personal remote agents.
- The definition holds the address, the nickname, the title, the on or off state, and the permission level. A nickname is unique among all agents of the project.
- Tokens and trust decisions stay on each computer. The rules for address form, HTTPS, trust, redirects, and tokens are the same as for A2A remote agents. Nothing is sent to an address that this computer does not trust.
- A new remote agent has the level **Talk**. A higher level that arrives with a pull, or a changed address, has no effect until the author accepts it on that computer.
- The settings show for each remote agent if it can be reached, and why it can not be used.

### Conversations
- The author can call a remote agent in every discussion. A remote agent answers only when it is called. It is never the default agent, never an advisor, and never gets work by delegation.
- After a call by name, the rules for the active agent of a discussion apply to a remote agent as to a local agent.
- With the agent group switch on, a remote agent takes part in a group when the author names it with other agents or uses `@all`. A local agent writes the Synthesis. A remote agent that fails or is too slow does not block the group answer.
- A remote agent receives the discussion and the document or context that it is about. It does not receive the memory, other discussions, or other files unless its level lets it read them.
- The author sees the text while the agent writes it, the reasoning and the activity that the agent sends, its tool calls, and its token usage when it sends one. The delivered comment is a normal comment of that agent, marked as remote.
- The author can stop a turn, and can send a new message during a turn, with the same results as for a local agent where the agent supports it.
- A remote agent works in voice mode as a local agent does.

### Permission levels
- **Talk:** the agent answers, asks the author questions, and shows panels.
- **Read:** also, the agent can search and read the specifications, tasks, project documents, notes, HLD, and delivery plan of the open project.
- **Propose:** also, the agent can offer each kind of proposal that a local agent can offer in that discussion.
- At each level, a remote agent can not change anything without a decision of the author. It can not decide proposals, create files, start, stop, or steer runs, approve, merge, or publish.
- A remote agent never gets memory, secrets, tokens, files that git ignores, files outside the project, reference documents, or the MCP servers of the project.
- Synthesis checks the level at each request of the agent, not only when the turn starts. A request above the level is refused, and the agent gets the reason.

### Security, reliability, and accessibility
- All that a remote agent sends is untrusted data. It never changes the permissions of an agent. Its text and panels can not run code or load local files.
- A turn has a time limit and a size limit for what it receives. A failed turn shows its cause and offers Retry. A retry or a lost connection does not record a proposal or a question two times.
- A slow or unreachable remote agent does not block the application or other discussions.
- No log holds a token, message content, or document content.
- Each new control works with the keyboard and has an accessible name.

### Scope
- In scope: AG-UI 1.0 and 1.1 agents in conversations. For 1.1, the target is the release candidate. If none is published when the work starts, the target is the working draft of that date, and the delivered work names that date.
- Agents of the two versions work side by side, and the author does not set the version. Each story of this task works with both.
- A feature that only 1.1 has is not required. A 1.1 agent that sends one, or a later change of the draft, does not break Synthesis: a turn ignores what it does not know, or fails with a clear cause.
- Out of scope: ACP agents, personal remote agents, AG-UI shared state, and remote agents that start a conversation themselves.
- A2A delegation and the implementation backends do not change. Gerald continues to delegate through A2A.

## Expected deliverables

- The author can add, trust, set, turn off, and remove a remote AG-UI agent, and a second computer gets the definition through the repository.
- A test agent that speaks AG-UI 1.0 and 1.1 shows each of these in automated checks, for each version: a streamed answer, a group answer with `@all`, a question and its answer, a panel, a project read, and a proposal that the author accepts.
- Automated checks show that each request above the permission level is refused, that nothing is sent to an untrusted address, and that a higher level from a pull has no effect before the author accepts it.
- Automated checks show a clear failure with Retry for an unreachable agent, a lost connection, and a time limit.
- The author does a trial with a real AG-UI agent. This trial is not a condition for the run.