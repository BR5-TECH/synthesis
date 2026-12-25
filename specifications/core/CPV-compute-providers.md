# Compute providers

**Spec code:** `CPV`
**HLD:** GR-3, GR-8

## Intent
A compute provider gives an implementation run a reachable machine and takes it back. The author uses a host that they already have, or lets the application provision a virtual machine (VM) at a cloud vendor. A provisioned VM costs money, so the application records, limits, and destroys each one. `REX-remote-execution.md` uses the machine. The permanent VM of a remote environment is in `CLH-cloud-hosts.md`, and no rule for the end of a VM applies to it.

## Functional requirements

### Port and adapters
1. **CPV-FR-PORT** The compute provider port gives six operations: provision a machine, wait until SSH is ready, read its status, power it on again, destroy it, and list the machines that carry the application's label. The port also lets this computer through the firewall of the vendor, where the vendor has one.
1. **CPV-FR-IDEQ** Each request for a machine says if it is for a run or for a cloud host. The port also changes the size of a stopped machine: its server type, and a larger disk.
2. **CPV-FR-ONEP** After provisioning, one SSH path serves every provider. No run logic names a vendor, and a new vendor adds only an adapter. Each provider kind says if it provisions machines. The kind of an executor, the orphan scan, and the token rule of CPV-FR-EDIT use that fact.
3. **CPV-FR-SSHA** The `ssh` adapter uses an existing host, port, and user, with one of the sign-ins of CPV-FR-WQZD. It provisions nothing, destroys nothing, and lists nothing.
3. **CPV-FR-WQZD** The sign-in of an `ssh` provider is `automatic`, `stored_key`, `key_file`, `agent`, or `tailscale`. `automatic` is the default. It offers the key file of the record where it has one, then each key of the SSH agent, then `~/.ssh/id_ed25519`, `id_ecdsa`, and `id_rsa`. An agent or a file that is not there is skipped.
3. **CPV-FR-HVXK** Where the host ends the connection during an `automatic` sign-in, the application connects again and offers the keys that it did not offer yet, at most 5 times. Where each key is refused and one key file needs a passphrase, the failure is `ssh_key_locked` and names the file.
3. **CPV-FR-PZKW** The application remembers, until it ends, which key each host accepted, and offers that key first at the next connection. This applies to `automatic` and to `agent`. Some SSH servers block an address for a time after a few refused sign-ins.
3. **CPV-FR-UJNO** A save of an `ssh` provider with no user uses the name of the user account of the computer that connects.
3. **CPV-FR-MVJK** With Tailscale SSH the application offers no key, because the host knows the author from the tailnet (per `TSC-tailscale.md`). The check of the host key comes first, as for each host. Where such a host waits for an approval of a connection with a key, the failure is `ssh_needs_approval`, and its sentence says to select Tailscale SSH.
3. **CPV-FR-CLDC** A host with Tailscale SSH can ask the author to approve the connection in the browser. A connection that the author looks at, which is a connection test or a connection to an environment, then gives the `https` address and waits for the approval for at most 5 minutes. The application opens the address only on an act of the author.
3. **CPV-FR-SBLD** Each other connection does not wait for an approval and fails with `ssh_needs_approval`. Its sentence says that the author approves in a connection test, or changes the rule of the tailnet. A wait of CPV-FR-CLDC that ends with no approval fails with the same code.
3. **CPV-FR-JXME** An `ssh` provider can have a proxy command. The application starts it on the computer that connects, and its standard input and output carry the SSH connection. The command goes through the shell, with the search path of the login shell of the author. `%h`, `%p`, `%r`, and `%n` in it stand for the host, the port, the user, and the host as entered, and `%%` for one percent sign. The command and each process that it started end with the connection.
3. **CPV-FR-KZJA** Where a proxy command ends before the connection stands, the failure is `ssh_unreachable` and gives the last line of its error output. With no such line, `TSC-tailscale.md` TSC-FR-FTCF applies. No log record holds the command or its output.
3. **CPV-FR-XSIM** A provider has a jump host or a proxy command, and not both. A save with both is refused.
4. **CPV-FR-HETZ** The `hetzner` adapter creates and deletes a server through the Hetzner Cloud API. It holds a server type, a location, and an image, and each one has a default that works. The server type fixes the disk (per `MSZ-machine-size.md` MSZ-FR-PPCK). The public IP addresses that Hetzner makes with a server are deleted with it.
5. **CPV-FR-WDIX** The `aws` adapter creates and deletes an instance of Amazon EC2 (per `AWP-aws-provider.md`).
5. **CPV-FR-DIMG** The default image of the `hetzner` adapter is the Hetzner `docker-ce` app image.

### Registry and secrets
6. **CPV-FR-REGI** Provider records are in the user-global store. Each record holds an id, a label, a kind, and the settings of its kind. An `ssh` record also holds an optional number of runs at one time. A record of a kind that provisions machines also holds the size of its machines (per `MSZ-machine-size.md` MSZ-FR-XJMK), the end choice of CPV-FR-PUVF, the idle timeout, the maximum lifetime, and the maximum number of machines.
7. **CPV-FR-DFLT** The default idle timeout is 30 minutes, the default maximum lifetime is 8 hours, and the default maximum number of machines is 2. The maximum lifetime is at most 24 hours.
8. **CPV-FR-VALT** Vendor API tokens, vendor sign-ins, SSH private keys, and key passphrases are in the application secret vault (per `ASV-application-secret-vault.md`). No command returns one. A masked hint is the only text that comes from a secret.
9. **CPV-FR-NOSC** No vendor token and no SSH private key of the application enters `synthesis.toml`, the machine ledger, the run checkpoint, a log, an event, cloud-init user-data, a process argument, or the agent environment.
10. **CPV-FR-DELP** The application refuses to remove a provider while the ledger holds a machine of it, or a turn session of it whose edits are not on this computer, with `provider_in_use`.
10. **CPV-FR-GLVI** A cloud host counts as a machine of its provider in CPV-FR-DELP and CPV-FR-EDIT (per `CLH-cloud-hosts.md` CLH-FR-MCDX).
11. **CPV-FR-EDIT** While the ledger holds a machine of a provider, the application accepts a new API token only where that token reaches each of these machines at the vendor. Otherwise it refuses the token with `provider_in_use`.
   - *Why:* A token of another vendor project would lose the machines, and a revoked token must not keep them from their end.
11. **CPV-FR-KCEX** A failure with `login_required` is not transient, and it does not end the billing of a machine. The application tries an end that failed so again each minute, and the end succeeds after the next sign-in.

### Connection test and host key
12. **CPV-FR-TSSH** The connection test of an `ssh` provider connects, authenticates, and reports the host key fingerprint, the operating system, and each missing tool of `REX-remote-execution.md` REX-FR-TOOL. Where a tool is missing, it also reports if the application can install it (REX-FR-QMXA), and the command that the author can run.
13. **CPV-FR-HKEY** The application stores one confirmed host key fingerprint for each `ssh` provider. The author confirms it, or CPV-FR-GLRT does. A connection to a host with no confirmed fingerprint runs no command and reports `host_key_unconfirmed`.
13. **CPV-FR-GLRT** A connection that the author looks at (CPV-FR-CLDC) reads `~/.ssh/known_hosts` for a host with no confirmed fingerprint. A key that agrees with an entry of this host and port is confirmed with no question, also where the entry has a hashed name. The author accepted that key before.
13. **CPV-FR-DKZE** Where that file has another key of the same type for the host, the question says so as a warning. A key with the mark `@revoked` is refused with `host_key_mismatch` and cannot be confirmed. An entry with the mark `@cert-authority` counts as no entry.
13. **CPV-FR-NYBS** The key of each jump host is checked in the same way, from the first one of the way. A question about a key, and a refused sign-in, name the host that they are of. An answer is stored on that host.
14. **CPV-FR-MISM** A host key that differs from the stored fingerprint stops the connection with `host_key_mismatch` before authentication. The application never accepts a key on first use without the author.
15. **CPV-FR-THTZ** The connection test of a `hetzner` provider checks the token, the server type and location, and the image. It reports the hourly price with the price of the IPv4 address, its currency, and the processor architecture. It refuses an image that is not Ubuntu or Debian.
16. **CPV-FR-SYAH** The application lists the server types of a provider that provisions machines, with the hourly price in each location. Each entry also holds the architecture, processors, memory, and facts of `MSZ-machine-size.md` MSZ-FR-YDYV. It marks a type that is deprecated or not available in a location. It lists them for a stored credential, and for one that is not saved yet.

### Provisioning
17. **CPV-FR-SPND** Before the first provisioning of a provider, the author confirms the spend one time, on a surface that shows the hourly price, the idle timeout, the maximum lifetime, and the maximum number of machines. A provisioning with no confirmation fails with `spend_not_confirmed`. A size of a project has a confirmation of its own (per `MSZ-machine-size.md` MSZ-FR-HGMG).
17. **CPV-FR-BWTE** `quote_compute_provider` gives the price of a provider that is not saved, after the checks of the connection test. It creates and stores nothing. `save_compute_provider` accepts that quote as the confirmation of CPV-FR-SPND. A quote that is not for the saved size, location, payer, and limits is refused with `spend_not_confirmed`, and nothing is saved.
18. **CPV-FR-RECD** The application writes the ledger record of a machine before the vendor create call. The record holds the unique machine name that the create call uses, and the server type.
19. **CPV-FR-DSNX** Where the machine ledger is not durable, a provisioning fails with `compute_store_failed` and creates no VM.
20. **CPV-FR-IDEM** A provisioning with a name that the vendor already holds returns that machine and creates no second one.
21. **CPV-FR-LABL** Each provisioned VM carries the labels `synthesis-managed`, `synthesis-project`, `synthesis-stream`, `synthesis-owner` with the id of this installation, and `synthesis-ends` with the end of its maximum lifetime in Unix seconds.
22. **CPV-FR-EKEY** Each provisioned VM uses a new client key pair and key-only login. The private key is in the secret vault until the VM is destroyed.
23. **CPV-FR-BOOT** The application injects a new host key pair into the VM with cloud-init and pins its public key for the first connection.
24. **CPV-FR-ROTA** On the first connection the application replaces the injected host key on the VM with a key that the VM generates, and pins the new public key that it reads over that connection.
    - *Why:* The injected key is in the user-data, which processes on the VM can read. After the replacement it opens nothing.
25. **CPV-FR-JHUQ** A new VM serves no turn before its setup is complete. The setup waits for the end of cloud-init, verifies that the watchdog runs, installs the missing tools of `REX-remote-execution.md` REX-FR-TOOL, and verifies each tool and at least 10 GB of free disk. A failure is `machine_setup_failed` and names the step and the last lines of its output.
26. **CPV-FR-FAIL** Where provisioning, the first connection, or the setup of CPV-FR-JHUQ fails, the application destroys the VM that it created, and removes its record after the vendor confirms.
27. **CPV-FR-LIMT** A provisioning above the maximum number of machines of the provider fails with `machine_limit`.
28. **CPV-FR-ERRS** Each failure has a typed code and a sentence that says what to do: `provisioning_failed`, `capacity_unavailable`, `token_rejected`, `ssh_unreachable`, `ssh_auth_failed`, `ssh_key_locked`, `sudo_password_refused`, `sudo_not_permitted`, `ssh_needs_approval`, `host_key_mismatch`, `host_key_unconfirmed`, `login_required`, `permission_missing`, `machine_not_ready`, `machine_setup_failed`, `machine_destroyed`, `image_missing`, and `remote_timeout`. A resource limit of the vendor is `capacity_unavailable`.

### Lifetime and cost
29. **CPV-FR-STRM** A provisioned VM serves one stream. Each turn of that stream, in the same run or a later run, reuses it until it is destroyed.
30. **CPV-FR-PUVF** A provider that provisions machines has an end choice: `merged`, `work_done`, or `limits_only`. `merged` is the default. With `merged`, the VM of a stream ends when its run is completed with no open pull request, or is discarded. With `work_done`, it ends also when the work of the run is done and the pull request waits.
31. **CPV-FR-AUDK** The end of CPV-FR-PUVF waits while another run of the stream is queued or in progress, and while the VM holds a result or edits that are not on this computer. The idle timeout and the maximum lifetime apply with each end choice.
32. **CPV-FR-FRJR** The ledger records the end of a VM and its reason before the vendor delete call. The application tries the delete again each minute until the vendor confirms it, also after a restart. A turn that takes the VM before its delete starts removes the record of an end by CPV-FR-PUVF, by idle time, or by quit.
33. **CPV-FR-DEST** The application destroys a VM at its end of CPV-FR-PUVF, when its idle timeout or maximum lifetime ends, when its stream is deleted, at a quit (CPV-FR-HZUP), or when the author destroys it. A cancel or a failure of a run destroys no VM. Only the lifetime, the stream, and the author take a VM from a turn.
34. **CPV-FR-HZUP** At a quit of the application, each idle VM is destroyed. All these deletes have 10 seconds together, and a delete that does not succeed is tried again after the next start.
35. **CPV-FR-MEUG** At a quit with a VM that is not idle, one question names each such VM, its project, its stream, and its hourly price. It says that the vendor bills the VM until the application opens again. The author keeps the VMs, destroys them, or cancels the quit. With no answer in 60 seconds the VMs stay.
36. **CPV-FR-IDLE** The idle time of a VM starts when its last turn ends. A VM is not idle while a turn runs on it, or while it holds a turn session that started and whose result or edits the application did not bring back and did not give up (per `REX-remote-execution.md` REX-FR-KILL and REX-FR-CJSE). This is so also when the turn ended with no reader, when the VM does not answer SSH, and when the VM is powered off. Such a VM stays until the application brings them back, the run ends, the author destroys the VM, its stream is deleted, or its maximum lifetime ends. Where the application brings them back or the run ends first, the idle time starts then.
    - *Why:* The changes of a turn are only on the VM until the application reads them.
37. **CPV-FR-MNHZ** The address of a machine can change when it is powered on. The application records the new address before it connects.
37. **CPV-FR-WAKE** Where a held machine is powered off and holds a turn result or edits that the application did not bring back, the next turn of the stream powers it on, within the maximum lifetime, and brings them back.
38. **CPV-FR-WTWS** Where the maximum lifetime of a VM ended while the application was closed, and the VM holds a result or edits that are not on this computer, the VM gets one rescue time of 1 hour from the start of the application. CPV-FR-WAKE applies in that time. The VM ends after it.
39. **CPV-FR-HBEA** While the application holds a VM, it writes a heartbeat to the VM each minute.
40. **CPV-FR-WDOG** A watchdog on the VM, installed by cloud-init with no secret, powers the VM off when the heartbeat is older than the idle timeout and no turn session ran in that time, or when the maximum lifetime or the rescue time of CPV-FR-WTWS ends. It does nothing in the first 5 minutes after a boot.
41. **CPV-FR-BILL** Each provider kind says what a machine that is powered off costs, and if the vendor bills each started hour or each second. Hetzner bills such a server in full, by the hour. AWS bills only its disk, by the second. The provider row warns that only the application or the author ends the billing.
42. **CPV-FR-ORPH** At startup and each hour the application lists the labelled machines of each provider that provisions machines. A machine with no ledger record is an orphan. The application shows each orphan, says if it is of another installation, and offers to destroy it.
43. **CPV-FR-VIOW** The application destroys an orphan by itself only where its owner label is this installation and its `synthesis-ends` time passed more than 1 hour ago. It tells the author. It destroys no other orphan without the author.
44. **CPV-FR-ZSIQ** The scan of CPV-FR-ORPH also removes each vendor SSH key of this installation that no provisioning uses.
45. **CPV-FR-VSVE** At startup, before any other work on the VMs, the application checks each VM of the ledger at the same time, with 20 seconds for each. It reads the vendor status, the `tmux` sessions, and the end of each recorded session. The author can start the same check.
46. **CPV-FR-VEWK** The check gives each VM one state: `running_turn`, `holds_edits`, `idle`, `powered_off`, or `unreachable`. A VM with a turn session that the ledger does not know is `running_turn`, and it is not idle. A VM that the vendor no longer holds is removed (CPV-FR-GONE).
47. **CPV-FR-AGSD** The application holds a notice for the author for: orphans that it found or destroyed, a VM whose delete failed 3 times, a provider with a VM and no valid sign-in, a VM with edits of a project that is not open, and a cloud host with no project (`CLH-cloud-hosts.md` CLH-FR-QMTU). A notice names the hourly price where it knows it, and ends when its cause ends.
47. **CPV-FR-RMJP** A notice of one provider, such as a missing sign-in, names the provider with its id, so that a surface can offer the act that ends the cause.
48. **CPV-FR-SDMQ** Where the delete of a VM fails with `token_rejected` or `login_required`, the author can remove the ledger record of that VM, after a warning that the VM can still cost money. For any other VM the application refuses this.
49. **CPV-FR-GONE** A ledger record whose VM the vendor no longer holds is removed, with its vault key.

## Contract surface

Commands: `list_compute_providers`, `save_compute_provider`, `quote_compute_provider`, `save_ssh_config_host`, `list_host_sources`, `install_host_tools`, `remove_compute_provider`, `test_compute_provider`, `confirm_compute_host_key`, `confirm_compute_spend`, `list_compute_server_types`, `start_compute_sign_in`, `cancel_compute_sign_in`, `list_compute_roles`, `list_compute_machines`, `check_compute_machines`, `destroy_compute_machine`, `forget_compute_machine`, `list_orphan_machines`, `destroy_orphan_machine`, `list_compute_notices`.

```
start_compute_sign_in(startUrl, region) -> { signInId, accounts: [{ id, name }] }
cancel_compute_sign_in()                -> ()
quote_compute_provider(input)           -> SizeQuote       // of MSZ
save_compute_provider(input, confirmed?: SizeQuote) -> Provider
save_ssh_config_host(alias)             -> Provider        // RNC-FR-ZQTB
list_host_sources()                     -> { config: ConfigHost[], tailscale }
install_host_tools(id, password?)       -> ProviderTest
list_compute_roles(signInId, accountId) -> string[]
```

The result of `test_compute_provider` of an `ssh` provider has `keyHost` with the id and the label of the host that a key question is of, `keyDiffers` where the author knows another key of that host (CPV-FR-DKZE, CPV-FR-MISM), `jumpRefused` with the host, the code, and the sentence of a jump host that refused the sign-in, and `install` with `possible`, `needsPassword`, and `command`.

`list_host_sources` reads the SSH configuration file and the tailnet of the computer that holds the provider.

`save_compute_provider` and `list_compute_server_types` accept a `signInId`. `list_compute_server_types` accepts the location that the form holds.

Events: `compute-changed` and `compute-notices-changed`, each with no payload fields. `compute-approval-changed` has `providerId` and `address`, and an absent address ends the wait of a connection test.

The machine ledger is `compute-machines.json` in the application data directory.

## Non-functional requirements
- SSH is in the application. No system `ssh` binary is necessary on macOS, Linux, or Windows.
- The remote machine runs Linux.
- Each remote script runs with `sh`, whatever the login shell of the SSH user is.
