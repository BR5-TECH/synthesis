import type {
  ComputeMachine,
  ComputeProvider,
  ExecutionTarget,
  ExecutionTargetState,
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

/** What `list_compute_kinds` answers. */
export const computeKinds = (): KindFacts[] => [
  {
    kind: "hetzner",
    serverType: "cx33",
    location: "fsn1",
    image: "docker-ce",
    disk: null,
    diskRules: null,
  },
  {
    kind: "aws",
    serverType: "m7i-flex.xlarge",
    location: "us-east-1",
    image: "ubuntu-24.04",
    disk: { gb: 80 },
    diskRules: {
      gb: { min: 20, max: 65536 },
      iops: { min: 3000, max: 80000 },
      throughputMib: { min: 125, max: 2000 },
      iopsPerGb: 500,
      throughputPerIops: 0.25,
    },
  },
];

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

export const executionTargetState = (
  target: Partial<ExecutionTarget> = {},
  over: Partial<ExecutionTargetState> = {},
): ExecutionTargetState => ({
  target: { kind: "local", providerId: null, imageDelivery: "auto", ...target },
  devcontainer: false,
  codexLoginFolder: false,
  providers: [computeProvider(), hetznerProvider()],
  ...over,
});
