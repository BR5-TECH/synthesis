# Remote execution UI

**Spec code:** `RXU`
**HLD:** GR-3, GR-4, GR-8

## Intent
The surfaces on which the author adds compute providers, builds the pool of executors of a project, and watches where a run executes. Each surface states what leaves this machine, so the author knows the consequences before the first remote run. The backend rules are in `../core/CPV-compute-providers.md`, `../core/MSZ-machine-size.md`, `../core/REX-remote-execution.md`, and `../core/EXP-executor-pool.md`.

## Functional requirements

### Global settings
1. **RXU-FR-SECT** Global settings has a `Compute` section. It lists the providers, and the machines that the application holds. Under **Add a machine** it has one button for each kind, which starts the flow of RXU-FR-ACQN.
1. **RXU-FR-ACQN** **Add a machine** is one flow for each kind: a computer that the author has, Hetzner, or AWS. The `Compute` and the `Execution` section show a button for each kind. The start dialog shows the kinds after **Add a machine…**. A flow that starts for a project also adds the machine to the pool of that project.
1. **RXU-FR-LDWS** For a project that can use no other machine (RXU-FR-DEVC, RXU-FR-REFU), the flow gives the reason before it asks for anything.
1. **RXU-FR-VHTN** For a computer of the author, the flow shows the host list of `RNU-remote-environments-ui.md` RNU-FR-PUXI. A choice saves the host, tests it, and asks only what the test needs: a host key, an approval, a user, a passphrase, or an installation. With a good test the host is ready and the flow ends.
1. **RXU-FR-YEKR** For Hetzner, the flow has the token field, a button that opens the Hetzner console, and one sentence that says how to make a token. For AWS, it has the values of `../core/AWP-aws-provider.md` AWP-FR-MSRG, else those of the last AWS provider, and the sign-in button. An only account and an only role are selected.
1. **RXU-FR-IBMG** As soon as the vendor accepts the login, the flow shows one card: the size, the location, the hourly price, the limits, and when a VM ends. The primary button names the vendor and the price, such as `Use Hetzner at EUR 0.0120/h`. It saves the provider and confirms the spend in one step.
1. **RXU-FR-OJCY** The size, the location, the image, the subnet, the end choice, the limits, and the label stand under **Options**, and each one has a default. A change reads the price again. The button waits for the price of the values on screen.
1. **RXU-FR-SGQE** Where the location does not offer the default type, the flow takes the cheapest offered type of the same architecture with at least its processors and memory, and says so.
1. **RXU-FR-NAPV** Where the role lacks a permission, the flow names it, and shows the full policy of `../core/AWP-aws-provider.md` AWP-FR-TUVC with a copy button and **Check again**. The policy shows at once, because a connection test cannot find each missing permission.
2. **RXU-FR-FORM** The author edits an SSH host (label, address, user, sign-in, an optional jump host or proxy command, an optional number of runs), a Hetzner provider (label, API token, location, image, size, end choice), or an AWS provider (RXU-FR-BNKL). A provider that makes machines also has the idle timeout, the maximum lifetime, and the maximum number of machines.
2. **RXU-FR-CZUL** The location is a list of the locations that the vendor offers, with the name of the place where it is known. The field for the AWS region suggests the known regions and accepts another one.
3. **RXU-FR-BNKL** The form of an AWS provider has a label, the start URL and region of IAM Identity Center, and a sign-in button. After the sign-in it has the account, the role, the AWS region, the image, an optional subnet, the size, and the end choice.
3. **RXU-FR-EWSH** While a sign-in waits, the form says that the author must approve it in the browser, and has a cancel button. The form cannot be saved before a new provider has a sign-in, an account, and a role.
3. **RXU-FR-GEYG** An AWS provider that needs a new sign-in says so on its row, and has a `Sign in again` button. The button keeps the settings of the provider.
3. **RXU-FR-MKQW** The end choice has the texts `When the pull request is merged`, `When the work of the run is done`, and `Only at the time limits`. The form says that the time limits apply with each choice.
4. **RXU-FR-PKDG** The size part of a form lists the server types of the vendor, the cheapest first, with architecture, processors, memory, included disk, and price in the chosen location. A type that is deprecated or not available there cannot be chosen, and names the locations that offer it. The author can always enter the type as text.
4. **RXU-FR-KZOI** The list has filters for the name, the least number of processors, the least memory, the architecture, and the kind of processors. It shows at most 50 types and says how many others match. The chosen type always shows, also where it does not match.
4. **RXU-FR-RSQP** A vendor with disk rules (per `../core/MSZ-machine-size.md` MSZ-FR-NRJR) has fields for the disk size, the IOPS, and the throughput, each with its limits. An empty IOPS or throughput field means the base speed. A vendor with no disk rules has no such field. With disk rules, the list says that its prices are without the disk.
4. **RXU-FR-KOFD** The size part is the same for each vendor. A form that a vendor needs holds only its login, its location, its image, and its network.
5. **RXU-FR-SECR** A stored secret shows its masked hint only. An empty secret field on an edit keeps the stored secret.
6. **RXU-FR-TEST** Each provider has a connection test that shows its result. For an SSH host with an unconfirmed key it shows the fingerprint and a confirm button. While a host waits for an approval in the browser (`../core/CPV-compute-providers.md` CPV-FR-CLDC), it says so and has **Open in browser**.
6. **RXU-FR-XJOD** Each surface that shows a failure of a provider also has the act that ends its cause: a sign-in, a confirmation of the price or of a host key, an approval in the browser, an installation (REX-FR-QMXA), or else **Edit**. This applies to each row of a provider or an executor, to the run region, and to a notice.
6. **RXU-FR-PEMA** An installation shows the text of `../core/REX-remote-execution.md` REX-FR-TWCI and the button **Install on** the host. Where it is not possible, the surface shows the command with a copy button, and **Check again**.
6. **RXU-FR-DGZL** Where `sudo` asks for a password, the installation has a field for the password of the user on the host. The text says that Synthesis uses it one time and does not store it. The field is empty after each try. A refused password shows its sentence and keeps the field. The command to run by hand stands below it.
6. **RXU-FR-FYIR** After a correction, the surface says that the runs that stopped there continue by themselves.
7. **RXU-FR-SPND** A provider that provisions machines and has no spend confirmation shows the hourly price of the current settings, the end choice, the limits, and a confirm button. A change of the settings of a provider removes the shown test result, so the author cannot confirm a price of earlier settings. It says where the vendor can bill more.
8. **RXU-FR-WARN** The row of a provider that provisions machines says what a machine that is powered off costs (per `../core/CPV-compute-providers.md` CPV-FR-BILL), and that only the application or the author ends the billing. The row of an AWS provider also says that port 22 is open only to the address of this computer.
9. **RXU-FR-MACH** Each held machine shows its provider, server type, project, stream, state, and the time of its last check. It shows its hourly price, its cost so far, its end time with the reason, and a destroy button.
10. **RXU-FR-WETN** The cost so far counts each started hour as one hour where the vendor bills so, and the passed time where the vendor bills by the second.
11. **RXU-FR-HSBT** A destroy asks once more before it acts, and that text says what is lost: a turn that runs, edits that are not on this computer, or nothing. While the destroy runs, the button says so and does not act again.
12. **RXU-FR-FDEF** A machine whose delete failed shows the reason. Where the vendor rejected the token or needs a new sign-in, the machine also has a button that removes its record, with a warning that the VM can still cost money.
13. **RXU-FR-VYZV** The machine list has a `Check now` button that starts the check of `../core/CPV-compute-providers.md` CPV-FR-VSVE and shows its new states.
14. **RXU-FR-ORPH** Each orphan machine is listed with a destroy button. An orphan of another installation says so.
15. **RXU-FR-CONS** The section states that Microsandbox and the local isolation settings do not apply to a remote turn.

### Project settings
16. **RXU-FR-TRGT** Project settings has an `Execution` section that shows the pool as an ordered list of executors, and the image way `Automatic`, `Ship`, or `Build`. The author adds a provider, removes an executor, and moves an executor up or down. `This machine` has an optional number of runs. Each change is saved at once.
16. **RXU-FR-BACP** For each executor of the pool that provisions machines, the section has the choice between the size of the provider, which it names, and another size for this project. The second choice shows the size part of RXU-FR-PKDG.
16. **RXU-FR-TXHM** A size of the project is used only after the author reads its price and confirms it, with the limits of the provider. A change of the size removes the shown price. Until then the section says which size the project uses.
16. **RXU-FR-ZLNN** Where the price of a stored size is not confirmed any more, or the stored size is damaged, the section says that no new VM starts and asks for a new confirmation.
17. **RXU-FR-LEAV** Where the pool holds a provider, the section states that the source code goes through the git remote, and that the prompts and the agent credential for the turn go to the machine.
18. **RXU-FR-NOIS** Where the pool holds a provider, the section states that Microsandbox and the local isolation settings do not apply to its turns.
19. **RXU-FR-DEVC** A dev container project with `This machine` alone shows no way to add a provider, and the section says why.
20. **RXU-FR-REFU** A refusal of the save shows its correction, for Codex in `login_folder` mode also.
21. **RXU-FR-RYVS** The `Execution` section always has the kinds of RXU-FR-ACQN under **Add a machine**, also where each provider is in the pool already. The flow starts in the same window. The providers that the pool does not hold stand under **Set up before**, each with a button that adds it, and the kinds stand under **New**.
21. **RXU-FR-PLST** Each executor in the list shows its label, its kind, its use and its capacity, such as `2 of 4 runs`, and its state in words. The states `no_answer`, `refused`, and `not_eligible` show their sentence.
21. **RXU-FR-LAST** The last executor of the pool cannot be removed, and its control says why.
21. **RXU-FR-ORDR** The section says that a run goes to the first executor in the list that has room, and that the runs of one stream stay on one executor.
21. **RXU-FR-SLEP** Where the pool holds a provider, the section says what a closed laptop does: a turn on another machine finishes there, and the next step of the run waits until this application runs again. In a window of an environment it says that the runs continue.

### Run view
22. **RXU-FR-INDI** The run region of a remote run shows an indicator that source code and prompts go to a machine that is not this one, with the target and the provider.
23. **RXU-FR-PHAS** The indicator shows the phase: provisioning, connecting, preparing the machine, working, reviewing, or reconnecting, and its detail sentence. After a turn, it keeps the sentence that says that edits are still on the machine, or that they cannot apply.
24. **RXU-FR-COST** While a VM is up, the indicator shows its state, its hourly price, its cost so far, and the time left before it ends, with the reason of that end.
25. **RXU-FR-WXGU** While a VM is up, the indicator has a destroy button with the rules of RXU-FR-HSBT.
26. **RXU-FR-ORPT** Each notice of `../core/CPV-compute-providers.md` CPV-FR-AGSD shows as a toast with a link. The link of a missing sign-in starts the sign-in, and each other link opens the `Compute` section. A failed delete is also raised as a desktop notification.

## Wireframes

```
Executors                    A run goes to the first executor with room.
 1  This machine             1 of 2 runs   Ready                [up] [down] [Remove]
 2  Build box     SSH host   3 of 4 runs   Ready                [up] [down] [Remove]
 3  Hetzner       VMs        0 of 2 runs   Does not answer      [up] [down] [Remove]
    No SSH connection to build.example.com:22. The application tries again each minute.
Add a machine   [Amazon]   [A computer that you have…] [Hetzner…] [AWS…]
```

```
Add a machine  ·  Hetzner
API token  [••••••••••••••••••••••]   [Open the Hetzner console]
┌──────────────────────────────────────────────────────────┐
│ cx43 · 8 processors · 16 GB · Falkenstein                │
│ EUR 0.0120/h for each VM, at most 2 VMs                  │
│ Ends when the pull request is merged, after 30 min with  │
│ no turn, and after 8 h at most                           │
│ > Options                                                │
└──────────────────────────────────────────────────────────┘
[Cancel]                       [Use Hetzner at EUR 0.0120/h]
```

```
Remote run  ·  Hetzner "Build box"  ·  Preparing the machine
Source code and prompts go to a machine that is not this computer.
Shipping the image: 340 MB sent
VM €0.012/h  ·  €0.02 so far  ·  ends in 7 h 12 min (maximum lifetime)    [Destroy VM]
```

## UI contract boundary

**Owned by the UI:** forms, button states, the sentences above, the cost so far, and the time-left text.

**Delegated to backend (abstract):** `list_compute_providers`, `save_compute_provider`, `quote_compute_provider`, `save_ssh_config_host`, `list_host_sources`, `install_host_tools`, `list_aws_sign_ins`, `remove_compute_provider`, `test_compute_provider`, `confirm_compute_host_key`, `confirm_compute_spend`, `list_compute_server_types`, `start_compute_sign_in`, `cancel_compute_sign_in`, `list_compute_roles`, `list_compute_machines`, `check_compute_machines`, `destroy_compute_machine`, `forget_compute_machine`, `list_orphan_machines`, `destroy_orphan_machine`, `list_compute_notices`, `load_executor_pool`, `save_executor_pool`, `list_compute_kinds`, `load_machine_size`, `quote_machine_size`, `save_machine_size`.
