import { describe, expect, it } from "vitest";

import { computeProvider } from "../../test/computeFixtures";
import type { SshConfigHost } from "../../types";
import { hostRows, hostText, matchingRows, parseHostText } from "./hostModel";

const entry = (alias: string, over: Partial<SshConfigHost> = {}): SshConfigHost => ({
  alias,
  host: `${alias}.example.com`,
  user: "",
  port: 22,
  keyPath: "",
  jump: "",
  proxyCommand: "",
  ...over,
});
const computer = (name: string, over = {}) => ({
  name,
  address: `${name}.tail1.ts.net`,
  os: "linux",
  online: true,
  tailscaleSsh: false,
  ...over,
});

describe("the one field of another host", () => {
  it.each<[string, string, [string, number, string] | null]>([
    ["a host alone", " build.example.com ", ["build.example.com", 22, ""]],
    ["a user", "me@build", ["build", 22, "me"]],
    ["a port", "build:2222", ["build", 2222, ""]],
    ["each part", "me@10.0.0.7:2222", ["10.0.0.7", 2222, "me"]],
    ["a user with an @", "me@corp.example@build", ["build", 22, "me@corp.example"]],
    ["IPv6 in brackets", "[2001:db8::7]", ["2001:db8::7", 22, ""]],
    ["IPv6 in brackets with each part", "me@[2001:db8::7]:2222", ["2001:db8::7", 2222, "me"]],
    ["IPv6 with no brackets", "2001:db8::7", ["2001:db8::7", 22, ""]],
    ["IPv6 with a zone", "me@fe80::1%br-lan", ["fe80::1%br-lan", 22, "me"]],
    ["words between colons", "foo:bar:baz", null],
    ["words in brackets", "[foo:bar:baz]", null],
    ["nothing", " ", null],
    ["a user with no host", "me@", null],
    ["a host with no user before the @", "@build", null],
    ["an empty port", "build:", null],
    ["a port that is a word", "build:ssh", null],
    ["a port that does not exist", "build:70000", null],
    ["a bracket that stays open", "[2001:db8::7", null],
    ["a command", "ssh me@build", null],
  ])("RNU-FR-WBQJ: reads %s", (_, text, expected) => {
    const parsed = parseHostText(text);
    expect(parsed && [parsed.host, parsed.port, parsed.user]).toEqual(expected);
    if (parsed) expect(parseHostText(hostText(parsed))).toEqual(parsed);
  });
});

describe("the rows of the host list", () => {
  it("RNU-FR-PUXI, RNU-FR-WAPS: a computer in two groups shows in the first one, and each row says what a choice does", () => {
    const rows = hostRows({
      saved: [
        computeProvider({ label: "Build", host: "BUILD.example.com", user: "me", port: 2222 }),
        computeProvider({ id: "cp-2", label: "inner", host: "10.0.0.5", jumpHostId: "cp-ssh" }),
      ],
      config: [
        entry("build", { port: 2222 }),
        entry("lab", { host: "tower" }),
        entry("lab-root", { host: "tower", user: "root" }),
        // The same private address behind another host is another computer.
        entry("other", { host: "10.0.0.5", jump: "edge" }),
      ],
      tailnet: {
        state: "running",
        computers: [
          computer("tower"),
          computer("nas", { online: false }),
          computer("gpu", { tailscaleSsh: true }),
        ],
      },
    });
    expect(rows.map(({ key, address }) => `${key} ${address}`)).toEqual([
      "saved:cp-ssh me@BUILD.example.com:2222",
      "saved:cp-2 agent@10.0.0.5",
      "config:lab tower",
      "config:lab-root root@tower",
      "config:other 10.0.0.5",
      "tailnet:nas.tail1.ts.net nas.tail1.ts.net",
      "tailnet:gpu.tail1.ts.net gpu.tail1.ts.net",
    ]);
    expect(rows.filter(({ offline }) => offline).map(({ name }) => name)).toEqual(["nas"]);
    const signIns = rows.map(({ choice }) => choice.kind === "new" && choice.input.auth);
    expect(signIns.slice(-2)).toEqual(["automatic", "tailscale"]);
    expect(matchingRows(rows, " TAIL1 ").map(({ name }) => name)).toEqual(["nas", "gpu"]);
    expect(matchingRows(rows, "")).toHaveLength(rows.length);
  });
});

describe("the rows of a move", () => {
  it("MPU-FR-CQCS: this computer and the environments come first, and an environment stands for its host in each group", () => {
    const rows = hostRows({
      saved: [
        computeProvider({ id: "h1", label: "Build", host: "build.example.com" }),
        computeProvider({ id: "h2", label: "Lab", host: "lab.example.com" }),
      ],
      config: [entry("build"), entry("gpu")],
      tailnet: null,
      known: [
        { kind: "laptop", id: "laptop", name: "This computer", text: "~/acme, 2 commits behind" },
        { kind: "environment", id: "b01d", name: "Build box", text: "Connected over SSH", sshHost: "h1" },
      ],
    });
    expect(rows.map(({ key }) => key)).toEqual([
      "laptop:laptop",
      "environment:b01d",
      "saved:h2",
      "config:gpu",
    ]);
    expect(rows[1].choice).toEqual({ kind: "environment", id: "b01d", name: "Build box" });
  });
});
