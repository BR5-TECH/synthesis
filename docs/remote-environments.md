# Remote environments

A remote environment is another computer where Synthesis works for you. Your projects, tools, agents, and runs are on that computer, and the application on your laptop is a window to it. You can start a run, close the laptop, and look at the finished run later, also from another laptop.

A remote environment is not the same as an executor. An executor (Project settings, **Execution**) takes turns of a project that is on your computer. A remote environment holds the project itself. A project in a remote environment can use executors too.

| | Project on this computer | Project in a remote environment |
| --- | --- | --- |
| Files, Git, and settings | On this computer | On the host |
| Laptop closed | The turns on other computers finish, and then the runs wait | All runs continue to their end |

## What the host needs

- Linux with glibc 2.35 or later (for example Ubuntu 22.04 or Debian 12), or macOS. A Windows computer is a host only through WSL 2.
- Git, and Docker or a Dev Container setup for the agents, as on your own computer.
- An SSH server, or a network that your laptop also uses.
- For an agent that signs in with a subscription, the CLI of that agent.

You need no administrator rights for Synthesis. Its service is in the folder `~/.synthesis-host` of your user.

## Connect

1. In the project picker, select **Connect to a remote environment…**, and then **Add an environment…**.
2. Select an SSH host: a saved one, one from your `~/.ssh/config`, or a new one. Synthesis signs in with your SSH agent, a key file, or a key that it stores.
3. Compare the key of the host at the first connection, and confirm it.
4. Synthesis installs its service. The first time takes some minutes.
5. Select the settings to copy from your computer, and where the key of the secrets is kept.
6. Open a folder, clone a Git URL, or make a new project.

The status bar shows the name of the environment and the state of the connection. Select it for a menu.

## Close the laptop

Nothing stops when you close a window, quit the application, or lose the network. When you come back, Synthesis connects by itself, opens the windows again, and shows what ended while you were away. To end the work of a project, select the environment in the status bar, and then **Stop work and close on the host…**.

One computer at a time shows a project. When you open it on a second computer, the first one says so and can take it back. The runs do not notice this.

## Secrets

The host needs the tokens of your agents and of GitHub to work without your laptop. They are in one encrypted file on the host. You select where its key is:

| Key | After a restart of the host | Who can read the secrets |
| --- | --- | --- |
| **Only on my computers** (default) | Runs wait until one of your computers connects | Nobody from the disk. An administrator can read the memory of the service |
| **Also on the host** | Runs continue by themselves | Each person who can use your account there or administer the host |

With the key on a Linux host, the service starts with the computer. The settings of the environment show a command when the host does not allow this yet.

## Connect with no SSH

On the same network, a laptop can connect directly. This is off by default. A paired computer has all the rights of your account on the host, terminals included, so use it only on a network that you trust.

- **With an environment that you use through SSH.** Open Global settings, **Environments**, and turn on **Accept connections from the network**. This laptop is then paired. For another one, select **Pair another computer…** and paste the code there.
- **With no SSH at all.** Unpack the package of your release on the host, and run `synthesis-host pair 0.0.0.0:7421`. It shows the code. The address `0.0.0.0` is each network of the host.

A code works one time, for 10 minutes. With the connection **Automatic**, Synthesis tries the direct way first and then SSH, so a laptop can move between the office and home.

## Look after the service

Run these on the host. The program is `~/.synthesis-host/bin/current/synthesis-host`.

| Command | Purpose |
| --- | --- |
| `synthesis-host status` | Show the open projects and the work in progress |
| `synthesis-host check` | Show if the libraries of the package work on this host |
| `synthesis-host stop` | End the work of each project and the service |

The log is `~/.synthesis-host/service.log`. The application and the service must be the same build. When you update the application, it updates the service at the next connection. When a run works there, it waits for the end of the turn, or you update at once and the run continues by itself.

To remove an environment, stop the service and delete the folder `~/.synthesis-host`. Your repositories and their branches stay. The working copies of the work streams are in that folder, so commit what you need first.
