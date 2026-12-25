# Remote connection

**Spec code:** `RNC`
**HLD:** RE-1, RE-4, RE-5

## Intent
This module connects the IDE of a laptop to the service of a remote environment (per `RNV-remote-environments.md`). It gives one protocol over two transports: an SSH tunnel, and a direct connection for computers on one network. That network can be a local one, a tailnet (per `TSC-tailscale.md`), or another VPN, so an author reaches a host in the way that their network permits. A window that shows a project of an environment sends its backend commands there, so each screen of the application works with no change. The network can be slow, and its speed and delay can change at any time, as on a cellular network. Then the connection stays usable: a key press does not wait for a large transfer, a transfer that moves comes to its end, and a short break costs only what was missed. Out of scope: a connection through the relay of `../server/RSN-remote-session.md`, the discovery of environments on a network, and two laptops that show one project at the same time.

## Functional requirements

### Environments of a laptop
1. **RNC-FR-RECO** The laptop keeps a record of each environment in its user-global store: the environment id, a name, the operating system, the way, and its connections. A connection that finds a known environment adds to its record and keeps the name. A connection is `ssh`, with an SSH host of `CPV-compute-providers.md`, or `direct`, with the addresses and the port of the service. The record also holds the own addresses of the author (RNC-FR-MRVY). A record holds no secret.
2. **RNC-FR-WAYS** The way of an environment is `automatic`, `ssh_only`, or `direct_only`. `automatic` starts the direct connection, and starts SSH when that fails or after 300 ms, or after 3 seconds where the last connection was direct. The way that is ready first is used. A service with direct connections on brings its addresses to the record of a paired laptop.
2. **RNC-FR-MRVY** The author can enter own addresses for the direct connection, for example of a VPN or of a forwarded port. Each one is a name or an IP address, with an optional port in place of the port of the service. There are at most 8. The laptop tries them at the same time as those of the service, and only the author changes them. They are used only where direct connections are on and the laptop is paired.
3. **RNC-FR-SSHX** The SSH transport runs `synthesis-host connect` in one channel of an SSH connection. That program joins the socket of the service, and starts the service where none runs. It needs no port forwarding of the SSH server.
4. **RNC-FR-SSHA** An SSH host authenticates with a sign-in of `CPV-compute-providers.md` CPV-FR-WQZD. A host of the SSH configuration file of the author gives its name, user, port, key file, and its jump host or proxy command (CPV-FR-JXME). Of these two, the first one in the file counts. The application runs nothing of that file before the author connects. CPV-FR-HKEY and CPV-FR-MISM apply to each host.
4. **RNC-FR-ZQTB** A connection to a host of the SSH configuration file saves that host with the sign-in `automatic`, and each jump host of its way. A jump host is another host of that file, or `user@host:port`. A saved host with the same address, port, and user is used and not saved again. A ring of jump hosts is refused.

### Direct connections
5. **RNC-FR-DOFF** A service accepts no network connection until the author turns direct connections on and chooses the port and where to listen: on each network, on the tailnet alone, or on one address. The author does this on a connected laptop, or on the host with `synthesis-host pair <address>:<port>`, for a host that no laptop reaches with SSH. The word `tailscale` stands there for the tailnet alone. The off switch ends each direct connection. A laptop that turns them off through a direct connection gets its answer first.
5. **RNC-FR-HCXM** A service that listens on the tailnet alone uses the address that Tailscale gives to the host at that time. It accepts only a connection whose sender has an address of the tailnet, because a neighbour on another network of the host can also send to that address. So a computer behind a subnet router that keeps the address of the sender is refused. It looks at the address each minute and follows a change. Where Tailscale does not run on the host, the setup is refused with `direct_address_not_usable`, and a stored setup waits for it. A laptop keeps the addresses that it knows in that time.
5. **RNC-FR-YWRJ** A service that listens on each network names to its laptops the address with which it reaches the network, its name, and its address and name in the tailnet. A service that listens on the tailnet alone names only the last two.
6. **RNC-FR-TLSM** A direct connection uses TLS 1.3. The laptop accepts only the identity key of the environment (per `RNV-remote-environments.md` RNV-FR-IDEN), and the service accepts only the key of a paired laptop. A service key that does not agree ends the attempt with `environment_identity_mismatch`, and no other way is tried.
7. **RNC-FR-PAIR** A **pairing code** pairs a new laptop. The code holds the addresses, the environment id, and a random secret. It is valid for 10 minutes and for one laptop. After 5 wrong secrets, the service cancels the code. The secret goes only to a service with the identity key of the code. The author can enter an address with the code, for a host that the addresses of the code do not reach. A pairing keeps it as an own address.
8. **RNC-FR-PSSH** `pair_connected_laptop` pairs a laptop through its SSH connection with no code.
9. **RNC-FR-LAPT** The service lists its paired laptops with name and time of the last connection. A removal of a laptop ends its direct connection at once. A laptop that removes itself gets its answer first.
10. **RNC-FR-LKEY** Each laptop has its own key pair for direct connections. The private part is in its secret vault.

### Service version
11. **RNC-FR-BLDI** The laptop and the service work together only where both have the same **build id**, which is made from the source files of the build.
11. **RNC-FR-JQOW** Each build reads the first messages of each other build, and the request and the answer of `environment_status` and `stop_environment`. The rules of the section *Slow networks* apply only where both sides have the same build.
12. **RNC-FR-INST** The laptop installs the service of its own build where the host has none. It finds the program for the operating system and processor of the host in the application, or downloads it from the release of its version and checks it. It sends the program through the connection, and the host needs no internet for it.
13. **RNC-FR-UPDT** Where the service is older than the laptop, the laptop replaces it. Where a run works there, or a terminal that is not persistent, the author chooses between a wait for its end, which is the default, and a replacement at once. A persistent terminal and a run that waits for its start hold up no update. A run then continues by itself (RNV-FR-STRT).
14. **RNC-FR-OLDL** Where the service is newer than the laptop, the connection is refused with `laptop_too_old`. No laptop replaces a newer service.

### Routing
15. **RNC-FR-ADDR** On the laptop, a project of an environment has the path `remote://<environment id>/<path on the host>`. It is the project id there. The same path on two hosts gives two ids. The service sees only the path on the host.
16. **RNC-FR-CLAS** Each command of the application has one class. `environment` runs where the project of the window is. `laptop` always runs on the laptop. `both` has a rule of its own. A command with no class fails the build checks.
17. **RNC-FR-ROUT** A command of class `environment` from a window of an environment goes to the service, with its arguments. So does a command of the Settings window that such a window opened. A command from any other window runs on the laptop.
18. **RNC-FR-EVTS** An event of the service goes to the windows that show the project of the event, or to each window of the environment where it names no project. The laptop accepts only the event names that it knows. A window of an environment does not get the events of the laptop that its environment also sends, such as a change of the settings.
19. **RNC-FR-STRM** The output of a channel, such as that of a terminal, reaches the window in order. The flow control of a terminal works through the connection. A large answer does not hold up other messages.
19. **RNC-FR-OZKD** The commands of `CEX-command-execution.md` CEX-FR-IXRE from one window run on the host in the order in which the window sent them, also after a lost link. So the keys and the parts of a paste reach a terminal in order.
20. **RNC-FR-TRST** The laptop gives the service no way to run a command of the laptop. It opens a link of the service only where it is an `http` or `https` address. A service reaches only the windows, the channels, and the forwarded ports of its own environment. The laptop limits the length of each name and address that the service gives and that it stores.
21. **RNC-FR-ONCE** Each request has an id. The service keeps each answer until the laptop confirms it, also through a sleep of days. It drops one of more than 64 KiB after 10 minutes with no transfer, and keeps its id. After a lost link, the laptop asks again with the same id, and the service does not run the command again.
21. **RNC-FR-LVHY** Where the answer was dropped, the request fails with `environment_answer_dropped`, and its sentence says that the command ran. After a restart of the service, an open request fails with `environment_restarted`.
22. **RNC-FR-FILE** A command that writes a file for the author writes it on the laptop. The service makes the file in a folder of its own and removes it when the laptop took it. A command that reads a file that the author chooses reads it on the host.
23. **RNC-FR-PORT** The laptop can forward one of its loopback ports to the same port of the host, for a sign-in in the browser of the laptop. The laptop opens a port only after the author started a sign-in in a window of that environment, and one start gives one port. The forward ends with the sign-in, or after 10 minutes. A port below 1024 is not forwarded.

### Slow networks
35. **RNC-FR-YTRN** The receiver acknowledges the bytes that it gets. The sender limits the bytes on their way: the limit grows while the delay stays near its lowest value, and falls when the delay is more than 100 ms above it. So the buffers of the network and of SSH do not fill, on each transport.
36. **RNC-FR-BQLE** Signs of life, acknowledgements, and the commands of RNC-FR-OZKD go out before all other messages and have no limit. A request or an answer of more than 64 KiB goes out in small parts that take turns with the other messages.
37. **RNC-FR-GVSU** An event that says only that something changed is not added where the last waiting event of its name is equal. So the last state always arrives. Where more than 4 MiB of events wait, they are dropped and the windows of the environment get `project-resynced`.
38. **RNC-FR-ZCFM** Each direction of a connection is one compressed stream. A request can hold a secret, so each request, each secret of the service, and content that is compressed already stay out of the stream. A document or an image of a request is compressed by itself. The receiver accepts no part that grows to more than 64 KiB.
39. **RNC-FR-NDIK** Both sides keep the last large answers of a window, at most 32 MiB. Where the laptop asks the same thing again, the answer is only the difference from the kept one. A kept answer that is gone on one side gives a full answer. The command runs each time.
40. **RNC-FR-PSWO** A save of a document sends only the difference from the last save of the same document, where the service has that one. Where it does not, the laptop sends the full content.
41. **RNC-FR-HMQE** The service keeps the session of a laptop for 2 minutes after a lost link: the projects that its windows show, and the events for them, at most 4 MiB. A laptop that comes back in this time gets the events that it missed, one time and in order, and `project-continued` in place of `project-resynced`.
42. **RNC-FR-ERJA** After a lost link, a request or an answer of more than 64 KiB continues at the last byte that arrived. The service keeps a part of a request for 10 minutes, and at most 64 MiB for each laptop.
43. **RNC-FR-UFBV** A connection of a laptop ends the earlier one of the same application, which can hang on a path that is gone.

### Trust between the two sides
33. **RNC-FR-PROV** On each transport, the service proves that it holds the identity key of the environment id that it names (RNV-FR-IDEN). It signs a random value that the laptop chose for this connection. Without the proof the laptop ends the connection with `environment_identity_mismatch` and sends nothing more. So an SSH host cannot take the place of another environment, and it does not get the key of its secrets.
34. **RNC-FR-HELO** Before a side says who it is, the other one accepts at most 64 KiB from it. The service holds at most 32 connections from the network that did not say it.

### Connection state
24. **RNC-FR-STAT** The state of an environment is `disconnected`, `connecting`, `connected`, `reconnecting`, or `failed`, with the step, the transport, the address in use, the address of an approval that waits, the delay, the last failure, and the time of the next try. Each change emits `environment-changed`.
24. **RNC-FR-DWPX** The delay is a smoothed value of the time that signs of life take, there and back. A connection is `slow` where this delay is more than 400 ms, or where a message waits for more than 2 seconds to go out. It is not slow any more after 20 seconds with neither.
25. **RNC-FR-RETR** After a lost link the laptop tries again with a delay from 1 to 30 seconds and with no end, while a window shows the environment. A return from sleep, a focus of such a window, a change of the network, and **Try again** start a try at once. They also replace a try that is 5 seconds old or more, because it can hang on a path that is gone. Each replacement doubles this time for the next try, up to 80 seconds, so many signs do not stop a slow connection. The transfer of the service program and the wait for an approval (CPV-FR-CLDC) are not replaced. The transfer ends with its connection, and a wait for an approval can be replaced after 6 minutes. Where no window shows the environment, the first failure ends the tries.
26. **RNC-FR-FAIL** A failure that only the author can correct ends the tries with the state `failed` and its sentence. An SSH agent that does not answer is no such failure, and a connection that ends in the sign-in is none either, because the host refused nothing. Such failures are a rejected key, an approval that did not come, a changed host key, an identity that does not agree, and a build that does not fit.
26. **RNC-FR-VOKH** A failure with a host key names the SSH host that the key is of (CPV-FR-NYBS), and says if the known hosts file has another key for it. `connect_environment` accepts the confirmed key together with the id of that host.
27. **RNC-FR-DEAD** Each side sends a sign of life every 10 seconds, and ends a connection from which no byte came for 30 seconds. Each byte is a sign of life, also one of a message that is not complete.
27. **RNC-FR-CKTB** After a return from sleep or a change of the network, the laptop looks at the connection that stands. It ends it where no byte comes in 5 seconds plus 4 times the usual delay, at most 15 seconds.
28. **RNC-FR-WAIT** A request with no link waits for at most 30 seconds. Then it fails with `environment_disconnected` where it was never sent, and else with `environment_outcome_unknown`, whose sentence says that the command possibly ran. A request that changes something is never run two times (RNC-FR-ONCE).
29. **RNC-FR-SYNC** After a reconnection that does not continue the session (RNC-FR-HMQE), the window gets `project-resynced`. Each view then reads its state again.
30. **RNC-FR-TAKE** One laptop at a time shows a project of an environment. An open on a second laptop takes the project over, and the first one gets `project-taken` with the name of the second. The work of the project goes on. A laptop that only reconnects does not take a project back.
31. **RNC-FR-REOP** The laptop keeps the list of the project windows of environments that are open at a quit, and opens them again at the next start.
32. **RNC-FR-LOGS** Each connection, failure, installation, and takeover writes a log record with the environment id, the transport, and a code. No record holds a secret, a pairing code, an argument, or an answer.
32. **RNC-FR-XGUA** The record of the end of a connection has the time that it stood and the bytes of each direction, before and after compression. The record of a reconnection says if it continued the session, and how long the link was away.

## Contract surface

Commands of the laptop: `list_environments`, `connect_environment`, `disconnect_environment`, `retry_environment`, `save_environment`, `remove_environment`, `pair_environment`, `list_ssh_config_hosts`, `list_laptop_ssh_hosts`, `update_environment_service`, `install_environment_tools`, `list_projects_to_clone`, `list_environment_windows`, `list_changed_settings`.

Commands of the service, which the laptop passes on with the environment id in `environment`: `create_pairing_code`, `pair_connected_laptop`, `list_paired_laptops`, `remove_paired_laptop`, `set_direct_connections`, `resume_environment_project`, `make_environment_export`, `take_environment_export`.

Events: `environment-changed`, `project-resynced`, `project-continued`, `project-taken`.

## Non-functional requirements
- The laptop runs on macOS, Linux, and Windows. It needs no installed `ssh` program.
- On a connection with a delay of 50 ms, a command adds one round trip and no more.
- A network with 50 KB/s and a delay of 400 ms, and a break every 20 seconds, is usable. A transfer of 10 MB comes to its end there and sends less than 10% of its bytes two times.
- While such a transfer runs with no break, a key press shows its result in at most two round trips plus 300 ms.
- A read of 1 MB of run records where one run changed needs less than 20 KB.
