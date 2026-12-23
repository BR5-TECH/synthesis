import type {
  ComputeMachine,
  ComputeProvider,
  ExecutionTarget,
  ExecutionTargetState,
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
    ...over,
  });

export const computeMachine = (over: Partial<ComputeMachine> = {}): ComputeMachine => ({
  id: "vm-1",
  providerId: "cp-hz",
  providerLabel: "Cloud",
  projectName: "acme",
  streamName: "Feature",
  address: "203.0.113.7",
  state: "idle",
  checkedAtMs: null,
  loses: "nothing",
  hourly: 0.012,
  currency: "EUR",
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
