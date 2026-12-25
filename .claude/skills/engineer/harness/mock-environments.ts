// RNC-remote-connection.md and RNV-remote-environments.md, in memory.
//
// Flags of the page:
//   ?remote        the recent list starts with a project of "Build box"
//   ?noenvs        no environment is known
//   ?freshhost     the next host has no settings, and its key is not confirmed
//   ?awayruns      two runs ended while the author was away
//   ?lockedhost    the secrets of "Build box" are locked
//   ?approval      a new host asks for an approval in the browser
//   ?tailscale=<state>  the Tailscale of this computer and of the host
//   ?nodocker      a copy of the settings finds no Docker on the host
//   ?byhand        an installation is not possible, and gives a command
//   ?linger        the host ends the programs of the user at a logout
//   ?nothingtoopen there is no project to list, so the folder browser starts
//
// The hosts "vault" and "locked" of ~/.ssh/config refuse the first sign-in, and
// "inner" is behind "edge", which refuses it.
//
// `window.__env.set(id, change)` changes the state and tells the page.
import { CONFIG_HOSTS, isCorrected, TAILNET } from "./mock-compute";

const flag = (name: string) => new URLSearchParams(location.search).has(name);
const tailscale = () => new URLSearchParams(location.search).get("tailscale") ?? "running";
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const fire = (name: string, payload: unknown) =>
  (globalThis as any).__fireBusEvent?.(name, payload);

export const REMOTE_PROJECT = "remote://b01d/home/demo/dev/acme";

const host = (name: string, change = {}) => ({
  environment: "b01d",
  name,
  user: "demo",
  os: "linux",
  arch: "x86_64",
  build: "4f2a9c77be01",
  buildTime: 1,
  locked: flag("lockedhost"),
  hasSettings: true,
  ...change,
});

const base = { step: null, transport: null, address: null, approval: null, ownAddresses: [], failure: null, nextTryMs: null, host: null, delayMs: 0, slow: false, keyNotKept: false };
let environments: any[] = flag("noenvs")
  ? []
  : [
      {
        ...base,
        id: "b01d",
        name: "Build box",
        os: "linux",
        way: "automatic",
        sshHost: "cp-ssh",
        direct: { addresses: ["192.0.2.7", "build-box.local"], port: 7421 },
        state: "connected",
        transport: "ssh",
        address: "build.example.com",
        host: host("build-box"),
        delayMs: flag("slowhost") ? 640 : 24,
        slow: flag("slowhost"),
      },
      { ...base, id: "0ff1", name: "Office Mac", os: "macos", way: "ssh_only", sshHost: "cp-ssh", state: "disconnected" },
    ];

const COMMANDS = {
  docker: "sudo apt-get update && sudo apt-get install -y docker.io && sudo usermod -aG docker demo",
  linger: "sudo loginctl enable-linger demo",
};

export const change = (id: string, next: object) => {
  environments = environments.map((one) => (one.id === id ? { ...one, ...next } : one));
  fire("environment-changed", environments.find((one) => one.id === id));
};
export const environmentOf = (id: string) => environments.find((one) => one.id === id);
/** The environment of a cloud host. */
export function addEnvironment(id: string, name: string, state: string, hasSettings = true) {
  const link = state === "connected" ? { transport: "ssh", delayMs: 38, host: host(name, { environment: id, user: "synthesis", hasSettings }) } : {};
  environments = [...environments.filter((one) => one.id !== id), { ...base, id, name, os: "linux", way: "ssh_only", sshHost: `cp-${id}`, state, ...link }];
  fire("environment-changed", environments.find((one) => one.id === id));
}
(globalThis as any).__env = { set: change, list: () => environments };

let status: any = {
  host: host("build-box"),
  secretMode: "locked",
  locked: flag("lockedhost"),
  direct: { enabled: false, address: "0.0.0.0", port: 7421 },
  paired: false,
  addresses: ["192.0.2.7", "build-box.local"],
  tailscale: tailscale(),
  openProjects: ["/home/demo/dev/acme"],
  work: [],
  turns: [],
  autostart: "off",
  endsWithLogin: flag("linger"),
  dockerWorks: !flag("nodocker"),
};
if (flag("nothingtoopen")) status.openProjects = [];
let laptops = [{ id: "l1", name: "Demo laptop", lastSeenMs: Date.now() - 60_000 }];
let hostKnown = !flag("freshhost");
let away = flag("awayruns");

const FOLDERS: Record<string, { name: string; repository: boolean }[]> = {
  "/home/demo": [
    { name: "dev", repository: false },
    { name: "Documents", repository: false },
  ],
  "/home/demo/dev": [
    { name: "acme", repository: true },
    { name: "widgets", repository: true },
    { name: "a-folder-with-a-name-that-is-long-enough-to-need-an-ellipsis-in-the-list", repository: false },
  ],
};

/** The SSH host of a new environment, which the first try saves. */
let newHost: any = null;
const EDGE = { id: "cp-edge", label: "edge", kind: "ssh", host: "edge.example.com", port: 22, user: "demo", auth: "automatic", provisions: false };
const REFUSED: Record<string, any> = {
  inner: { code: "ssh_auth_failed", message: "edge refuses the user demo and each key. Check the user and the sign-in.", signInHost: { id: EDGE.id, label: EDGE.label } },
  vault: { code: "ssh_auth_failed", message: "vault refuses the user demo and each key. Check the user and the sign-in." },
  locked: { code: "ssh_key_locked", message: "The key ~/.ssh/id_ed25519 needs its passphrase." },
};

async function connect(input: any) {
  if (input.configHost) {
    const entry = CONFIG_HOSTS.find((one) => one.alias === input.configHost)!;
    newHost = { ...entry, id: "cp-new", label: entry.alias, user: entry.user || "demo", kind: "ssh", auth: "automatic", provisions: false };
  } else if (input.newHost) {
    // A second sign-in of the same host is accepted.
    newHost = { ...input.newHost, id: "cp-new", kind: "ssh", provisions: false, accepted: input.newHost.id === "cp-new" };
  }
  const refused = !input.environment && newHost && !newHost.accepted && !(newHost.label === "inner" && isCorrected(EDGE.id)) && REFUSED[newHost.label];
  if (refused) {
    await wait(500);
    return { environment: null, sshHost: "cp-new", failure: { ...refused, fatal: true } };
  }
  const id = input.environment ?? "c4fe";
  const known = environments.some((one) => one.id === id);
  if (known) change(id, { state: "connecting", step: "connect", failure: null });
  if (!hostKnown && !input.confirmedKey) {
    await wait(300);
    return {
      environment: null,
      sshHost: "cp-new",
      failure: {
        code: "host_key_unconfirmed",
        message: "Confirm the host key.",
        fatal: true,
        fingerprint: "SHA256:7sV0q9yQm1m0t3c2l5b8Yx6Zk4Wn2Jr9Ue1Ha5Pd0Gs",
        keyHost: { id: "cp-new", label: newHost?.label ?? "Build server" },
        keyDiffers: newHost?.label === "ssm",
      },
    };
  }
  hostKnown = true;
  if (flag("approval")) {
    const approval = "https://login.tailscale.com/a/1f2e3d4c";
    if (known) change(id, { state: "connecting", step: "approve", approval });
    else fire("environment-changed", { id: null, sshHost: "cp-new", step: "approve", approval });
    await wait(6000);
    if (known) change(id, { approval: null });
  }
  for (const step of ["connect", "install", "start"]) {
    if (known) change(id, { state: "connecting", step });
    else fire("environment-changed", { id: null, sshHost: "cp-new", step, approval: null });
    await wait(400);
  }
  if (!known) {
    environments = [
      ...environments,
      { ...base, id, name: newHost?.label ?? "Build server", os: "linux", way: "automatic", sshHost: "cp-new", state: "connecting" },
    ];
  }
  change(id, { state: "connected", step: null, transport: "ssh", delayMs: 31, host: host("new-host", { hasSettings: !flag("freshhost") }) });
  return { environment: environments.find((one) => one.id === id), sshHost: null, failure: null };
}

/** `{ value }` for a command of environments, else `null`. */
export function environmentsCommand(cmd: string, a: any): { value: unknown } | null {
  const answer = (value: unknown) => ({ value });
  switch (cmd) {
    case "list_environments":
      return answer(environments);
    case "connect_environment":
      return answer(connect(a.input));
    case "update_environment_service":
      return answer(connect({ environment: a.environment }));
    case "disconnect_environment":
      if (a.environment) change(a.environment, { ...base, state: "disconnected" });
      return answer(undefined);
    case "retry_environment":
      if (a.environment) void wait(500).then(() => change(a.environment, { ...base, state: "connected", transport: "ssh", host: host("build-box") })).then(() => fire(flag("longbreak") ? "project-resynced" : "project-continued", { projectId: REMOTE_PROJECT }));
      return answer(undefined);
    case "save_environment":
      change(a.environment.id, a.environment);
      return answer(environments.find((one) => one.id === a.environment.id));
    case "remove_environment":
      environments = environments.filter((one) => one.id !== a.environment);
      fire("environment-changed", { id: a.environment, removed: true });
      return answer(undefined);
    case "pair_environment":
      return answer({ environment: null, sshHost: null, failure: { code: "pairing_code_invalid", message: "This is no pairing code. Copy the whole text that the host shows.", fatal: true } });
    case "list_ssh_config_hosts":
      return answer(CONFIG_HOSTS);
    case "list_tailscale_computers":
      return answer(TAILNET());
    case "list_laptop_ssh_hosts":
      return answer([{ id: "cp-ssh", label: "Build server", kind: "ssh", host: "build.example.com", port: 22, user: "agent", auth: "agent", provisions: false }, ...(newHost ? [newHost, EDGE] : [])]);
    case "list_projects_to_clone":
      return answer(
        flag("nothingtoopen")
          ? []
          : [
              { name: "synthesis", path: "/Users/demo/develop/synthesis-june", url: "git@github.com:br5-tech/synthesis.git", unpushed: 2, uncommitted: true },
              { name: "acme", path: "/Users/demo/dev/acme", url: "https://github.com/acme/acme.git", unpushed: 0, uncommitted: false },
              { name: "design-skills", path: "/Users/demo/dev/design-skills", url: "https://github.com/acme/design-skills.git", unpushed: 1, uncommitted: false },
            ],
      );
    case "install_environment_tools": {
      const byHand = a.what === "docker" ? COMMANDS.docker : COMMANDS.linger;
      if (flag("byhand")) return answer(wait(600).then(() => ({ state: "by_hand", command: byHand, left: [] })));
      // `?sudo`: the host asks for a password, and `sesame` is the right one.
      if (flag("sudo") && !a.password) return answer(wait(600).then(() => ({ state: "needs_password", command: byHand, left: [] })));
      if (flag("sudo") && a.password !== "sesame") return answer(wait(600).then(() => Promise.reject("The host did not accept the password. Nothing was changed. Enter it again.")));
      if (a.what === "docker") status = { ...status, dockerWorks: true };
      if (a.what === "linger") status = { ...status, endsWithLogin: false, autostart: "on" };
      return answer(wait(1500).then(() => ({ state: "installed", left: [] })));
    }
    case "copy_settings_to_environment":
      return answer(wait(500).then(() => [{ name: "local", reason: "this_computer" }, ...(flag("nodocker") ? [{ name: "docker", reason: "docker_not_found" }] : [])]));
    case "list_environment_windows":
      return answer([]);
    case "environment_status":
    case "reset_environment_secrets":
      return answer(status);
    case "set_environment_secret_mode":
      status = { ...status, secretMode: a.mode, autostart: a.mode === "kept" ? "needs_linger" : "off" };
      return answer(status);
    case "set_direct_connections":
      status = { ...status, direct: a.direct };
      return answer(status);
    case "pair_connected_laptop":
      status = { ...status, paired: true };
      return answer(status);
    case "list_paired_laptops":
      return answer(laptops);
    case "remove_paired_laptop":
      laptops = laptops.filter((one) => one.id !== a.laptop);
      return answer(laptops);
    case "create_pairing_code":
      return answer({ code: `synthesis-pair-${"eyJhZGRyZXNzZXMiOlsiMTkyLjAuMi43Il0s".repeat(4)}`, validMs: 600_000 });
    case "list_environment_folder": {
      const path = a.path && a.path !== "~" ? a.path.replace(/\/$/, "") : "/home/demo";
      if (path.startsWith("/root")) throw "folder_not_readable: This folder cannot be read.";
      return answer({
        path,
        parent: path === "/home/demo" ? "/home" : path.slice(0, path.lastIndexOf("/")) || "/",
        home: "/home/demo",
        repository: path.endsWith("acme"),
        folders: FOLDERS[path] ?? [],
        files: a.files ? ["Dockerfile", "README.md"] : [],
      });
    }
    case "list_changed_settings":
      return { value: flag("changedkeys") ? ["ai_providers", "github"] : [] };
    case "create_environment_folder":
      return { value: { path: `${a.folder}/${a.name}` } };
    case "clone_environment_repository":
      return answer(wait(900).then(() => ({ path: a.folder ? `${a.folder}/repo` : "/home/demo/dev/acme" })));
    case "stop_environment_project":
    case "stop_environment":
      return answer(undefined);
    case "list_ended_while_away": {
      const runs = away
        ? [
            { project: a.project, runId: "g-24", title: "Editor scroll keeps its place", state: "completed", atMs: Date.now() - 5_400_000 },
            { project: a.project, runId: "g-25", title: "Panel search", state: "awaiting_author", atMs: Date.now() - 1_800_000 },
          ]
        : [];
      away = false;
      return answer(runs);
    }
    case "resolve_project_at_path":
    case "open_project_at_path":
    case "resolve_new_project":
      if (typeof (a.path ?? a.targetPath) !== "string" || !(a.path ?? a.targetPath).startsWith("remote://")) return null;
      return answer({ name: "acme", path: a.path ?? REMOTE_PROJECT, activeWorktreePath: "/home/demo/dev/acme" });
    default:
      return null;
  }
}
