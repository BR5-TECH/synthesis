#!/bin/sh
# A scratch environment service for tests of the agents with no window
# (specifications/core/AGS-agui-server.md). The skill `test-agent` uses it.
#
#   host.sh build                      build the service from this checkout
#   host.sh project [<path or URL>]    clone the project to test on. The default
#                                      is this checkout
#   host.sh start [<option>...]        start the service with AG-UI and ACP
#   host.sh setup <provider> <base URL> <model> [<key file>]
#                                      save the model of the agent
#   host.sh call [--app]               backend calls from the standard input, one
#                                      JSON object on each line. With --app, for
#                                      calls that belong to no project
#   host.sh run history | watch | dream | event "<text>"
#                                      a run of the permanent conversation with
#                                      no message. It needs actl
#   host.sh stop | restart | status
#   host.sh profiles                   write actl.toml, which `start` also does
#   host.sh save <name> | load <name>  keep or bring back the service and the project
#   host.sh remove                     stop, and delete everything of the test
#
# Everything is in AGENT_TEST_HOME, and never in the data of the application. The
# folder has a short path, because the service makes a socket in it.
set -eu

checkout=$(cd "$(dirname "$0")/../.." && pwd)
root="${AGENT_TEST_HOME:-/tmp/synthesis-test-$(id -u)}"
# The service names a project by its real path, and /tmp can be a link.
root="$(cd "$(dirname "$root")" && pwd -P)/$(basename "$root")"
home="$root/home"
project="$root/project"
program="$root/bin/synthesis-host"
export SYNTHESIS_HOST_HOME="$home"

fail() {
    echo "host.sh: $1" >&2
    exit 1
}

# /tmp is shared, so the folder must be ours alone: this script runs a program in
# it, and deletes in it.
check_folder() {
    [ -e "$root" ] || [ -L "$root" ] || return 0
    [ ! -L "$root" ] && [ -d "$root" ] && [ -O "$root" ] ||
        fail "$root belongs to another user. Set AGENT_TEST_HOME."
}

own_folder() {
    mkdir -p -m 700 "$root"
    check_folder
    chmod 700 "$root"
}

is_up() {
    [ -f "$home/data/agui-server.json" ] && "$program" status >/dev/null 2>&1
}

need_program() {
    [ -x "$program" ] || fail "there is no service yet. Run: host.sh build"
}

need_up() {
    need_program
    is_up || fail "the service does not run. Run: host.sh start"
}

name_of() {
    case "$1" in
        '' | *[!A-Za-z0-9_-]*) fail "a name has letters, digits, - and _ only" ;;
    esac
    echo "$root/saved/$1.tar"
}

build() {
    own_folder
    pin=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' "$checkout/src-tauri/rust-toolchain.toml")
    # One command for both: two different builds refuse each other.
    (cd "$checkout/host" && RUSTUP_TOOLCHAIN="$pin" \
        cargo build --locked --bin synthesis-host --example agent_setup)
    mkdir -p "$root/bin"
    target="${CARGO_TARGET_DIR:-$checkout/host/target}/debug"
    # A program that runs can not be written again, so each one is replaced.
    for file in synthesis-host examples/agent_setup; do
        cp "$target/$file" "$root/bin/new"
        mv -f "$root/bin/new" "$root/bin/$(basename "$file")"
    done
    changed=$(git -C "$checkout" status --porcelain -- src-tauri host resources)
    echo "$(git -C "$checkout" rev-parse --short HEAD)${changed:+ with changes}" >"$root/bin/build"
}

make_project() {
    own_folder
    [ ! -e "$project" ] || fail "$project exists. Run host.sh remove first, or use it."
    git clone --quiet "${1:-$checkout}" "$project"
    # The application pushes its own branch. It must not reach the source.
    git -C "$project" remote set-url --push origin "$root/no-push"
    echo "$project"
}

start() {
    own_folder
    need_program
    ! is_up || fail "the service runs already"
    mkdir -p -m 700 "$home"
    rm -f "$home/data/agui-server.json" "$home/data/acp-server.json"
    nohup "$program" serve --agui-server 127.0.0.1:0 --acp-server 127.0.0.1:0 "$@" \
        >"$root/serve.log" 2>&1 </dev/null &
    tries=0
    until is_up; do
        tries=$((tries + 1))
        [ "$tries" -le 150 ] || fail "the service does not start. Read $root/serve.log and $home/service.log"
        sleep 0.2
    done
    # The first call unlocks the settings, and with no key each turn fails.
    echo '{"cmd":"load_default_agent"}' | app_calls >/dev/null
    profiles
    [ ! -d "$project" ] || open_project
    status
}

# A service that starts has no open project, and a client that names none is then
# refused. The history of the conversation opens it, with no model call.
open_project() {
    field() { sed -n "s/.*\"$1\":\"\([^\"]*\)\".*/\1/p" "$home/data/agui-server.json"; }
    # The token goes through the standard input, where no other user sees it.
    printf 'header = "Authorization: Bearer %s"\n' "$(field token)" |
        curl -fsS -K - -o /dev/null --max-time 60 "$(field url)" -d "{\"threadId\":\"gerald\",\
\"runId\":\"open\",\"messages\":[],\"state\":{\"project\":\"$project\"},\
\"forwardedProps\":{\"synthesis\":{\"start\":\"history\"}}}" ||
        fail "the project could not be opened. Read $home/service.log"
}

# The agents of this service for actl, which reads actl.toml in the current folder.
profiles() {
    own_folder
    profile() {
        printf '[profile.%s]\nprotocol = "%s"\ntimeout = "10m"\n' "$1" "$2"
        printf 'target = { connect_file = "home/data/%s-server.json" }\n' "$2"
        printf '%s\n\n' "$3"
    }
    {
        profile gerald agui "session = { id = \"gerald\", state = { project = \"$project\" } }"
        profile gerald-text agui \
            "session = { id = \"gerald\", state = { project = \"$project\", live = false } }"
        profile thread agui "session = { state = { project = \"$project\" } }"
        profile map agui "session = { state = { project = \"$project\", surface = \"map\" } }"
        profile acp acp "session = { cwd = \"project\" }"
    } >"$root/actl.toml"
}

app_calls() {
    "$root/bin/agent_setup" "$program" "$home" "$@"
}

stop() {
    need_program
    "$program" stop >/dev/null
    tries=0
    while is_up; do
        tries=$((tries + 1))
        [ "$tries" -le 150 ] || fail "the service does not end"
        sleep 0.2
    done
}

setup() {
    [ "$#" -ge 3 ] || fail "setup needs <provider> <base URL> <model> [<key file>]"
    need_up
    provider=$1 base=$2 model=$3 key_file=${4:-}
    key=null
    set --
    if [ -n "$key_file" ]; then
        key='"$KEY"'
        set -- --key-file "$key_file"
    fi
    for word in "$provider" "$base" "$model"; do
        case "$word" in *[\"\\[:cntrl:]]*) fail "a value has a character that is not allowed" ;; esac
    done
    app_calls "$@" <<EOF
{"cmd":"verify_ai_api_integration","args":{"provider":"$provider","baseUrl":"$base","apiKey":$key}}
{"cmd":"set_ai_api_model","args":{"provider":"$provider","modelId":"$model"}}
{"cmd":"set_active_ai_api_integration","args":{"provider":"$provider"}}
EOF
}

call() {
    need_up
    if [ "${1:-}" = --app ]; then
        app_calls
    else
        app_calls --project "$project"
    fi
}

# AGS-FR-FNGI: work that the agent does with no message of the author.
run() {
    need_up
    command -v actl >/dev/null || fail "actl is not on the PATH"
    start=${1:-}
    text=
    case "$start" in
        history | watch | dream) ;;
        event)
            [ -n "${2:-}" ] || fail "an event needs its text"
            text=$(printf '%s' "$2" | tr '[:cntrl:]' ' ' | sed 's/\\/\\\\/g; s/"/\\"/g')
            text=",\"text\":\"$text\""
            ;;
        *) fail "run takes history, watch, dream, or event" ;;
    esac
    cd "$root"
    actl call @gerald run "{\"threadId\":\"gerald\",\"runId\":\"run-$$\",\"messages\":[],\
\"state\":{\"project\":\"$project\"},\
\"forwardedProps\":{\"synthesis\":{\"start\":\"$start\"$text}}}"
}

status() {
    if [ -x "$program" ] && is_up; then
        echo "running  yes"
        model=$(echo '{"cmd":"load_default_agent"}' | app_calls | sed -n 's/.*"modelId":"\([^"]*\)".*/\1/p')
        echo "model    ${model:-none. Run: host.sh setup}"
    else
        echo "running  no"
    fi
    [ ! -f "$root/bin/build" ] || echo "build    $(cat "$root/bin/build")"
    echo "project  $project"
    echo "agui     $home/data/agui-server.json"
    echo "acp      $home/data/acp-server.json"
    echo "log      $home/service.log"
    echo "data     $home/data"
    echo "actl     $root/actl.toml"
}

save() {
    file=$(name_of "${1:-}")
    ! is_up || fail "stop the service first"
    mkdir -p "$root/saved"
    set -- home project
    [ ! -f "$root/home.vaultkey" ] || set -- "$@" home.vaultkey
    # A socket of the service is no file that can be kept.
    COPYFILE_DISABLE=1 tar -C "$root" --exclude '*.sock' -cf "$file" "$@"
    echo "$file"
}

load() {
    file=$(name_of "${1:-}")
    [ -f "$file" ] || fail "there is no $file"
    ! is_up || fail "stop the service first"
    rm -rf "$home" "$project" "$root/home.vaultkey"
    tar -C "$root" -xf "$file"
}

remove() {
    if [ -x "$program" ] && is_up; then stop; fi
    [ -e "$root" ] || return 0
    own_folder
    # Only what this script made: AGENT_TEST_HOME can name a folder with more.
    rm -rf "$home" "$project" "$root/home.vaultkey" "$root/bin" "$root/saved" "$root/serve.log" "$root/actl.toml"
    rmdir "$root" 2>/dev/null || echo "host.sh: $root has other files, so it stays" >&2
}

command=${1:-}
[ "$#" -eq 0 ] || shift
check_folder
case "$command" in
    build) build ;;
    project) make_project "$@" ;;
    start) start "$@" ;;
    setup) setup "$@" ;;
    call) call "$@" ;;
    run) run "$@" ;;
    stop) stop ;;
    restart) stop && start "$@" ;;
    profiles) profiles ;;
    status) status ;;
    save) save "$@" ;;
    load) load "$@" ;;
    remove) remove ;;
    *) sed -n '2,/^set -eu/p' "$0" | sed '$d; s/^# \{0,1\}//' >&2; exit 64 ;;
esac
