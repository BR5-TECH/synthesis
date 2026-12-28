/** DOC-FR-IKZR: the check of the pages. Run with `pnpm check`. */
import { pathToFileURL } from "node:url";
import { readPages, readSpecs } from "./pages.mjs";

/** Each fault of `page`, in words. `codes` holds each specification code. Pure. */
export function faultsOf(page, codes) {
  const faults = [];
  const { description, specs } = page.data;
  if (typeof description !== "string" || description.trim() === "") faults.push("no description");
  if (!Array.isArray(specs)) faults.push("no specs");
  else for (const code of specs) if (!codes.has(code)) faults.push(`unknown specification ${code}`);
  for (const id of new Set(page.body.match(/\b[A-Z]{3}-(?:FR|TS)-[0-9A-Z]+\b/g) ?? [])) {
    faults.push(`requirement ID ${id} in the text`);
  }
  return faults;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const codes = new Set(readSpecs().map((spec) => spec.code));
  const pages = readPages();
  const faults = pages.flatMap((page) => faultsOf(page, codes).map((fault) => `${page.path}: ${fault}`));
  for (const fault of faults) console.error(fault);
  console.log(`${pages.length} pages, ${faults.length} faults`);
  process.exitCode = faults.length > 0 ? 1 : 0;
}
