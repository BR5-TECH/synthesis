# Actor identity

**Spec code:** `ACI`
**HLD:** KN-7, FA-14

## Intent
Who did something, for each record that must answer that question later. A decision, a comment, and an entry of the memory are worth more when the reader knows who made them. This module gives one form, the **actor**, for a person, an agent, and the application, and it says where the identity of each comes from. A person is a GitHub account. An agent is its own unique identity. The core sets each actor itself, so no model and no caller can name somebody else. Out of scope: a proof of identity with a signature, access rights, and the identity of the agents of implementation runs.

## Functional requirements

### The actor
1. **ACI-FR-OIOC** An **actor** has a kind, an id, a name, and, for an agent, the model that it ran as. The kind is `person`, `agent`, or `application`.
2. **ACI-FR-TMRM** Two actors are the same one where their kinds and their ids are equal. The name is a copy from the instant of the record. It is for display alone and is never compared.
3. **ACI-FR-SYSQ** An actor that came from an imported file (per `OKF-okf-exchange.md`) is **claimed**. A claimed actor is never the same one as an actor that this application set, and each surface that shows it says that it comes from an import.
    - *Why:* a file can hold any name and any id.
4. **ACI-FR-HRKN** A record with no actor is **not recorded**. The application shows it so and never fills it in from a guess.
5. **ACI-FR-PUPF** An actor holds no email address.

### Where an identity comes from
6. **ACI-FR-HTJT** The id of a person is the normalized host and the account number of the GitHub account, such as `github.com/1234567` (per `GTS-github-token-storage.md` GTS-FR-IPFI). The name is the login.
    - *Why:* the owner of an account can change the login, and another person can then take it.
7. **ACI-FR-ICXK** A person whose account number is not known has the id `@` and the login. It is the same person as an actor with an account number where the login is equal and that actor is the present person of the project.
8. **ACI-FR-BKOI** With no GitHub token, the person is the local participant (per `CMS-comments-storage.md` CMS-FR-HTOA), with the id `local` and the name `Me`. A surface and an export show it as the present person of the project, as CMS-FR-KTHN does for a comment. The stored record does not change.
9. **ACI-FR-NMGN** The id of an agent is its identity (per `AGR-agent-registry.md` AGR-FR-KILA), and the name is its nickname.
10. **ACI-FR-VLMF** The application has the id `synthesis` and the name `Synthesis`.

### Who sets it
11. **ACI-FR-GRYU** The core sets each actor, from the present person of the project, from the author of a stored comment, or from the agent of the turn or the dream. No argument of a tool and no input of a Tauri command carries one.
12. **ACI-FR-MCWA** `present_person()` returns the person that `resolve_comment_author_identity()` of `CMS-comments-storage.md` gives (CMS-FR-13). Where that one refuses, it returns nothing, and the record is written as not recorded.
13. **ACI-FR-KLEG** A log record holds the kind of an actor, and never its id or its name.

## Contract surface

```
Actor {
  kind,        // "person" | "agent" | "application"
  id,          // ACI-FR-HTJT to ACI-FR-VLMF
  name,
  model?,      // of an agent
  claimed?     // true for an actor of an import (ACI-FR-SYSQ)
}
```

### In-process
- `present_person()` → `Actor | null`. Called by `CTL-conversation-timeline.md` and `MEM-agent-memory.md`.
- `person_of(participant)` → `Actor | null`. The actor of a human participant of `CMS-comments-storage.md`, and null for an agent.
- `is_same(actor, actor)` → bool.

It registers no Tauri command.

## Non-functional requirements
- An identity needs no network at the time of the record.
