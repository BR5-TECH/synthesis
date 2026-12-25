# Cloud hosts

**Spec code:** `CLH`
**HLD:** RE-7

## Intent
A cloud host is a virtual machine (VM) that the application makes at a compute provider to hold a remote environment. The author says what the machine must have, and each provider answers with a machine and its price. A cloud host is permanent: only the author ends it. It is not a VM of a run, which `CPV-compute-providers.md` makes and destroys. `RNV-remote-environments.md` owns the environment on it. Out of scope: a cloud host that two laptops can start, a static address, and snapshots.

## Functional requirements

### Need and offers
1. **CLH-FR-CRYV** A need holds the least number of processors, the least memory, and the least disk, an area of the world, and optionally the architecture and the type of processor of MSZ-FR-YDYV.
2. **CLH-FR-FWUP** `find_host_offers` gives, for each stored provider that provisions machines, the machines that meet the need, from the lowest price to the highest. The price includes the disk and the public address. An offer also holds the price for a month, the price while the VM is stopped, and if it stops when idle.
3. **CLH-FR-KLHM** Where the server type fixes the disk, a type with a smaller disk does not meet the need. Where the author sets the disk, the offer has the disk of the need, within the disk rules of MSZ-FR-NRJR.
4. **CLH-FR-UGFN** A provider with no match gives its nearest machine and says which part of the need it misses. A provider whose credential fails gives the failure, and the others still answer.
5. **CLH-FR-BFTK** Each kind gives the area of each of its locations and the order in which it uses them. The offers of a provider come from the location of its record where that one is in the area, else from the first one in the order.
6. **CLH-FR-RACB** `suggest_host_need` gives the first need: the last one of the author for this project, else `hostRequirements` of its dev container, else the processors, the memory, and the used disk space of the laptop. It names the source. The need of a creation becomes the last one of its project.
7. **CLH-FR-YNAF** `create_cloud_host` accepts only the price that the author confirmed for this size and location. Another price fails with `spend_not_confirmed`. The confirmation permits this one VM, and no VM of a run.

### Creation
8. **CLH-FR-ICXF** Cloud hosts are in a store of their own, and never in the machine ledger. The record is written before the vendor create call. Where the store is not durable, the creation fails with `compute_store_failed`.
   - *Why:* Each rule that ends a VM reads the machine ledger, also in an earlier build that uses the same data folder.
9. **CLH-FR-ESOH** The VM has the label `synthesis-host` with the id of the record, and none of the labels of CPV-FR-LABL. So no scan for orphans finds it.
10. **CLH-FR-BLBQ** The client key, the injected host key, and its replacement follow CPV-FR-EKEY, CPV-FR-BOOT, and CPV-FR-ROTA. The VM has no watchdog of CPV-FR-WDOG.
11. **CLH-FR-KUXD** The service of the environment runs as the user `synthesis`, which has Docker, `sudo` with no password, and services with no login. The VM has Git LFS. After the setup, SSH refuses `root`, and the VM installs security updates by itself.
    - *Why:* An agent CLI refuses to work as `root`.
12. **CLH-FR-EHCZ** The VM is an SSH host of the application, with a stored key and a confirmed host key. That SSH host is no executor, is not in the lists of hosts, and cannot be changed or removed alone. The environment of a cloud host is removed only with it.
13. **CLH-FR-BUPP** A creation that fails, or that the author cancels, deletes the VM. After an end of the application during a creation, the record has the state `incomplete`, and the author continues it (`continue_cloud_host_creation`) or deletes it.
14. **CLH-FR-PUTC** Each provider kind that provisions machines can make a cloud host. No code or surface for cloud hosts names a vendor.

### Life
15. **CLH-FR-XNHI** Nothing but the author deletes a cloud host: no idle time, maximum lifetime, quit, end of a stream or run, or scan. It does not count for the maximum number of machines of its provider.
16. **CLH-FR-NVHE** Where a stopped VM costs less (CPV-FR-BILL), the VM stops after 30 minutes with no connected laptop, run, agent turn, active Factory, and input or output of a terminal. A Factory is active here where it is not paused and has an item that starts by itself. It stops itself, with no credential of the vendor. The author can turn this off.
17. **CLH-FR-TWUH** A run that waits for a time or for an answer of a remote counts as work. A run that waits for the author does not.
18. **CLH-FR-RSKV** Before each connection to a cloud host, the laptop reads the state of the VM, starts it where it is stopped, and opens the firewall for its own address. It stores a new address before it connects. The connection shows the step `start_machine` for this time.
19. **CLH-FR-ZPXJ** A failure with `login_required` or `permission_missing` ends the tries of RNC-FR-RETR until the author corrects it. A lack of capacity at the vendor is tried again each minute.
20. **CLH-FR-PFCG** Where the vendor no longer holds the VM, the state is `gone`, and the author removes the record. The application makes no new VM in its place.
21. **CLH-FR-ZLJS** `resize_cloud_host` changes the server type and can make the disk larger. It stops the VM, changes it, and starts it again, and needs the price that the author confirmed. A failure starts the VM with its earlier size. The offers for a change are for the location and the architecture of the VM, with a disk that is not smaller than its disk.
22. **CLH-FR-XIFK** Where a run or a turn works on the host, a stop and a change of the size are refused with `host_busy`, unless the author confirms. The runs continue after the start (RNV-FR-STRT).
23. **CLH-FR-AHML** `delete_cloud_host` deletes the VM, its disk, its keys, its SSH host, and the environment of the laptop. The application tries the delete again each minute until the vendor confirms it, and says so.
24. **CLH-FR-CDLH** `check_cloud_host_work` names each project of the host with work that is only there: commits that are on no remote, uncommitted files, stashes, drafts, discussions, and runs. A commit is not only there where a copy of the project on this laptop has it now. The same is true for a record that such a copy has now, in this version or in a newer one of its own. A copy on another host does not count. It counts the submodules too. In a repository with Git LFS, only a remote makes a commit safe, because a move takes no file of Git LFS along. Where the host does not answer, its VM is stopped, or a project cannot be read, it says that the work is not known. It starts no VM.
24. **CLH-FR-QMTU** The application holds a notice (CPV-FR-AGSD) for a cloud host whose creation broke off, and for one that is on and that had no project of this laptop in the 30 minutes after its creation started. The notice names the VM and its hourly price. It ends when the VM has a project, stops, or is deleted. It also shows in a window of an environment.
25. **CLH-FR-RXVQ** At startup, and for 15 minutes after a create call whose VM the vendor does not list, the application lists the VMs with the label of CLH-FR-ESOH of this installation. One with no record is shown with its price, and the author can delete it.
26. **CLH-FR-MCDX** A provider with a cloud host cannot be removed, and CPV-FR-EDIT applies to its new token.

### Secrets
27. **CLH-FR-ZFCF** No credential of a vendor goes to a cloud host. A copy of the settings (RNV-FR-COPY) leaves out each provider that provisions machines, and the SSH hosts of CLH-FR-EHCZ, and names the providers.
28. **CLH-FR-DKQG** Each operation writes a log record with the kind of the provider, the operation, and a code. No record holds an address, a name, or a key.

## Contract surface

Commands, which always run on the laptop:

```
suggest_host_need(project?)              -> { need: Need, source: "last" | "dev_container" | "laptop" }
find_host_offers(need, host?)            -> [{ providerId, label, offers: Offer[], nearest?: Offer & { misses }, failure? }]
create_cloud_host(providerId, offer, name, need?, project?) -> { host, environment: <environment id> }
continue_cloud_host_creation(host)       -> { host, environment: <environment id> }
cancel_cloud_host_creation(host)         -> ()
list_cloud_hosts()                       -> CloudHost[]
start_cloud_host(host) / stop_cloud_host(host, evenBusy?)
resize_cloud_host(host, offer, evenBusy?)
set_cloud_host_idle_stop(host, on)
check_cloud_host_work(host)              -> { known, projects: [{ name, path, commits, uncommitted, records, stashes }], working: [name] }
delete_cloud_host(host)
forget_cloud_host(host)                  // state gone

Need      { cpus, memoryGb, diskGb, area, architecture?, cpu? }
Offer     { serverType, location, cores, memoryGb, diskGb, architecture, cpu?, hourly, monthly, stoppedMonthly?,
            currency, extraCost, stopsWhenIdle, terms }
CloudHost { id, name, providerId, environment?, state, offer, idleStop, stoppedAt?, phase?, detail?,
            failure?: { code, message }, unrecorded }
```

`state` is `creating`, `incomplete`, `running`, `starting`, `stopping`, `stopped`, `resizing`, `deleting`, `gone`, or `unknown`. `phase` is `create_vm`, `set_up`, or `install_service`, during a creation.

Event: `cloud-hosts-changed`, with no payload fields.

The store is `compute-hosts.json` in the application data directory.

## Non-functional requirements
- Two running applications with one data folder lose no record: each write reads the store again under a lock.
- `find_host_offers` asks the providers at the same time, and uses a list of types that is at most 10 minutes old.
