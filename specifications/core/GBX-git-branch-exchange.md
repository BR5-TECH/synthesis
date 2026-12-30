# Git branch exchange

**Spec code:** `GBX`
**HLD:** GR-3, GR-6

## Intent
A remote agent cannot read or write the working copy of a run, because the working copy is on the author's machine. Git branch exchange moves code between the two through one branch on the project's GitHub remote. Before a turn, Synthesis pushes the exact state of the execution directory to the branch. The agent clones it, works, and pushes its commits to the same branch. After the turn, Synthesis fetches the branch and applies what the agent added to the execution directory as uncommitted changes, so the rest of the graduation loop reads the change set from the working copy exactly as it does after a container turn (per `GXD-graduation-execution.md` GXD-FR-LBYG). It serves every `a2a` backend and every `acp` backend in `git_branch` mode (per `PAB-protocol-agent-backends.md` PAB-FR-HBOP). Out of scope: the agent's own access to the remote, which the agent's operator supplies; and the commits that the run itself makes, which the graduation loop owns.

## Functional requirements
1. **GBX-FR-QOAP** The exchange remote is the project's remote named `origin` when its URL is a GitHub repository (per `GHP-github-publication.md` GHP-FR-BXTU). A project without such a remote refuses the exchange with `exchange_no_remote`.
2. **GBX-FR-LXZE** Every push, fetch, and delete goes over HTTPS with the secret that `GTS-github-token-storage.md` GTS-FR-13 resolves for the remote's host. A project that resolves no token refuses the exchange with `exchange_no_token`. The secret is in no URL, argument, log record, or error.
3. **GBX-FR-WTHN** Each run has one **exchange branch**, `synthesis-work/exchange/<run_id>`. Only the run that owns it writes it from this application.
4. **GBX-FR-MRUE** Before each turn, the executor makes a **snapshot commit** of the execution directory: its tree includes uncommitted changes, follows the run's ignore rules, and has HEAD as its first parent. Where `refs/synthesis/update/<run-id>` names a commit that HEAD does not reach, that commit is a second parent (`RBU-run-branch-update.md`). It force-pushes the snapshot as the tip of the exchange branch.
4. **GBX-FR-RMTE** A CLI turn on a remote executor uses the same exchange branch, snapshot, and apply rules (per `REX-remote-execution.md` REX-FR-EXCH). Unlike a protocol turn, a remote turn that did not complete applies its tip too (per `REX-remote-execution.md` REX-FR-UHPR).
5. **GBX-FR-WDNS** The turn's `input` holds `exchange`: `{ repository_url, branch, base_commit }`. `repository_url` is the remote's HTTPS URL with no user info, `branch` is the exchange branch, and `base_commit` is the snapshot commit.
6. **GBX-FR-UHQS** The response contract of an exchange turn tells the agent to push its work as commits on top of `base_commit` to `branch` before it answers, and never to rewrite the branch history.
7. **GBX-FR-YTPA** After a completed `work` or `merge_work` turn, the executor fetches the exchange branch. A tip equal to the snapshot means that the agent changed nothing. A tip that descends from the snapshot is applied: the difference between the snapshot and the tip is written to the execution directory as uncommitted changes, and HEAD does not move.
8. **GBX-FR-JTIA** A fetched tip that does not descend from the snapshot, or a branch that no longer exists, gives the outcome `exchange_diverged` or `exchange_branch_missing`, and nothing is written to the execution directory.
8. **GBX-FR-SWQM** Before it writes anything, the executor checks every path of the difference. A path with a `.git` component in any letter case, a path that is absolute or holds `..`, a symbolic link, and a path that the run's ignore rules keep out of the snapshot give `exchange_unsafe_path`, and nothing is written.
9. **GBX-FR-EVMK** A `review` or `merge_review` turn reads the branch and changes nothing: the executor applies nothing after such a turn, whatever the agent pushed.
10. **GBX-FR-NOQC** A push that the remote refuses gives `exchange_push_rejected`, and a fetch that fails gives `exchange_fetch_failed`. Each carries the remote's message on one line, cut to 300 characters, with every secret masked.
10. **GBX-FR-VKRT** A failure of the local repository while the executor makes the snapshot or applies the tip gives `exchange_local_failed`, with the cause on one line. A turn that needs the exchange and has no exchange scope gives `exchange_unavailable`, and no turn starts.
11. **GBX-FR-BFVX** An exchange refusal before the turn is a pre-launch error, and the run rests `interrupted` with `launch_failed` (per `GXD-graduation-execution.md` GXD-FR-UZHX). An exchange failure after the turn rests the run `interrupted` with the reason `exchange_failed`, and the detail names the outcome code and its correction.
12. **GBX-FR-PZLR** The executor deletes the exchange branch on the remote when the run completes, is discarded, or is reverted. A delete that fails is a `WARN` log record and does not change the run.
13. **GBX-FR-AKRE** Each exchange step gives one `exchange` activity: the snapshot pushed, the number of commits fetched, and the number of files applied. The activity names the branch and the short commit ids, and no file content.
14. **GBX-FR-FMGL** Each exchange step emits one log record that names the run id, the step, and the outcome code. It holds no URL with a credential and no secret.

## Contract surface
### Internal (Rust API, no Tauri command)
```text
prepare_exchange(run_id, execution_directory, ignore_rules) → ExchangeTicket | ExchangeError
apply_exchange(ticket, execution_directory, turn_kind)      → ExchangeApplied | ExchangeError
delete_exchange_branch(run_id)                               → ()

ExchangeTicket  { repository_url, branch, base_commit }
ExchangeApplied { commits: u32, files: u32 }
ExchangeError   = exchange_no_remote | exchange_no_token | exchange_push_rejected
                | exchange_fetch_failed | exchange_diverged | exchange_branch_missing
                | exchange_local_failed | exchange_unavailable | exchange_unsafe_path
```

## Non-functional requirements
- A push sends only the objects that the remote does not hold.
- The exchange works on Linux, macOS, and Windows with no `git` executable on the host.
