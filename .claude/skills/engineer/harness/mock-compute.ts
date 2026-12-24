import kinds from "../../../../src/test/contracts/machineKinds.json";

// CPV-compute-providers.md, REX-remote-execution.md and EXP-executor-pool.md, in memory.
const HOUR = 3_600_000;

const providers: any[] = [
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
  ["cx33", "amd64", "shared", 4, 8, 80, 0.012, true],
  ["cx43", "amd64", "shared", 8, 16, 160, 0.0204, false],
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
    return {
      providerId: provider.id,
      label: provider.label,
      kind: provider.provisions ? "vm_provider" : "ssh_host",
      maxRuns: provider.provisions ? provider.maxMachines : 4,
      inUse: down ? 1 : 0,
      state: down ? "no_answer" : "ready",
      message: down ? DOWN : null,
    };
  }),
  available: providers.filter((p) => !pool.executors.some((m: any) => m.providerId === p.id)),
  vmProviders: providers.filter(
    (p) => p.provisions && pool.executors.some((m: any) => m.providerId === p.id),
  ),
  devcontainer: false,
  codexLoginFolder: false,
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
    case "save_compute_provider":
      if (a.provider.signInId) {
        const saved = providers.find((p) => p.id === a.provider.id);
        if (saved) saved.loginRequired = false;
      }
      return { value: { ...providers[0], ...a.provider } };
    case "start_compute_sign_in":
      return { value: signIn() };
    case "cancel_compute_sign_in":
      endSignIn?.();
      return { value: null };
    case "list_compute_roles":
      return { value: a.accountId === "111111111111" ? ["Admin", "Reader"] : ["Reader"] };
    case "remove_compute_provider":
    case "destroy_orphan_machine":
      orphans = orphans.filter((o) => o.vendorId !== a.vendorId);
      return { value: null };
    case "test_compute_provider":
      return {
        value:
          a.id !== "cp-ssh"
            ? {
                fingerprint: null,
                confirmed: false,
                system: null,
                missing: [],
                price:
                  a.id === "cp-aws"
                    ? { hourly: 0.2194, currency: "USD" }
                    : { hourly: 0.012, currency: "EUR" },
                architecture: "amd64",
              }
            : {
                fingerprint: "SHA256:Yx3bq0Zr8m1fJ2wqkq0l9h7mUu6o2bV4c1dN5pQeR0s",
                confirmed: false,
                system: null,
                missing: [],
                price: null,
                architecture: null,
              },
      };
    case "confirm_compute_host_key":
      return { value: providers[0] };
    case "confirm_compute_spend": {
      const paid = providers.find((p) => p.id === a.id);
      if (paid) paid.confirmedPrice = a.price;
      return { value: paid };
    }
    case "list_compute_machines":
      return { value: [...machines] };
    case "check_compute_machines":
      machines = machines.map((m) => ({ ...m, checkedAtMs: Date.now() }));
      return { value: [...machines] };
    case "list_compute_server_types":
      return { value: a.kind === "aws" ? awsTypes(a.location) : serverTypes };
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
      return { value: [] };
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
