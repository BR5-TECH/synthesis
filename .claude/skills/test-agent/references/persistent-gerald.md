# Persistent Gerald

The thread `gerald` is the Dashboard conversation: one for each project, for each client, for ever. These are the tests that a new thread cannot do. `H` is `tools/agent-test/host.sh`, and the current folder is the one of `actl.toml`.

## Work with no message

`$H run` starts what AG-UI has no message for, and prints each event as JSON.

| Command | What happens |
|---|---|
| `$H run history` | The newest 50 messages. No model works. |
| `$H run dream` | He goes over his memory now. The event `synthesis.dream` lists each change with its reason. |
| `$H run event "<text>"` | A Factory event with this text. First the background model says if he must act. Then the event `synthesis.quiet` gives the reason to do nothing, or his turn follows. |
| `$H run watch` | Waits for the next thing that he does by himself, and shows it. |

A run that cannot start ends with `RUN_ERROR` and a code:

| Code | Meaning |
|---|---|
| `nothing_new` | Nothing was said since the last dream. |
| `busy` | He works. Try again after his turn. |
| `memory_off` | The memory or its review is off in the settings. |
| `day_limit` | The dreams of today used their tokens. |
| `dream_failed` | The model failed. Read `home/service.log`. |

A dream of a test skips only the waits: 10 quiet minutes, the time of the next dream, and 24 hours of rest for an open topic. Its evidence rules and its limits are the real ones. The turn of a test event cannot act on a run: each action is refused with "neither the author nor an event of the Factory started it". That is correct, and no fault.

## What to test, and how

**He remembers after a restart.** Use a fact that is in no file of the project, because he also searches the files.

```sh
actl prompt @gerald "We keep export files for 60 days. Remember this decision."
$H restart
actl prompt @gerald-text "How long do we keep export files?"
actl prompt @map "How long do we keep export files?"
```

The first answer proves only that the conversation goes on: its stored comments hold the fact too. The answer on the Map is the test of the memory, because that thread has none of the messages. Then do the control, which must fail:

```sh
$H stop; $H start --acp-memory off
actl prompt @map "How long do we keep export files?"
$H restart                 # the normal memory again
```

The memory is more than its entries: he also gets short records of old exchanges. To see if a good **entry** exists, read the memory (below).

**A dream learns what he did not save.** After "Remember this" he saves the fact at once, and a dream then has nothing to add. Give a new fact, and tell him to call no tool:

```sh
actl prompt @gerald "A deleted export keeps its number, and we never use it again. Call no tool now, only say that you understand."
$H run dream
$H restart
actl prompt @map "Can we use the number of a deleted export again?"
```

A dream with `"outcome":"done"` and no `changes` is a success that found nothing to save. It does not show that dreams work.

**A dream learns from a correction.** Read `changes` in the output. Each one has a `title`, a `change`, and a `reason`. A correction becomes a `preference` of the author or a `practice` of the agent.

```sh
actl prompt @gerald "Suggest a name for the export command."
actl prompt @gerald "Too many. Always give me one option and one reason."
$H run dream
actl prompt @gerald "Suggest a name for the import command."
```

**A dream merges and does not repeat.** Say one fact in two ways in two talks, then `$H run dream`. A merge shows as one entry `added` and each older one `superseded`. A second `$H run dream` ends with `nothing_new`, or it changes nothing where the first one left an agenda.

**The author stops a dream.** Start `$H run dream` in one shell and send a prompt in another one. The dream ends with the outcome `cancelled`, and its material comes again in the next dream.

**An event with nothing to do stays quiet.** The first one must give `synthesis.quiet`. The second one can start a turn.

```sh
$H run event "Item t-4 merged. The next item started by itself."
$H run event "The run g-7 has no new step for 45 minutes."
```

**He tells what happened while nobody was there.** Send an event, then ask `actl prompt @gerald "What did I miss?"`.

**A long conversation stays cheap.** `RUN_FINISHED` has `usage`: `inputTokens`, the part `cachedInputTokens`, and `outputTokens`. Send 20 or more prompts and compare them. The new part, which is `inputTokens` minus `cachedInputTokens`, must stay small from message to message. A cached part that drops and stays low means that something changes the start of each request. The first message after a restart or a change of the model has no cache.

```sh
actl prompt @gerald "Next question …" --trace usage.jsonl >/dev/null
grep -o '"usage":\[[^]]*\]' usage.jsonl | tail -1
```

**A new build is better.** Compare both builds from the same state, and with the same prompts:

```sh
$H stop; $H save before; $H start
actl test --on @gerald-text my-scenario.toml --format json > old.json
$H stop; $H load before
# switch to the other code, then
$H build; $H start
actl test --on @gerald-text my-scenario.toml --format json > new.json
```

**Memory or no memory.** `$H stop; $H start --acp-memory off` turns the memory off for this process, and `in_memory` starts with an empty one. Run the same prompt with and without it, to see what the memory adds.

## Clicks and settings

A click of the author is a backend command. `$H call` takes any command of `src-tauri/src/command_names.rs`, one JSON object on each line, with the argument names in camelCase:

```sh
echo '{"cmd":"load_agent_memory_settings"}' | $H call --app
echo '{"cmd":"list_agent_dreams","args":{"owner":"<identity>","limit":5}}' | $H call
echo '{"cmd":"undo_agent_memory_change","args":{…}}' | $H call
```

The identity of Gerald is the field `identity` in the answer of `load_default_agent`. Read the arguments of a command in the code before you call it.

## Read the memory

```sh
for file in home/data/memory.sqlite home/data/repositories/*/memory.sqlite; do
  sqlite3 -readonly -header "$file" "select kind,status,title,body from entries order by updated_at"
done
```

The first file holds what he knows about the author, and the other one what he knows about the project. This is the only place with the full text of an entry. He uses the entries with the status `active`. A `superseded` one has a newer entry in its place, and a `retired` one is not true any more. Open the files with `-readonly` alone: the service writes in them.
