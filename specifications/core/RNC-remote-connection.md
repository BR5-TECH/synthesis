# Remote connection

**Spec code:** `RNC`
**HLD:** RE-1, RE-4, RE-5

## Intent
This module connects the IDE of a laptop to the service of a remote environment (per `RNV-remote-environments.md`). It gives one protocol over two transports: an SSH tunnel, and a direct connection for computers on one network. A window that shows a project of an environment sends its backend commands there, so each screen of the application works with no change. Out of scope: a connection through the relay of `../server/RSN-remote-session.md`, the discovery of environments on a network, and two laptops that show one project at the same time.

## Functional requirements

### Environments of a laptop
1. **RNC-FR-RECO** The laptop keeps a record of each environment in its user-global store: the environment id, a name, the operating system, the way, and its connections. A connection that finds a known environment adds to its record and keeps the name. A connection is `ssh`, with an SSH host of `CPV-compute-providers.md`, or `direct`, with addresses and a port. A record holds no secret.
2. **RNC-FR-WAYS** The way of an environment is `automatic`, `ssh_only`, or `direct_only`. `automatic` tries the direct connection first, for at most 3 seconds, and then SSH. A connection to a service with direct connections on brings its addresses to the record of a paired laptop.
3. **RNC-FR-SSHX** The SSH transport runs `synthesis-host connect` in one channel of an SSH connection. That program joins the socket of the service, and starts the service where none runs. It needs no port forwarding of the SSH server.
4. **RNC-FR-SSHA** An SSH host authenticates with a stored private key, a key file, or the SSH agent of the laptop. A host of the SSH configuration file of the author gives its name, user, port, key file, and jump host. The rules of CPV-FR-HKEY and CPV-FR-MISM apply to each host, a jump host included.

### Direct connections
5. **RNC-FR-DOFF** A service accepts no network connection until the author turns direct connections on and chooses the address and the port. The author does this on a connected laptop, or on the host with `synthesis-host pair <address>:<port>`, for a host that no laptop reaches with SSH. The off switch ends each direct connection. A laptop that turns them off through a direct connection gets its answer first.
6. **RNC-FR-TLSM** A direct connection uses TLS 1.3. The laptop accepts only the identity key of the environment (per `RNV-remote-environments.md` RNV-FR-IDEN), and the service accepts only the key of a paired laptop. A service key that does not agree ends the attempt with `environment_identity_mismatch`, and no other way is tried.
7. **RNC-FR-PAIR** A **pairing code** pairs a new laptop. The code holds the addresses, the environment id, and a random secret. It is valid for 10 minutes and for one laptop. After 5 wrong secrets, the service cancels the code. The secret goes only to a service with the identity key of the code.
8. **RNC-FR-PSSH** `pair_connected_laptop` pairs a laptop through its SSH connection with no code.
9. **RNC-FR-LAPT** The service lists its paired laptops with name and time of the last connection. A removal of a laptop ends its direct connection at once. A laptop that removes itself gets its answer first.
10. **RNC-FR-LKEY** Each laptop has its own key pair for direct connections. The private part is in its secret vault.

### Service version
11. **RNC-FR-BLDI** The laptop and the service work together only where both have the same **build id**, which is made from the source files of the build.
12. **RNC-FR-INST** The laptop installs the service of its own build where the host has none. It finds the program for the operating system and processor of the host in the application, or downloads it from the release of its version and checks it. It sends the program through the connection, and the host needs no internet for it.
13. **RNC-FR-UPDT** Where the service is older than the laptop, the laptop replaces it. Where a run works there, or a terminal that is not persistent, the author chooses between a wait for its end, which is the default, and a replacement at once. A persistent terminal and a run that waits for its start hold up no update. A run then continues by itself (RNV-FR-STRT).
14. **RNC-FR-OLDL** Where the service is newer than the laptop, the connection is refused with `laptop_too_old`. No laptop replaces a newer service.

### Routing
15. **RNC-FR-ADDR** On the laptop, a project of an environment has the path `remote://<environment id>/<path on the host>`. It is the project id there. The same path on two hosts gives two ids. The service sees only the path on the host.
16. **RNC-FR-CLAS** Each command of the application has one class. `environment` runs where the project of the window is. `laptop` always runs on the laptop. `both` has a rule of its own. A command with no class fails the build checks.
17. **RNC-FR-ROUT** A command of class `environment` from a window of an environment goes to the service, with its arguments. So does a command of the Settings window that such a window opened. A command from any other window runs on the laptop.
18. **RNC-FR-EVTS** An event of the service goes to the windows that show the project of the event, or to each window of the environment where it names no project. The laptop accepts only the event names that it knows. A window of an environment does not get the events of the laptop that its environment also sends, such as a change of the settings.
19. **RNC-FR-STRM** The output of a channel, such as that of a terminal, reaches the window in order. The flow control of a terminal works through the connection. A large answer does not hold up other messages.
20. **RNC-FR-TRST** The laptop gives the service no way to run a command of the laptop. It opens a link of the service only where it is an `http` or `https` address. A service reaches only the windows, the channels, and the forwarded ports of its own environment. The laptop limits the length of each name and address that the service gives and that it stores.
21. **RNC-FR-ONCE** Each request has an id. The service keeps each answer until the laptop confirms it, also through a sleep of days. It drops an answer of more than 64 KiB after 10 minutes and keeps its id. After a lost link, the laptop asks again with the same id, and the service does not run the command again. Where the answer was dropped, the request fails with `environment_answer_dropped`, and its sentence says that the command ran. After a restart of the service, an open request fails with `environment_restarted`.
22. **RNC-FR-FILE** A command that writes a file for the author writes it on the laptop. The service makes the file in a folder of its own and removes it when the laptop took it. A command that reads a file that the author chooses reads it on the host.
23. **RNC-FR-PORT** The laptop can forward one of its loopback ports to the same port of the host, for a sign-in in the browser of the laptop. The laptop opens a port only after the author started a sign-in in a window of that environment, and one start gives one port. The forward ends with the sign-in, or after 10 minutes. A port below 1024 is not forwarded.

### Trust between the two sides
33. **RNC-FR-PROV** On each transport, the service proves that it holds the identity key of the environment id that it names (RNV-FR-IDEN). It signs a random value that the laptop chose for this connection. Without the proof the laptop ends the connection with `environment_identity_mismatch` and sends nothing more. So an SSH host cannot take the place of another environment, and it does not get the key of its secrets.
34. **RNC-FR-HELO** Before a side says who it is, the other one accepts at most 64 KiB from it. The service holds at most 32 connections from the network that did not say it.

### Connection state
24. **RNC-FR-STAT** The state of an environment is `disconnected`, `connecting`, `connected`, `reconnecting`, or `failed`, with the step, the transport, the delay, the last failure, and the time of the next try. Each change emits `environment-changed`.
25. **RNC-FR-RETR** After a lost link the laptop tries again with a delay from 1 to 30 seconds and with no end, while a window shows the environment. A return from sleep, a focus of such a window, a change of the network, and **Try again** start a try at once. They also replace a try that is 5 seconds old or more, because it can hang on a path that is gone. Each replacement doubles this time for the next try, up to 80 seconds, so many signs do not stop a slow connection. The transfer of the service program is not replaced. It ends with its connection. Where no window shows the environment, the first failure ends the tries.
26. **RNC-FR-FAIL** A failure that only the author can correct ends the tries with the state `failed` and its sentence. An SSH agent that does not answer is no such failure, and a connection that ends in the sign-in is none either, because the host refused nothing. Such failures are a rejected key, a changed host key, an identity that does not agree, and a build that does not fit.
27. **RNC-FR-DEAD** Each side sends a sign of life every 10 seconds, and ends a connection that is silent for 30 seconds.
28. **RNC-FR-WAIT** A request with no link waits for at most 10 seconds and then fails with `environment_disconnected`. A request that changes something is never sent two times (RNC-FR-ONCE).
29. **RNC-FR-SYNC** After each reconnection, the window gets `project-resynced`. Each view then reads its state again.
30. **RNC-FR-TAKE** One laptop at a time shows a project of an environment. An open on a second laptop takes the project over, and the first one gets `project-taken` with the name of the second. The work of the project goes on. A laptop that only reconnects does not take a project back.
31. **RNC-FR-REOP** The laptop keeps the list of the project windows of environments that are open at a quit, and opens them again at the next start.
32. **RNC-FR-LOGS** Each connection, failure, installation, and takeover writes a log record with the environment id, the transport, and a code. No record holds a secret, a pairing code, an argument, or an answer.

## Contract surface

Commands of the laptop: `list_environments`, `connect_environment`, `disconnect_environment`, `retry_environment`, `save_environment`, `remove_environment`, `pair_environment`, `list_ssh_config_hosts`, `list_laptop_ssh_hosts`, `update_environment_service`, `list_environment_windows`, `list_changed_settings`.

Commands of the service, which the laptop passes on with the environment id in `environment`: `create_pairing_code`, `pair_connected_laptop`, `list_paired_laptops`, `remove_paired_laptop`, `set_direct_connections`, `resume_environment_project`, `make_environment_export`, `take_environment_export`.

Events: `environment-changed`, `project-resynced`, `project-taken`.

## Non-functional requirements
- The laptop runs on macOS, Linux, and Windows. It needs no installed `ssh` program.
- On a connection with a delay of 50 ms, a command adds one round trip and no more.
