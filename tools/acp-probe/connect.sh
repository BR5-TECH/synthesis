#!/bin/sh
# Join the standard streams to the ACP server of a running Synthesis program
# (specifications/core/APS-acp-server.md), for a client that starts its agent as
# a process, such as acpx:
#
#   npx acpx --agent 'tools/acp-probe/connect.sh' exec 'Where are we?'
#
# The server writes acp-server.json into its data folder. SYNTHESIS_ACP_FILE
# names another place. The program needs websocat and python3.
set -eu
default="${HOME}/Library/Application Support/synthesis/acp-server.json"
[ -f "$default" ] || default="${XDG_DATA_HOME:-$HOME/.local/share}/synthesis/acp-server.json"
file="${SYNTHESIS_ACP_FILE:-$default}"
if [ ! -f "$file" ]; then
    echo "connect.sh: no ACP server writes $file. Start Synthesis with --acp-server 127.0.0.1:0." >&2
    exit 69
fi
read_field() {
    python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$file" "$1"
}
url=$(read_field url)
token=$(read_field token)
# One line is one text frame. The buffer holds the largest message of the server.
exec websocat --text --exit-on-eof --buffer-size 16777216 \
    --header="Authorization: Bearer $token" "$url"
