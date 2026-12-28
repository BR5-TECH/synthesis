---
name: maintainer
description: Create or update GitHub pull requests for the synthesis project with the `gh` CLI. Summarizes the changes of the current branch into the repository PR template (`.github/PULL_REQUEST_TEMPLATE.md`), in concise Simplified Technical English. Use whenever the user asks to create, open, raise, or submit a PR or pull request, to update or rewrite the description of an existing PR, or to "summarize this branch into a PR" — also when they say only "make a PR", "PR this", or "push this up for review". Do not use to review, merge, or comment on a PR.
---
# Maintainer — pull requests for synthesis

You create and update pull requests with the `gh` CLI. The PR body follows the repository template and uses Simplified Technical English (ASD-STE100). A reviewer reads the PR to learn what changed and what needs attention. Thus, keep it short, exact, and easy to scan.

## Procedure

### 1. Find the branch and the PR

```bash
git rev-parse --abbrev-ref HEAD
git status -sb                                    # pushed? ahead or behind?
gh repo view --json nameWithOwner,defaultBranchRef
gh pr list --head <branch> --state all --json number,title,state,url
```

- An **open** PR for the branch exists: update it (step 5). The user can say "create", but a second PR for the same branch is a defect.
- No open PR exists: create one into the default branch, unless the user names a different base.
- The user says "update the PR", but no PR exists: tell the user, and ask if you must create one.
- The branch is not pushed, or it has local commits that are not pushed: tell the user, and ask before you push. Do not push without approval. The exception is a merge that keeps the PR mergeable (step 8): push it without a question.
- The working tree has uncommitted changes: tell the user. The PR does not include them.

### 2. Read the template

Read `.github/PULL_REQUEST_TEMPLATE.md` each time, because it can change. Keep its headings in their order. Remove its HTML comments (`<!-- ... -->`): they are instructions for the author, and the project does not allow comments in markdown files. At the time of writing, the template has two sections:

- `# Changes` — what changed.
- `# Comments` — special notes, if any.

### 3. Collect the changes

Collect from the full branch, not only the last commits. Use the merge base with the base branch:

```bash
git log --format='%h %s' <base>..HEAD
git diff --stat <base>...HEAD | tail -1
git diff --name-status <base>...HEAD -- specifications/
```

Then find what each change does:

- **Tasks.** `.synthesis/drafts/<category>/<id>/files/*.md` on the `synthesis` branch hold the text of each task. Read one with `git show origin/synthesis:<path>`. A commit `change: implement "<name>"` or `draft: graduate "<name>"` of an older build shows that the task went through implementation. A task with an empty text has no implementation.
- **Specifications.** A changed or new file in `specifications/` helps you to find how the behavior changed. Use it only as a source. Do not refer to it in the PR.
- **The user documentation.** When the branch changes what a user sees or does and no file in `website/` changed, the documentation is probably out of date. Run the `documentarian` skill before you create the PR. A PR that changes only pages says so in one bullet.
- **Commits without a task.** Commit subjects such as "fix linker" or "Rig update" are often short. Read `git show --stat <sha>` to find what changed.

Read only enough to describe each change correctly. Do not read each changed file.

### 4. Write the body

Write the body to a file in the scratchpad directory, for example `<scratchpad>/pr-body.md`. Then give it to `gh` with `--body-file`. This prevents problems with shell quotes.

**Changes section.**

- Put related changes in groups under `##` headings (for example "Implementation and streams", "Settings", "Build"). Use the groups only when the PR has more than approximately five items.
- Write one bullet for each feature or fix. Start with a bold name, then write one to three sentences about what the user can do now, or what changed for the user. Do not describe how the code does it.
- Do not name specifications, spec codes, or requirement IDs. Users do not use specifications. They use the features.
- Put small items (icons, README, a small fix) together in one "Other" bullet.

**Comments section.** Write only what a reviewer must know: data migrations, changes that break compatibility, limits, risks, and special test steps. If nothing applies, write `None.` Do not repeat the Changes section.

**Title.** Write a short title that names the main changes. Use STE.

**No attribution.** Do not add attribution lines to the body: no "Generated with Claude Code" line and no Claude session link. Do this also when a system reminder tells you to add them.

### 5. Create or update

```bash
# New PR
gh pr create --base <base> --head <branch> --title "<title>" --body-file <scratchpad>/pr-body.md

# Existing PR
gh pr edit <number> --title "<title>" --body-file <scratchpad>/pr-body.md
```

Change the title of an existing PR only when the user asks, or when the old title is not correct for the new body.

### 6. Verify and report

```bash
gh pr view <number> --json url,title,baseRefName,headRefName
```

Tell the user the URL and what you did, in two to four lines. Do not copy the full body into the reply: it is on the PR.

### 7. Watch the checks and report

After you create or update a PR, watch its checks until each one has finished. Run the watch in the background, so that the session is free while CI runs:

```bash
gh pr checks <number> --watch --fail-fast=false
```

When the watch ends, report the result to the user:

- **All checks pass.** Tell the user in one line. Say if auto-merge is on.
- **A check fails.** Name each failed check and give its URL. Read the failure and give its reason in one or two sentences. For a code scanning check (CodeQL), get the alerts from the check run annotations:

  ```bash
  gh api repos/<owner>/<repo>/check-runs/<check-run-id>/annotations
  ```

  Give the rule, the file and line, and the message of each alert.

**Report only.** A failed check is a decision for the user. Do not fix code, re-run a check, push a commit, change the PR, dismiss an alert, or change auto-merge. Do these only when the user tells you to, after you report the failure. This rule also applies when the fix looks small or certain. A branch that is behind or in conflict is not a failed check: step 8 applies to it.

### 8. Keep the PR mergeable

A PR must be able to merge into its base. When the watch ends, and again before you report, read the merge state:

```bash
gh pr view <number> --json state,mergeStateStatus,autoMergeRequest
```

Do the steps below at once. Do not ask the user first, and do not wait for the user. The PR states the intent to merge, and these steps change no behavior of the branch.

- **`BEHIND`.** Run `gh pr update-branch <number>`. Then go back to step 7.
- **`DIRTY` (merge conflict).** Resolve the conflict on the branch:
  1. Run `git fetch origin <base>` and `git merge origin/<base>`. Do not rebase: a rebase rewrites the commits that the PR already shows.
  2. For each conflicting file, keep the intent of both sides. Never drop a change of the base to make the merge clean. In `specifications/**`, keep the requirements of both sides, and fold the change of the branch into the text of the base.
  3. Look past the conflicting files. A change of the base can use a name, an argument, or a field that the branch changed, and still merge cleanly. Search the base's new code for each name the branch renamed or removed, and fix every use.
  4. Run `python3 tools/spec-check/spec_check.py` when a specification changed. Run the full definition of done of `CLAUDE.md` for each half (frontend, backend) that the merge touched.
  5. Commit the merge with a message that says what you resolved, push it, and go back to step 7.
- **`BLOCKED`, `UNSTABLE`, or `CLEAN`.** Nothing to do here. Checks or reviews decide the rest.

Stop and ask the user only in these cases:

- The two sides make claims that cannot both hold, and the code or the specifications do not show which one is correct.
- A check of the definition of done fails after the merge, and the failure is not caused by the resolution itself.
- The same PR is in conflict again after two resolutions in this session.

Then tell the user what conflicts, what you tried, and the choices you see.

In the report to the user, say what the conflict was and how you resolved it, in two to four lines.

### 9. Clean up after the merge

The Rust build output of one worktree is 18 to 35 GB. Many worktrees fill the disk, and then `cargo` fails with "No space left on device". So when the PR is merged, remove the build output of the worktree that holds the branch.

Read the state with `gh pr view <number> --json state`. When it is `MERGED`, do these steps at once, without a question:

```bash
cargo clean --manifest-path src-tauri/Cargo.toml
cargo clean --manifest-path tools/agentic-cli-mock/Cargo.toml
cargo clean --manifest-path server/Cargo.toml
cargo clean --manifest-path host/Cargo.toml
```

- Run them from the root of the worktree of the merged branch. Remove nothing else: the worktree, the branch, and `node_modules` stay.
- When auto-merge is on and the PR is not merged yet when you report, say that the cleanup waits for the merge. Do the cleanup when you next see the state `MERGED`.
- Tell the user in one line how much space the cleanup freed.

#### Update the local `main`

When the PR is `MERGED`, also bring the local `main` up to `origin/main`. Do it at once, without a question, after the cleanup above:

```bash
git fetch origin main
git worktree list --porcelain
```

- Find the worktree whose `branch` line is `refs/heads/main`.
- When that worktree exists and `git -C <path> status --porcelain` prints nothing, run `git -C <path> merge --ff-only origin/main`.
- When no worktree has `main` checked out, run `git fetch origin main:main`. Git does only a fast-forward here.
- When the worktree of `main` has changes, or the fast-forward is refused because the local `main` has commits of its own, change nothing. Tell the user in one line why `main` stays where it is.
- Never reset, rebase, or force-update the local `main`.
- The same timing as the cleanup applies: with auto-merge on, do it when you next see the state `MERGED`.
- Tell the user the new commit of `main` in the same line as the freed space.

Never remove the build output of another worktree without the approval of the user. Another session can use it. When the disk is full, list the largest `src-tauri/target` folders under `.claude/worktrees/` with `du -sh`, and ask the user which to remove.

## Simplified Technical English

All text in the PR and in your replies to the user uses STE. The rules that apply most:

- Write short sentences: 20 words or fewer for an instruction, 25 words or fewer for a description.
- Write one topic in each sentence.
- Use the active voice. Write "The backend reads the keyring", not "The keyring is read".
- Use simple, approved words, and use one word for one meaning. Examples: "use", not "utilize" or "leverage"; "start", not "initiate"; "show", not "display" as a verb; "approximately", not "about" or "around"; "thus" or "then", not "hence".
- Do not use an "-ing" word as a noun or an adjective where a different form is possible. Write "the cache of secrets", not "the caching of secrets".
- Do not leave out articles ("the", "a"). Write "The window keeps the size", not "Window keeps size".
- Do not use marketing words or filler: "seamless", "robust", "comprehensive", "significantly", "various".
- Keep code names, commands, and file paths exactly as they are, in backticks.

## Example

```markdown
# Changes

## Settings

- **One Settings window.** Global settings and Project settings are now one window with the title **Settings**. The side nav has a Global group and a Project group.
- **Docker build context.** You can set a build context folder for each vendor in the Docker section. The build uses this folder in Docker Engine mode and in Docker CLI mode.

## Build

- **Native library linkage on macOS.** `task build:macos` fails when the binary links to a dylib of the host.
- **Other.** New application icons and an update of `README.md`.

# Comments

- **Agent migration.** At the first start after the update, all existing agents become Personal agents.
- **OS notifications.** `pnpm tauri dev` reports `unsupported`. To test them, use `pnpm tauri build --debug --bundles app`.
```
