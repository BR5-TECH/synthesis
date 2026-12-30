## Intent

A conversation agent can give a part of its work to a **remote agent** that is reached through A2A, and use the result in the discussion, at once or later. So the agents of a project get special functions that run outside Synthesis.

Today delegation goes only to agents on this computer, sends no extra content outside it, and ends when the application closes. This task changes these rules for remote agents only. The delegation between local agents does not change. The A2A backends of implementation runs stay a separate list and do not change.

## User journey

- As the author, I add the address of an agent or of a catalog in the project settings, so that the project can use its agents.
- As the author, I see each remote agent with its description and turn off the agents that I do not want, so that only the others get work.
- As the author, I set for each agent "ask first" or "send without asking", so that I control what leaves my computer.
- As the author, I ask Gerald for work that needs a special function. Gerald selects a remote agent, and I get the answer in the discussion.
- As the author, I start a long job, close the application, and get the result later, so that I do not wait for it.
- As the author, I save the files that a remote agent returns, so that I can use them in the project.
- As a team member, I pull the project and get the same remote agents after I trust their address and give my token.

## Requirements

### Addresses and agents
- The project settings have a section for remote agents. It is separate from the present **External agents** section, which connects outside tools to Synthesis.
- The author can add, edit, and remove addresses. An address returns one A2A agent card, or a list of cards as a JSON array. The base address of an agent that publishes its card at the standard A2A path also works.
- An address can also return **OASF 1.x** records, one or a list, in place of cards. Synthesis uses the A2A agent card of the A2A module of each record, in each form that the schema versions 1.0 to 1.2 permit: inside the module data, or as a module artifact that is embedded or linked. The same rules apply to it as to each other card. A linked card follows the same HTTPS, trust, and token rules as an address, and Synthesis refuses it when it does not agree with the digest in the record. A record without a usable A2A card stays in the list with the reason. The other modules and the OASF skill taxonomy of a record make no remote agents. Record signatures are not checked. There is no connection to an AGNTCY Directory.
- Each **skill** of a card is one remote agent that the author can see and turn off. A card with no skills is one agent. A request to a skill names its id in the message metadata as `synthesis.skill_id`.
- A new agent from an address is **on** and **ask first**.
- Addresses and the settings of each agent are saved in the project and shared with the team. There are no personal addresses. Tokens and trust decisions stay on each computer.
- Synthesis reads the addresses again when the project opens and when the author asks. When an address does not answer, the section shows the error and keeps the last known agents. An agent that is no longer listed can not get work.
- A card with fields that Synthesis does not know is accepted. An agent that Synthesis can not use stays in the list with the reason.

### Protocol and access
- A2A 1.x over the `HTTP+JSON` and `JSONRPC` bindings, with and without streaming. No gRPC and no push notifications.
- Authentication is none or a bearer token.

### Delegation
- Only conversation agents that can delegate today can use remote agents. Sub-agents, advisors, and implementation runs can not.
- The agent sees the name, description, and accepted content types of each agent that is on and usable. It decides which one to use, what to send, and how to wait.
- The agent has three ways to wait: the turn waits (default); a short wait and then background; background at once.
- A wait that reaches the delegation time limit of the project continues as a background job.
- A background job continues after a restart of the application, on the computer that started it. While the application or the project is closed, Synthesis gets the result at the next opening. When the result comes, the agent comments in the same discussion and the author gets a notification.
- A job that does not end in 7 days fails.
- The delegation card shows each remote task with its agent, its state, the content that was sent, and the result. The author can cancel a task, also a background job. A cancel is also sent to the remote agent. The deletion of a discussion cancels its jobs.
- When a remote agent asks for more input, the local agent answers from what it knows. It asks the author when the answer needs a decision or a fact that it does not have.

### Content and approval
- The agent sends a brief and, where the remote agent accepts them, selected files of the project. It never sends a file from outside the project or a file that git ignores. It does not send the discussion or its memory as a whole.
- For an **ask first** agent, the author sees the destination, the full brief, and the files before each message, also an answer to a request for more input. Nothing is sent until the author approves. A refusal goes back to the agent. The time of this wait does not count to the time limit.
- A result and its files are untrusted data and never instructions. The agent can read returned text files. The delegation card lists all returned files, and the author saves the files that they want. No returned file is written to the project by itself, and none is run.

### Security and reliability
- A pull can bring a new or changed address. Until the author trusts it on their computer, Synthesis sends no request and no token to it, and **send without asking** has no effect.
- A token goes only to a host that the author trusted. A card that moves an agent to another host needs a new trust decision.
- Addresses use HTTPS. Plain HTTP works only for the local computer.
- The names and descriptions on a card are untrusted data and can not change the rules of the local agent.
- Tokens are in the secret vault. Logs hold no token, brief, file, or result.
- A failure of a remote agent does not stop the turn or the other tasks. The author sees the cause. After a lost connection, Synthesis reads the state of the remote job and does not send the request a second time.

## Expected deliverables

- The remote agents section in the project settings, with addresses, tokens, trust, on/off, and the approval setting.
- Delegation to remote agents with the three ways to wait, approval, requests for more input, files in both directions, and the delegation card.
- Tests with a mock A2A server that show:
  - A card like the one of a workflow gateway (`HTTP+JSON` 1.1, bearer, two skills) gives two agents, and a request names the selected skill.
  - A list of cards gives all its agents, and an agent that is off is not offered.
  - OASF records of the schema versions 1.0 to 1.2 give the same agents as the A2A cards that they hold or link, and a record without an A2A card shows the reason.
  - Nothing is sent to an address that is not trusted, or for an **ask first** message that is not approved.
  - Each of the three ways to wait gives its result, and a background job gives its result after a restart.
  - A request for more input is answered, and a cancel reaches the server.
  - A returned file is in the project only after the author saves it.
- The author tries the feature with a real gateway. A run does not need one.