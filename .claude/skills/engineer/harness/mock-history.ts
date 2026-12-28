/*
 * The History viewer stand-in (HIS-history.md), for UI auditing only.
 *
 * With no flag, each artifact has four versions. Flags:
 *
 *   ?noVersions        the artifact has no version (HVW-FR-QWNB)
 *   ?cutVersions       the list is truncated (HVW-FR-TGLP)
 *   ?unreadVersions    the walk read only the newest commits (HVW-FR-TGLP)
 *   ?historyFails=X    every read rejects with X, for example
 *                      `not a git repository`
 *   ?restoreFails=X    the restore rejects with X, for example
 *                      `uncommitted_changes`
 */
const hash = (n: number) => `${n}${"e3f1a2b7c".repeat(5)}`.slice(0, 40);

const TEXTS = [
  "# Refunds\n\nA refund can cover a part of a payment.\n\nTwo people cannot refund the same amount.\n\n- Reserve the amount first.\n- Then send the refund.\n",
  "# Refunds\n\nA refund can cover a part of a payment.\n\n- Reserve the amount first.\n",
  "# Refunds\n\nA refund covers the whole payment.\n",
];

export function historyInvoke(
  cmd: string,
  args: Record<string, unknown>,
  flag: (name: string) => string | null,
  flowBody: string,
): unknown {
  const id = String(args.entityId ?? "");
  const old = id.replace(/^.*\//, "docs/archive/2026/");
  const version = (n: number, message: string, author: string, status: string, path = id) => ({
    hash: hash(n),
    shortHash: hash(n).slice(0, 7),
    commitMessage: message,
    author,
    timestamp: 1_798_000_000 - n * 40_000,
    path,
    status,
    isCurrent: n === 1,
  });
  const versions = [
    version(1, "Reserve the amount before a refund, so that two people cannot refund the same payment at the same time", "Kira", "modified"),
    version(2, "Move the payment documents", "Kira", "renamed"),
    version(3, "Allow a refund in parts", "Mara", "modified", old),
    version(4, "Add the refund document", "Mara", "added", old),
  ];
  const fail = flag("historyFails");
  switch (cmd) {
    case "list_versions_for_entity":
      if (fail) throw fail;
      if (flag("noVersions") !== null) return { versions: [], truncated: false, unread: false, branch: "feature/partial-refunds" };
      return { versions, truncated: flag("cutVersions") !== null, unread: flag("unreadVersions") !== null, branch: "feature/partial-refunds" };
    case "load_version_detail": {
      if (fail) throw fail;
      const at = versions.findIndex((v) => v.hash === args.versionHash);
      // eslint-disable-next-line no-throw-literal
      if (at < 0) throw "unknown_version";
      const isFlow = id.includes(".flow");
      const text = (n: number) => (isFlow ? flowBody.replace(/"name": "/, `"name": "v${4 - n} `) : TEXTS[Math.min(n, 2)]);
      const to = String(args.compareTo ?? "previous");
      const other = to === "previous" ? at + 1 : versions.findIndex((v) => v.hash === to);
      const otherIsNewer = to === "current" || (to !== "previous" && other < at);
      const side = to === "current" ? text(0) : other < versions.length ? text(other) : null;
      const own = text(at);
      return {
        kind: isFlow ? "flow" : "text",
        version: versions[at],
        ...(to !== "current" && versions[other] ? { other: versions[other] } : {}),
        otherIsNewer,
        revisions: otherIsNewer
          ? { old: own, new: side, isBinary: false }
          : { old: side, new: own, isBinary: false },
        ...(isFlow ? { body: own, references: [] } : {}),
      };
    }
    case "restore_version": {
      const refused = flag("restoreFails");
      if (refused) throw refused;
      return { commitId: hash(9), shortId: hash(9).slice(0, 7) };
    }
    default:
      return undefined;
  }
}
