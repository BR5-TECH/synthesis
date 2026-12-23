# Remote execution UI

**Spec code:** `RXU`
**HLD:** GR-3, GR-4

## Intent
The surfaces on which the author adds compute providers, chooses the execution target of a project, and watches where a run executes. Each surface states what leaves this machine, so the author knows the consequences before the first remote run. The backend rules are in `../core/CPV-compute-providers.md` and `../core/REX-remote-execution.md`.

## Functional requirements

### Global settings
1. **RXU-FR-SECT** Global settings has a `Compute` section. It lists the providers, and the machines that the application holds.
2. **RXU-FR-FORM** The author adds or edits an SSH host (label, host, port, user, private key, passphrase) or a Hetzner provider (label, API token, server type, location, image). Both have the idle timeout, the maximum lifetime, and the maximum number of machines.
3. **RXU-FR-SECR** A stored secret shows its masked hint only. An empty secret field on an edit keeps the stored secret.
4. **RXU-FR-TEST** Each provider has a connection test that shows its result. For an SSH host with an unconfirmed key it shows the fingerprint and a confirm button.
5. **RXU-FR-SPND** A Hetzner provider with no spend confirmation shows the hourly price of the current settings, the limits, and a confirm button. A change of the settings of a provider removes the shown test result, so the author cannot confirm a price of earlier settings.
6. **RXU-FR-WARN** A Hetzner provider row says that a server that is powered off still costs money, and that only the application or the author ends the billing.
7. **RXU-FR-MACH** Each held machine shows its provider, stream, hourly price, and end time, and a destroy button.
8. **RXU-FR-ORPH** Each orphan machine is listed with a destroy button.
9. **RXU-FR-CONS** The section states that Microsandbox and the local isolation settings do not apply to a remote turn.

### Project settings
10. **RXU-FR-TRGT** Project settings has an `Execution` section with the choice `Local`, `Remote over SSH`, or `Remote with a provisioned VM`, a provider choice, and the image way `Ship` or `Build`.
11. **RXU-FR-LEAV** For a remote choice the section states that the source code goes through the git remote, and that the prompts and the agent credential for the turn go to the machine.
12. **RXU-FR-NOIS** For a remote choice the section states that Microsandbox and the local isolation settings do not apply.
13. **RXU-FR-DEVC** A dev container project shows no target choice, and the section says why.
14. **RXU-FR-REFU** A refusal of the save shows its correction, for Codex in `login_folder` mode also.
15. **RXU-FR-RYVS** Where a remote choice on screen has no provider and is not the stored target, the section says, directly below the target choice, that the choice is not saved, that a provider is necessary, and which target the runs use.

### Run view
16. **RXU-FR-INDI** The run region of a remote run shows an indicator that source code and prompts go to a machine that is not this one, with the target and the provider.
17. **RXU-FR-PHAS** The indicator shows the phase: provisioning, connecting, preparing the machine, working, reviewing, or reconnecting, and its detail sentence. After a turn, it keeps the sentence that says that edits are still on the machine, or that they cannot apply.
18. **RXU-FR-COST** While a VM is up, the indicator shows its hourly price and the time left before it ends.
19. **RXU-FR-ORPT** When the startup scan finds orphan machines, a toast says how many and names the `Compute` section.

## Wireframes

```
Remote run  ·  Hetzner "Build box"  ·  Preparing the machine
Source code and prompts go to a machine that is not this computer.
Shipping the image: 340 MB sent
VM €0.012/h  ·  ends in 7 h 12 min
```

## UI contract boundary

**Owned by the UI:** forms, button states, the sentences above, and the time-left text.

**Delegated to backend (abstract):** `list_compute_providers`, `save_compute_provider`, `remove_compute_provider`, `test_compute_provider`, `confirm_compute_host_key`, `confirm_compute_spend`, `list_compute_machines`, `destroy_compute_machine`, `list_orphan_machines`, `destroy_orphan_machine`, `load_execution_target`, `save_execution_target`.
