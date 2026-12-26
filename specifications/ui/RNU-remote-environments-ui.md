# Remote environments UI

**Spec code:** `RNU`
**HLD:** RE-1, RE-2, RE-3, RE-4

## Intent
The surfaces with which the author connects to a remote environment, opens a project in it, and sees where a window works and if it is connected. An author who comes back to a laptop must see at once what ended while they were away. The backend rules are in `../core/RNV-remote-environments.md` and `../core/RNC-remote-connection.md`.

## Functional requirements

### Open a project in an environment
1. **RNU-FR-ENTR** The Project picker has the button **Connect to a remote environment…** in its Open card, in the picker window and in the picker modal. It opens a dialog with the saved environments and the state of each. A connected one has **Open…**, and another one has **Connect**. With no saved environment the dialog starts with the host list of RNU-FR-PUXI.
1. **RNU-FR-QILF** The dialog also has **New VM**, with the need and the offers of `MPU-move-project-ui.md` MPU-FR-PPCD. Its button is `Create VM, <price>/h`, and the project step follows.
1. **RNU-FR-PUXI** The **host list** shows one row for each saved SSH host, each host of the SSH configuration file, and each computer of the tailnet, in groups, with a filter field where there are more than 8 rows. A row shows the name and the address. One computer that is in two groups shows one time, in the first one.
1. **RNU-FR-WBQJ** A row is selected with one click or with the keyboard, and it asks for nothing else. **Another host…** has one field for `user@host:port`, where the user and the port are optional. The sign-in, the jump host, and the proxy command stand under **Options**.
2. **RNU-FR-ADDS** The author adds an environment from the host list, or with **Pairing code…**. The form for the code has an optional address of the host.
2. **RNU-FR-WAPS** The computers of `../core/TSC-tailscale.md` TSC-FR-TJLA are a group of the host list. A choice takes the name and the address, and uses Tailscale SSH where the computer offers it. A computer that is offline says so. Where Tailscale is installed and not connected, one line says so. Where it is not installed, nothing about it shows here.
3. **RNU-FR-STEP** While it connects, the surface shows the current step in words: connect, confirm the host key, install or replace the service, start the service, copy the settings. It has a **Cancel** button. A failure shows its sentence and **Try again**. Where an older service still works, the surface waits and offers **Update now**. A missing package names its task.
3. **RNU-FR-TEKF** A host key that is not known, or that changed, shows its fingerprint and the name of its host, and asks for a confirmation. The confirmation continues the connection. Where the known hosts file has another key, the question is a warning.
3. **RNU-FR-OZVA** Where the host refuses the user or the key, the failure shows the user and the sign-in in fields, and **Try again** uses them. The fields are those of the host that refused, which can be a jump host. Where a key file needs a passphrase, it shows the field for it.
3. **RNU-FR-YGYV** Where the host waits for an approval in the browser (`../core/CPV-compute-providers.md` CPV-FR-CLDC), the surface says so, names the site, and has **Open in browser**. The line of RNU-FR-LOST does the same for a connection that comes back.
4. **RNU-FR-FRST** Beside **Connect** to a host with no saved environment, the surface says that Synthesis installs its service in `~/.synthesis-host`, and copies the settings and the keys of this computer where the host has none. **Change…** opens the groups to copy and the choice of where the key of the secrets is kept. The connection then does both.
4. **RNU-FR-MGNX** An environment that has no settings, and for which the author did not see this text, shows the same choice after the connection, with **Copy and continue** and **Skip**.
4. **RNU-FR-CKAT** After the copy the project step names each entry that did not go along or that does not work on the host yet. Where Docker is missing, it has **Install on** the host, with the rules of `RXU-remote-execution-ui.md` RXU-FR-PEMA. None of this stops the author from the choice of a project.
4. **RNU-FR-MWSE** An installation that needs a password (RNV-FR-JTQK) then shows the field of `RXU-remote-execution-ui.md` RXU-FR-DGZL and puts the focus on it. This applies to the correction of RNU-FR-RHBU too.
5. **RNU-FR-KEEP** The choice of the key says the effect of each value. `Only on my computers`: after a restart of the host, runs wait until one of the computers of the author connects. `Also on the host`: runs continue by themselves, and each person who can use this account or administer the host can read the secrets.
6. **RNU-FR-BRWS** The project step lists the recent projects of the host, and then **Projects on this computer** (`../core/RNV-remote-environments.md` RNV-FR-CIUW), with the project of the window first. A choice of the second kind opens the clone on the host, or makes it (RNV-FR-XGPE).
6. **RNU-FR-DVLH** A project of this computer with commits that are on no remote, or with changes that are not committed, says that these do not go along.
6. **RNU-FR-YSNW** **Another folder…** opens a folder browser of the host, where the author chooses a folder, clones a Git URL, or makes a new project. The browser goes up and down, accepts a typed path, and marks Git repositories. With no project to list, the step starts there.
7. **RNU-FR-RCNT** A recent project of an environment shows the name of the environment. An environment that is not connected does not make it `missing`.

### Window of a remote project
8. **RNU-FR-BADG** The status bar of a window of an environment starts with a badge: the name of the environment, the state in words, and the transport. The tab title and the project switcher show the name of the environment too.
9. **RNU-FR-MENU** The badge opens a menu with the delay, the address in use, the version of the service, **Reconnect**, **Environment settings**, **Disconnect**, and **Stop work and close on the host**. The last one asks first and names the runs that it stops.
9. **RNU-FR-IXJM** The menu has **Move project…** (`MPU-move-project-ui.md` MPU-FR-SJSH). For a cloud host it also shows the machine, its price for each hour, and when it stops.
9. **RNU-FR-SLOW** While the connection is slow (`../core/RNC-remote-connection.md` RNC-FR-DWPX), the badge says `Slow connection` in place of `Connected`. It does not say it with colour alone, and it hides no action.
10. **RNU-FR-LOST** With no link, a line across the top of the window says that the connection is lost, that runs continue on the host, and when the next try is. It has **Try now**. After a disconnection by the author it says so and has **Connect**. After a changed host key it shows the new key and has **Trust the new key**. A window that opens again and does not reach its environment has the same buttons. The window stays readable, and unsaved edits stay.
10. **RNU-FR-RCLK** Where the environment is on a cloud host that starts, the line says so, and the window connects by itself. For a missing sign-in, a lack of capacity, and a machine that is gone, the line names the cause and has its action: **Sign in again**, **Try now**, or **Open the local copy**, where one exists.
11. **RNU-FR-BACK** After a reconnection the line goes away, each view shows the current state, and the open tabs, the scroll position, and the unsaved edits stay. A tab whose file is gone from the host closes only where it has no unsaved edit.
11. **RNU-FR-CNTN** After a reconnection that continues the session (RNC-FR-HMQE), the line goes away and no view loads again. A terminal keeps its content and adds the output of the meantime. The summary of RNU-FR-AWAY shows here too.
11. **RNU-FR-TLST** The first attach of a terminal in a window of an environment asks for the last 512 KiB of its history. After a reconnection, an attach asks for the output after the position that the tab has.
12. **RNU-FR-TAKN** A window whose project another laptop took over says so, with its name, and offers **Take it back** and **Close the project here**.
13. **RNU-FR-AWAY** Where runs completed, stopped, or asked a question while the author was away, an open or a reconnection shows one summary with each run and its outcome. A row opens its run.
14. **RNU-FR-CLOS** The close of a window and the quit of the application do not ask about the runs of an environment, because they continue.

### Laptop and host
15. **RNU-FR-PLAT** Shortcuts, menus, and window controls follow the platform of the laptop. Terminals, paths, and isolation follow the platform of the host. So a laptop with Windows shows the terminals of a Linux host.
16. **RNU-FR-PICK** A choice of a folder or a file of the project uses the folder browser of the host. A save of an export uses the save dialog of the laptop.
17. **RNU-FR-OPNI** In a window of an environment, **Open in** offers a terminal tab. It offers no reveal in the file manager and no system terminal, because the files are on the host.

### Settings
18. **RNU-FR-WHCH** In a window of an environment, a text does not call the host "this computer". It gives the name of the environment where the difference counts: what leaves the computer, where a key is kept, and what a closed laptop does.
18. **RNU-FR-CHNG** Where a key or a token changed on the laptop after its copy (RNV-FR-CHNG), the settings of the environment name the groups and offer **Update on** that environment. The menu of the badge says that there is one.
18. **RNU-FR-SETT** In the Settings window of a remote project, the Global group edits the settings of the environment under its name. The sections that belong to the laptop say so.
19. **RNU-FR-ENVS** Global settings has an `Environments` section. For each environment it shows the connections and their way, the addresses of the service, the own addresses of the author, direct connections with the place to listen, port, and paired laptops, where the key of the secrets is kept, the version of the service, and a remove button.
19. **RNU-FR-JOLB** An environment on a cloud host (`../core/CLH-cloud-hosts.md`) also shows the machine, the provider and location, its state, its price now and while it works, and a switch **Stop when idle** where CLH-FR-NVHE applies. It has **Start** or **Stop**, **Change size…**, **Move projects back…**, and **Delete VM…**.
19. **RNU-FR-HAUO** **Change size…** shows the need and the matches of the same provider and location, with the architecture of the machine. Each match has the new price and the price of today. The dialog says that the VM restarts, that the projects stay, and that a disk cannot shrink.
19. **RNU-FR-EVGR** **Delete VM…** says that the disk is deleted and the cost ends. It lists each project with work that is only there (CLH-FR-CDLH), and then offers **Move back, then delete**, **Delete VM and work**, and **Cancel**. Where the work is not known, it says so. After the moves of **Move back, then delete**, it reads the work again. The VM is deleted only where nothing is left and nothing works there. Else the dialog names what is left and stays.
19. **RNU-FR-OZZP** A cloud host whose creation did not end shows **Continue** and **Delete VM**. A VM with no record (CLH-FR-RXVQ) shows its price and **Delete VM…**.
19. **RNU-FR-JQTP** The `Environments` section has **Connect to a remote environment…**. Where Docker does not work on a connected host, the section has the act of RNU-FR-CKAT. This button, and **Connect** of an environment, open the dialog of RNU-FR-ENTR, so that a host key, an approval, and an update can be answered there.
19. **RNU-FR-RHBU** Where the services of the user on the host end with the login (RNV-FR-HLOG), the section has a button that corrects it, and the command only where the button cannot.
20. **RNU-FR-DIRW** The switch for direct connections says that a paired laptop has all the rights of the user account on the host, terminals included.
20. **RNU-FR-BPVJ** The place to listen is `Each network`, `Only Tailscale`, or `One address`, which has a field. `Only Tailscale` shows where the host has Tailscale or already uses this choice. Where Tailscale does not run on the host, the surface says so.
21. **RNU-FR-CODE** The pairing code shows one time with a copy button and the time that is left.
22. **RNU-FR-LOCK** An environment with locked secrets that this laptop cannot unlock says so, names the ways on, and offers the reset of RNV-FR-LOST with its effect. In a window of the environment this stands where RNU-FR-LOST shows the lost connection.

## Wireframes

```
┌ Open ────────────────────────────────┐
│ [Browse folder…]                     │
│ [Connect to a remote environment…]   │
│ Open from Git URL  [          ][Open]│
└──────────────────────────────────────┘

┌ Remote environments ─────────────── ✕┐
│ Build box                            │
│ Connected over SSH          [Open…]  │
│ Office Mac                           │
│ Not connected               [Connect]│
│                [Add an environment…] │
└──────────────────────────────────────┘

┌ Connect to a host ───────────────── ✕┐
│ From ~/.ssh/config                   │
│ (•) build        build.example.com   │
│ ( ) lab          10.0.0.7            │
│ From Tailscale                       │
│ ( ) office-mac   office-mac  offline │
│ Another host…   Pairing code…        │
├──────────────────────────────────────┤
│ Synthesis installs its service in    │
│ ~/.synthesis-host and copies your    │
│ settings and keys. Change…           │
│                    [Back] [Connect]  │
└──────────────────────────────────────┘

┌ Open a project on build ─────────── ✕┐
│ On build                             │
│ api-server   ~/api-server     [Open] │
│ Projects on this computer            │
│ synthesis    2 commits are not       │
│              pushed           [Open] │
│ Another folder…                      │
└──────────────────────────────────────┘

┌──────────────────────────────────────────────────────────────┐
│ No connection to Build box. Runs continue there. Next try in 8 s. [Try now]
├──────────────────────────────────────────────────────────────┤
│                                                              │
├──────────────────────────────────────────────────────────────┤
│ ● Build box  Reconnecting   ⚙               LF  Spaces: 2    │
└──────────────────────────────────────────────────────────────┘
```

## UI contract boundary

**Owned by the UI:** the steps and sentences above, the folder browser, the badge, the line of a lost connection, and the summary.

**Delegated to backend (abstract):** `list_environments`, `connect_environment`, `disconnect_environment`, `save_environment`, `remove_environment`, `pair_environment`, `list_ssh_config_hosts`, `create_pairing_code`, `list_paired_laptops`, `remove_paired_laptop`, `set_direct_connections`, `update_environment_service`, `environment_status`, `list_environment_folder`, `clone_environment_repository`, `create_environment_folder`, `list_changed_settings`, `stop_environment_project`, `stop_environment`, `set_environment_secret_mode`, `reset_environment_secrets`, `copy_settings_to_environment`, `list_ended_while_away`, `pair_connected_laptop`, `retry_environment`, `list_laptop_ssh_hosts`, `list_environment_windows`, `list_tailscale_computers`, `list_projects_to_clone`, `install_environment_tools`, `suggest_host_need`, `find_host_offers`, `create_cloud_host`, `cancel_cloud_host_creation`, `list_cloud_hosts`, `start_cloud_host`, `stop_cloud_host`, `resize_cloud_host`, `set_cloud_host_idle_stop`, `check_cloud_host_work`, `delete_cloud_host`, `forget_cloud_host`.