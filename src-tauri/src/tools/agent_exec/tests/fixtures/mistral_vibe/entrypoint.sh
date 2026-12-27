#!/bin/sh
# The entrypoint of the acceptance image: the stand-in API, and then the real
# CLI with the arguments of the launch.
export SCRIPT="$PWD/.uat/script.json" SEEN="$PWD/.uat/seen.jsonl"
export VIBE_PROVIDERS='[{"name":"mistral","api_base":"http://127.0.0.1:9999/v1","api_key_env_var":"MISTRAL_API_KEY","backend":"mistral"}]'
python3 /opt/stub_api.py &
curl --silent --output /dev/null --retry 50 --retry-delay 1 --retry-connrefused http://127.0.0.1:9999/ || exit 9
exec vibe "$@"
