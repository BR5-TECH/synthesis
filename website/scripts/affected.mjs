/** DOC-FR-CMYH: the pages that a change can affect. Run with `pnpm affected <revision>`. */
import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import { readPages, readSpecs, REPO } from "./pages.mjs";

/**
 * The pages to read again, each with its changed specifications, and the changed
 * specifications that no page names. Pure.
 */
export function affectedBy(changedPaths, specs, pages) {
  const changed = new Set(changedPaths);
  const codes = specs.filter((spec) => changed.has(spec.path)).map((spec) => spec.code);
  const named = new Set(pages.flatMap((page) => page.data.specs ?? []));
  return {
    pages: pages
      .map((page) => ({ path: page.path, codes: codes.filter((code) => page.data.specs?.includes(code)) }))
      .filter((page) => page.codes.length > 0),
    unnamed: specs.filter((spec) => codes.includes(spec.code) && !named.has(spec.code)),
  };
}

/** What changed since `base`, the files that are not committed included. */
function changedSince(base) {
  const git = (...args) => execFileSync("git", args, { cwd: REPO, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).split("\n").filter(Boolean);
  const from = git("merge-base", base, "HEAD")[0];
  return [...git("diff", "--name-only", from), ...git("ls-files", "--others", "--exclude-standard")];
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const base = process.argv[2] ?? "origin/main";
  let changed;
  try {
    changed = changedSince(base);
  } catch {
    console.error(`Git does not know the revision ${base}. Fetch it, or name another one: pnpm affected <revision>`);
    process.exit(1);
  }
  const { pages, unnamed } = affectedBy(changed, readSpecs(), readPages());
  console.log(`Pages to read again since ${base}: ${pages.length}`);
  for (const page of pages) console.log(`  ${page.path}  (${page.codes.join(", ")})`);
  console.log(`Changed specifications that no page names: ${unnamed.length}`);
  for (const spec of unnamed) console.log(`  ${spec.code}  ${spec.path}`);
}
