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
    ready: true,
    hourly: 0.012,
    currency: "EUR",
    createdAtMs: Date.now() - HOUR,
    expiresAtMs: Date.now() + 7 * HOUR,
  },
];

let orphans: any[] = [
  {
    providerId: "cp-hz",
    providerLabel: "Hetzner",
    vendorId: "991",
    name: "synth-acme-old",
    address: "203.0.113.9",
    createdAt: "2026-12-01T10:00:00Z",
  },
];

let target: any = { kind: "local", providerId: null, imageDelivery: "ship" };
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
              }
            : {
                fingerprint: "SHA256:Yx3bq0Zr8m1fJ2wqkq0l9h7mUu6o2bV4c1dN5pQeR0s",
                confirmed: false,
                system: null,
                missing: [],
                price: null,
              },
      };
    case "confirm_compute_host_key":
    case "confirm_compute_spend":
      return { value: providers[0] };
    case "list_compute_machines":
      return { value: [...machines] };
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
