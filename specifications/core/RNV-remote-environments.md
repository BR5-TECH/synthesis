# Remote environments

**Spec code:** `RNV`
**HLD:** RE-1, RE-2, RE-3, RE-5

## Intent
A remote environment is one Synthesis service on one computer, the host. It holds projects with their code, drafts, runs, terminals, settings, and secrets. The author opens such a project in the IDE of a laptop, and the window is only a view of it. So a run continues in full while the laptop is closed. `RNC-remote-connection.md` connects a laptop to the service, and `../ui/RNU-remote-environments-ui.md` shows it. Out of scope: a host with Windows, which runs the service in WSL2 as a Linux host, more than one user in one environment, and turns on other machines, which are the executors of `EXP-executor-pool.md`.

## Functional requirements

### Service
1. **RNV-FR-SVCE** The service is the backend of the application with no window system. It runs on Linux and macOS, on x86_64 and arm64. On Linux it needs no graphics library.
2. **RNV-FR-HOME** The service keeps all its data below `~/.synthesis-host`, which only its user can read. It shares no store with a desktop application on the same computer.
3. **RNV-FR-ONLY** One service runs for one home folder. A second start finds the first one and ends.
4. **RNV-FR-IDEN** At its first start the service makes an identity key. The fingerprint of its public part is the **environment id**. The id stays the same when the address or the way to connect changes.
5. **RNV-FR-LOCK** The service and a desktop application never open one repository at the same time. The second one is refused with `project_in_use`, which names the computer and the program that holds it. The end of a program frees its lock.
6. **RNV-FR-OPNS** The service keeps a durable list of its open projects. A project is open from the first time a laptop opens it until the author stops its work (RNV-FR-STOP) or RNV-FR-REST closes it.
7. **RNV-FR-REST** The service closes a project that has no connected laptop and no run, agent turn, or terminal in progress for 12 hours. It ends where it has no open project and no connected laptop. A service with direct connections on does not end.

### Work with no laptop
8. **RNV-FR-DTCH** A laptop that closes a window, quits, sleeps, or loses its link stops no run, turn, or terminal of the environment. The attached channel of a terminal ends with the link, so its program does not wait for the laptop (`TRS-terminal-sessions.md` TRS-FR-KENG).
9. **RNV-FR-STRT** At a start, the service opens each project of its list, continues each run that the end of the service stopped, and starts queued runs. Before that, it removes each agent container that an earlier service left, so two agents never work in one working copy. It keeps the names of its containers in a file for this purpose. Where Docker is set up and a project is open, the service waits for Docker for at most 2 minutes before it continues a run, because Docker can start later. A run that is blocked only because such a container could not be removed (`GRD-graduation.md` GRD-FR-PDNY) then continues too, and the block is no failed attempt. Where Docker does not remove a container, no stopped run continues by itself, and the author decides. It continues each run one time, also where a laptop opens the project at the same moment. It needs no act of a laptop. Where the secrets are locked (RNV-FR-LCKD), it waits for the unlock first. Until then no run starts, also where a laptop with no key opens the project.
10. **RNV-FR-STOP** `stop_environment_project` stops the runs, turns, and terminals of one project and closes it, with the same steps as the close of a local project. It also ends the persistent terminals, which a local close keeps. `stop_environment` does this for each project and ends the service. With `keepProjects`, it ends the service alone and the projects stay in the list of RNV-FR-OPNS, which is what an update needs.
11. **RNV-FR-AWAY** The service keeps a durable list of the runs that completed, stopped, failed, or asked a question. For each laptop it knows which of them that laptop saw. An open of a project gives the laptop the ones that it did not see, and marks them as seen.
12. **RNV-FR-NTFY** While a laptop is connected, each notification of the service shows on the laptop. With no laptop it goes to RNV-FR-AWAY only.

### Settings and secrets
13. **RNV-FR-OWNS** The environment owns its settings: integrations, token records, profiles, limits, compute providers, and the settings, the layout, and the open tabs of its projects. Each laptop sees the same ones. The preferences of the application, the recent projects, and the notification settings belong to the laptop.
14. **RNV-FR-COPY** `copy_settings_to_environment` copies the chosen groups of settings of the laptop, with their secrets, to an environment. It copies no fact of the laptop as a machine: no Docker backend, CLI path, isolation, or verification result. The service detects its own. On a cloud host, `CLH-cloud-hosts.md` CLH-FR-ZFCF applies. It leaves out a provider whose address is the laptop itself, and an SSH host whose key is in a file or in the agent of the laptop, that uses Tailscale SSH, or that has a proxy command, because these belong to the laptop. The answer names each thing that was left out, and each agent that does not work on the host. The service finds and verifies Docker by itself, at its start and after a copy, and the answer says so where Docker does not work. An AWS sign-in does not go along, because it renews itself and two computers cannot share it.
14. **RNV-FR-CHNG** The laptop keeps a digest of the secrets of each group that it copied to an environment. `list_changed_settings` names the groups whose secrets changed on the laptop after that. A copy with `secretsOnly` brings the new secrets, and a record that the host has keeps its settings.
15. **RNV-FR-VLTF** The secrets of an environment are in one file, encrypted with a random key. No command, event, or log returns a secret to a laptop. A masked hint is the only text that comes from one.
16. **RNV-FR-LCKD** In the mode `locked`, the default, the key is in the memory of the service and in the keychain of each laptop that connected while the service was unlocked. It is in no file of the host. After a restart of the service, the first laptop that has the key unlocks it.
17. **RNV-FR-KEPT** In the mode `kept`, the key is also in a file that only the user of the service can read. The service unlocks itself at each start.
18. **RNV-FR-MODE** The author changes the mode at any time. A change to `locked` deletes the key file, makes a new key, and encrypts the secrets again.
19. **RNV-FR-LOST** A laptop with no key for a locked environment can reset its secrets. The reset deletes them after a confirmation, and keeps each settings record.
20. **RNV-FR-NODK** The service gives no agent credential to Docker as a container variable, because Docker writes it to its disk. The credential of a turn reaches the container through the standard input of its start. A terminal of an agent takes the keyboard on that input, so its container has the variable until the terminal ends.
21. **RNV-FR-HLOG** In the mode `kept`, and with direct connections on, on Linux with systemd, the service starts with the computer where the user can have services with no login session. On other hosts it starts at the next connection of a laptop through SSH. `environment_status` says which one applies, and says if the computer ends the programs of the user at a logout. Where the service does not start with the computer, it leaves no unit.

### Projects of an environment
22. **RNV-FR-FLDR** `list_environment_folder` lists the folders and the Git repositories in one folder of the host, for the choice of a project. It starts in the home folder of the user.
23. **RNV-FR-CLON** `clone_environment_repository` clones a Git URL into a folder of the host and gives its path. It uses the GitHub token of the environment where one fits the URL, else the Git and SSH setup of the user of the host.
23. **RNV-FR-XGPE** With no folder, the clone goes into the home folder of the user. Where a folder there already is a clone of the same repository, the answer is that folder and nothing is cloned. An SSH and an HTTPS URL can name the same one. A name that is in use for another thing gets a number.
23. **RNV-FR-CIUW** `list_projects_to_clone` gives the recent projects of the laptop that have an `origin` remote. Each one has its name, path, and URL with no credential, the number of commits that are on no remote, and if it has changes that are not committed. A project that cannot be read is not in the list.
23. **RNV-FR-ZDHX** A project with its work and records comes to a host with a move (per `PMV-project-move.md`). A clone brings only what is on the Git remote.
23. **RNV-FR-KTYA** `install_environment_tools` installs Docker on the host, or lets the services of the user run with no login, through the SSH host of the environment and only on an act of the author. REX-FR-QMXA applies. `environment_status` says if Docker works. After an installation of Docker the service starts again and its projects stay open.
23. **RNV-FR-SLJD** Where an agent or a terminal works on the host, the installation does not end it: the service starts again after the work, as RNC-FR-UPDT says for an update. With no SSH host, the answer is the command that the author can run on the host.
23. **RNV-FR-JTQK** Where `sudo` asks for a password, `install_environment_tools` with no password changes nothing and answers `needs_password`. A call with the password then follows `REX-remote-execution.md` REX-FR-HWBP and REX-FR-YCNV, for Docker and for the services of the user.
23. **RNV-FR-NFLD** `create_environment_folder` makes one folder with a plain name in a folder of the host, for a new project, with a Git repository and its first commit (per `PST-project-storage.md` PST-FR-02). It refuses a name that is there already, and a place in a Git repository.
23. **RNV-FR-INST** `synthesis-host install` puts the files of its package where a laptop puts them, and starts the service of its build. An older service ends first, and its projects stay open. Where a run or a terminal that is not persistent works, it refuses, and `install now` does not wait. `pair` with an address installs too.
23. **RNV-FR-UNST** `synthesis-host uninstall` stops the projects, ends the service, and removes the programs of each build and the systemd unit of RNV-FR-HLOG. Where a run works or waits for its start, or a terminal is open, a persistent one included, it refuses, and `uninstall now` does not wait. The settings, the run history, and the working copies stay, and the answer names their folder.
24. **RNV-FR-SAME** Agents in an environment have the same choices as in a local project: Docker images, Microsandbox, and the dev container. A login folder of Codex is the one of the user of the host, and no laptop copies one there.
25. **RNV-FR-POOL** The pool of executors of a project in an environment works as in a local project. `this_machine` is the host. The environment holds each VM that it makes.

## Contract surface

Commands of the service: `environment_status`, `list_environment_folder`, `clone_environment_repository`, `create_environment_folder`, `stop_environment_project`, `stop_environment`, `set_environment_secret_mode`, `reset_environment_secrets`, `list_ended_while_away`, `import_environment_settings`, and `check_environment`, which looks for Docker and the agents of the host again. The commands of a move are in `PMV-project-move.md`.

Commands of the laptop: `copy_settings_to_environment`, `list_projects_to_clone`, `install_environment_tools`.

```
list_projects_to_clone() -> [{ name, path, url, unpushed, uncommitted }]
install_environment_tools(environment, what: "docker" | "linger", password?)
  -> { state: "installed" | "waits" | "needs_password" | "by_hand", command?, left }
clone_environment_repository(url, folder?) -> { path }
```

Program: `synthesis-host`, with the commands `install`, `serve`, `connect`, `pair`, `status`, `stop`, `version`, and `check`.

## Non-functional requirements
- The service writes its log records to the session log of the application, and to a file of at most 10 MiB below `~/.synthesis-host`.
- A turn, a run, and a terminal have the same limits as in a local project.
