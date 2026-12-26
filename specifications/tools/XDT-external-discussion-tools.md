# External discussion tools

**Spec code:** `XDT`
**HLD:** KN-6, DR-3

## Intent
The four tools that give an external agent a place to work in: a discussion of the application. An external agent has no conversation in the application, so it opens or finds one, posts and proposes in it, and reads there what the author decided (per `../core/EXA-external-agent-connections.md`). Only a connection grant serves these tools, because a conversation agent is always in a discussion already.

## Functional requirements
1. **XDT-FR-MVVA** The set is four `rig` portable tools that conform to `TLC-tool-conventions.md`: `list_discussions`, `read_discussion`, `open_discussion`, and `post_comment`. The first two are read-only.
2. **XDT-FR-WMED** `list_discussions` returns the unresolved discussions with no fragment target, the newest comment first, each as the contract surface shows it. The title is the first line of the first comment, cut at 120 characters. An optional `target` limits the answer to one target. The answer holds at most 50 discussions and says when it left some out.
3. **XDT-FR-IECV** `read_discussion` takes a `discussion_id` and returns the target and the comments in their order, each with its id, its author handle, whether the author is a person or an agent, its time, its text, and its proposals.
4. **XDT-FR-PYXP** Each proposal in the answer has its kind, its id, and its state: `waiting`, `accepted`, `rejected`, `mixed`, or `closed`. `mixed` says that the author accepted a part of it. `closed` says that it can take no decision more.
5. **XDT-FR-YMRU** A queue proposal is `waiting`, `accepted`, or `rejected`, and it is not shown after the Factory forgot it (per `../core/FOR-factory-orchestrator.md` FOR-FR-QLXC). A run start proposal is `waiting` while each item that it names is `ready`, and `closed` otherwise.
5. **XDT-FR-DIOB** An optional `after_comment_id` limits the comments to the ones after it. An unknown id is the **unknown comment** refusal.
6. **XDT-FR-SUFD** `open_discussion` takes a `target` and returns the id of a discussion. For a `factory` target it returns the current discussion of that target (per `../core/FDS-factory-discussions.md` FDS-FR-CNWP) and appends the `comment` where one is given. For each other target it opens a new discussion with the given `comment` as its first comment.
7. **XDT-FR-UZFQ** A target is a change of the project (a draft), an artifact file, an OpenSpec change, the Map, or a Factory surface. A target that does not exist is the **unknown target** refusal, which names what is missing.
7. **XDT-FR-OARS** A discussion of the `project` target shows with the kind `project` in an answer of `list_discussions` and `read_discussion`. `open_discussion` does not take that target.
8. **XDT-FR-AQNE** `post_comment` appends one comment of the external agent to the discussion. A blank text, and a text over 20,000 characters, is the **bad comment** refusal.
9. **XDT-FR-XMUW** No call of these tools starts an agent turn, also when the text holds the nickname of an agent.
10. **XDT-FR-NJWT** An attachment that is not a proposal shows in the answer as its kind alone.
11. **XDT-FR-OODZ** Each call logs as TLC-FR-14 states. No record holds a text, a title, or a path.

## Contract surface

### The descriptions
> `list_discussions`: List the open discussions of the project, newest first, with what each one is about. Use it to continue a discussion in place of opening a second one.

> `read_discussion`: Read one discussion: its comments, and the state of each proposal in it. Use it to learn what the author decided about your proposals. The author decides when they want to, so a proposal can wait for a long time. A run start proposal is `closed` when its items are not ready any more: read the Factory state to see if the author started them.

> `open_discussion`: Open a discussion about a change, a file, an OpenSpec change, the Map, or a Factory surface, and get its id. You need an id for each tool that proposes something. It starts no agent.

> `post_comment`: Post a comment in a discussion for the author to read. It starts no agent, and you get no answer in the result.

### Arguments
```
Target =
    { kind: "change", change_id }
  | { kind: "artifact", path }
  | { kind: "openspec_change", stream_id, change }
  | { kind: "map" }
  | { kind: "factory", surface, subject? }      // FDS-FR-WLNJ

list_discussions { target?: Target }
read_discussion  { discussion_id, after_comment_id? }
open_discussion  { target: Target, comment?: string }   // required for a target
                                                        // that is not a factory target
post_comment     { discussion_id, text }
```

### Output
```
list_discussions → { discussions: { id, target, title, comments, newest_comment_at }[], left_out }
read_discussion  → { id, target, resolved, comments: Comment[] }
Comment          { id, author, author_kind: "person" | "agent", created_at, text,
                   proposals: { kind, id, state }[], attachments: string[] }
open_discussion  → { discussion_id }
post_comment     → { comment_id }
```

### Refusals
**no open project**, **unknown discussion**, **unknown comment**, **unknown target**, **bad comment**.

### Side effects
`open_discussion` opens one discussion and appends its first comment. `post_comment` appends one comment. The other two have none.

## Non-functional requirements
- The answers hold the text that the author sees and no path on the machine of the author.
