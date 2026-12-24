//! The shell scripts of a remote turn. No script holds a secret: each secret
//! comes on standard input (REX-FR-GTOK, REX-FR-ACRD).

use crate::compute::shell::{quote, quote_all};

/// REX-FR-ACRD: the first process of the container. It reads `NAME=value`
/// lines up to the first empty line, then starts the agent, which reads the
/// rest of its standard input.
pub(in crate::tools::agent_exec) const ENV_READER: &str =
    r#"while IFS= read -r line; do [ -z "$line" ] && break; export "$line"; done; exec "$@""#;

/// REX-FR-GTOK: `git` with a credential helper that answers from a variable.
/// The helper text names the variable and holds no value. Only this function
/// gets the token in its environment.
const GIT: &str = r#"gitc() { SYNTHESIS_GIT_TOKEN="$TOKEN" git -c credential.helper= -c 'credential.helper=!f() { echo username=x-access-token; echo "password=$SYNTHESIS_GIT_TOKEN"; }; f' "$@"; }"#;

/// The folders of one turn on the machine, each one absolute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Folders {
    /// The folder of the stream.
    pub stream: String,
}

impl Folders {
    pub(super) fn new(home: &str, stream: &str) -> Self {
        Self { stream: format!("{home}/.synthesis/streams/{stream}") }
    }

    /// The folders of the session whose turn folder is `dir`.
    pub(super) fn of_turn(dir: &str) -> Self {
        let stream = dir.rsplit_once("/turns/").map_or(dir, |(stream, _)| stream);
        Self { stream: stream.to_string() }
    }

    pub(super) fn repository(&self) -> String {
        format!("{}/repo", self.stream)
    }

    /// REX-FR-GTOK: the git folder of the application. No container mounts it,
    /// so no agent can add a hook or a setting that sees the token.
    pub(super) fn git(&self) -> String {
        format!("{}/git", self.stream)
    }

    pub(super) fn sessions(&self, vendor: &str) -> String {
        format!("{}/sessions/{vendor}", self.stream)
    }

    pub(super) fn turn(&self, session: &str) -> String {
        format!("{}/turns/{session}", self.stream)
    }
}

/// REX-FR-EXCH / REX-FR-DIRT: clone or fetch the snapshot, then move HEAD to
/// its parent so that the changes stand uncommitted, as in a local turn. The
/// agent gets a copy of the git folder. The standard input holds the git token
/// on one line.
pub(super) fn prepare_workspace(
    folders: &Folders,
    transfer_url: &str,
    origin_url: &str,
    branch: &str,
    base: &str,
) -> String {
    format!(
        r#"set -e
IFS= read -r TOKEN || true
{GIT}
umask 022
R={repo}
G={git}
if [ "$(id -u)" = 0 ] && [ -d "$R" ]; then chown -R 0:0 "$R"; fi
mkdir -p "$R"
[ -f "$G/HEAD" ] || git init -q --bare "$G"
export GIT_DIR="$G" GIT_WORK_TREE="$R"
git config core.bare false
git remote get-url origin >/dev/null 2>&1 || git remote add origin {origin}
git config user.name >/dev/null 2>&1 || git config user.name Synthesis
git config user.email >/dev/null 2>&1 || git config user.email noreply@synthesis.invalid
cd "$R"
gitc fetch -q --no-tags {url} {refspec}
rm -rf "$R/.git"
git -c diff.ignoreSubmodules=all checkout -q -f -B synthesis-turn {base}
git clean -q -f -f -d
git reset -q --soft HEAD^
git reset -q
cp -R "$G" "$R/.git"
"#,
        repo = quote(&folders.repository()),
        git = quote(&folders.git()),
        origin = quote(origin_url),
        url = quote(transfer_url),
        refspec = quote(&format!("+refs/heads/{branch}:refs/synthesis/turn")),
        base = quote(base),
    )
}

/// REX-FR-PUSH: commit the working tree as one child of the snapshot and push
/// it. The side folders keep what the snapshot holds of them (REX-FR-SIDE).
pub(super) fn collect_workspace(
    folders: &Folders,
    transfer_url: &str,
    branch: &str,
    base: &str,
    side_folders: &[String],
) -> String {
    // `git reset` with no path would take the whole index back to the snapshot.
    let restore = match side_folders {
        [] => String::new(),
        dirs => format!(
            "git reset -q {} -- {}",
            quote(base),
            quote_all(dirs.iter().map(String::as_str))
        ),
    };
    format!(
        r#"set -e
IFS= read -r TOKEN || true
{GIT}
R={repo}
if [ "$(id -u)" = 0 ]; then chown -R 0:0 "$R"; fi
export GIT_DIR={git} GIT_WORK_TREE="$R"
cd "$R"
git -c diff.ignoreSubmodules=all add -A
{restore}
tree=$(git write-tree)
commit=$(git -c user.name=Synthesis -c user.email=noreply@synthesis.invalid commit-tree "$tree" -p {base} -m 'Synthesis remote turn')
git reset -q
gitc push -q -f {url} "$commit:"{target}
"#,
        repo = quote(&folders.repository()),
        git = quote(&folders.git()),
        base = quote(base),
        url = quote(transfer_url),
        target = quote(&format!("refs/heads/{branch}")),
    )
}

/// The script that `tmux` runs. It reads the variables of the container from a
/// named pipe, so that they are on no disk, and writes the exit status last.
pub(super) fn run_script(
    folders: &Folders,
    session: &str,
    vendor: &str,
    docker_args: &[String],
    user: &str,
    timeout_secs: u64,
) -> String {
    // The container user is known on the machine alone.
    let command = docker_args
        .iter()
        .map(|arg| if arg == user { "\"$U\"".to_string() } else { quote(arg) })
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        r#"#!/bin/sh
T={turn}
cd "$T" || exit 1
CONTAINER_ENV=$(timeout 120 cat secrets)
rm -f secrets
R={repo}
S={sessions}
mkdir -p "$S"
if [ "$(id -u)" = 0 ]; then U=10001:10001; chown -R "$U" "$R" "$S"; else U=$(id -u):$(id -g); fi
docker rm -f {name} >/dev/null 2>&1
{{ if [ -n "$CONTAINER_ENV" ]; then printf '%s\n' "$CONTAINER_ENV"; fi; echo; cat request; }} |
  timeout -k 30 {timeout_secs} docker {command} >out 2>err
code=$?
unset CONTAINER_ENV
docker rm -f {name} >/dev/null 2>&1
if [ "$(id -u)" = 0 ]; then chown -R 0:0 "$R" "$S"; fi
echo "$code" >exit.tmp && mv exit.tmp exit
"#,
        turn = quote(&folders.turn(session)),
        repo = quote(&folders.repository()),
        sessions = quote(&folders.sessions(vendor)),
        name = quote(session),
    )
}

/// Make the pipe, start the session, and hand it the variables that come on
/// standard input.
pub(super) fn start_session(folders: &Folders, session: &str) -> String {
    let turn = folders.turn(session);
    format!(
        r#"set -e
T={turn}
cd "$T"
rm -f secrets exit out err
mkfifo -m 600 secrets
tmux new-session -d -s {name} {command}
timeout 120 sh -c 'cat >"$0/secrets"' "$T"
"#,
        turn = quote(&turn),
        name = quote(session),
        command = quote(&format!("sh {}", quote(&format!("{turn}/run.sh")))),
    )
}

/// `attach` where the session runs or ended, and `none` where nothing is left.
pub(super) fn probe_session(folders: &Folders, session: &str) -> String {
    format!(
        "if tmux has-session -t {target} 2>/dev/null || [ -f {exit} ]; then echo attach; else echo none; fi",
        target = quote(&format!("={session}")),
        exit = quote(&format!("{}/exit", folders.turn(session))),
    )
}

/// REX-FR-KILL: end every process of the session, then remove the container.
/// `timeout` has its own process group, so the end of the pane alone leaves it.
pub(super) fn kill_session(session: &str) -> String {
    format!(
        r#"pane=$(tmux list-panes -t {pane} -F '#{{pane_pid}}' 2>/dev/null)
[ -z "$pane" ] || pkill -TERM -s "$pane" 2>/dev/null
tmux kill-session -t {target} 2>/dev/null
docker rm -f {name} >/dev/null 2>&1
true"#,
        pane = quote(&format!("={session}:")),
        target = quote(&format!("={session}")),
        name = quote(session),
    )
}

/// The end of a session that the application ends after its final answer. The
/// exit status is written, so a later turn can read the result again.
pub(super) fn end_answered_session(folders: &Folders, session: &str) -> String {
    format!(
        "{}\necho 0 >{}",
        kill_session(session),
        quote(&format!("{}/exit", folders.turn(session)))
    )
}

/// REX-FR-RCON: send each new byte of the two streams as a frame, then the
/// exit status. It starts at the offsets the caller holds.
pub(super) fn follow(folders: &Folders, session: &str, out: u64, err: u64) -> String {
    format!(
        r#"cd {turn} || {{ echo gone; exit 0; }}
o={out}
e={err}
send() {{
  size=0
  if [ -f "$1" ]; then size=$(($(wc -c <"$1"))); fi
  if [ "$size" -gt "$2" ]; then
    n=$((size - $2))
    if [ "$n" -gt 32768 ]; then n=32768; fi
    printf '%s %s\n' "$1" "$n"
    tail -c +$(($2 + 1)) "$1" | head -c "$n"
    return 0
  fi
  return 1
}}
idle=0
while :; do
  done=0
  if [ -f exit ]; then done=1; fi
  alive=1
  if [ "$done" = 0 ] && ! tmux has-session -t {target} 2>/dev/null; then
    alive=0
    if [ -f exit ]; then done=1; alive=1; fi
  fi
  more=0
  if send out "$o"; then o=$((o + n)); more=1; fi
  if send err "$e"; then e=$((e + n)); more=1; fi
  if [ "$more" = 0 ]; then
    if [ "$done" = 1 ]; then printf 'exit %s\n' "$(cat exit)"; break; fi
    if [ "$alive" = 0 ]; then echo gone; break; fi
    idle=$((idle + 1))
    if [ "$idle" -ge 25 ]; then echo ping; idle=0; fi
    sleep 0.2
  else
    idle=0
  fi
done
"#,
        turn = quote(&folders.turn(session)),
        target = quote(&format!("={session}")),
    )
}

/// Replace the side folders with the archive on standard input (REX-FR-SIDE).
pub(super) fn upload_side_folders(folders: &Folders, side_folders: &[String]) -> String {
    format!(
        "set -e\ncd {repo}\nrm -rf -- {dirs}\ntar -xf -",
        repo = quote(&folders.repository()),
        dirs = quote_all(side_folders.iter().map(String::as_str)),
    )
}

/// Send the side folders that exist, as one archive.
pub(super) fn download_side_folders(folders: &Folders, side_folders: &[String]) -> String {
    format!(
        "cd {repo} && set -- && for d in {dirs}; do [ -d \"$d\" ] && set -- \"$@\" \"$d\"; done; [ $# -eq 0 ] || tar -cf - -- \"$@\"",
        repo = quote(&folders.repository()),
        dirs = quote_all(side_folders.iter().map(String::as_str)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // REX-FR-TMUX, REX-FR-GTOK, REX-FR-ACRD, REX-FR-NLOG: the scripts name
    // variables and hold no value of them, and the container user is the
    // machine's.
    #[test]
    fn the_scripts_quote_each_word_and_hold_no_secret() {
        let folders = Folders::new("/home/a b", "s1");
        let args = ["run", "--user", "1:1", "--env", "A=it's"].map(String::from);
        let script = run_script(&folders, "synth-1", "claude_code", &args, "1:1", 60);
        assert!(script.contains(r#"'run' '--user' "$U" '--env' 'A=it'\''s'"#), "{script}");
        assert!(script.contains("T='/home/a b/.synthesis/streams/s1/turns/synth-1'"));
        let prepare = prepare_workspace(&folders, "https://h/r.git", "https://h/r", "b", "abc");
        assert!(prepare.contains("password=$SYNTHESIS_GIT_TOKEN"));
        let collect = collect_workspace(
            &folders,
            "https://h/r.git",
            "b",
            "abc",
            &[".synthesis-checks".to_string()],
        );
        assert!(collect.contains("git reset -q 'abc' -- '.synthesis-checks'"), "{collect}");
    }
}
