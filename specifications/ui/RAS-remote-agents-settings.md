# Remote agents settings

**Spec code:** `RAS`
**HLD:** GR-6, KN-5

## Intent
The **Remote agents** section of the Project group of the Settings window (per `SET-project-settings.md` SET-FR-03). The section holds the agents outside Synthesis in two groups, one for each direction. The group **Agents that send requests to Synthesis** is `EXU-external-agents-settings.md`'s. The group **Agents that Synthesis calls** is this specification's: here the author adds the addresses of remote agents and catalogs, decides what each computer trusts, gives a token, turns agents off, and selects which agents get a message without a question. The records are `../core/RMA-remote-agents.md`'s.

## Functional requirements

### Groups
1. **RAS-FR-AWJB** The section shows two groups, each with its heading: first **Agents that send requests to Synthesis**, then **Agents that Synthesis calls**. The sentence of the section is `Agents outside Synthesis: agents that send requests to this project, and agents that Synthesis calls.` In the results of a settings search, a group with no result is not shown.
    - *Why:* a list of addresses can be long, and the connected agents are few, so they stand first.

### Addresses
1. **RAS-FR-HQZD** The heading **Agents that Synthesis calls** is followed by the sentence `Agents outside Synthesis that the agents of this project can give work to, and that you can call in conversations. The list is saved in the project and shared with the team.`
2. **RAS-FR-MVKP** The group has an address field, a field `Token (optional)` that hides its value, and an `Add address` button. Under the token field stands `Sent as a bearer token. It stays on this computer.` A refusal shows under the fields and keeps what the author typed: `Enter a full http or https address, with no user name, query, or fragment.`, `This address is in the list already.`, or the cause of a refused token. A successful add clears both fields.
3. **RAS-FR-TBOX** Each address is one block with its URL, its state, and the buttons `Edit`, `Remove`, and `Set token` or `Change token`. The state is `Trusted`, `Not trusted on this computer`, `Reading…`, or the error in words. The error `rejected` is `The address needs a token` where the address has no token, and `The address refused the token` where it has one.
3. **RAS-FR-NRRS** While the address field or the `Edit` field holds an address that is not encrypted (RMA-FR-JKFE), the section shows `http is not encrypted. Others on the network can read the messages and the token.` The trust dialog and the token dialog show it for such an address or origin. A block of such an address has the mark `Not encrypted`.
4. **RAS-FR-LEAN** `Refresh`, at the head of the list of addresses, reads the trusted addresses again. The section also reads the list at each `"remote agents changed"`.
5. **RAS-FR-WGUC** `Remove` asks for a confirmation. `Edit` puts the URL into a field with `Save` and `Cancel`. A refused `Save` shows its cause under that field and keeps the text. Where the address has a token, the field says `A new address removes the stored token.`

### Trust and token
6. **RAS-FR-IDRM** An untrusted address shows `Trust…`. The dialog names the URL and the origin, and says `Synthesis sends requests and your token for this address to this host.` Trust invokes `"trust remote agent address"`.
7. **RAS-FR-CYFS** An agent with `untrusted_host` shows `Trust <origin>…`, with the same dialog for that origin.
8. **RAS-FR-NPJB** `Set token` opens a field that hides its value. The section never shows a stored token. An untrusted address offers no token field. An address with a stored token shows `Change token`, and its field has a `Remove token` control, which invokes "clear remote agent token".

### Agents
9. **RAS-FR-KXTE** Under each address, below the heading **Work**, each agent shows its name, its description, its accepted content types, an on/off switch, and a select `Ask first` or `Send without asking`.
10. **RAS-FR-OUVM** An agent with a reason shows it in words, and its switch and select still work. An agent with `no_a2a_card` has no switch and no select.
11. **RAS-FR-AJYW** Names and descriptions render as plain text.
12. **RAS-FR-FSGN** While an address is untrusted, each select of its agents says that `Send without asking` has no effect on this computer.
13. **RAS-FR-ZRHI** With no address, the section shows `No remote agents yet. Add the address of an agent or of a catalog.`
14. **RAS-FR-QWLC** A failed command shows its error in the section and changes no row.

### Conversations
15. **RAS-FR-BYBM** Under each address, each card shows a **Conversations** row with the card name and a switch `Use in conversations`. A card with a reason `no_agui`, `agui_version_unsupported`, or `invalid_agui_url` shows it in words, and its switch is disabled. The cards and their settings are those of `../core/RAC-remote-agent-conversations.md`.
16. **RAS-FR-XOPP** While the switch is on, or when the author turns it on, the row shows a field `Nickname`, a field `Title`, a select `Permission level` with `Talk`, `Read`, and `Propose`, and a `Save` button. While the author turned the switch on and did not save, the row says `Select Save to turn this on.` A refused save shows its cause under the row and changes nothing.
17. **RAS-FR-ZNPK** Under the select, one sentence says what the level permits: `Answers, asks you questions, and shows panels.`, `Also searches and reads the project.`, or `Also proposes changes that you accept or reject.`
18. **RAS-FR-HTJL** Where the effective level is lower than the level of the definition, the row shows `This computer allows <effective> only.` and an `Accept <level>` button, which invokes "accept remote conversation level".
19. **RAS-FR-JPGK** The row shows whether the agent can answer: `Ready`, or the reason in words. Where the card has no reason and the last read of the address failed, the row shows `The address did not answer at the last read.` in place of `Ready`; a call is not blocked for it. A removed card that the definition still holds shows `The address no longer lists this agent.`
20. **RAS-FR-DESE** For a card with no stored nickname, the field starts with a valid nickname that is made from the card name. While a nickname is empty, `Save` is disabled and the row says `A nickname is required.`
21. **RAS-FR-NKJP** Turning the switch off saves at once and keeps the nickname, title, and level.

## Wireframes

```
Agents that send requests to Synthesis
┌ Connect an agent to this project ──────────────────────────────── [Connect an agent] ┐
│ claude   Created 3 Dec 2026 · Last used 2 h ago                             [Remove]  │
└──────────────────────────────────────────────────────────────────────────────────────┘

Agents that Synthesis calls
Agents outside Synthesis that the agents of this project can give work to. …

Address of an agent or a catalog
[ https://gateway.example.com/catalog                                  ]
Token (optional)
[ ••••••••••••••                                     ] [ Add address ]
Sent as a bearer token. It stays on this computer.

Addresses                                                       [ Refresh ]

┌ https://gateway.example.com/catalog ─────────── Trusted ── [Change token][Edit][Remove] ┐
│ Work                                                                                   │
│ ● Translate documents                                  [ Ask first ▾ ]  (on)           │
│   Translates a document between languages. · text/plain                                 │
│ ○ Render diagrams                        Needs a token  [ Ask first ▾ ]  (off)          │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

- Layout notes: the section uses the rows, buttons, fields, switches, and status chips of the other sections of the Settings window. A long URL and a long description wrap, and nothing scrolls sideways.

## UI contract boundary
- **Owned by the UI**: the section, the blocks, the dialogs, the field checks, and the words of each state and reason.
- **Delegated to backend (abstract)**: `"list remote agent addresses"`, `"add remote agent address"`, `"update remote agent address"`, `"remove remote agent address"`, `"refresh remote agents"`, `"trust remote agent address"`, `"set remote agent token"`, `"clear remote agent token"`, `"set remote agent setting"`, `"set remote conversation"` and `"accept remote conversation level"` (both owned by `../core/RAC-remote-agent-conversations.md`), and the event `"remote agents changed"`, all owned by `../core/RMA-remote-agents.md`.

## Non-functional requirements
- Every control is reachable and operable from the keyboard, and has an accessible name.
