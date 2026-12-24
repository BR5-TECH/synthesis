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
  },
];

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
      return { value: { ...providers[0], ...a.provider } };
    case "remove_compute_provider":
    case "destroy_orphan_machine":
      orphans = orphans.filter((o) => o.vendorId !== a.vendorId);
      return { value: null };
    case "test_compute_provider":
      return {
        value:
          a.id === "cp-hz"
            ? {
                fingerprint: null,
                confirmed: false,
                system: null,
                missing: [],
                price: { hourly: 0.012, currency: "EUR" },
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
    case "confirm_compute_spend":
      return { value: providers[0] };
    case "list_compute_machines":
      return { value: [...machines] };
    case "check_compute_machines":
      machines = machines.map((m) => ({ ...m, checkedAtMs: Date.now() }));
      return { value: [...machines] };
    case "list_compute_server_types":
      return { value: serverTypes };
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
