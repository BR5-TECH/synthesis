# Compute providers

**Spec code:** `CPV`
**HLD:** GR-3

## Intent
A compute provider gives an implementation run a reachable machine and takes it back. The author uses a host that they already have, or lets the application provision a virtual machine (VM) at a cloud vendor. A provisioned VM costs money, so the application records, limits, and destroys each one. `REX-remote-execution.md` uses the machine.

## Functional requirements

### Port and adapters
1. **CPV-FR-PORT** The compute provider port gives six operations: provision a machine, wait until SSH is ready, read its status, power it on again, destroy it, and list the machines that carry the application's label.
2. **CPV-FR-ONEP** After provisioning, one SSH path serves every provider. No run logic names a vendor, and a new vendor adds only an adapter. Each provider kind says if it provisions machines. The match of the execution target, the orphan scan, and the token rule of CPV-FR-EDIT use that fact.
3. **CPV-FR-SSHA** The `ssh` adapter uses an existing host, port, user, and private key. It provisions nothing, destroys nothing, and lists nothing.
4. **CPV-FR-HETZ** The `hetzner` adapter creates and deletes a server through the Hetzner Cloud API. It holds a server type, a location, and an image, and each one has a default that works.
5. **CPV-FR-DIMG** The default image of the `hetzner` adapter is the Hetzner `docker-ce` app image.

### Registry and secrets
6. **CPV-FR-REGI** Provider records are in the user-global store. Each record holds an id, a label, a kind, the settings of its kind, the idle timeout, the maximum lifetime, and the maximum number of machines.
7. **CPV-FR-DFLT** The default idle timeout is 30 minutes, the default maximum lifetime is 8 hours, and the default maximum number of machines is 2. The maximum lifetime is at most 24 hours.
8. **CPV-FR-VALT** Vendor API tokens, SSH private keys, and key passphrases are in the application secret vault (per `ASV-application-secret-vault.md`). No command returns one. A masked hint is the only text that comes from a secret.
9. **CPV-FR-NOSC** No vendor token and no SSH private key of the application enters `synthesis.toml`, the machine ledger, the run checkpoint, a log, an event, cloud-init user-data, a process argument, or the agent environment.
10. **CPV-FR-DELP** The application refuses to remove a provider while the ledger holds a machine of it, or a turn session of it whose edits are not on this computer, with `provider_in_use`.
11. **CPV-FR-EDIT** The application refuses a new API token for a provider while the ledger holds a machine of it, with `provider_in_use`.

### Connection test and host key
12. **CPV-FR-TSSH** The connection test of an `ssh` provider connects, authenticates, and reports the host key fingerprint, the operating system, and each missing tool of `REX-remote-execution.md` REX-FR-TOOL.
13. **CPV-FR-HKEY** The author confirms the host key fingerprint of an `ssh` provider one time. The application stores it. A connection to a host with no confirmed fingerprint runs no command and reports `host_key_unconfirmed`.
14. **CPV-FR-MISM** A host key that differs from the stored fingerprint stops the connection with `host_key_mismatch` before authentication. The application never accepts a key on first use without the author.
15. **CPV-FR-THTZ** The connection test of a `hetzner` provider checks the token and the server type and location, and reports the hourly price and its currency.

### Provisioning
16. **CPV-FR-SPND** Before the first provisioning of a provider, the author confirms the spend one time, on a surface that shows the hourly price, the idle timeout, the maximum lifetime, and the maximum number of machines. A provisioning with no confirmation fails with `spend_not_confirmed`.
17. **CPV-FR-RECD** The application writes the ledger record of a machine before the vendor create call. The record holds the unique machine name that the create call uses.
18. **CPV-FR-IDEM** A provisioning with a name that the vendor already holds returns that machine and creates no second one.
19. **CPV-FR-LABL** Each provisioned VM carries the labels `synthesis-managed`, `synthesis-project`, and `synthesis-stream`.
20. **CPV-FR-EKEY** Each provisioned VM uses a new client key pair and key-only login. The private key is in the secret vault until the VM is destroyed.
21. **CPV-FR-BOOT** The application injects a new host key pair into the VM with cloud-init and pins its public key for the first connection.
22. **CPV-FR-ROTA** On the first connection the application replaces the injected host key on the VM with a key that the VM generates, and pins the new public key that it reads over that connection.
    - *Why:* The injected key is in the user-data, which processes on the VM can read. After the replacement it opens nothing.
23. **CPV-FR-FAIL** Where provisioning or the first connection fails, the application destroys the VM that it created, and removes its record after the vendor confirms.
24. **CPV-FR-LIMT** A provisioning above the maximum number of machines of the provider fails with `machine_limit`.
25. **CPV-FR-ERRS** Each failure has a typed code and a sentence that says what to do: `provisioning_failed`, `capacity_unavailable`, `token_rejected`, `ssh_unreachable`, `ssh_auth_failed`, `host_key_mismatch`, `host_key_unconfirmed`, `machine_not_ready`, `machine_destroyed`, `image_missing`, and `remote_timeout`.

### Lifetime and cost
26. **CPV-FR-STRM** A provisioned VM serves one stream. Each turn of that stream, in the same run or a later run, reuses it until it is destroyed.
27. **CPV-FR-DEST** The application destroys a VM when its idle timeout ends, its maximum lifetime ends, its stream is deleted, or the author destroys it. A cancel or a failure of a run destroys no VM. The idle expiry destroys no VM that a turn of the stream takes at the same time.
28. **CPV-FR-IDLE** The idle time of a VM starts when its last turn ends. A VM is not idle while a turn runs on it, or while it holds a turn session that started and whose result or edits the application did not bring back and did not give up (per `REX-remote-execution.md` REX-FR-KILL and REX-FR-CJSE). This is so also when the turn ended with no reader, when the VM does not answer SSH, and when the VM is powered off. Such a VM stays until the application brings them back, the run ends, the author destroys the VM, its stream is deleted, or its maximum lifetime ends. Where the application brings them back or the run ends first, the idle time starts then.
    - *Why:* The changes of a turn are only on the VM until the application reads them.
29. **CPV-FR-WAKE** Where a held machine is powered off and holds a turn result or edits that the application did not bring back, the next turn of the stream powers it on, within the maximum lifetime, and brings them back.
30. **CPV-FR-HBEA** While the application holds a VM, it writes a heartbeat to the VM each minute.
31. **CPV-FR-WDOG** A watchdog on the VM, installed by cloud-init with no secret, powers the VM off when the heartbeat is older than the idle timeout and no turn session ran in that time, or when the maximum lifetime is reached.
32. **CPV-FR-BILL** Hetzner bills a server that is powered off. The Hetzner connection test, the spend confirmation, and the provider row warn that only the application or the author ends the billing.
33. **CPV-FR-ORPH** At startup the application lists the labelled machines of each provider that provisions machines, shows those with no ledger record, and offers to destroy them. It destroys none by itself.
34. **CPV-FR-GONE** A ledger record whose VM the vendor no longer holds is removed, with its vault key.

## Contract surface

Commands: `list_compute_providers`, `save_compute_provider`, `remove_compute_provider`, `test_compute_provider`, `confirm_compute_host_key`, `confirm_compute_spend`, `list_compute_machines`, `destroy_compute_machine`, `list_orphan_machines`, `destroy_orphan_machine`.

Events: `compute-changed` (no payload fields), `compute-orphans-found` (the number of orphans).

The machine ledger is `compute-machines.json` in the application data directory.

## Non-functional requirements
- SSH is in the application. No system `ssh` binary is necessary on macOS, Linux, or Windows.
- The remote machine runs Linux.
- Each remote script runs with `sh`, whatever the login shell of the SSH user is.
