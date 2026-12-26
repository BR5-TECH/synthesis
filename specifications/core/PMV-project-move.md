# Project move

**Spec code:** `PMV`
**HLD:** RE-6

## Intent
A move takes a project from one computer to another one: from the laptop to a remote environment, back, or between two environments. The author continues on the destination with the same branches, drafts, discussions, work streams, and run history. Git is the only source of the code, and the application sends its own records beside it. A move changes nothing on the source and publishes nothing. `../ui/MPU-move-project-ui.md` shows it, `CLH-cloud-hosts.md` makes a new machine for it, and `RNV-remote-environments.md` owns the host. Out of scope: files that Git ignores, a run in progress, and a synchronization of two copies.

## Functional requirements

### Check
1. **PMV-FR-JCIW** `check_project_move` reads the source and gives the **blockers**, the **notes**, and the counts of what goes along. It changes nothing. A move starts only where the source has no blocker, and the application checks again after PMV-FR-VPTL.
2. **PMV-FR-TUSX** These are blockers of work in progress: a run that did not end; an agent turn; a Factory that can start work by itself; and a virtual machine that holds a turn or edits. A run that is queued, paused, or waits for an answer did not end. A run that only waits for its merge is no blocker.
3. **PMV-FR-CQNT** These are blockers of the repository: uncommitted or untracked files in the active worktree or in the working copy of a stream, a submodule included; a merge, rebase, or similar Git operation in progress there; a merge conflict or a migration of the `synthesis` branch that is not done; no Git repository; and no commit.
4. **PMV-FR-AXCP** A note names what stays on the source and stops no move: the ignored files of the top folders, the stashes, the terminals, the uncommitted files of other worktrees of the author, a signing key, and files of Git LFS that the destination must get from the remote.

### What goes along
5. **PMV-FR-NGVA** The move takes each local branch, each tag, and the refs below `refs/synthesis/`, with the commits that no remote has. It does the same for each initialized submodule. It pushes nothing to a remote.
6. **PMV-FR-OMFV** The move takes these records: the repository store of `RMS-repository-machine-storage.md` without its identity file and its vector store; drafts that are not shared, and the private files of each draft; the work streams; each implementation run that is no blocker, with its logs; and the state of the Factory.
7. **PMV-FR-TRHG** The move takes the settings of the project, the project-local store included. It leaves out each fact of the source as a machine, the trust in MCP servers, and each reference to a provider or token that the destination does not have. The answer names what the author must do again on the destination, and says where the files of Git LFS did not come from the remote.
8. **PMV-FR-ALGR** On a move from the laptop, the secrets of the MCP servers of the project go in a request of their own. They are in no file of the transfer and in no log record. A move from a host takes no secret (per `RNV-remote-environments.md` RNV-FR-VLTF), and the answer names the servers that need one.
9. **PMV-FR-DGKE** The clone on the destination gets the name and the email address with which the source commits, and the remotes of the source with no credential. A GitHub remote with an SSH URL gets the HTTPS URL where the destination has a token for it.

### Transfer
10. **PMV-FR-HZLH** The destination first clones `origin` where it can reach it. The source then sends only the objects that the destination does not have. Where the clone fails, or the source has no `origin`, the source sends all objects.
11. **PMV-FR-NTAL** A file of the transfer goes in parts of at most 4 MiB, on each transport of `RNC-remote-connection.md`. The receiver writes each part to its disk and knows how much it has. After a lost link, or a restart of the application or the service, the transfer continues there.
12. **PMV-FR-CWJQ** The receiver compares the SHA-256 of the complete file, and the commit of each ref. A difference fails the move with `move_damaged`, and nothing of it is used. A name from the other side that would lead out of the project is refused before its first use.
13. **PMV-FR-GYAG** Before the transfer, the destination needs free disk space for two times its size and 2 GiB more. With less, the move fails with `move_no_space`, and its sentence names the space.

### On the destination
14. **PMV-FR-INMO** With no clone of the repository there, the project goes to `<home folder>/<name>`, or to a name with a number where that one is in use. A name for which the destination still has records of an earlier project is in use. A caller of the contract can name the folder above it.
15. **PMV-FR-MUGP** Where the destination has a clone of the same repository, the move brings the work into it. The clone must have no blocker of PMV-FR-TUSX and PMV-FR-CQNT. A host that no laptop shows waits a short time for an operation that ends by itself. Each branch only moves forward, and a branch that is ahead there stays. Each submodule goes to the commit that its parent then names. With more than one such clone, the one of the last move with the same source counts.
16. **PMV-FR-CFOI** A branch that has different new commits on both sides, and a record that changed on both sides, stop the move with `move_diverged` and the name of each one. The author can then move the project to a new folder. The move overwrites no work of the destination.
17. **PMV-FR-HYBO** Each side keeps the digests of the records of its last move with the other side. A record changed on one side where its digest differs from that one. With no such digests, a draft of the destination changed where it is not shared. The branch of the drafts brings a shared draft and its removal, so a draft that the archive does not name is no removal. A change that the source wrote on the shared version of the destination needs no question.
18. **PMV-FR-NEVP** An append-only log merges by the id of its events. A layout, a view, and the project-local settings take the version of the source.
19. **PMV-FR-WVFH** Each record that holds the path of the project or of a working copy gets the path on the destination. A run log keeps its text.
19. **PMV-FR-VTYE** Where one computer has two copies of a project, the streams and the runs of the second copy get ids of their own. A later move from that copy still knows them as the same streams and runs.
19. **PMV-FR-RDDA** The project memory goes to the default agent of the destination (per `MEM-agent-memory.md` MEM-FR-XPRJ) before the destination notes its digests of PMV-FR-HYBO. This change of the owner is no change of the record since the move.
20. **PMV-FR-NEWP** The repository comes first, then the working copy of each stream from its branch, then the records. The project opens last.
    - *Why:* The list of the streams removes the record of a stream whose working copy is not there.

### End, failure, and cancel
21. **PMV-FR-VPTL** During the move, no run and no turn starts on the source, and the store of the drafts makes its pending commit first. This hold ends with the move, also where it fails. A project of a host that is closed there opens for the move. New work on the source that is not in the transfer stops the move before the destination changes: a commit, a stream, a run, a comment, or a draft. A signal of the Maintainer waits for the end of the hold.
22. **PMV-FR-HILL** The project opens on the destination before it closes on the source. Then the window that started the move shows it there.
23. **PMV-FR-IJQH** The project on the source stays as it is and is a usual project. A host closes it. No mark connects the two copies.
23. **PMV-FR-EMHX** `find_laptop_copy` gives the recent project of the laptop that has digests of a move with a project of an environment. It needs no connection to the environment.
24. **PMV-FR-GSXS** A move that fails or that the author cancels leaves the source as it was. The destination removes each file of it, but not a clone that was there before. After the project opened on the destination, a cancel has no effect. A step that runs at the cancel ends before the destination removes the files.
25. **PMV-FR-LOAV** During a move the laptop keeps the connection of each environment that takes part, and tries again after a lost link as RNC-FR-RETR says, also where no window shows the environment.
26. **PMV-FR-TIBX** A move between two environments goes through the laptop. Neither host gets an access to the other one.
27. **PMV-FR-FQKS** A move has the steps `check`, `connect`, `code`, `records`, and `open`, with the bytes that are done and the total, where it is known. Each change emits `project-move-changed`. One project has at most one move at a time.
28. **PMV-FR-UYNM** Each step and each failure writes a log record with a code, a count, and the bytes. No record holds a path, a name of a branch or a draft, or a secret.

## Contract surface

Commands of the laptop:

```
check_project_move(project) -> MoveCheck
start_project_move(project, to: "laptop" | <environment id>, folder?, newFolder?) -> ()
get_project_move(project)   -> Move | null
cancel_project_move(project) -> ()
find_laptop_copy(project)    -> <path> | null

MoveCheck { blockers: [{ kind, count?, runId?, title? }], goes: { branches, drafts, streams, runs, bytes? },
            stays: [{ kind, count?, names? }], laptopCopy?: { path, behind } }
Move      { project, to, step, done?, total?, records?, waits,
            failure?: { code, message, diverged?, blockers?, copy? }, opened? }
```

`project` is the project id of the window, which is `remote://…` for a project of an environment (`RNC-remote-connection.md` RNC-FR-ADDR). `opened` holds the project id on the destination and what the author must do there. `copy` is the project id of the copy on the destination that stops the move.

Commands of the service: `check_move`, `pack_move`, `place_move`, `finish_move`, `drop_move`, `begin_parcel`, `append_parcel`, `read_parcel`, and `drop_parcel`.

Event: `project-move-changed`, with the `Move`.

Typed errors: `move_blocked`, `move_diverged`, `move_damaged`, `move_no_space`, `move_running`, and the codes of `RNC-remote-connection.md`.

## Non-functional requirements
- A move of a repository of several GB holds at most 64 MiB of it in the memory of each side.
- A key press in a terminal of the same connection stays usable during a move (`RNC-remote-connection.md`, *Non-functional requirements*).
- The laptop needs no installed `git` program for a move.
