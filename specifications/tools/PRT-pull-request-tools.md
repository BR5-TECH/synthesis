# Pull request tools

**Spec code:** `PRT`

## Intent
Four tools that let an agent on a coding-agent CLI work on a pull request: create it, read its state, change it, and comment on it. The agent runs without a GitHub credential, so the application does the work and the agent never gets a token. A call acts as the author's GitHub App where one is installed on the repository (per `../core/GAC-github-app-credential.md`), and as the author where none is. The tools add to what the application does and replace nothing: the pull request end of a run (per `../core/RPR-run-pull-request.md`) stays as it is. No agent reads a comment or a review through them, because each reader of a public repository can write one. Out of scope: a merge, auto-merge, a close, and an approval.

## Functional requirements

### The set
1. **PRT-FR-KPBF** The tools are `create_pull_request`, `get_pull_request`, `update_pull_request`, and `comment_on_pull_request` of the server `synthesis`, served tools in the sense of `TLC-tool-conventions.md` TLC-FR-OEYJ. Their names, descriptions, and input schemas are the fixed text of the contract surface.
2. **PRT-FR-JWFL** A launch gets the **full set** or the **read set**, which is `get_pull_request` alone. The caller of the launch chooses it (per `EAC-execute-agent-cli.md` EAC-FR-RUZC).
2. **PRT-FR-JKWP** No tool gives an agent the text of a comment or a review, or the description of a pull request. The answer of `get_pull_request` holds `title` only in the full set, and only for a pull request whose head is the own branch of the same repository.
3. **PRT-FR-IHUX** The tools of a launch are bound to one **pull request desk**: the project, the repository checkout, the **own branch** of the launch, and the default base branch. No argument names a repository, a host, or a directory.

### Who acts
4. **PRT-FR-ZBFK** Each call resolves the primary remote (per `../core/GTC-git.md` GTC-FR-GXUB), then asks `resolve_app_token` for its host, owner, and repository (per `../core/GAC-github-app-credential.md` GAC-FR-JEOI). With a token, every GitHub request of the call uses it.
5. **PRT-FR-NHTW** Where `resolve_app_token` answers `None`, every GitHub request of the call uses the token of the project (per `../core/GTC-git.md` GTC-FR-09, GTC-FR-10).
6. **PRT-FR-BEDD** Where `resolve_app_token` fails, the call is refused with the text of that error. It does not continue with the token of the project.
7. **PRT-FR-ZZUX** Each answer carries `acting_as`: `{ kind: "app", name: "<slug>[bot]" }` or `{ kind: "author", name: <account login or null> }`.

### Create
8. **PRT-FR-OSZO** `create_pull_request` takes `title`, `body`, and the optional `base` and `draft`. The title is not blank and has at most 256 characters. The body has at most 60000 characters. `base` defaults to the default base branch of the desk, and `draft` to false.
9. **PRT-FR-HUQI** Before it pushes, the call reads the open pull requests. Where one has the own branch as its head, from the same repository, and the same base, the call answers with it and `created: false`. The push of PRT-FR-KDOU still runs first where the branch has commits that the remote does not have.
10. **PRT-FR-KDOU** The call pushes the own branch through the push primitive of `../core/GTC-git.md` GTC-FR-YHDU, with the author's credentials also where an App acts. It never forces. A failed push refuses the call, and no pull request is created.
11. **PRT-FR-HTKJ** Where the own branch equals the base, or holds no commit that the base does not hold, the call is refused, pushes nothing, and creates nothing. The text says that work which is not committed is not part of a pull request.
11. **PRT-FR-FMHV** Where the own branch is the default branch of the repository, the call is refused for every base, pushes nothing, and creates nothing.
    - *Why:* A direct run can work on the default branch, and an agent must not publish it through this tool.
12. **PRT-FR-PKFY** The call then creates the pull request (per `../core/GTC-git.md` GTC-FR-MMFM) from the own branch into the base and answers with its status and `created: true`.

### Read
13. **PRT-FR-ABBX** `number` is optional in the three other tools. Without it, the call takes the open pull request whose head is the own branch from the same repository, the newest one where there are several. Where there is none, the call is refused.
14. **PRT-FR-XQDN** `get_pull_request` answers with the `PullRequestStatus` of the contract surface. `mergeable` is `unknown` while GitHub has no result.
15. **PRT-FR-NGSI** `checks` combines the latest check runs and commit statuses that GitHub reports for the head commit. Two checks with the same name both count. Its state is `failing` where one failed, else `pending` where one is not complete, else `passing`, and `none` where there is no check.
16. **PRT-FR-BADS** A check counts as failed with the conclusion `failure`, `timed_out`, `cancelled`, `action_required`, `startup_failure`, or `stale`, or with the commit status `failure` or `error`.
17. **PRT-FR-VZFG** Where GitHub refuses the read of the checks with a `404`, or a `403` that is no limit answer (per `../core/GTC-git.md` GTC-FR-SQEX), `checks.state` is `unavailable` and the rest of the answer stays. `checks.partial` is true where only one of the two sources is refused, or where a source holds more than 1000 checks.
18. **PRT-FR-VGAQ** `reviews` names each reviewer once with the state of their newest review that is `approved`, `changes_requested`, or `dismissed`. A `dismissed` reviewer is not listed.

### Change
21. **PRT-FR-IUOR** `update_pull_request` takes at least one of `title`, `body`, and `ready: true`. It replaces the title and the body as given, on the limits of PRT-FR-OSZO. `ready` marks a draft as ready for review, and changes nothing on a pull request that is no draft.
22. **PRT-FR-DSMJ** `comment_on_pull_request` writes `body`, 1 to 60000 characters that are not all white space, as a comment in the conversation of the pull request.
23. **PRT-FR-JOPI** `update_pull_request` and `comment_on_pull_request` are refused for a pull request whose head is not the own branch of the same repository. `get_pull_request` takes any number.
24. **PRT-FR-YUIE** `update_pull_request` is refused for a pull request that is not open.

### Every call
25. **PRT-FR-QWIU** Each call gives a waiting answer (per `../core/AME-agent-mcp-endpoint.md` AME-FR-WAOV), so it holds up no other tool of the launch.
26. **PRT-FR-COVU** The writes of one launch run one at a time, in the order of arrival. The call works to its end also where the turn ends before it.
    - *Why:* A write that stops in the middle leaves a pushed branch or a pull request that nobody knows of.
27. **PRT-FR-EAYN** A call with an unknown field, a wrong type, or a value outside the limits is refused before any request. The text names the field and the rule.
28. **PRT-FR-TLUW** A refusal is one plain sentence that says what happened and what the agent can do. It holds no token. It can hold the reason that GitHub gave for a refused write.
28. **PRT-FR-MZPP** A call that GitHub limits is refused with a text that says so and names the time when requests can start again (per `../core/GTC-git.md` GTC-FR-HZXW). The text tells the agent to continue without the call.
29. **PRT-FR-WPDU** No call fails the turn or changes its outcome.
30. **PRT-FR-VXXB** Each call logs its start and its end with the tool name, the project key, the repository, the number, the kind of `acting_as`, the result or the error code, and the duration. No record holds a title, a body, or a comment.

## Contract surface

These are **served tools** (per `TLC-tool-conventions.md` TLC-FR-OEYJ). They register no Tauri command.

```
server: synthesis

create_pull_request({ title, body, base?, draft? })   → PullRequestStatus & { created: boolean }
get_pull_request({ number? })                         → PullRequestStatus
update_pull_request({ number?, title?, body?, ready? }) → PullRequestStatus
comment_on_pull_request({ number?, body })            → { acting_as, number, id, url }

PullRequestStatus {
  acting_as, number, url,
  title?,                            // PRT-FR-JKWP
  state:     "open" | "merged" | "closed",
  draft:     boolean,
  head, base, head_commit,
  mergeable: "yes" | "conflicts" | "unknown",
  checks: {
    state:   "passing" | "failing" | "pending" | "none" | "unavailable",
    partial: boolean,
    items:   { name, state: "passed" | "failed" | "pending" | "skipped", url: string | null }[]
  },
  reviews: { reviewer, state: "approved" | "changes_requested" }[]
}

PullRequestDesk {                    // bound by the caller of the launch
  project_key, root, own_branch, default_base, access: "full" | "read"
}
```

### The descriptions

- `create_pull_request` — *"Push your branch and open a pull request for it. Only committed work is part of it. When an open pull request for the branch and the base exists already, you get that one. Synthesis opens a pull request by itself when a run is complete, so call this only when your task or the author asks for a pull request now."*
- `get_pull_request` — *"Read the state of a pull request: open, merged or closed, if it is a draft pull request, merge conflicts, CI checks, and reviews. Without a number you get the open pull request of your branch."*
- `update_pull_request` — *"Change the title or the description of a pull request, or mark a draft pull request as ready for review with ready true. A new description replaces the whole old one."*
- `comment_on_pull_request` — *"Write a comment on the pull request of your branch."*

## Non-functional requirements
- An agent sees each tool as `mcp__synthesis__<tool>` in Claude Code, as a tool of the server `synthesis` in Codex, and as `mcp_synthesis.<tool>` in Mistral Vibe.
- Each GitHub request has the time limits of the pull request operations of `../core/GTC-git.md`, and a push ends within 300 seconds.
