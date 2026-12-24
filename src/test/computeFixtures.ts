import type {
  ComputeMachine,
  ComputeProvider,
  ExecutorPoolState,
  ExecutorView,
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
  devcontainer: false,
  codexLoginFolder: false,
  ...over,
});
