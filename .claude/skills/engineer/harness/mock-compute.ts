// CPV-compute-providers.md and REX-remote-execution.md, in memory.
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
    aws: {
      startUrl: "https://acme.awsapps.com/start",
      ssoRegion: "us-east-1",
      accountId: "111111111111",
      accountName: "Build",
      roleName: "Admin",
      diskGb: 80,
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

const place = (hourly: number, offered = true) => [{ name: "fsn1", hourly, offered }];
const serverTypes = [
  { name: "cx33", architecture: "amd64", cores: 4, memoryGb: 8, currency: "EUR", locations: place(0.012) },
  { name: "cx43", architecture: "amd64", cores: 8, memoryGb: 16, currency: "EUR", locations: place(0.0204, false) },
  { name: "cax21", architecture: "arm64", cores: 4, memoryGb: 8, currency: "EUR", locations: place(0.0132) },
];

const awsTypes = (region: string) =>
  [
    ["m8g.large", "arm64", 2, 8, 0.1],
    ["t3.large", "amd64", 2, 8, 0.0932],
    ["m7i-flex.xlarge", "amd64", 4, 16, 0.2055],
    ["c7i.2xlarge", "amd64", 8, 16, 0.371],
  ].map(([name, architecture, cores, memoryGb, hourly]) => ({
    name,
    architecture,
    cores,
    memoryGb,
    currency: "USD",
    locations: [{ name: region, hourly, offered: true }],
  }));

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

let target: any = { kind: "local", providerId: null, imageDelivery: "auto" };
const targetState = () => ({ target, devcontainer: false, codexLoginFolder: false, providers });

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
    case "list_compute_notices":
      return { value: [] };
    case "forget_compute_machine":
    case "destroy_compute_machine":
      machines = machines.filter((m) => m.id !== a.id);
      return { value: null };
    case "list_orphan_machines":
      return { value: [...orphans] };
    case "load_execution_target":
      return { value: targetState() };
    case "save_execution_target":
      target = a.target;
      return { value: targetState() };
    default:
      return null;
  }
}
