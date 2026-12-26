/**
 * The nodes and the edges of a Mermaid flowchart, read from its source
 * (`DCR-draft-change-review.md` DCR-FR-GNJA).
 *
 * The Mermaid library reads a source only after it loads, and only in a
 * promise. A card and a review compare two sources at once, on each render, so
 * this reads the part of the syntax that names a step: its id, its label, its
 * shape, and its edges. A source with anything that this does not know gives
 * null, and then nothing is compared (DCR-FR-ICVH). It never guesses.
 */

export interface FlowchartNode {
  id: string;
  /** The text on the step, or its id where it has none. */
  label: string;
  shape: string;
}

export interface FlowchartEdge {
  from: string;
  to: string;
  /** The line and the heads, for example `->`, with no length. */
  link: string;
  label: string;
}

export interface Flowchart {
  /** In the order of the source. */
  nodes: Map<string, FlowchartNode>;
  edges: FlowchartEdge[];
}

const HEADER = /^(?:flowchart(?:-elk)?|graph)(?:[ \t]+(?:TB|TD|BT|RL|LR|[<>^v]))?[ \t]*(?=[;\n]|$)/;

/** Statements that change no step. Each one goes to the end of its line. */
const QUIET = /^(?:direction|classDef|class|style|linkStyle|click|accTitle|accDescr)(?=[\s:]|$)[^\n;]*/;

/**
 * An id: the characters that Mermaid takes. A `-` or a `=` that can start a
 * link ends it.
 */
const ID = /^(?:[\p{L}\p{N}_!#$%'*+.`?\\/]|-(?![-.>])|=(?!=))+/u;

/** The openers of a shape, the longest first, each with the closers it takes. */
const SHAPES: readonly [open: string, closes: readonly string[], shape: string][] = [
  ["(((", [")))"], "double-circle"],
  ["((", ["))"], "circle"],
  ["([", ["])"], "stadium"],
  ["(-", ["-)"], "ellipse"],
  ["(", [")"], "rounded"],
  ["[[", ["]]"], "subroutine"],
  ["[(", [")]"], "cylinder"],
  ["[/", ["/]", "\\]"], "slope"],
  ["[\\", ["\\]", "/]"], "slope-back"],
  ["[", ["]"], "square"],
  ["{{", ["}}"], "hexagon"],
  ["{", ["}"], "diamond"],
  [">", ["]"], "flag"],
];

/** The shape of a node with no brackets, and of plain `[ ]`. */
const PLAIN = "square";

/** A link whose line is made of this mark, to its end. */
const endOf = (mark: string, start = "") => new RegExp(`${start}${mark}${mark}+[${mark}xo>]`);

/** Whole links with no text in them. */
const LINKS = [endOf("-", "^[xo<]?"), endOf("=", "^[xo<]?"), /^[xo<]?-\.+-[xo>]?/, /^~~~+/];

/** Links that hold their text: the start, and the end that closes it. */
const TEXT_LINKS: readonly [start: RegExp, end: RegExp][] = [
  [/^[xo<]?--/, endOf("-")],
  [/^[xo<]?==/, endOf("=")],
  [/^[xo<]?-\./, /\.+-[xo>]?/],
];

/** The line of a link and its heads. The number of the marks is its length alone. */
function linkForm(start: string, end: string): string {
  const line = ["~", "=", "."].find((mark) => start.includes(mark)) ?? "-";
  const tail = /^[xo<]/.exec(start)?.[0] ?? "";
  const head = /[xo>]$/.exec(end)?.[0] ?? "";
  return `${tail}${line}${head}`;
}

/** The text with no tag. The words around a tag can make a new one, so it repeats. */
function withoutTags(text: string): string {
  let rest = text;
  let before: string;
  do {
    before = rest;
    rest = rest.replace(/<\/?[a-z][^<>]*>/gi, "");
  } while (rest !== before);
  return rest;
}

/** The text of a label: no quotes, no markup, and one space between words. */
export function plainLabel(raw: string): string {
  const text = raw
    .trim()
    .replace(/^"([\s\S]*)"$/, "$1")
    .replace(/^`([\s\S]*)`$/, "$1")
    .replace(/<br\s*\/?>|\\n/gi, " ");
  return withoutTags(text)
    .replace(/[#&]quot;/g, '"')
    .replace(/[#&]lt;/g, "<")
    .replace(/[#&]gt;/g, ">")
    .replace(/[#&]amp;/g, "&")
    .replace(/\*\*(.+?)\*\*/g, "$1")
    .replace(/\s+/g, " ")
    .trim();
}

/** The source with no frontmatter, no directive, and no comment line. */
function withoutPreamble(source: string): string {
  return source
    .replace(/\r\n?/g, "\n")
    .replace(/^\s*---[ \t]*\n[\s\S]*?\n[ \t]*---[ \t]*(?=\n|$)/, "")
    .replace(/%%\{[\s\S]*?\}%%/g, "")
    .replace(/^[ \t]*%%[^\n]*$/gm, "")
    .replace(/^[ \t]*accDescr[ \t]*\{[^}]*\}/gm, "");
}

/** What a read throws where it meets a part that it does not know. */
class Unknown extends Error {}

class Reader {
  readonly nodes = new Map<string, FlowchartNode>();
  readonly edges: FlowchartEdge[] = [];
  private readonly groups = new Set<string>();
  private readonly linkIds = new Set<string>();
  private at = 0;

  constructor(private readonly text: string) {}

  read(): Flowchart {
    this.match(/^\s+/);
    this.take(HEADER);
    for (;;) {
      this.match(/^[\s;]+/);
      if (this.at >= this.text.length) break;
      this.statement();
    }
    // An edge can name a group. A group is no step.
    for (const id of this.groups) this.nodes.delete(id);
    return { nodes: this.nodes, edges: this.edges };
  }

  private rest(): string {
    return this.text.slice(this.at);
  }

  private match(pattern: RegExp): string | null {
    const found = pattern.exec(this.rest());
    if (found === null) return null;
    this.at += found[0].length;
    return found[0];
  }

  private take(pattern: RegExp): string {
    const found = this.match(pattern);
    if (found === null) throw new Unknown();
    return found;
  }

  private statement(): void {
    if (this.match(/^end(?=[\s;]|$)/) !== null) return;
    const group = this.match(/^subgraph(?=[\s;]|$)[^\n;]*/);
    if (group !== null) {
      const id = /^[^\s[("]+/.exec(group.slice("subgraph".length).trim())?.[0];
      if (id) this.groups.add(id);
      return;
    }
    if (this.match(QUIET) !== null) return;
    // `e1@{ animate: true }` sets a property of a link that has an id.
    const property = /^([^\s@]+)@\{[^}]*\}/.exec(this.rest());
    if (property && this.linkIds.has(property[1])) {
      this.at += property[0].length;
      return;
    }
    let from = this.group();
    for (;;) {
      this.match(/^[ \t]+/);
      if (/^(?:[\n;]|$)/.test(this.rest())) return;
      const link = this.link();
      this.match(/^\s+/);
      const to = this.group();
      for (const a of from) for (const b of to) this.edges.push({ from: a, to: b, ...link });
      from = to;
    }
  }

  /** `A & B`: the nodes that a link starts or ends at. */
  private group(): string[] {
    const ids = [this.node()];
    while (this.match(/^\s*&\s*/) !== null) ids.push(this.node());
    return ids;
  }

  private node(): string {
    const id = this.take(ID);
    const found = this.shape();
    const known = this.nodes.get(id) ?? { id, label: id, shape: PLAIN };
    this.nodes.set(id, {
      id,
      label: found?.label ?? known.label,
      shape: found?.shape ?? known.shape,
    });
    this.match(/^:::[\w-]+(?:,[\w-]+)*/);
    return id;
  }

  private shape(): { label?: string; shape?: string } | null {
    if (this.rest().startsWith("@{")) {
      const block = this.take(/^@\{(?:"[^"]*"|[^"}])*\}/);
      const shape = /\bshape\s*:\s*"?([\w-]+)/.exec(block)?.[1];
      const label = /\blabel\s*:\s*("[^"]*"|'[^']*'|[^,}\n]+)/.exec(block)?.[1];
      return {
        ...(shape ? { shape } : {}),
        ...(label ? { label: plainLabel(label.replace(/^'([\s\S]*)'$/, "$1")) } : {}),
      };
    }
    const opener = SHAPES.find(([open]) => this.rest().startsWith(open));
    if (!opener) return null;
    const [open, closes, name] = opener;
    this.at += open.length;
    const quoted = this.match(/^\s*"[^"]*"\s*/);
    const end = closes
      .map((close) => ({ close, index: this.rest().indexOf(close) }))
      .filter(({ index }) => (quoted === null ? index >= 0 : index === 0))
      .sort((a, b) => a.index - b.index)[0];
    if (!end) throw new Unknown();
    const label = plainLabel(quoted ?? this.rest().slice(0, end.index));
    this.at += end.index + end.close.length;
    // A slope has two closers, and each one is a shape of its own.
    return { label, shape: closes.length > 1 ? `${name}${end.close}` : name };
  }

  private link(): { link: string; label: string } {
    const id = this.match(/^[^\s@"]+@(?=[xo<]?(?:--|-\.|==|~~))/);
    if (id !== null) this.linkIds.add(id.slice(0, -1));
    for (const pattern of LINKS) {
      const whole = this.match(pattern);
      if (whole === null) continue;
      const label = this.match(/^[ \t]*\|[^|]*\|/);
      return { link: linkForm(whole, whole), label: label ? plainLabel(label.trim().slice(1, -1)) : "" };
    }
    for (const [start, end] of TEXT_LINKS) {
      const open = this.match(start);
      if (open === null) continue;
      const line = this.rest();
      const close = end.exec(line);
      if (close === null || line.slice(0, close.index).includes("\n")) throw new Unknown();
      this.at += close.index + close[0].length;
      return { link: linkForm(open, close[0]), label: plainLabel(line.slice(0, close.index)) };
    }
    throw new Unknown();
  }
}

/** The steps of a flowchart source, or null for another diagram or an unknown form. */
export function readFlowchart(source: string): Flowchart | null {
  try {
    return new Reader(withoutPreamble(source)).read();
  } catch (error) {
    if (error instanceof Unknown) return null;
    throw error;
  }
}

/** The title that a Mermaid source gives its diagram, if it has one. */
export function mermaidTitle(source: string): string | null {
  const front = /^\s*---[ \t]*\r?\n([\s\S]*?)\r?\n[ \t]*---/.exec(source)?.[1];
  const title =
    (front && /^[ \t]*title[ \t]*:[ \t]*(.+)$/m.exec(front)?.[1]) ||
    /^[ \t]*accTitle[ \t]*:[ \t]*(.+)$/m.exec(source)?.[1];
  const plain = title ? plainLabel(title.replace(/^'([\s\S]*)'$/, "$1")) : "";
  return plain === "" ? null : plain;
}
