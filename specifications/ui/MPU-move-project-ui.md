# Move project UI

**Spec code:** `MPU`
**HLD:** RE-6, RE-7

## Intent
The surfaces with which the author moves a project to another computer and back, and says which new machine it needs. The goal is one act for a destination that the application knows. The author sees what goes along, what stays, and what a machine costs, before the act. The backend rules are in `../core/PMV-project-move.md` and `../core/CLH-cloud-hosts.md`. Out of scope: the environment after the move, which `RNU-remote-environments-ui.md` shows.

## Functional requirements

### Start
1. **MPU-FR-SJSH** **Move project…** is in the menu of the place control of the status bar (`STB-status-bar.md` STB-FR-NBXO), in the menu of the environment badge, in the project switcher, and in the File menu. Each one opens the move dialog for the project of the window.
2. **MPU-FR-GMOC** The move dialog has the title `Move <project>` and two parts: **Your computers** and **New VM**. It opens on the part of the last destination. With no saved environment and no host in the list, it opens on **New VM**.
3. **MPU-FR-CQCS** **Your computers** lists the saved environments and then the hosts of `RNU-remote-environments-ui.md` RNU-FR-PUXI, with **Another host…** and **Pairing code…**. The last destination is selected, else the first connected environment. In a window of an environment, the first row is this computer, with the folder of its copy and the number of commits that it is behind.
4. **MPU-FR-HLRZ** The dialog says in two lines what goes along and what stays, with counts, and names the ignored files of the top folder. It also says that the copy on the source stays, and that nothing is pushed to the Git remote.
5. **MPU-FR-HKZR** The button names the destination, for example `Move to Build box`. For a new VM it is `Create VM and move, <price>/h`, and the act confirms the price.
6. **MPU-FR-QVKR** For a host with no environment, the dialog shows the text and the choices of RNU-FR-FRST. A host key, a sign-in, an approval, and an update are answered in the dialog, as RNU-FR-TEKF, RNU-FR-OZVA, and RNU-FR-YGYV say. The move then continues by itself.

### New VM
7. **MPU-FR-PPCD** **New VM** starts with `I need at least`: a slider each for the processors, the memory, and the disk, and a choice of the location and of the architecture. A line names where the first values come from (CLH-FR-RACB). **Like this computer** sets the values of the laptop.
8. **MPU-FR-HJOP** Below the need, each provider shows its cheapest match: the processors, the memory, the disk, the location, the price for each hour, and the price for a month. Where the VM stops when idle, the row says so and has the price while it is stopped. No row is called the cheapest of all providers.
9. **MPU-FR-IRNU** The provider of the last cloud host is selected, else the first one with a match. A change of the need keeps the selected provider and shows its new match.
10. **MPU-FR-LMYG** **All matches** lists each match for each provider with the type of its processors, and has filters for the location, the architecture, and the type of the processors. **Use this machine** goes back to the dialog with this one.
11. **MPU-FR-LUIU** A provider with no match says which value it misses, and offers its nearest machine. A provider with a failure shows the sentence and its correction (`RXU-remote-execution-ui.md` RXU-FR-XJOD).
12. **MPU-FR-VIIO** With no provider, the need stays, and each kind of provider has a row with its token field or its sign-in. After that, its match shows in the same place. **Add a provider…** opens these rows for the kinds that are not set up.

### Blockers
13. **MPU-FR-IZDQ** Where the source has blockers, the dialog shows them in place of the destinations, with the chosen destination in one line above. Each blocker says what it is and has its action: **Open run**, **Answer**, **Commit…**, or **Pause**. The move button is off.
14. **MPU-FR-CVUD** The dialog reads the blockers again when a run, the Factory, or the repository changes. A blocker that is done goes away, and the last one brings the destinations back. An action that opens another surface closes the dialog, and the next opening has the same destination.

### Progress and end
15. **MPU-FR-QAXE** The move shows its steps, with a mark for each one that is done, the bytes of the step in progress, and one bar. A new VM adds the steps for its creation and its setup. **Cancel** asks nothing, and for a new VM it is named `Cancel and delete the VM`.
16. **MPU-FR-YLXG** With no connection, the dialog says so, names the bytes at which the transfer continues and the time of the next try, and has **Try now**.
17. **MPU-FR-KVHF** Where both copies changed, the dialog lists what differs and the state on each side. It offers **Move to a new folder**, **Open the copy on** the destination, and **Cancel**.
18. **MPU-FR-LRGE** A failure shows its sentence with **Try again** and **Back**, and says that the project is still here. A new VM of a move that failed stays, and the dialog says so with its price and **Delete the VM**.
19. **MPU-FR-NLYY** At the end, the window shows the project on the destination. A message names the destination, says that the copy of the source is still there and where, and has one row with an action for each thing that the author must do again.
20. **MPU-FR-RTHN** Before the check, the unsaved edits of the window are written. A write that cannot proceed stops the move and shows the reason.

### Accessibility
21. **MPU-FR-NHSG** The keyboard reaches each control in the order of the dialog. A slider says its value with its unit, for example `32 GB`. Each new step, each blocker that goes away, and the end are announced. No state shows by colour alone.

## Wireframes

```
┌ Move acme-api ──────────────────────────── ✕┐
│ [ Your computers ][      New VM           ] │
│ I need at least   From the dev container    │
│ CPUs    ━━━━●──────                       8 │
│ Memory  ━━━━━●─────                   32 GB │
│ Disk    ━━●────────                  100 GB │
│ Location [Europe ▾]  Processor [x86 or Arm ▾]
│ Cheapest match of each provider             │
│ (•) Hetzner  16 CPUs, 32 GB  EUR 0.0360/h   │
│ ( ) AWS       8 CPUs, 32 GB  USD 0.3910/h   │
│ All matches (14)   Add a provider…          │
│ Goes along  4 branches, 12 drafts, …        │
│ Stays here  Files that Git ignores, …       │
│        [Cancel] [Create VM and move, …/h]   │
└─────────────────────────────────────────────┘
```

- The dialog is 560px wide. Its body scrolls where the window is too low, and its buttons stay visible.

## UI contract boundary

**Owned by the UI:** the parts and the texts above, the choice of the destination, the filters, and the steps of the slider.

**Delegated to backend (abstract):** `check_project_move`, `start_project_move`, `get_project_move`, `cancel_project_move`, `suggest_host_need`, `find_host_offers`, `create_cloud_host`, `cancel_cloud_host_creation`, `list_cloud_hosts`, `delete_cloud_host`, `list_environments`, `connect_environment`, `copy_settings_to_environment`, `save_compute_provider`, `start_compute_sign_in`, `list_laptop_ssh_hosts`, `list_ssh_config_hosts`, `list_tailscale_computers`, `pair_environment`.

## Non-functional requirements
- The dialog is usable at a window of 800 × 600.
- A change of a slider shows the new matches in 100 ms, with no request to a provider.
