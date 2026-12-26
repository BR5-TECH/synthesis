import { readStylesheet } from "./readStylesheet";

/**
 * A small, strict reader for asserting against the real stylesheets.
 *
 * Vitest runs with `css: false`, so jsdom never applies a stylesheet: the DOM a
 * component test inspects is identical whether a rule is present, absent, or
 * overridden. Every guard written against this reader was found by driving the
 * real app in a browser, and every one would have shipped again — silently,
 * with a green suite — without an assertion at the source.
 *
 * The parser is deliberately small and strict. It reads declaration blocks by
 * selector; anything it cannot find fails rather than passing vacuously, since
 * a guard that quietly stops matching is worse than no guard.
 */
export function sheet(name: string): string {
  // Comments are stripped so a rule quoted in prose cannot satisfy a guard.
  return readStylesheet(name).replace(/\/\*[\s\S]*?\*\//g, "");
}

/** The parts of `list` between the commas that stand in no parentheses. */
function topLevelParts(list: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let from = 0;
  for (let at = 0; at < list.length; at += 1) {
    if (list[at] === "(") depth += 1;
    else if (list[at] === ")") depth -= 1;
    else if (list[at] === "," && depth === 0) {
      parts.push(list.slice(from, at));
      from = at + 1;
    }
  }
  parts.push(list.slice(from));
  return parts;
}

/** `selector` with each `:is(a, b)` written out: one selector for each choice. */
function writeOut(selector: string): string[] {
  const start = selector.indexOf(":is(");
  if (start < 0) return [selector];
  let depth = 0;
  let end = start + 3;
  for (; end < selector.length; end += 1) {
    if (selector[end] === "(") depth += 1;
    else if (selector[end] === ")" && --depth === 0) break;
  }
  const before = selector.slice(0, start);
  const after = selector.slice(end + 1);
  return topLevelParts(selector.slice(start + 4, end)).flatMap((choice) => writeOut(`${before}${choice.trim()}${after}`));
}

/**
 * The selectors of a rule, as the browser splits them: a comma inside
 * parentheses splits nothing, and `:is()` stands for each of its choices.
 */
export function selectorsOf(prelude: string): string[] {
  return topLevelParts(prelude)
    .map((s) => s.trim().replace(/\s+/g, " "))
    .flatMap(writeOut);
}

/**
 * Every declaration block whose selector list contains `selector` exactly.
 * Returns one entry per rule, so a class defined twice is visible as two.
 */
export function blocksFor(css: string, selector: string): string[] {
  const out: string[] = [];
  for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selectors = selectorsOf(m[1]);
    if (selectors.includes(selector)) out.push(m[2]);
  }
  return out;
}

/**
 * The value of `prop` in a block, or null when the block does not set it.
 *
 * The *last* occurrence, because that is the one the cascade takes. Reading the
 * first would un-guard every assertion against the commonest way a rule is
 * undone: appending the old declaration to the end of the block, which is what
 * a merge-conflict resolution and a "just add the line" edit both do.
 */
export function decl(block: string, prop: string): string | null {
  const found = [
    ...block.matchAll(new RegExp(`(?:^|;)\\s*${prop}\\s*:\\s*([^;]+)`, "gi")),
  ];
  return found.length === 0 ? null : found[found.length - 1][1].trim();
}

/** Every `z-index` declared on a rule whose selector starts with `prefix`. */
export function layersOf(css: string, prefix: RegExp): number[] {
  const out: number[] = [];
  for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selectors = selectorsOf(m[1]);
    if (!selectors.some((s) => prefix.test(s))) continue;
    const z = decl(m[2], "z-index");
    if (z !== null && z !== "auto") out.push(Number(z));
  }
  return out;
}
