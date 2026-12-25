import kinds from "../../../../src/test/contracts/machineKinds.json";

// CPV-compute-providers.md, REX-remote-execution.md and EXP-executor-pool.md, in memory.
//
// Flags of the page:
//   ?execstop=<code>   the first run stopped at "Amazon", and its executor has this
//                      code, such as login_required or spend_not_confirmed
//   ?executorsfull     no executor can take a run
//   ?vmfirst           the pool starts with "Hetzner"
//   ?codexfolder       Codex uses its login folder, so no other machine is possible
//   ?noaws             ~/.aws/config has no sign-in
//   ?reader            the only role of AWS lacks a permission
//   ?nocx33            Falkenstein does not offer the default type
//   ?notice            a toast says that the AWS sign-in ended
//
// A new host answers by its name (`HOST_ANSWERS`). The token "bad" is rejected.
const param = (name: string) => new URLSearchParams(location.search).get(name);
const has = (name: string) => param(name) !== null;
const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const changed = () => (globalThis as any).__fireBusEvent?.("compute-changed");
const HOUR = 3_600_000;

export const providers: any[] = [
  {
    id: "cp-ssh",
    label: "Build server",
    kind: "ssh",
    host: "build.example.com",
    port: 22,
    user: "agent",
    serverType: "",
    location: "",
    image: "",
    destroyWhen: "merged",
    idleTimeoutMinutes: 30,
    maxLifetimeMinutes: 480,
    maxMachines: 2,
    maskedHint: "••••ab12",
    provisions: false,
    billing: null,
    loginRequired: false,
  },
  {
    id: "cp-hz",
    label: "Hetzner",
    kind: "hetzner",
    host: "",
    port: 22,
    user: "",
    serverType: "cx33",
    location: "fsn1",
    image: "docker-ce",
    destroyWhen: "merged",
    idleTimeoutMinutes: 30,
    maxLifetimeMinutes: 480,
    maxMachines: 2,
    maskedHint: "••••9f3c",
    provisions: true,
    billing: { poweredOff: "full", step: "hour" },
    loginRequired: false,
  },
  {
    id: "cp-aws",
    label: "Amazon",
    kind: "aws",
    host: "",
    port: 22,
    user: "",
    serverType: "m7i-flex.xlarge",
    location: "us-east-1",
    image: "ubuntu-24.04",
    disk: { gb: 80 },
    aws: {
      startUrl: "https://acme.awsapps.com/start",
      ssoRegion: "us-east-1",
      accountId: "111111111111",
      accountName: "Build",
      roleName: "Admin",
      subnetId: "",
    },
    destroyWhen: "merged",
    idleTimeoutMinutes: 30,
    maxLifetimeMinutes: 480,
    maxMachines: 2,
    maskedHint: "",
    provisions: true,
    billing: { poweredOff: "disk_only", step: "second" },
    loginRequired: true,
  },
];

if (has("noproviders")) providers.splice(0, providers.length, ...providers.filter((one) => !one.provisions));

/** A sign-in completes after this time, so that the wait shows. */
const SIGN_IN_MS = 1500;
let endSignIn: (() => void) | null = null;
const signIn = () =>
  new Promise((resolve, reject) => {
    const timer = setTimeout(
      () =>
        resolve({
          signInId: "sign-in-1",
          accounts: [
            { id: "111111111111", name: "Build" },
            { id: "222222222222", name: "Production" },
          ],
        }),
      SIGN_IN_MS,
    );
    endSignIn = () => {
      clearTimeout(timer);
      reject("cancelled: The sign-in was cancelled.");
    };
  });

let machines: any[] = [
  {
    id: "synth-acme-4f2a9c",
    providerId: "cp-hz",
    providerLabel: "Hetzner",
    serverType: "cx33",
    projectName: "acme",
    streamName: "Editor scroll",
    address: "203.0.113.7",
    state: "running_turn",
    checkedAtMs: Date.now(),
    loses: "turn",
    hourly: 0.012,
    currency: "EUR",
    billing: { poweredOff: "full", step: "hour" },
    createdAtMs: Date.now() - 1.5 * HOUR,
    expiresAtMs: Date.now() + 7 * HOUR,
    endsBy: "lifetime",
    endFailure: null,
    forgettable: false,
  },
  {
    id: "synth-acme-77be01",
    providerId: "cp-hz",
    providerLabel: "Hetzner",
    serverType: "cx33",
    projectName: "acme",
    streamName: "Panel",
    address: "203.0.113.8",
    state: "ending",
    checkedAtMs: Date.now(),
    loses: "nothing",
    hourly: 0.012,
    currency: "EUR",
    billing: { poweredOff: "full", step: "hour" },
    createdAtMs: Date.now() - 9 * HOUR,
    expiresAtMs: Date.now() - HOUR,
    endsBy: "lifetime",
    endFailure: "token_rejected",
    forgettable: true,
  },
];

const place = (hourly: number, offered = true) => [
  { name: "fsn1", hourly, offered },
  { name: "nbg1", hourly, offered: true },
];
const serverTypes = [
  ["cx33", "amd64", "shared", 4, 8, 80, 0.012, !new URLSearchParams(location.search).has("nocx33")],
  ["cx43", "amd64", "shared", 8, 16, 160, 0.0204, new URLSearchParams(location.search).has("nocx33")],
  ["cax21", "arm64", "shared", 4, 8, 80, 0.0132, true],
  ["ccx33", "amd64", "dedicated", 8, 32, 240, 0.0953, true],
  ["ccx63", "amd64", "dedicated", 48, 192, 960, 0.5716, true],
].map(([name, architecture, cpu, cores, memoryGb, diskGb, hourly, offered]) => ({
  name,
  architecture,
  cpu,
  cores,
  memoryGb,
  diskGb,
  extraCost: false,
  currency: "EUR",
  locations: place(hourly as number, offered as boolean),
}));

/** The sizes of the open project, by provider. */
const machineSizes: Record<string, any> = {};

/** As many types as a region of AWS has. */
const awsTypes = (region: string) => {
  const families = "m7i-flex m7i m8g m8i c7i c8g c8i r7i r8g x2idn x8g i4i i7ie d3 z1d hpc7a t3 t4g".split(" ");
  const sizes = ["large", "xlarge", "2xlarge", "4xlarge", "8xlarge", "12xlarge", "16xlarge", "24xlarge", "32xlarge", "48xlarge"];
  return families.flatMap((family, f) =>
    sizes.slice(0, family.startsWith("t") ? 3 : sizes.length).map((size) => {
      const cores = size === "large" ? 2 : 4 * (parseInt(size, 10) || 1);
      const burstable = family.startsWith("t");
      return {
        name: `${family}.${size}`,
        architecture: /g$/.test(family) ? "arm64" : "amd64",
        cores,
        memoryGb: cores * (family.startsWith("c") ? 2 : family.startsWith("r") ? 8 : 4),
        diskGb: null,
        cpu: burstable ? "burstable" : null,
        extraCost: burstable,
        currency: "USD",
        locations: [{ name: region, hourly: 0.005 + cores * (0.04 + f * 0.003), offered: true }],
      };
    }),
  );
};

let orphans: any[] = [
  {
    providerId: "cp-hz",
    providerLabel: "Hetzner",
    vendorId: "991",
    name: "synth-acme-old",
    address: "203.0.113.9",
    createdAt: "2026-12-01T10:00:00Z",
    owner: "other",
  },
];

// EXP-executor-pool.md.
let pool: any = {
  executors: [{ providerId: null, maxRuns: 2 }, { providerId: "cp-ssh" }],
  imageDelivery: "auto",
};
const DOWN = "No SSH connection to build.example.com:22. Check the host and the network.";
/** The state of the executor of `?execstop`, until it is corrected. */
let stopCode = param("execstop");
const STOPPED: Record<string, string> = {
  login_required: "The AWS sign-in ended. Sign in again.",
  spend_not_confirmed: "The price of this provider is not confirmed, so no VM starts.",
  permission_missing: "The role does not permit ec2:RunInstances.",
};
if (stopCode) pool.executors.push({ providerId: "cp-aws" });
if (has("vmfirst")) pool.executors.unshift({ providerId: "cp-hz" });
const correct = (id: string) => {
  if (id === "cp-aws") stopCode = null;
  setTimeout(changed, 0);
};
export const stoppedRun = () =>
  param("execstop")
    ? {
        state: "interrupted",
        interruption: { reason: "remote_failed", at: "2026-12-24T10:00:00Z", detail: "" },
        executor: { id: "cp-aws", label: "Amazon", kind: "vm_provider" },
      }
    : {};
export const executorsFull = () => has("executorsfull");

const KEY = "SHA256:Yx3bq0Zr8m1fJ2wqkq0l9h7mUu6o2bV4c1dN5pQeR0s";
const GOOD = { fingerprint: KEY, confirmed: true, system: "Linux 6.8", missing: [], price: null, architecture: null };
const UNKNOWN = { ...GOOD, confirmed: false, system: null };
const COMMAND = "sudo apt-get update && sudo apt-get install -y tmux git docker.io && sudo usermod -aG docker $USER";
/** What the test of a host answers, by the name of the host. */
const HOST_ANSWERS: Record<string, any> = {
  gpu: { ...GOOD, missing: ["docker", "tmux"], install: has("sudo") ? { possible: false, needsPassword: true, command: COMMAND } : { possible: true, command: COMMAND } },
  nas: { ...GOOD, missing: ["docker"], install: { possible: false, command: COMMAND } },
  ssm: { ...UNKNOWN, keyDiffers: true, keyHost: { id: "cp-edge", label: "edge" } },
  vault: "ssh_auth_failed: vault refuses the user demo and each key. Check the user and the sign-in.",
  locked: "ssh_key_locked: The key ~/.ssh/id_ed25519 needs its passphrase.",
};
const confirmedHosts = new Set<string>();
const correctedHosts = new Set<string>();
/** The author gave this host another sign-in. */
export const isCorrected = (id: string) => correctedHosts.has(id);
async function testHost(host: any) {
  await pause(700);
  const label = host.label;
  // The way to "inner" goes through "edge", which refuses the first sign-in.
  if (label === "inner" && !correctedHosts.has("cp-edge")) {
    const message = "edge refuses the user demo and each key. Check the user and the sign-in.";
    return { ...UNKNOWN, fingerprint: null, jumpRefused: { host: { id: "cp-edge", label: "edge" }, code: "ssh_auth_failed", message } };
  }
  if (label === "inner") return GOOD;
  const answer = HOST_ANSWERS[label] ?? (label === "lab" ? GOOD : UNKNOWN);
  if (typeof answer === "string") {
    if (!correctedHosts.has(host.id)) throw answer;
    return GOOD;
  }
  if (!answer.confirmed && !confirmedHosts.has(host.id) && !confirmedHosts.has("cp-edge")) return answer;
  return correctedHosts.has(host.id) ? GOOD : { ...answer, confirmed: true, system: "Linux 6.8" };
}

/** RNC-FR-ZQTB: the hosts of a configuration file. */
export const CONFIG_HOSTS = [
  { alias: "gpu", host: "gpu.example.com", user: "demo", port: 2222, keyPath: "~/.ssh/id_ed25519" },
  { alias: "lab", host: "10.0.0.7" },
  { alias: "vault", host: "vault.example.com" },
  { alias: "locked", host: "locked.example.com" },
  { alias: "inner", host: "10.1.0.4", jump: "edge" },
  {
    alias: "ssm",
    host: "i-0abc1234",
    user: "ec2-user",
    proxyCommand:
      "aws ssm start-session --target %h --document-name AWS-StartSSHSession --parameters portNumber=%p",
  },
].map((entry) => ({ user: "", port: 22, keyPath: "", jump: "", proxyCommand: "", ...entry }));

export const TAILNET = () => {
  const state = param("tailscale") ?? "running";
  return {
    state,
    computers:
      state !== "running"
        ? []
        : [
            { name: "gpu-tower", address: "gpu-tower.tail1f2e.ts.net", os: "linux", online: true, tailscaleSsh: true },
            { name: "office-mac", address: "office-mac.tail1f2e.ts.net", os: "macOS", online: true, tailscaleSsh: false },
            { name: "nas", address: "nas.tail1f2e.ts.net", os: "linux", online: false, tailscaleSsh: false },
          ],
  };
};

const AWS_ENTRIES = [
  { name: "build", startUrl: "https://acme.awsapps.com/start", ssoRegion: "eu-central-1", accountId: "111111111111", roleName: "Admin", region: "eu-central-1" },
  { name: "production", startUrl: "https://acme.awsapps.com/start", ssoRegion: "eu-central-1", accountId: "222222222222", roleName: "Reader", region: "eu-west-1" },
];

let made = 0;
/** Keep a provider as the backend does. */
export function keepProvider(input: any): any {
  const at = providers.findIndex((p) => p.id === input.id);
  const known = at < 0 ? {} : providers[at];
  const isVm = input.kind !== "ssh";
  const { secret, passphrase, signInId, ...rest } = input;
  if (input.id) correctedHosts.add(input.id);
  const next = {
    maskedHint: isVm ? "••••7c21" : "keys of the computer",
    provisions: isVm,
    billing: !isVm
      ? null
      : input.kind === "aws"
        ? { poweredOff: "disk_only", step: "second" }
        : { poweredOff: "full", step: "hour" },
    ...known,
    ...rest,
    id: input.id ?? `cp-new-${++made}`,
    user: input.user || (isVm ? "" : "demo"),
    loginRequired: false,
  };
  if (at < 0) providers.push(next);
  else providers[at] = next;
  setTimeout(changed, 0);
  return next;
}

const poolState = () => ({
  pool,
  executors: pool.executors.map((member: any) => {
    const provider = providers.find((p) => p.id === member.providerId);
    if (!provider) {
      return {
        providerId: null,
        label: "This machine",
        kind: "this_machine",
        maxRuns: member.maxRuns ?? null,
        inUse: 1,
        state: "ready",
        message: null,
      };
    }
    const down = provider.id === "cp-ssh";
    const code = down ? "ssh_unreachable" : provider.id === "cp-aws" ? stopCode : null;
    return {
      providerId: provider.id,
      label: provider.label,
      kind: provider.provisions ? "vm_provider" : "ssh_host",
      maxRuns: provider.provisions ? provider.maxMachines : 4,
      inUse: down ? 1 : 0,
      state: down ? "no_answer" : code ? "refused" : "ready",
      message: down ? DOWN : code ? (STOPPED[code] ?? "This machine cannot take a run.") : null,
      code,
      price: !provider.provisions
        ? null
        : provider.kind === "aws"
          ? { hourly: 0.2194, currency: "USD" }
          : { hourly: 0.012, currency: "EUR" },
    };
  }),
  available: providers.filter((p) => !pool.executors.some((m: any) => m.providerId === p.id)),
  vmProviders: providers.filter(
    (p) => p.provisions && pool.executors.some((m: any) => m.providerId === p.id),
  ),
  devcontainer: false,
  codexLoginFolder: has("codexfolder"),
});

export const remoteRunView = () => ({
  target: "remote_vm",
  providerLabel: "Hetzner",
  phase: "preparing",
  detail: "Shipping the image: 340 MB sent",
  machineId: "synth-acme-4f2a9c",
});

export function computeCommand(cmd: string, a: any): { value: unknown } | null {
  switch (cmd) {
    case "list_compute_providers":
      return { value: [...providers] };
    case "save_compute_provider": {
      const saved = keepProvider(a.provider);
      if (a.confirmed) saved.confirmedPrice = a.confirmed.price;
      correct(saved.id);
      return { value: saved };
    }
    case "quote_compute_provider":
      return {
        value: pause(500).then(() => {
          if (a.provider.aws?.roleName === "Reader")
            throw "permission_missing: The role Reader does not permit ec2:RunInstances.";
          const list = a.provider.kind === "aws" ? awsTypes(a.provider.location) : serverTypes;
          const type = list.find((one) => one.name === a.provider.serverType);
          const place = type?.locations.find((one) => one.name === a.provider.location);
          if (!type || !place?.offered)
            throw `provider_invalid: The vendor does not offer ${a.provider.serverType} there.`;
          return {
            price: { hourly: place.hourly, currency: type.currency },
            architecture: type.architecture,
            extraCost: type.extraCost,
            terms: "digest",
          };
        }),
      };
    case "list_host_sources":
      return { value: pause(200).then(() => ({ config: CONFIG_HOSTS, tailscale: TAILNET() })) };
    case "save_ssh_config_host": {
      const entry = CONFIG_HOSTS.find((one) => one.alias === a.alias)!;
      if (entry.jump && !providers.some((p) => p.id === "cp-edge"))
        providers.push({ ...providers[0], id: "cp-edge", label: "edge", host: "edge.example.com", user: "demo", auth: "automatic", hostFingerprint: KEY, maskedHint: "keys of the computer" });
      return {
        value: keepProvider({
          ...providers[0],
          id: undefined,
          maskedHint: undefined,
          label: entry.alias,
          host: entry.host,
          port: entry.port,
          user: entry.user,
          auth: "automatic",
          keyPath: entry.keyPath,
          proxyCommand: entry.proxyCommand || null,
        }),
      };
    }
    case "install_host_tools":
      // `?sudo`: `sesame` is the right password.
      if (has("sudo") && a.password !== "sesame") return { value: pause(600).then(() => Promise.reject("sudo_password_refused: The host did not accept the password. Nothing was changed. Enter it again.")) };
      correctedHosts.add(a.id);
      return { value: pause(1500).then(() => GOOD) };
    case "list_aws_sign_ins":
      return { value: has("noaws") ? [] : has("reader") ? [AWS_ENTRIES[1]] : AWS_ENTRIES };
    case "start_compute_sign_in":
      return { value: signIn() };
    case "cancel_compute_sign_in":
      endSignIn?.();
      return { value: null };
    case "list_compute_roles":
      return { value: a.accountId === "111111111111" ? ["Admin", "Reader"] : ["Reader"] };
    case "remove_compute_provider":
      providers.splice(providers.findIndex((p) => p.id === a.id), 1);
      return { value: null };
    case "destroy_orphan_machine":
      orphans = orphans.filter((o) => o.vendorId !== a.vendorId);
      return { value: null };
    case "test_compute_provider": {
      const provider = providers.find((p) => p.id === a.id);
      if (provider.kind === "ssh") return { value: testHost(provider) };
      const price =
        provider.kind === "aws"
          ? { hourly: 0.2194, currency: "USD" }
          : { hourly: 0.012, currency: "EUR" };
      return { value: pause(400).then(() => ({ ...UNKNOWN, fingerprint: null, price, architecture: "amd64" })) };
    }
    case "confirm_compute_host_key":
      confirmedHosts.add(a.id);
      return { value: { ...providers.find((p) => p.id === a.id), hostFingerprint: a.fingerprint } };
    case "confirm_compute_spend": {
      const paid = providers.find((p) => p.id === a.id);
      if (paid) paid.confirmedPrice = a.price;
      correct(a.id);
      return { value: { ...paid } };
    }
    case "list_compute_machines":
      return { value: [...machines] };
    case "check_compute_machines":
      machines = machines.map((m) => ({ ...m, checkedAtMs: Date.now() }));
      return { value: [...machines] };
    case "list_compute_server_types":
      return {
        value: pause(400).then(() => {
          if (a.secret === "bad") throw "token_rejected: Hetzner rejects this token. Check that you copied all of it.";
          return a.kind === "aws" ? awsTypes(a.location) : serverTypes;
        }),
      };
    case "list_compute_kinds":
      return { value: kinds };
    case "load_machine_size":
      return { value: machineSizes[a.providerId] ?? null };
    case "quote_machine_size":
      return {
        value: {
          price: { hourly: 0.4312, currency: a.providerId === "cp-aws" ? "USD" : "EUR" },
          architecture: "amd64",
          extraCost: a.size.serverType.startsWith("t"),
          terms: "digest",
        },
      };
    case "save_machine_size":
      machineSizes[a.providerId] = a.size && { size: a.size, ...a.quote, confirmed: true };
      return { value: machineSizes[a.providerId] ?? null };
    case "list_compute_notices":
      return {
        value: has("notice")
          ? [{ id: "LoginRequired:cp-aws", kind: "login_required", names: ["synth-acme-1"], providerId: "cp-aws", projectName: "", hourly: null, currency: "USD" }]
          : [],
      };
    case "forget_compute_machine":
    case "destroy_compute_machine":
      machines = machines.filter((m) => m.id !== a.id);
      return { value: null };
    case "list_orphan_machines":
      return { value: [...orphans] };
    case "load_executor_pool":
      return { value: poolState() };
    case "save_executor_pool":
      pool = a.pool;
      return { value: poolState() };
    default:
      return null;
  }
}
