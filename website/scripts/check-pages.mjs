/** DOC-FR-IKZR: the check of the pages. Run with `pnpm check`. */
import { pathToFileURL } from "node:url";
import { SECTIONS } from "../src/data/nav.mjs";
import { readPages, readSpecs } from "./pages.mjs";

/** The path of a page below the content folder, with no extension. */
const idOf = (page) => page.path.replace(/^.*content\/docs\//, "").replace(/\.mdx?$/, "");

/**
 * Each fault of `page`, in words. `codes` holds each specification code, and
 * `listed` each page of the navigation (DOC-FR-YCUF). Pure.
 */
export function faultsOf(page, codes, listed) {
  const faults = [];
  const { title, description, specs } = page.data;
  if (!listed.has(idOf(page)) && idOf(page) !== "index") faults.push("in no section of src/data/nav.mjs");
  if (typeof description !== "string" || description.trim() === "") faults.push("no description");
  if (!Array.isArray(specs)) faults.push("no specs");
  else for (const code of specs) if (!codes.has(code)) faults.push(`unknown specification ${code}`);
  for (const id of new Set(`${title} ${description} ${page.body}`.match(/\b[A-Z]{3}-(?:FR|TS)-[0-9A-Z]+\b/g) ?? [])) {
    faults.push(`requirement ID ${id} in the text`);
  }
  return faults;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const codes = new Set(readSpecs().map((spec) => spec.code));
  const listed = new Set(SECTIONS.flatMap(([, pages]) => pages));
  const pages = readPages();
  const faults = pages.flatMap((page) => faultsOf(page, codes, listed).map((fault) => `${page.path}: ${fault}`));
  for (const fault of faults) console.error(fault);
  console.log(`${pages.length} pages, ${faults.length} faults`);
  process.exitCode = faults.length > 0 ? 1 : 0;
}
