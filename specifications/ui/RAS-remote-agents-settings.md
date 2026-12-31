# Remote agents settings

**Spec code:** `RAS`
**HLD:** GR-6, KN-5

## Intent
The **Remote agents** section of the Project group of the Settings window (per `SET-project-settings.md` SET-FR-03). Here the author adds the addresses of remote agents and catalogs, decides what each computer trusts, gives a token, turns agents off, and selects which agents get a message without a question. It is separate from **External agents**, which connects outside tools to Synthesis. The records are `../core/RMA-remote-agents.md`'s.

## Functional requirements

### Addresses
1. **RAS-FR-HQZD** The heading is followed by the sentence `Agents outside Synthesis that the agents of this project can give work to. The list is saved in the project and shared with the team.`
2. **RAS-FR-MVKP** The section has an address field and an `Add address` button. A refusal shows under the field: `Use an https address. http works only for this computer.` or `This address is in the list already.`
3. **RAS-FR-TBOX** Each address is one block with its URL, its state, and the buttons `Edit`, `Remove`, and `Set token` or `Change token`. The state is `Trusted`, `Not trusted on this computer`, `Reading…`, or the error in words.
4. **RAS-FR-LEAN** `Refresh` reads the trusted addresses again. The section also reads the list at each `"remote agents changed"`.
5. **RAS-FR-WGUC** `Remove` asks for a confirmation. `Edit` puts the URL into a field with `Save` and `Cancel`.

### Trust and token
6. **RAS-FR-IDRM** An untrusted address shows `Trust…`. The dialog names the URL and the origin, and says `Synthesis sends requests and your token for this address to this host.` Trust invokes `"trust remote agent address"`.
7. **RAS-FR-CYFS** An agent with `untrusted_host` shows `Trust <origin>…`, with the same dialog for that origin.
8. **RAS-FR-NPJB** `Set token` opens a field that hides its value. The section never shows a stored token. An untrusted address offers no token field. An address with a stored token shows `Change token`, and its field has a `Remove token` control, which invokes "clear remote agent token".

### Agents
9. **RAS-FR-KXTE** Under each address, each agent shows its name, its description, its accepted content types, an on/off switch, and a select `Ask first` or `Send without asking`.
10. **RAS-FR-OUVM** An agent with a reason shows it in words, and its switch and select still work. An agent with `no_a2a_card` has no switch and no select.
11. **RAS-FR-AJYW** Names and descriptions render as plain text.
12. **RAS-FR-FSGN** While an address is untrusted, each select of its agents says that `Send without asking` has no effect on this computer.
13. **RAS-FR-ZRHI** With no address, the section shows `No remote agents yet. Add the address of an agent or of a catalog.`
14. **RAS-FR-QWLC** A failed command shows its error in the section and changes no row.

## Wireframes

```
Remote agents
Agents outside Synthesis that the agents of this project can give work to. …

[ https://gateway.example.com/catalog        ] [ Add address ]           [ Refresh ]

┌ https://gateway.example.com/catalog ─────────── Trusted ── [Change token][Edit][Remove] ┐
│ ● Translate documents                                  [ Ask first ▾ ]  (on)           │
│   Translates a document between languages. · text/plain                                 │
│ ○ Render diagrams                        Needs a token  [ Ask first ▾ ]  (off)          │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

- Layout notes: the section uses the rows, buttons, fields, switches, and status chips of the other sections of the Settings window. A long URL and a long description wrap, and nothing scrolls sideways.

## UI contract boundary
- **Owned by the UI**: the section, the blocks, the dialogs, the field checks, and the words of each state and reason.
- **Delegated to backend (abstract)**: `"list remote agent addresses"`, `"add remote agent address"`, `"update remote agent address"`, `"remove remote agent address"`, `"refresh remote agents"`, `"trust remote agent address"`, `"set remote agent token"`, `"clear remote agent token"`, `"set remote agent setting"`, and the event `"remote agents changed"`, all owned by `../core/RMA-remote-agents.md`.

## Non-functional requirements
- Every control is reachable and operable from the keyboard, and has an accessible name.
