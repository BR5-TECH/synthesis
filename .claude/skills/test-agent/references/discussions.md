# Other discussions, questions, and ACP

## Surfaces

A thread with any other name than `gerald` is a discussion of its own. `state.surface` selects where it opens:

```sh
P=$PWD/project
actl prompt agui --connect-file home/data/agui-server.json \
  --state "{\"project\":\"$P\",\"surface\":\"planning\"}" "What is not planned yet?"
```

The values are `project`, `map`, `floor`, `planning`, `reconcile`, `draft:<id>`, and `note:<id>`. The agent gets the surface skill and the tools of that place, so test a change of a surface skill there.

- The endpoint remembers a thread name until the service ends. To continue a discussion later, use its id as the thread: `actl prompt @thread --session <id> "…"`. The first event `synthesis.discussion` gives the id.
- With no `project` in the state, the one open project is used.

## Other agents

- `@name` in the text sends the message to that agent, and `@all` to each one.
- A thread stays with the agent that was named last. `@Gerald` hands it back.
- Each message names its agent. Two agents in one run give two messages.

## Questions

When an agent asks or proposes something, the run ends with the outcome `needs_input`, and the question has the text with its options. The next prompt of the same `actl` command, or the next step of a scenario, is the answer:

```sh
actl prompt @gerald "Ask me which export format we want." "CSV"
```

An answer is a comment. It never accepts a proposal and never approves anything. A click does that: see "Clicks and settings" in `persistent-gerald.md`.

## Cancel

`cancel_on = "text"` or `"tool"` in a scenario, or Ctrl-C, closes the stream. `"started"` is too early: `actl` then sends no request. The endpoint then cancels the turn that this message started. A turn that another client started goes on.

## AG-UI or ACP

Both use the same backend and the same routing. AG-UI is the default. ACP has what AG-UI does not have:

| Need | Use |
|---|---|
| The text while it is written, tokens, dreams, events | AG-UI |
| A list of the discussions, or all messages of an old one | ACP: `actl call @acp session/list` |
| A second message while a turn runs, on one connection | ACP |
| To check the ACP server itself | `actl check acp --connect-file home/data/acp-server.json --cwd project` |

The rules are in `specifications/core/AGS-agui-server.md` and `specifications/core/APS-acp-server.md`.
