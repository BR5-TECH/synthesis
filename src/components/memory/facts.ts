/**
 * Who stands behind a memory entry, in words (`MMU-memory-ui.md` MMU-FR-HESF,
 * MMU-FR-GFME, MMU-FR-NKTV). The rules of the trust are the backend's.
 */
import type { Actor, MemoryPerson, RecalledEntry } from "../../types";
import { MEMORY_KINDS } from "../memoryKinds";

const DAY = { day: "numeric", month: "short", year: "numeric" } as const;
export const dayOf = (at: string) => new Date(at).toLocaleDateString(undefined, DAY);

/** A piece of a line. A name stands out from the words around it. */
export type Piece = string | { name: string };

const NOT_RECORDED = "not recorded";

/**
 * The id of the person who works here now (ACI-FR-TMRM): a name is never compared. `local`
 * with no GitHub token, and null while nobody can tell.
 */
export type Present = string | null;

export const LOCAL = "local";

export function isPresent(actor: Actor, present: Present): boolean {
  return actor.kind === "person" && !actor.claimed && actor.id === present;
}

/** MMU-FR-GFME. `Me` stays the name of the local participant. */
function nameOf(actor: Actor, present: Present): string {
  return isPresent(actor, present) && present !== LOCAL ? "you" : actor.name;
}

/** `ann`, `ann and ben`, `ann, ben, and eve`. */
function names(people: readonly MemoryPerson[], present: Present): Piece[] {
  return people.flatMap(({ actor }, at): Piece[] => {
    const name = { name: nameOf(actor, present) };
    if (at === 0) return [name];
    const last = at === people.length - 1;
    return [last ? (people.length > 2 ? ", and " : " and ") : ", ", name];
  });
}

const newest = (people: readonly MemoryPerson[]) =>
  people.reduce((last, { at }) => (at > last ? at : last), "");

function pageOf({ entry }: RecalledEntry): string | null {
  const page = entry.sources.find((source) => source.kind === "url");
  if (!page) return null;
  try {
    return new URL(page.ref).hostname;
  } catch {
    return page.ref;
  }
}

/** The sentences of the line of facts. */
export function factsOf(recalled: RecalledEntry, present: Present): Piece[][] {
  const { entry, checked } = recalled;
  const { people, writer, imported } = entry;
  const lines: Piece[][] = [];
  const day = (at: string) => ` on ${dayOf(at)}`;
  if (imported) {
    // MMU-FR-NKTV.
    const by: Piece = imported.by ? { name: nameOf(imported.by, present) } : NOT_RECORDED;
    lines.push(["From an import by ", by, day(imported.at)]);
    if (people.length > 0) lines.push(["The file names ", ...names(people, present), " as its source"]);
  } else {
    const verb = entry.kind === "decision" ? "Decided by " : "From ";
    const page = pageOf(recalled);
    const said = people.length > 0 ? dayOf(newest(people)) : null;
    const byHand = writer?.actor?.kind === "person";
    if (said) lines.push([verb, ...names(people, present), ` on ${said}`]);
    else if (page) lines.push([`From ${page}`]);
    else if (entry.kind === "decision" && !byHand) lines.push([`Decided by: ${NOT_RECORDED}`]);
    // The day is the one of the words before it, in the usual case.
    const saved = writer && dayOf(writer.at) !== said ? day(writer.at) : "";
    const actor: Piece = writer?.actor ? { name: nameOf(writer.actor, present) } : NOT_RECORDED;
    lines.push(["Saved by ", actor, saved]);
  }
  if (checked) lines.push(["Checked by ", { name: nameOf(checked.actor, present) }, day(checked.at)]);
  else lines.push(["Not checked"]);
  return lines;
}

/** MMU-FR-NKTV: what a file says of an entry, for the preview of an import. */
export function claimWords(
  kind: keyof typeof MEMORY_KINDS,
  type: string,
  people: readonly MemoryPerson[],
  writer: Actor | null,
): string {
  const parts = [
    type.toLowerCase() === kind ? MEMORY_KINDS[kind] : `${MEMORY_KINDS[kind]} with the type ${type}`,
    people.length > 0 && `by ${people.map(({ actor }) => actor.name).join(", ")}`,
    writer && `saved by ${writer.name}`,
  ];
  return parts.filter(Boolean).join(", ");
}
