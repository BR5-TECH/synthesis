/**
 * The sentences of the move dialog
 * (`../../../specifications/ui/MPU-move-project-ui.md`).
 */
import type {
  MoveBlocker,
  MoveCheck,
  MoveDiverged,
  MoveStays,
  MoveStep,
  SettingsLeft,
} from "../../types";

const count = (number: number, one: string, more = `${one}s`) =>
  `${number} ${number === 1 ? one : more}`;

const joined = (parts: readonly string[]): string =>
  parts.length < 2 ? (parts[0] ?? "") : `${parts.slice(0, -1).join(", ")}, and ${parts[parts.length - 1]}`;

export const capital = (text: string): string => `${text.slice(0, 1).toUpperCase()}${text.slice(1)}`;

/** A place at the start of a sentence. The name of a computer stays as it is. */
export const placeTitle = (place: string): string =>
  place === "this computer" ? capital(place) : place;

/** MPU-FR-HLRZ. */
export function goesText({ goes }: MoveCheck): string {
  return joined([
    count(goes.branches, "branch", "branches"),
    count(goes.drafts, "draft"),
    "discussions",
    ...(goes.streams > 0 ? [count(goes.streams, "work stream")] : []),
    ...(goes.runs > 0 ? ["the run history"] : []),
  ]);
}

const STAYS: Record<MoveStays["kind"], (one: MoveStays) => string> = {
  ignored: ({ names }) =>
    names?.length ? `files that Git ignores (${names.slice(0, 3).join(", ")})` : "files that Git ignores",
  stash: ({ count: n = 1 }) => count(n, "stash", "stashes"),
  terminal: ({ count: n = 1 }) => count(n, "terminal"),
  other_worktree: ({ count: n = 1 }) =>
    `uncommitted files of ${n === 1 ? "another worktree" : `${n} other worktrees`}`,
  signing: () => "your key that signs commits",
  lfs: () => "Git LFS files, which the destination gets from the remote",
};

export function staysText({ stays }: MoveCheck): string {
  const text = joined(stays.map((one) => STAYS[one.kind]?.(one) ?? one.kind));
  return text ? capital(text) : "Nothing";
}

export type BlockerAction = "run" | "answer" | "commit" | "pause" | "factory" | null;

interface BlockerText {
  title: string;
  note: string;
  button: string;
  action: BlockerAction;
}

const PLAIN = { button: "", action: null } as const;

/** MPU-FR-IZDQ: what stops the move, and how the author ends it. */
export function blockerText({ kind, count: n = 1, title }: MoveBlocker): BlockerText {
  const at = title ? `In the work stream “${title}”.` : "In the active worktree.";
  switch (kind) {
    case "run":
      return {
        title: `Run “${title ?? "without a name"}” did not end`,
        note: "Wait for its end, or discard it.",
        button: "Open run",
        action: "run",
      };
    case "run_waits":
      return {
        title: `Run “${title ?? "without a name"}” waits for your answer`,
        note: "The run goes on after it.",
        button: "Answer",
        action: "answer",
      };
    case "turn":
      return {
        title: n === 1 ? "An agent or Git works now" : `${n} agents or Git operations work now`,
        note: "The status bar shows them.",
        ...PLAIN,
      };
    case "factory":
      return {
        title: "The Factory is on",
        note: "It can start a run at any time.",
        button: "Pause",
        action: "pause",
      };
    case "machine":
      return {
        title: `${count(n, "machine")} for runs ${n === 1 ? "holds" : "hold"} work of this project`,
        note: "Synthesis brings the work back when the run goes on or ends.",
        ...PLAIN,
      };
    case "uncommitted":
      return {
        title: `${count(n, "file")} ${n === 1 ? "is" : "are"} not committed`,
        note: at,
        button: title ? "" : "Commit…",
        action: title ? null : "commit",
      };
    case "git_operation":
      return { title: "A merge or a rebase is not complete", note: at, ...PLAIN };
    case "drafts_conflict":
      return {
        title: "The drafts have a merge conflict",
        note: "Solve it on the branch synthesis first.",
        ...PLAIN,
      };
    case "drafts_migration":
      return {
        title: "The drafts are not on their branch yet",
        note: "This usually takes some seconds.",
        ...PLAIN,
      };
    case "not_git":
      return {
        title: "The project is in no Git repository",
        note: "Make one, and commit the files.",
        ...PLAIN,
      };
    case "no_commit":
      return { title: "The repository has no commit", note: "Commit the files first.", ...PLAIN };
  }
}

/** MPU-FR-QAXE. */
export const STEPS: readonly MoveStep[] = ["connect", "check", "code", "records", "open"];

export const stepText = (step: MoveStep, place: string): string =>
  ({
    connect: "Connect",
    check: "Check the project",
    code: "Copy the code",
    records: "Copy drafts, discussions, and run history",
    open: `Open the project on ${place}`,
  })[step];

/** MPU-FR-QAXE: the steps that a new VM adds, after the check. */
export type VmStep = "create" | "set_up" | "settings";
export const VM_STEPS: readonly VmStep[] = ["create", "set_up", "settings"];
export const vmStepText = (step: VmStep, provider: string): string =>
  ({
    create: `Create the VM at ${provider}`,
    set_up: "Set up Docker and Synthesis",
    settings: "Copy your settings and keys",
  })[step];

const UNITS = ["bytes", "KB", "MB", "GB"];

export function sizeText(bytes: number): string {
  let [value, unit] = [bytes, 0];
  while (value >= 1000 && unit < UNITS.length - 1) [value, unit] = [value / 1000, unit + 1];
  const digits = unit < 2 || value >= 10 ? 0 : 1;
  return `${value.toFixed(digits)} ${UNITS[unit]}`;
}

/** MPU-FR-KVHF: one side of a difference. */
export function differsText(one: MoveDiverged): { name: string; source: string; target: string } {
  if (one.kind === "branch") {
    const news = (n?: number) => count(n ?? 0, "new commit");
    return { name: `Branch ${one.name}`, source: news(one.source), target: news(one.destination) };
  }
  const name = one.kind === "draft" ? `Draft ${one.name}` : one.name;
  return { name: capital(name), source: "Changed", target: "Changed" };
}

/** The settings that a thing to do again opens. */
export type LeftTarget =
  | { scope: "global"; section: string }
  | { scope: "project"; section: string };

/** MPU-FR-NLYY: what the author must do again on the destination. */
export function leftRow({ name, reason }: SettingsLeft): {
  text: string;
  button: string;
  to: LeftTarget;
} | null {
  const n = Number(name) || 1;
  switch (reason) {
    case "mcp_needs_trust":
      return {
        text: `${count(n, "MCP server")} ${n === 1 ? "needs" : "need"} your trust`,
        button: "Review…",
        to: { scope: "project", section: "mcp" },
      };
    case "mcp_needs_secret":
      return {
        text: `${count(n, "MCP server")} ${n === 1 ? "needs" : "need"} a secret again`,
        button: "Enter…",
        to: { scope: "project", section: "mcp" },
      };
    case "token_not_there":
      return {
        text: "The GitHub token of the project is not there",
        button: "Choose…",
        to: { scope: "global", section: "github" },
      };
    case "lfs_not_there":
      return {
        text: "The Git LFS files did not come. Check the GitHub token, and run git lfs pull there",
        button: "Open settings…",
        to: { scope: "global", section: "github" },
      };
    case "executor_not_there":
      return {
        text: `${count(n, "machine")} for runs ${n === 1 ? "is" : "are"} not known there`,
        button: "Open…",
        to: { scope: "project", section: "execution" },
      };
    default:
      return null;
  }
}
