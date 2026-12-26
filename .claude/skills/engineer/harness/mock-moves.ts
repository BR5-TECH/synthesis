// PMV-project-move.md and CLH-cloud-hosts.md, in memory.
//
// Flags of the page:
//   ?blocked       four things stop the move. A pause of the Factory ends one, and
//                  `window.__move.unblock()` ends each one
//   ?diverged      the destination has another copy, until a new folder is chosen
//   ?movefails     the destination has no free space
//   ?movelost      the connection breaks for 8 s while the code goes
//   ?movewaits     the connection does not come back until "Try now"
//   ?slowmove      a move takes 20 s
//   ?noproviders   no provider that makes VMs is known
//   ?awsout        the AWS provider needs a sign-in
//   ?vmfails       the vendor has no capacity
//   ?cloudhost=<state>  "acme-vm" exists, in this state (default: stopped)
//   ?halfvm        a VM whose creation did not end, and one with no record
import { addEnvironment, change } from "./mock-environments";
import { providers } from "./mock-compute";
import kinds from "../../../../src/test/contracts/machineKinds.json";

const param = (name: string) => new URLSearchParams(location.search).get(name);
const flag = (name: string) => param(name) !== null;
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const fire = (name: string, payload?: unknown) => (globalThis as any).__fireBusEvent?.(name, payload);

let blockers: any[] = flag("blocked")
  ? [
      { kind: "run", runId: "g-21", title: "Rate limits" },
      { kind: "run_waits", runId: "g-24", title: "Fix login redirect" },
      { kind: "uncommitted", count: 5 },
      { kind: "factory" },
    ]
  : [];
let cancelled = false;
let now: any = null;
let hurry: (() => void) | null = null;
(globalThis as any).__move = { unblock: () => (blockers = []), state: () => now };

const tell = (next: object) => {
  now = { ...now, ...next };
  fire("project-move-changed", now);
};

async function run(project: string, to: string, newFolder: boolean) {
  cancelled = false;
  now = { project, to, step: "connect", waits: false };
  tell({});
  const pace = flag("slowmove") ? 10 : 1;
  const total = 412_000_000;
  const fail = (failure: object) => tell({ failure, waits: false });
  const gone = () => {
    if (cancelled) fail({ code: "move_cancelled", message: "The move was cancelled. The project is still here." });
    return cancelled;
  };
  await wait(200 * pace);
  tell({ step: "check" });
  await wait(200 * pace);
  if (flag("movefails"))
    return fail({ code: "move_no_space", message: "The destination needs 6 GB of free disk space for this project." });
  if (flag("diverged") && !newFolder)
    return fail({
      code: "move_diverged",
      message: "Both copies changed.",
      copy: "remote://b01d/home/demo/dev/acme",
      diverged: [
        { kind: "branch", name: "main", source: 3, destination: 2 },
        { kind: "draft", name: "Payment retries" },
      ],
    });
  for (let done = 0; done <= 10; done += 1) {
    if (gone()) return;
    tell({ step: "code", done: (total * done) / 10, total, records: 38_000_000 });
    if (done === 4 && (flag("movelost") || flag("movewaits"))) {
      if (to !== "laptop") change(to, { state: "reconnecting", nextTryMs: Date.now() + 8000 });
      tell({ waits: true });
      await Promise.race([
        new Promise<void>((resolve) => (hurry = resolve)),
        ...(flag("movewaits") ? [] : [wait(8000)]),
      ]);
      if (to !== "laptop") change(to, { state: "connected", nextTryMs: null });
      tell({ waits: false });
    }
    await wait(120 * pace);
  }
  for (let done = 0; done <= 3; done += 1) {
    if (gone()) return;
    tell({ step: "records", done: (38_000_000 * done) / 3, total: 38_000_000 });
    await wait(120 * pace);
  }
  tell({ step: "open", done: undefined, total: undefined });
  await wait(300 * pace);
  const name = newFolder ? "acme-2" : "acme";
  tell({
    opened: {
      project: to === "laptop" ? "/Users/demo/dev/acme" : `remote://${to}/home/demo/dev/${name}`,
      left: to === "laptop" ? [] : [{ name: "2", reason: "mcp_needs_trust" }],
    },
  });
}

// ---- Cloud hosts -------------------------------------------------------------

const TYPES: Record<string, any[]> = {
  hetzner: [
    ["cx33", "amd64", "shared", 4, 8, 80, 0.012],
    ["cx43", "amd64", "shared", 8, 16, 160, 0.0204],
    ["cx53", "amd64", "shared", 16, 32, 320, 0.036],
    ["ccx33", "amd64", "dedicated", 8, 32, 240, 0.08],
    ["ccx43", "amd64", "dedicated", 16, 64, 360, 0.159],
    ["cax41", "arm64", "shared", 16, 32, 320, 0.0385],
    ["ccx63", "amd64", "dedicated", 48, 192, 960, 0.5716],
  ],
  aws: ["m8g", "m7i", "c8g", "r8g"].flatMap((family, f) =>
    [2, 4, 8, 16, 32, 64, 96, 192].map((cores) => [
      `${family}.${cores / 4}xlarge`,
      family.endsWith("g") ? "arm64" : "amd64",
      "dedicated",
      cores,
      cores * (family === "c8g" ? 2 : family === "r8g" ? 8 : 4),
      null,
      cores * (0.045 + f * 0.012),
    ]),
  ),
};
const COMPUTE_MONTH = 730;
let signedOut = flag("awsout");

function offersOf(provider: any, need: any, host: any) {
  if (provider.kind === "aws" && signedOut)
    return { offers: [], failure: { code: "login_required", message: "The AWS sign-in ended. Sign in again." } };
  const facts: any = kinds.find((one) => one.kind === provider.kind);
  const own = facts.areas.find((one: any) => one.area === need.area);
  const location = host?.offer.location ?? own?.locations[0] ?? provider.location;
  const stops = provider.kind === "aws";
  const all = TYPES[provider.kind].map(([serverType, architecture, cpu, cores, memoryGb, disk, base]) => {
    const diskGb = disk ?? Math.max(8, need.diskGb);
    const extra = stops ? (diskGb * 0.0952) / COMPUTE_MONTH : 0;
    const hourly = base + extra;
    return {
      serverType, location, cores, memoryGb, diskGb, architecture, cpu, hourly,
      monthly: hourly * COMPUTE_MONTH,
      ...(stops && { stoppedMonthly: extra * COMPUTE_MONTH }),
      currency: stops ? "USD" : "EUR",
      extraCost: false,
      stopsWhenIdle: stops,
      terms: `${provider.id} ${serverType} ${location} ${diskGb}`,
    };
  });
  const missed = (one: any) =>
    [
      !host && !own && "area",
      one.cores < need.cpus && "cpus",
      one.memoryGb < need.memoryGb && "memory",
      one.diskGb < need.diskGb && "disk",
      need.architecture && one.architecture !== need.architecture && "architecture",
      need.cpu && one.cpu !== need.cpu && "cpu",
    ].filter(Boolean);
  const offers = all.filter((one) => missed(one).length === 0).sort((a, b) => a.hourly - b.hourly);
  if (offers.length > 0) return { offers };
  const nearest = [...all].sort((a, b) => missed(a).length - missed(b).length || b.cores - a.cores)[0];
  return { offers, nearest: { ...nearest, misses: missed(nearest) } };
}

const FIRST = offersOf({ id: "cp-aws", kind: "aws", location: "eu-central-1" }, { cpus: 8, memoryGb: 32, diskGb: 100, area: "europe", architecture: "amd64" }, null);
let hosts: any[] = [];
const seeded = param("cloudhost");
if (seeded !== null) {
  const state = seeded || "stopped";
  const offer = (FIRST as any).offers?.[0] ?? null;
  hosts.push({
    id: "synth-host-1", name: "acme-vm", providerId: "cp-aws", environment: "c10d", state, offer,
    idleStop: true, stoppedAt: state === "stopped" ? Date.now() - 2 * 3_600_000 : undefined, unrecorded: false,
  });
  addEnvironment("c10d", "acme-vm", state === "running" ? "connected" : "disconnected");
}
if (flag("halfvm")) {
  const [offer] = (offersOf({ id: "cp-hz", kind: "hetzner", location: "fsn1" }, { cpus: 8, memoryGb: 16, diskGb: 20, area: "europe" }, null) as any).offers;
  hosts.push(
    { id: "synth-host-2", name: "widgets-vm", providerId: "cp-hz", state: "incomplete", offer, idleStop: false, unrecorded: false },
    { id: "991", name: "synth-host-old", providerId: "cp-hz", state: "running", offer, idleStop: false, unrecorded: true },
  );
}
const changeHost = (id: string, next: object | null) => {
  hosts = next ? hosts.map((one) => (one.id === id ? { ...one, ...next } : one)) : hosts.filter((one) => one.id !== id);
  fire("cloud-hosts-changed");
};
(globalThis as any).__hosts = { set: changeHost, list: () => hosts };

async function build(id: string) {
  const steps: [string, string | undefined][] = [
    ["create_vm", undefined],
    ["set_up", "Waiting for the VM"],
    ["set_up", "Installing Docker"],
    ["install_service", "Installing the service"],
  ];
  const pace = flag("slowmove") ? 4000 : 500;
  changeHost(id, { state: "creating" });
  for (const [phase, detail] of steps) {
    changeHost(id, { phase, detail });
    await wait(pace);
    if (!hosts.some((one) => one.id === id)) throw "cancelled: The creation was cancelled.";
  }
  const host = hosts.find((one) => one.id === id);
  addEnvironment("c10e", host.name, "connected", false);
  changeHost(id, { state: "running", phase: undefined, detail: undefined, environment: "c10e" });
  return { host: hosts.find((one) => one.id === id), environment: "c10e" };
}

async function create(a: any) {
  await wait(300);
  if (flag("vmfails")) throw "no_capacity: The provider has no free machine of this size in this location now. Choose another size or location.";
  const id = `synth-host-${hosts.length + 3}`;
  hosts = [...hosts, { id, name: a.name, providerId: a.providerId, state: "creating", offer: a.offer, idleStop: a.offer.stopsWhenIdle, unrecorded: false }];
  return build(id);
}

/** `{ value }` for a command of a move or of a cloud host, else `null`. */
export function movesCommand(cmd: string, a: any): { value: unknown } | null {
  const answer = (value: unknown) => ({ value });
  const host = hosts.find((one) => one.id === a?.host);
  switch (cmd) {
    case "check_project_move":
      return answer(
        wait(150).then(() => ({
          blockers,
          goes: { branches: 4, drafts: 12, streams: 3, runs: 7 },
          stays: [
            { kind: "ignored", names: [".env", "node_modules", "dist"] },
            { kind: "stash", count: 1 },
            { kind: "terminal", count: 2 },
          ],
          ...(a.project.startsWith("remote://") && { laptopCopy: { path: "/Users/demo/dev/acme", behind: 2 } }),
        })),
      );
    case "start_project_move":
      void run(a.project, a.to, a.newFolder);
      return answer(undefined);
    case "get_project_move":
      return answer(now?.project === a.project ? now : null);
    case "cancel_project_move":
      cancelled = true;
      hurry?.();
      return answer(undefined);
    case "find_laptop_copy":
      return answer("/Users/demo/dev/acme");
    case "retry_environment":
      hurry?.();
      return null;
    case "pause_factory":
      blockers = blockers.filter((one) => one.kind !== "factory");
      return null;
    case "suggest_host_need":
      return answer(
        a.project
          ? { need: { cpus: 8, memoryGb: 32, diskGb: 100, area: "europe" }, source: "dev_container" }
          : { need: { cpus: 10, memoryGb: 36, diskGb: 240, area: "europe" }, source: "laptop" },
      );
    case "find_host_offers":
      return answer(
        providers
          .filter((one) => one.provisions && (!host || host.providerId === one.id))
          .map((one) => ({ providerId: one.id, label: one.label, ...offersOf(one, host ? { ...a.need, architecture: host.offer.architecture } : a.need, host) })),
      );
    case "create_cloud_host":
      return answer(create(a));
    case "continue_cloud_host_creation":
      return answer(build(a.host));
    case "cancel_cloud_host_creation":
    case "delete_cloud_host":
    case "forget_cloud_host":
      return answer(wait(400).then(() => changeHost(a.host, null)));
    case "list_cloud_hosts":
      return answer(hosts);
    case "start_cloud_host":
      changeHost(a.host, { state: "starting", stoppedAt: undefined });
      return answer(wait(1500).then(() => changeHost(a.host, { state: "running" })));
    case "stop_cloud_host":
      if (flag("busyvm") && !a.evenBusy) return answer(Promise.reject("host_busy: A run works in acme now."));
      changeHost(a.host, { state: "stopping" });
      return answer(wait(1500).then(() => changeHost(a.host, { state: "stopped", stoppedAt: Date.now() })));
    case "resize_cloud_host":
      if (flag("busyvm") && !a.evenBusy) return answer(Promise.reject("host_busy: A run works in acme now."));
      changeHost(a.host, { state: "resizing" });
      return answer(wait(1500).then(() => changeHost(a.host, { state: "running", offer: a.offer })));
    case "set_cloud_host_idle_stop":
      changeHost(a.host, { idleStop: a.on });
      return answer(undefined);
    case "check_cloud_host_work":
      return answer(
        wait(500).then(() =>
          flag("unknownwork")
            ? { known: false, projects: [], working: [] }
            : { known: true, projects: [{ name: "acme", path: "/home/synthesis/dev/acme", commits: 2, uncommitted: 0, records: 7, stashes: 0 }], working: [] },
        ),
      );
    case "save_compute_provider":
      if (a.provider?.kind === "aws") signedOut = false;
      return null;
    default:
      return null;
  }
}
