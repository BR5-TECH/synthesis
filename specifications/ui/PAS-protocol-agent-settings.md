# Protocol agent settings

**Spec code:** `PAS`
**HLD:** GR-6

## Intent
Protocol agent settings is where the author adds, verifies, and shapes the protocol agent backends that implementation runs can hand turns to: a remote A2A agent found by its URL, or an ACP agent reached over a WebSocket, over streamable HTTP, or through a container this application starts. It is a part of the Global settings **Agentic AI** section, below the CLI tabs (per `AII-ai-integrations.md`), because a backend is one more answer to "which agent does this work". The author sees what a backend can do before they depend on it: the Agent Card's skills, or the ACP agent's own description. They say which stage each backend serves, how code reaches it, and whether its permission requests come to them. Out of scope: binding a backend to a project's stage, which `SET-project-settings.md` owns; and what a running turn shows, which `RSG-run-steering.md` owns.

## Functional requirements
1. **PAS-FR-QHEN** The Agentic AI section renders a **Protocol backends** part below the CLI tab strip. Its heading has an **Add backend** button, and one line under the heading says that a backend is bound to the Work or the Review stage of a project in Settings → Runs → Implementation.
2. **PAS-FR-WTCV** The part reads "list protocol backends" when the section mounts. While the read is outstanding it renders one loading line, and a failed read renders one line that says the backends could not be read, with a **Try again** action.
3. **PAS-FR-BNSI** With no backend, the part renders one empty-state line that says what to add: an A2A agent by its URL, or an ACP agent by its endpoint or its container image.
4. **PAS-FR-FDPK** Each backend is one row: its name, a protocol chip (`A2A` or `ACP`), the transport for ACP (`WebSocket`, `HTTP`, or `Container`), a state chip, and one mark per stage that says whether the backend serves it. Rows are in the order the backend returns.
5. **PAS-FR-KVMI** The state chip reads **Verified**, **Not verified**, **Token missing**, or **Unknown sign-in method** for the states `verified`, `unverified`, `key_unavailable`, and `auth_unsupported`. Only **Verified** uses the success colour.
6. **PAS-FR-OYCL** A stage mark shows a check where the stage's `suitability.serves` is true, and a dash otherwise. Its tooltip and accessible name say the cause in words: not verified, not bound to this stage, the skill is missing from the card, or the agent does not stream.
7. **PAS-FR-EAJR** Activating a row or **Add backend** opens the **backend dialog**, a modal of the wide modal kind. It is the only overlay open (per `SNV-shell-navigation.md` SNV-FR-56). Escape and **Done** close it.
8. **PAS-FR-ZRLP** The dialog's **Connection** group has a Name field, a protocol control with `A2A` and `ACP`, and the fields of the chosen protocol. The protocol control is fixed once the backend exists.
9. **PAS-FR-MGXU** For `A2A`, the group shows an **Agent URL** field with a helper line that says Synthesis reads the Agent Card from `/.well-known/agent-card.json` under it.
10. **PAS-FR-VUPT** For `ACP`, the group shows a transport control with **WebSocket**, **Streamable HTTP**, and **Container (stdio)**. A remote transport shows an **Endpoint** field. **Container (stdio)** shows **Image**, **Command**, and **Environment variables** fields.
10. **PAS-FR-RLAE** While **Agent URL** or **Endpoint** holds a URL that uses `http` or `ws` on a host that is not a loopback host, the group shows `This address is not encrypted. Others on the network can read the messages and the token.` below the field. **Verify** stays available.
11. **PAS-FR-HSLB** The group has an **Authentication** select with **None** and **Bearer token**. **Bearer token** shows a password-style field that is never filled with the stored secret. With a stored secret, the field shows the masked hint and says that an empty field keeps the stored token. **Container (stdio)** offers **None** alone.
12. **PAS-FR-ICOX** A backend whose stored auth kind this build does not know shows **Unknown sign-in method** in the select, and a line that says to choose **None** or **Bearer token** and verify again.
13. **PAS-FR-DAPW** **Verify** invokes "verify protocol backend" with the backend id, or none for a new backend, the name, and the config of the group. The status line under it renders the outcome: the verification time on success, or the typed failure named in words the author can act on.
14. **PAS-FR-RTYG** Editing a field of the Connection group away from the stored config returns the group to an unverified presentation, without invoking any operation. Only a successful Verify stores the config. A new backend exists only after its first successful Verify.
15. **PAS-FR-UXBN** After a verification, the dialog shows a **Capabilities** panel. For A2A it shows the card's name, version, protocol version, whether it streams, and each skill with its name, description, and tag chips. For ACP it shows the agent's name, version, protocol version, whether it can resume a session, and its sign-in methods, marked as not used.
16. **PAS-FR-GPCJ** An `auth_scheme_mismatch` warning renders in the Capabilities panel as one line that says the card asks for a sign-in that this backend does not send, and names the scheme types of the card.
17. **PAS-FR-YJTA** The **Stages** group has one row for **Work** and one for **Review**. For A2A each row is a select of the card's skills with a first entry **Not used for this stage**. For ACP each row is a checkbox **Serve this stage**. Each row shows its suitability in words.
18. **PAS-FR-SLNQ** When a stage row is not bound and a card skill has a tag that names the stage (`work`, `implement`, `coding`, or `code` for Work; `review` or `code-review` for Review), the select shows that skill as a suggestion, and does not bind it until the author chooses it.
19. **PAS-FR-CEZW** The **Code exchange** group shows two radios for ACP: **Served workspace**, with a line that says Synthesis gives the agent the run's files and runs its commands in a container, and **Git branch**, with a line that says the agent pushes to the project's GitHub remote with its own access. For A2A it shows **Git branch** as a fixed statement.
20. **PAS-FR-AIRD** For a remote ACP transport in **Served workspace**, the group shows a **Terminal image** field and a line that says an empty field gives the agent no terminal.
21. **PAS-FR-PUWK** The **Permissions** group shows two radios: **Ask me**, with a line that says each request waits in the run for an answer, and **Allow within the run**, with a line that says each request is approved and the result is reviewed. For A2A the group says that A2A agents send no permission requests.
22. **PAS-FR-NRDH** A change in the Stages, Code exchange, or Permissions group, the Terminal image field, and a name change of an existing backend invoke "update protocol backend settings" at once. A refused change keeps the previous value and renders the refusal inline. These groups are disabled until the backend exists.
23. **PAS-FR-LJOF** The dialog of an existing backend has a **Remove backend** action. It asks for a confirmation in place that names the backend and says that projects that bind it cannot start runs of that stage until another agent is chosen (per `../core/AIC-agentic-integrations.md` AIC-FR-ZTTQ). Confirming invokes "remove protocol backend" and closes the dialog.
24. **PAS-FR-TWHM** No secret is displayed anywhere in the part or the dialog beyond the masked hint. A typed secret is not echoed into a status line, an error, or a URL.

## Wireframes

```
┌─ Global settings ──────────────────────────────────────────────────────────┐
│ Agentic AI          │  ┌─ Claude Code ─┬ Codex ─┬ Mistral Vibe ─┬ OpenCode ┐ │
│                     │  │  …                                              │ │
│                     │  └─────────────────────────────────────────────────┘ │
│                     │                                                      │
│                     │  Protocol backends                    [ Add backend ]│
│                     │  Bind one to the Work or Review stage of a project   │
│                     │  in Settings → Runs → Implementation.               │
│                     │  ┌───────────────────────────────────────────────┐   │
│                     │  │ Gemini coder   ACP·WebSocket  Verified  W✓ R✓ │   │
│                     │  │ Acme reviewer  A2A            Verified  W– R✓ │   │
│                     │  │ Goose local    ACP·Container  Not verified W– R–│ │
│                     │  └───────────────────────────────────────────────┘   │
└──────────────────────────────────────────────────────────────────────────────┘
```

```
┌─ Acme reviewer ───────────────────────────────────────────────┐
│ Connection                                                    │
│  Name            [ Acme reviewer                     ]        │
│  Protocol        (•) A2A  ( ) ACP                             │
│  Agent URL       [ https://agents.acme.dev           ]        │
│                  Synthesis reads /.well-known/agent-card.json │
│  Authentication  [ Bearer token ▾ ]                           │
│  Token           [ ••••a71c                          ] [Verify]│
│                  empty keeps the stored token                 │
│                  Verified · 2026-12-18 14:02                  │
│ Capabilities                                                  │
│  Acme reviewer 2.3 · A2A 1.0 · streams                        │
│  • Review a change   [review] [code-review]                   │
│  • Summarize         [docs]                                   │
│ Stages                                                        │
│  Work    [ Not used for this stage            ▾]  not bound   │
│  Review  [ Review a change                    ▾]  ✓ can run   │
│ Code exchange                                                 │
│  Git branch · the agent pushes to a branch on the project's   │
│  GitHub remote and needs its own access to it.                │
│ Permissions                                                   │
│  A2A agents send no permission requests.                      │
│                                                               │
│ [ Remove backend ]                                   [ Done ] │
└───────────────────────────────────────────────────────────────┘
```

- Layout notes: the dialog's body scrolls and its action row stays visible. The groups keep one order for both protocols, and a group that does not apply to the protocol renders one statement in its place, so the author's eye finds the same group in the same place.

## UI contract boundary

**Owned by the UI**: the part's placement and empty state, the row layout and chips, the dialog, its groups and their order, field validation feedback before Verify, the unverified presentation of edited fields, the stage suggestions, the in-place remove confirmation, and every wording.

**Delegated to backend (abstract)**:
- "list protocol backends" (`list_protocol_backends`), owned by `../core/PAB-protocol-agent-backends.md`
- "verify protocol backend" (`verify_protocol_backend`), owned by `../core/PAB-protocol-agent-backends.md`
- "update protocol backend settings" (`update_protocol_backend_settings`), owned by `../core/PAB-protocol-agent-backends.md`
- "remove protocol backend" (`remove_protocol_backend`), owned by `../core/PAB-protocol-agent-backends.md`

## Non-functional requirements
- Every control is reachable by keyboard, and every chip and mark has an accessible name.
- The part renders without a network request.
