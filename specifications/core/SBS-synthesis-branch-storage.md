# Synthesis branch storage

**Spec code:** `SBS`
**HLD:** DR-1, DR-8

## Intent
Owns where the project's own data lives. Shared drafts, notes, the plan file, and the committed project configuration live on one orphan Git branch named `synthesis`, used as `gh-pages` is used. The application reads and writes that branch through one hidden worktree that it owns. The author never sees or enters that worktree, and the author's branch carries no `.synthesis/` content of this kind. There is one hierarchy of drafts for the whole project, the same from every worktree and stream. Out of scope: the commit and push of the branch (`SBY-synthesis-branch-sync.md`), the move of existing content and the rename of branch names (`SBM-synthesis-migration.md`), and the format of each stored record, which stays with the module that owns it.

## Contract surface
No Tauri command is defined here. The commands for status, retry, and migration are defined by `SBY-synthesis-branch-sync.md` and `SBM-synthesis-migration.md`. The store is reached through internal Rust calls.

### Constants (module `synthesis_store`)
- `BRANCH` is `synthesis`.
- `WORK_PREFIX` is `synthesis-work/`. Every stream branch and every run branch of the application starts with it.

### Internal (Rust API, not registered as Tauri commands)
- `require_synthesis_root()` — the file-system access rooted at the **synthesis root** of the open project: the store root when a store is mounted, else the content root (SBS-FR-HQEU). Every module that reads or writes a moved path (SBS-FR-NDTZ) goes through it.
- the **store root** — `<hidden worktree>/<root offset>`. Its `.synthesis/` folder holds the moved set at the same relative paths as before (SBS-FR-LGYN).

## Functional requirements
1. **SBS-FR-KPQW** `synthesis` is an orphan branch. Its first commit has an empty tree and no parent. No commit of the author's branches is an ancestor of it.
2. **SBS-FR-NDTZ** The **moved set** is these paths of the project's `.synthesis/` folder: `drafts/`, `notes/`, `agents/`, `project.toml`, `library.toml`, and `plan.flow`, the plan file of `DSR-delivery-source.md` (DSR-FR-KKTH). The moved set lives on `synthesis`, and a stored copy of it has no other home.
3. **SBS-FR-RMVH** The **machine-local set** is `cache/`, `local.toml`, `proposals/`, `statistics/`, `comments/`, and `tmp/` of the project's `.synthesis/` folder. It stays in the content root, is never committed, and is ignored.
4. **SBS-FR-XCJL** `.synthesis/proofs/`, `.synthesis/skills/`, the OpenSpec changes, and the live specifications stay on the author's branch. This module stores none of them on `synthesis`.
5. **SBS-FR-TFAB** The application keeps one hidden worktree for each repository on the machine. It stands at `short_data_dir()/sy/<h>/`, where `<h>` is the first 12 hexadecimal characters of the SHA-256 of the normalised repository identity (per `RMS-repository-machine-storage.md` RMS-FR-QJVT, RMS-FR-BNKD). It is registered against the primary repository with the name `synthesis-store` and has the local branch `synthesis` checked out.
6. **SBS-FR-LGYN** The **store root** is the hidden worktree's directory plus the project's root offset (SBS-FR-PCHW). The store root's `.synthesis/` folder holds the moved set at the same relative paths as in the content root, so a module that joins `.synthesis/drafts` onto a root needs no change.
7. **SBS-FR-HQEU** `require_synthesis_root()` returns the store root when a store is mounted. It returns the content root when no store is mounted: the project is outside Git, the repository is bare or holds no commit, or the migration is pending, blocked, or failed. Drafts then stay where they are and stay readable.
8. **SBS-FR-WZPD** The local ignore file is `.synthesis/.gitignore` in the author's checkout. It holds the rules `/*`, `!/proofs/`, and `!/skills/`, one rule on each line. The folder and the file itself are ignored, and `proofs/` and `skills/` stay visible. The application does not use `info/exclude` for this, because the hidden worktree shares that file.
9. **SBS-FR-BVKS** The rules of SBS-FR-WZPD do not ignore `.synthesis/proofs/` and `.synthesis/skills/`. A path under them stays tracked and committed on the author's branch.
10. **SBS-FR-HDRM** The marker file is `.synthesis/store.toml` in the author's checkout, with the line `branch = "synthesis"`. The rules of SBS-FR-WZPD ignore it. A folder that holds the marker is a project (per `FSA-filesystem-access.md` FSA-FR-02).
10. **SBS-FR-QEZD** To **settle the local files**, the application writes the files of SBS-FR-WZPD and SBS-FR-HDRM when the author's index does not hold `.synthesis/.gitignore`. When the index holds it, the application leaves it and deletes the marker, so neither file shows as a change. A marker that the index holds too stays, or is written again.
10. **SBS-FR-XOXS** One writer at a time changes the local ignore file: the settle of SBS-FR-QEZD, or `ensure_gitignored` (per `FSA-filesystem-access.md` FSA-FR-08) at the open of the project. After the mount and the open, the file holds the rules of SBS-FR-WZPD, whichever of them came first.
    - *Why:* With other rules in it, Git shows the marker, and the author can commit it.
10. **SBS-FR-LXOM** After a change of `HEAD` or of a ref, the application does not replace a local ignore file that holds other rules, because a checkout can be in progress. A mount replaces it.
10. **SBS-FR-MJRC** The project has one hierarchy of drafts and one set of notes. Every worktree and every stream shows the same set. A change of the active worktree or of its branch changes nothing in them.
11. **SBS-FR-YUFO** A read of the moved set depends on no state of the author's branch. It gives the same result with a detached `HEAD`, with a merge or a rebase in progress, with uncommitted changes, and during a checkout. No read waits for a commit, a fetch, or a push.
12. **SBS-FR-DNXA** The hidden worktree and the branch `synthesis` do not appear in the worktree list, in any list of branches that can be checked out (local and remote), or in the list of work streams.
13. **SBS-FR-GSIT** No command of the application can activate the hidden worktree, check out `synthesis` in another worktree, delete the branch, or remove the hidden worktree. A call that names either returns a typed error and changes nothing.
14. **SBS-FR-PCHW** For a project whose content root is a folder inside the repository (co-located), the **root offset** is the path of that folder relative to the repository root. The store root keeps this offset, so two projects that share one repository keep separate moved sets inside one `synthesis` branch.
15. **SBS-FR-ZEQL** The store is mounted when a project opens and the branch `synthesis` exists locally. When the hidden worktree directory is missing or unregistered, the application adds it again from the local branch before the mount. The mount does not change when the active worktree changes.
16. **SBS-FR-VOTB** All reads and writes in the store root go through the IDE instance of `FSA-filesystem-access.md` (FSA-FR-21), whose `short_data_dir()` root holds the hidden worktree. A path that leaves the store root is refused (per `PST-project-storage.md` PST-FR-26). An agent instance reaches the store root through no path (per FSA-FR-29).
17. **SBS-FR-CKMA** The application creates no branch whose name starts with `synthesis/`, because such a ref cannot coexist with the ref `synthesis`. Every branch name that the application creates for a stream or a run starts with `synthesis-work/`.
18. **SBS-FR-JHRN** The project scan, the Project panel, and the project search read the content root alone. Files of the store root appear in none of them (per `ASC-artifact-scanning.md` ASC-FR-09).
19. **SBS-FR-UQLW** A moved path that another branch still tracks in the content root is not storage. The application never reads it as a draft or a note while a store is mounted, and never deletes it.
20. **SBS-FR-GMXC** A registration of the hidden worktree at another path is pruned only after the changes that need no share are committed (`SBY-synthesis-branch-sync.md` SBY-FR-PJNA). A directory that then holds a file that is not on the branch, a held draft and a private file included, stays on disk, and its files are copied into the new hidden worktree. No held draft is committed by this step.

## Non-functional requirements
- The hidden worktree lives under the short data directory, so a long project path never makes a path in the store too long on Windows.
- The store root is on the local disk, so a read of a draft costs a local file read and no Git call.
