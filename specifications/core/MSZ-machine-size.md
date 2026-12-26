# Machine size

**Spec code:** `MSZ`
**HLD:** GR-3

## Intent
The size of a virtual machine (VM) is its server type and its disk. An author chooses a size that fits the work, from what the vendor offers. The model of a size names no vendor, so a new vendor gives only its facts and its adapter. A provider holds the usual size, and a project can use another size of the same provider with no second token or sign-in. `CPV-compute-providers.md` owns the providers and the machines. Out of scope: a size for one run, a GPU in the container of a turn, and an extra volume.

## Functional requirements

### Model
1. **MSZ-FR-XJMK** A size holds the name of a server type and an optional disk. A disk holds its size in GB, an optional number of IOPS, and an optional throughput in MiB/s. An absent IOPS or throughput means the base speed of the vendor. A size with no disk means that the server type fixes the disk.
2. **MSZ-FR-PPCK** Each provider kind that provisions machines gives its facts: the default server type, location, image, and disk, the disk rules, and the permissions that its login needs, where the vendor has them by name. A kind whose server types fix the disk has no disk rules. `list_compute_kinds` returns the facts, and no other code holds them.
2. **MSZ-FR-ZDER** The facts of a kind also hold its locations for each area of the world, in the order of use, and how the author signs in: with a token or in the browser. A surface reads these facts and names no vendor.
3. **MSZ-FR-NRJR** The disk rules hold the limits of the disk size, of the IOPS, and of the throughput. They also hold the most IOPS for each GB, and the most throughput for each IOPS. A limit of IOPS or throughput is absent where the vendor has no such setting.
4. **MSZ-FR-EWCB** One check applies the disk rules to a size of each kind. It fails with `provider_invalid`, and its sentence names the limit. An absent IOPS or throughput counts as the lowest value of its limit in the check of the ratios. A disk on a kind with no disk rules is not valid.
5. **MSZ-FR-YDYV** An entry of the type list gives the disk that the type includes, where the vendor states it. It says if the processors are `shared`, `dedicated`, or `burstable`, only where the vendor states it.
6. **MSZ-FR-LQPV** Where the kind has disk rules, a price in the type list is without the disk. The connection test and `quote_machine_size` give the full price.
6. **MSZ-FR-GRME** An entry of the type list, and each price, says if the vendor can bill more than the hourly price for the same machine.

### Size of a project
7. **MSZ-FR-UGBM** A project can hold one size for each provider that provisions machines. It is in the project-local store (per `PSS-project-settings-storage.md` PSS-FR-HGLC). A new VM of the project has that size. With no such size, it has the size of the provider.
8. **MSZ-FR-JMUR** `quote_machine_size` gives the hourly price and the architecture of a size of a stored provider, after the checks of the connection test. It creates and stores nothing.
9. **MSZ-FR-HGMG** `save_machine_size` stores a size together with the price that the author confirmed. This is the spend confirmation of CPV-FR-SPND for that project. A quote that is not for this size, or not for the provider as it is now, is refused with `spend_not_confirmed`. A save with no size removes the size of the project.
10. **MSZ-FR-ELES** The confirmation of a project size is for the location, the vendor account and role, the idle timeout, the maximum lifetime, and the maximum number of machines that the provider then had. After a change of one of them, the price is not confirmed.
11. **MSZ-FR-EMUD** A VM of a project size with no confirmed price is not created. The failure is `spend_not_confirmed`, and its sentence names the `Execution` section of Project settings.
12. **MSZ-FR-DVFO** A damaged size of a project counts as a size with no confirmed price, and not as the size of the provider.
    - *Why:* A VM of another size than the author chose can cost more, or be too small for the work.
13. **MSZ-FR-TUEF** A change of a size changes no VM that exists. A stream that holds a VM keeps it, and the next new VM has the new size.
14. **MSZ-FR-SKSL** The maximum number of machines of a provider counts its VMs of each size and each project.

## Contract surface

Commands: `list_compute_kinds`, `load_machine_size`, `quote_machine_size`, `save_machine_size`.

```
MachineSize { serverType, disk?: { gb, iops?, throughputMib? } }

KindFacts {
  kind, serverType, location, image,
  disk?,                                  // the default disk
  permissions,                            // names; empty where the vendor has none
  login,                                  // "token" | "browser"
  areas: [{ area, locations: [name] }],
  diskRules?: {
    gb: { min, max }, iops?: { min, max }, throughputMib?: { min, max },
    iopsPerGb?, throughputPerIops?
  }
}

list_compute_kinds()                        -> KindFacts[]
load_machine_size(providerId)               -> ProjectSize | null
quote_machine_size(providerId, size)        -> SizeQuote
save_machine_size(providerId, size, quote)  -> ProjectSize | null

SizeQuote   { price, architecture?, extraCost, terms }   // terms: a digest of what the price is for
ProjectSize { size | null, price | null, architecture, extraCost, confirmed }
```

`size` is null in a `ProjectSize` where the stored size is damaged.

## Non-functional requirements
- A new vendor changes no command, no check, and no surface of this specification.
