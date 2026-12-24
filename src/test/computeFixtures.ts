import machineKinds from "./contracts/machineKinds.json";
import type {
  ComputeMachine,
  ComputeProvider,
  ExecutorPoolState,
  ExecutorView,
  KindFacts,
  ServerType,
} from "../types/compute";

export const computeProvider = (over: Partial<ComputeProvider> = {}): ComputeProvider => ({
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
  ...over,
});

export const hetznerProvider = (over: Partial<ComputeProvider> = {}): ComputeProvider =>
  computeProvider({
    id: "cp-hz",
    label: "Cloud",
    kind: "hetzner",
    provisions: true,
    serverType: "cx33",
    location: "fsn1",
    image: "docker-ce",
    billing: { poweredOff: "full", step: "hour" },
    ...over,
  });

export const awsProvider = (over: Partial<ComputeProvider> = {}): ComputeProvider =>
  computeProvider({
    id: "cp-aws",
    label: "Amazon",
    kind: "aws",
    provisions: true,
    serverType: "m7i-flex.xlarge",
    location: "us-east-1",
    image: "ubuntu-24.04",
    maskedHint: "",
    disk: { gb: 80 },
    billing: { poweredOff: "disk_only", step: "second" },
    aws: {
      startUrl: "https://acme.awsapps.com/start",
      ssoRegion: "us-east-1",
      accountId: "111111111111",
      accountName: "Build",
      roleName: "Admin",
      subnetId: "",
    },
    ...over,
  });

/** What `list_compute_kinds` answers. A Rust test compares the same file. */
export const computeKinds = () => machineKinds as KindFacts[];

export const serverType = (name: string, over: Partial<ServerType> = {}): ServerType => ({
  name,
  architecture: "amd64",
  cores: 4,
  memoryGb: 8,
  diskGb: null,
  cpu: null,
  extraCost: false,
  currency: "EUR",
  locations: [{ name: "fsn1", hourly: 0.012, offered: true }],
  ...over,
});

export const computeMachine = (over: Partial<ComputeMachine> = {}): ComputeMachine => ({
  id: "vm-1",
  providerId: "cp-hz",
  providerLabel: "Cloud",
  serverType: "cx33",
  projectName: "acme",
  streamName: "Feature",
  address: "203.0.113.7",
  state: "idle",
  checkedAtMs: null,
  loses: "nothing",
  hourly: 0.012,
  currency: "EUR",
  billing: { poweredOff: "full", step: "hour" },
  createdAtMs: 0,
  expiresAtMs: 0,
  endsBy: "lifetime",
  endFailure: null,
  forgettable: false,
  ...over,
});

export const executorView = (over: Partial<ExecutorView> = {}): ExecutorView => ({
  providerId: null,
  label: "This machine",
  kind: "this_machine",
  maxRuns: null,
  inUse: 0,
  state: "ready",
  message: null,
  ...over,
});

export const sshExecutor = (over: Partial<ExecutorView> = {}): ExecutorView =>
  executorView({ providerId: "cp-ssh", label: "Build server", kind: "ssh_host", ...over });

/** The pool of `executors`, with the providers that it does not hold. */
export const executorPoolState = (
  executors: ExecutorView[] = [executorView()],
  over: Partial<ExecutorPoolState> = {},
): ExecutorPoolState => ({
  pool: {
    executors: executors.map(({ providerId }) => ({ providerId })),
    imageDelivery: "auto",
  },
  executors,
  available: [computeProvider(), hetznerProvider()].filter(
    (provider) => !executors.some((executor) => executor.providerId === provider.id),
  ),
  vmProviders: executors.some((executor) => executor.providerId === "cp-hz")
    ? [hetznerProvider()]
    : [],
  devcontainer: false,
  codexLoginFolder: false,
  ...over,
});
