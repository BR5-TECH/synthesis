/**
 * Delegated work and the delegation settings for the UI harness.
 *
 * A discussion shows a demo delegation only while the flag is set, so other
 * verifications see no card:
 *
 * ```js
 * localStorage.setItem("harness.delegation", "1")  // then open a discussion
 * window.__fireBusEvent("delegation-changed", record)
 * ```
 *
 * `localStorage.setItem("harness.remoteDelegation", "1")` shows tasks of remote
 * agents (`RDG-remote-delegation.md`) in place of the sub-agents.
 */
const records = new Map<string, any>();
let settings = { timeLimitSecs: 300 };

const fire = (record: any) =>
  (globalThis as Record<string, any>).__fireBusEvent?.("delegation-changed", record);

const ago = (secs: number) => new Date(Date.now() - secs * 1000).toISOString();

const task = (id: string, agent: string, title: string, over: Record<string, unknown>) => ({
  id,
  agent,
  title,
  state: "queued",
  startedAt: null,
  endedAt: null,
  failure: null,
  toolCalls: [],
  result: null,
  ...over,
});

function demo(discussionId: string) {
  return {
    id: `dlg-${discussionId}`,
    discussionId,
    turnId: "turn-demo",
    coordinator: "arch",
    createdAt: new Date().toISOString(),
    tasks: [
      task("t1", "arch", "Decompose the storage layer of the HLD", {
        state: "working",
        startedAt: ago(42),
        toolCalls: [
          { id: "c1", tool: "search_specifications", state: "done", keyInput: "storage" },
          { id: "c2", tool: "read_file", state: "running", keyInput: "docs/HLD.md" },
        ],
      }),
      task("t2", "sec", "Find the security gaps", {
        state: "done",
        startedAt: ago(95),
        endedAt: ago(12),
        result:
          "Two gaps.\n1. No rule for key rotation (docs/HLD.md, section 4).\n2. Averylongidentifierwithoutanybreakopportunitythatmustwrapinsidethecard_0123456789.",
      }),
      task("t3", "scribe", "Review the wording of the public API section and every example in it", {
        state: "failed",
        startedAt: ago(320),
        endedAt: ago(20),
        failure: "timed_out",
      }),
      task("t4", "specification-reviewer-extraordinaire", "Check the billing feature", {}),
    ],
  };
}

const remotePart = (agentName: string, over: Record<string, unknown> = {}) => ({
  addressId: "a1",
  agentKey: agentName,
  agentName,
  destination: "https://gateway.example.com",
  messages: [
    {
      brief:
        "Write the release notes of version 2.4.\n\nThe readers are the users of the product. Use the list of changes in the attached file.",
      files: [{ path: "docs/changes/2.4/list-of-changes-of-the-release.md", size: 4210 }],
      approval: "approved",
      sentAt: ago(40),
    },
  ],
  background: false,
  question: null,
  cause: null,
  detail: null,
  files: [],
  notKept: { tooLarge: 0, unreadable: 0, overLimit: 0 },
  ...over,
});

function remoteDemo(discussionId: string) {
  const record = demo(discussionId);
  const waiting = remotePart("Release notes writer");
  waiting.messages = [{ ...waiting.messages[0], approval: "waiting", sentAt: null as any }];
  record.tasks = [
    task("t1", "Release notes writer", "Write the release notes", {
      state: "awaiting_approval",
      remote: waiting,
    }),
    task("t2", "License checker", "Check the licenses of the new dependencies", {
      state: "done",
      startedAt: ago(95),
      endedAt: ago(12),
      result: "All licenses permit use. One needs a notice in the About window.",
      remote: remotePart("License checker", {
        background: true,
        notKept: { tooLarge: 1, unreadable: 0, overLimit: 3 },
        files: [
          { id: "f1", name: "licenses.csv", mediaType: "text/csv", size: 12800, host: null },
          {
            id: "f2",
            name: "full-report.pdf",
            mediaType: "application/pdf",
            size: null,
            host: "files.partner-with-a-very-long-host-name.example.org",
          },
        ],
      }),
    }),
    task("t3", "Invoice reader", "Read the invoices of March", {
      state: "failed",
      startedAt: ago(320),
      endedAt: ago(20),
      remote: remotePart("Invoice reader", {
        cause: "remote_failed",
        detail: "The monthly quota of this token is used up.",
      }),
    }),
    task("t4", "Release notes writer", "Translate the notes", {
      state: "input_required",
      startedAt: ago(60),
      remote: remotePart("Release notes writer", { question: "Which languages do you want?" }),
    }),
  ] as any;
  return record;
}

function answerMessage(recordId: string, taskId: string, send: boolean) {
  const record = [...records.values()].find((r) => r.id === recordId);
  if (!record) throw "delegation_not_found";
  const next = {
    ...record,
    tasks: record.tasks.map((t: any) =>
      t.id === taskId
        ? { ...t, state: send ? "working" : "refused", startedAt: new Date().toISOString() }
        : t,
    ),
  };
  records.set(next.discussionId, next);
  queueMicrotask(() => fire(next));
  return next;
}

function end(recordId: string, only: string | null) {
  const record = [...records.values()].find((r) => r.id === recordId);
  if (!record) throw "delegation_not_found";
  const next = {
    ...record,
    tasks: record.tasks.map((t: any) =>
      (only === null || t.id === only) && (t.state === "queued" || t.state === "working")
        ? { ...t, state: "cancelled", endedAt: new Date().toISOString() }
        : t,
    ),
  };
  records.set(next.discussionId, next);
  queueMicrotask(() => fire(next));
  return next;
}

export function delegationCommand(cmd: string, a: any): { value: unknown } | null {
  switch (cmd) {
    case "list_delegations": {
      const remote = localStorage.getItem("harness.remoteDelegation");
      if (!remote && !localStorage.getItem("harness.delegation")) return { value: [] };
      const id = String(a.discussionId);
      if (!records.has(id)) records.set(id, remote ? remoteDemo(id) : demo(id));
      return { value: [records.get(id)] };
    }
    case "approve_remote_message":
      return { value: answerMessage(String(a.delegationId), String(a.taskId), true) };
    case "refuse_remote_message":
      return { value: answerMessage(String(a.delegationId), String(a.taskId), false) };
    case "save_remote_file":
      return { value: null };
    case "cancel_delegated_task":
      return { value: end(String(a.delegationId), String(a.taskId)) };
    case "cancel_delegation":
      return { value: end(String(a.delegationId), null) };
    case "load_delegation_settings":
      return { value: { ...settings } };
    case "save_delegation_settings": {
      const secs = Number(a.settings?.timeLimitSecs);
      if (!Number.isInteger(secs) || secs < 30 || secs > 3600) throw "time_limit_out_of_range";
      settings = { timeLimitSecs: secs };
      return { value: { ...settings } };
    }
    default:
      return null;
  }
}

/** AGR-FR-QRUT: the card of an agent that stores none. */
export function cardOf(agent: { nickname: string; title: string; card?: unknown }) {
  return (
    agent.card ?? {
      name: agent.nickname,
      description: agent.title || `Conversation agent @${agent.nickname}.`,
      edited: false,
      skills: agent.title
        ? [{ name: agent.title.slice(0, 60), description: agent.title.slice(0, 200) }]
        : [],
    }
  );
}
