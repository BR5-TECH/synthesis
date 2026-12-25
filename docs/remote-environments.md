# Remote environments

A remote environment is another computer where Synthesis works for you. Your projects, tools, agents, and runs are on that computer, and the application on your laptop is a window to it. You can start a run, close the laptop, and look at the finished run later, also from another laptop.

A remote environment is not the same as an executor. An executor (Project settings, **Execution**) takes turns of a project that is on your computer. A remote environment holds the project itself. A project in a remote environment can use executors too.

| | Project on this computer | Project in a remote environment |
| --- | --- | --- |
| Files, Git, and settings | On this computer | On the host |
| Laptop closed | The turns on other computers finish, and then the runs wait | All runs continue to their end |

## What the host needs

- Linux with glibc 2.35 or later (for example Ubuntu 22.04 or Debian 12), or macOS on Apple silicon. On a Mac with an Intel processor, semantic search, the automatic voice detection, and Microsandbox are not available. A Windows computer is a host only through WSL 2.
- Git, and Docker or a Dev Container setup for the agents, as on your own computer.
- An SSH server, or a network that your laptop also uses. That network can be Tailscale or another VPN.
- For an agent that signs in with a subscription, the CLI of that agent.

You need no administrator rights for Synthesis. Its service is in the folder `~/.synthesis-host` of your user.

## The service package

Synthesis sends its service to the host. A release of Synthesis has the package for each kind of host, and Synthesis downloads it. When you build Synthesis from its sources, make the package in the source folder first, and again after each change of the sources:

```bash
task build:host:linux ARCH=x86_64   # for a Linux host, in Docker. Or ARCH=aarch64
task build:host                     # for a host like this computer
```

## Connect

1. In the project picker, or in Settings, **Environments**, select **Connect to a remote environment…**.
2. Select a host. The list has your saved hosts, the hosts of your `~/.ssh/config`, and the computers of your tailnet. For another one, select **Another host…** and enter `user@host:port`.
3. Select **Connect**. Synthesis installs its service, which takes some minutes the first time, and copies your settings and keys. Select **Change…** before that to copy less, or to keep the key of the secrets on the host too.
4. Select a project. A project of your computer is cloned to the host. For a folder, a Git URL, or a new project, select **Another folder…**.

Synthesis signs in as `ssh` does: with the key file of your configuration, your SSH agent, and your usual key files. It asks only what it cannot know:

- The key of a host that is not in your `~/.ssh/known_hosts`. Compare it with the key of the host, and confirm it.
- The passphrase of a key file, where no other key opens the host.
- Another user, where the host refuses the first one. With no user, Synthesis uses the name of your account.

A clone has what is on the Git remote. The list says when your computer has commits that are not pushed, or changes that are not committed. To take these along, move the project.

Where the host has no Docker, select **Install on** the host. This needs Ubuntu or Debian. It adds your user to the `docker` group, whose members have the rights of an administrator. Where `sudo` on the host asks for a password, enter it. Synthesis sends it to `sudo` over the SSH connection, uses it one time, and does not store it. Most hosts count one wrong password as two failed logins, which matters only where the host locks an account after some of them. On another host, Synthesis shows the command, and you run it there.

The status bar shows the name of the environment and the state of the connection. Select it for a menu.

## Move a project to a host and back

A move takes an open project to another computer, with its branches, commits that are not pushed, drafts, discussions, work streams, and finished runs.

1. Select **This computer** in the status bar, and then **Move project…**. It is also in the project switcher and in the File menu.
2. Select a computer, or select **New VM**.
3. Select the button with the name of the destination.

The same window then shows the project on the destination. The copy on the source stays, and it is a usual project with no connection to the other one. To come back, move the project from the host in the same way. The copy on your computer then gets the new work.

- **Git decides what goes along.** Files that Git ignores, stashes, and terminals stay. The dialog names them.
- **Work in progress stops the move.** Commit your files, let the runs end, and pause the Factory first. The dialog shows what is open and goes on when it is done.
- **Nothing goes through your Git remote.** Synthesis sends the commits and the drafts over its own connection. When the connection breaks, the copy continues where it stopped.
- **Both copies changed.** Synthesis does not join them. It offers a new folder on the destination.
- **Do again on the host:** trust the MCP servers of the project, and sign in where an agent needs it. A message lists these.

The two copies are independent, and both can publish drafts to the same Git remote, as two computers can today.

## A new VM

Synthesis can make a virtual machine (VM) for your projects at Hetzner or AWS. Say what you need: the processors, the memory, the disk, and the location. Each provider shows its cheapest machine for that. **All matches** has the others. The button shows the price, and you confirm it with that button.

The first time, a provider needs an API token (Hetzner) or a sign-in (AWS). It stays on your computer, and no key of a provider goes to the VM.

- **Only you delete the VM.** It is not one of the machines that Synthesis makes for runs and removes by itself.
- **When it is idle:** a VM at AWS stops after 30 minutes with no run, no terminal activity, and no connected computer. Then you pay only for its disk. It starts again when you connect. A VM at Hetzner stays on, because Hetzner bills a stopped VM in full.
- **Look after it** in Settings, **Environments**: **Start**, **Stop**, **Change size…**, **Move projects back…**, and **Delete VM…**. Before a delete, Synthesis names the projects with work that is only on the VM. **Move back, then delete** deletes the VM only when nothing is left there.
- Only the computer that made the VM can start it. For another computer, install Tailscale on the VM.
- An AWS role needs more permissions for this than for runs. Synthesis shows the policy when one is missing.

You can also make a VM with no project: in Settings, **Environments**, select **Connect to a remote environment…**, and then **New VM**.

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

An agent CLI in a terminal takes your keyboard as its input, so its token goes to the container as a variable. Docker keeps that variable on its disk until the terminal ends. The turns of a run do not do this.

When you change a key or a token on your computer, the settings of the environment say that the host has the earlier one, and offer to update it. An AWS provider needs its own sign-in on the host.

## Connect with no SSH

On the same network, a laptop can connect directly. A tailnet or another VPN is such a network too. This is off by default. A paired computer has all the rights of your account on the host, terminals included, so use it only on a network that you trust.

- **With an environment that you use through SSH.** Open Global settings, **Environments**, and turn on **Accept connections from the network**. This laptop is then paired. For another one, select **Pair another computer…** and paste the code there.
- **With no SSH at all.** Unpack the service package in a folder on the host, and run `./synthesis-host pair 0.0.0.0:7421` there. It installs and starts the service, and shows the code. The address `0.0.0.0` is each network of the host.

Only SSH can start the service from your laptop. So with direct connections on, a Linux host starts it with the computer. On another host, run `~/.synthesis-host/bin/current/synthesis-host install` after a restart.

A code works one time, for 10 minutes. With the connection **Automatic**, Synthesis tries the direct way first and then SSH, so a laptop can move between the office and home.

## Tailscale and other ways to reach the host

Synthesis uses the network that you have. It changes nothing in it and stores no key of it.

**Tailscale.** Install Tailscale on the laptop and on the host, and sign in on both.

- When you add an environment, the list of SSH hosts has a group **From Tailscale**. Select a computer and enter your user there.
- **Tailscale SSH, with no key** signs you in with your place in the tailnet. Turn it on on the host with `tailscale set --ssh`. Only Linux, and a Mac with the open source `tailscaled`, can be such a host. Another host needs a usual SSH key.
- When the rules of your tailnet have the action `check`, Synthesis shows a button that opens the approval page. A run cannot wait for you. When its executor asks for an approval, test the SSH host in Global settings, **Compute**, and approve it there.
- For direct connections, set **Listen on** to **Only Tailscale**. Then no other network reaches the service. With no SSH, run `./synthesis-host pair tailscale` on the host.
- An environment that listens on each network also gives its laptops its address in the tailnet. Thus one environment works in the office and away, with no change.

**A proxy command.** A program can make the SSH connection, as `ProxyCommand` does for `ssh`. Enter it in the form of the SSH host, or select a host of your `~/.ssh/config` that has one. Some examples:

| Way | Proxy command |
| --- | --- |
| Cloudflare Tunnel | `cloudflared access ssh --hostname %h` |
| AWS Session Manager | `aws ssm start-session --target %h --document-name AWS-StartSSHSession --parameters portNumber=%p` |
| A SOCKS proxy | `nc -X 5 -x 127.0.0.1:1080 %h %p` |

The command runs on the computer that connects, with your rights. Do not put a password in it, because the settings of Synthesis are not encrypted. Where the program needs a sign-in, do that in a terminal first, for example with `cloudflared access login`. A connection waits only 20 seconds for it.

**Another VPN or a forwarded port.** The host does not know each address that leads to it. Turn on direct connections for this laptop first (see above). Then open Global settings, **Environments**, and enter it in **Your addresses for the direct connection**, for example `box.example.com:17421`. For a new pairing, enter it below the code.

## On a slow or unstable network

An environment works on a cellular network or a weak Wi-Fi too. The badge in the status bar says **Slow connection** while the delay is long. A terminal and the editor stay usable while a large file or image goes through, and a transfer that breaks continues where it stopped.

After a break of up to 2 minutes, the window goes on as it was and gets what it missed. After a longer one, it reads its state again. Runs on the host do not notice either.

When a command was on its way and the connection does not come back in 30 seconds, Synthesis says that the command possibly ran. Look at the state before you do it again.

Hands-free voice needs approximately 100 KB/s to the host, so it does not work well on such a network.

## Look after the service

Run these on the host. The program is `~/.synthesis-host/bin/current/synthesis-host`.

| Command | Purpose |
| --- | --- |
| `synthesis-host status` | Show the open projects and the work in progress |
| `synthesis-host check` | Show if the libraries of the package work on this host |
| `synthesis-host install` | Install the service of an unpacked package, or start the one that is there |
| `synthesis-host stop` | End the work of each project and the service. A connected laptop starts it again |

The log is `~/.synthesis-host/service.log`. The application and the service must be the same build. When you update the application, it updates the service at the next connection. While a run or a terminal works there, it waits for the end, or you update at once. An update ends such a terminal, and the run continues by itself. With no SSH connection, unpack the new package on the host and run `./synthesis-host install`.

To remove an environment, first remove it in the settings of each laptop, because a connected laptop starts the service again. Then stop the service and delete the folder `~/.synthesis-host`. Your repositories and their branches stay. The working copies of the work streams are in that folder, so commit what you need first.
