/**
 * The link entries of a ticket (`HLI-hld-index.md` HLI-FR-MCVE, HLI-FR-BTMZ)
 * and the HLD mark of an item (`CRA-task-approval.md` CRA-FR-VKDE).
 *
 * The backend resolves links with the same rule. `hldLinks.cases.json` tests
 * both sides.
 */

/** HLI-FR-MCVE: the first parts of names of common standards, which are no requirement IDs. */
const STANDARDS = new Set("AES CVE ECMA GPT HTTP IEEE ISO MD RFC RSA SHA TLS UTC UTF".split(" "));

/** HLI-FR-MCVE: whether `token` is a requirement ID. */
export function isRequirementId(token: string): boolean {
  const parts = token.split(/[-.]/);
  if (!/^[A-Z]/.test(token) || !token.includes("-") || !parts.every((p) => /^[A-Za-z0-9]+$/.test(p))) return false;
  if (STANDARDS.has(parts[0])) return false;
  return /^[A-Z]{3}-FR-[A-Z]{4}$/.test(token) || /[0-9][a-z]?$/.test(parts[parts.length - 1]);
}

/** The IDs of `list`, where each entry of it between `,` is one, else null. */
function idList(list: string): string[] | null {
  const ids = list
    .trim()
    .replace(/\.+$/, "")
    .split(",")
    .map((id) => id.trim().replace(/^`+|`+$/g, ""));
  return ids.every(isRequirementId) ? ids : null;
}

/** HLI-FR-BTMZ: a name, a list of IDs, or a name, `:`, and a list of IDs. */
export function refsOf(entry: string): { name: string | null; ids: string[] } {
  const text = entry.trim();
  if (text === "") return { name: null, ids: [] };
  const ids = idList(text);
  if (ids) return { name: null, ids };
  const colon = text.lastIndexOf(":");
  const name = colon < 0 ? "" : text.slice(0, colon).trim();
  const listed = name === "" ? null : idList(text.slice(colon + 1));
  return listed ? { name, ids: listed } : { name: text, ids: [] };
}

/** Each part that the link entries of an item name, once. */
export function linkedNames(entries: readonly string[]): string[] {
  const out = new Set<string>();
  for (const entry of entries) {
    const { name, ids } = refsOf(entry);
    if (name !== null) out.add(name);
    for (const id of ids) out.add(id);
  }
  return [...out];
}

/** HLI-FR-DNWK: a name as two names are compared. */
export function normalizedName(name: string): string {
  return name.replace(/[*_`]/g, "").trim().split(/\s+/).join(" ").replace(/\.+$/, "").trimEnd().toLowerCase();
}

/** Whether the link entries of an item name the part `part`. */
export function linksPart(entries: readonly string[], part: string): boolean {
  const wanted = normalizedName(part);
  return linkedNames(entries).some((name) => normalizedName(name) === wanted);
}

/** CRA-FR-VKDE: the requirement IDs of the links of an item, or "" where they have none. */
export function hldMark(entries: readonly string[]): string {
  return [...new Set(entries.flatMap((entry) => refsOf(entry).ids))].join(", ");
}
