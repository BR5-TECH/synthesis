/**
 * The check of the built site, the last step of `pnpm build`. The link check of
 * Starlight reads the links of the pages, and not those of the components.
 *
 * - Each link and each file of a page is below the base path and exists
 *   (DOC-FR-AFOT, DOC-FR-BZKE).
 * - No page loads a file from another host (DOC-FR-RMXD).
 * - No page shows a requirement ID (DOC-FR-HDWO).
 */
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { REPO } from "./pages.mjs";

const DIST = join(REPO, "website/dist");
const BASE = "/synthesis/";
const faults = new Set();
const files = readdirSync(DIST, { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile())
  .map((entry) => join(entry.parentPath, entry.name));

const isThere = (url) => {
  const path = decodeURI(url.replace(/[?#].*$/, "")).slice(BASE.length);
  return existsSync(join(DIST, path.endsWith("/") || path === "" ? `${path}index.html` : path));
};

const pages = files.filter((file) => file.endsWith(".html"));
for (const file of pages) {
  const name = relative(DIST, file);
  const html = readFileSync(file, "utf8");
  for (const [, tag, attributes] of html.matchAll(/<(a|link|script|img|source|iframe|video|audio)\b([^>]*)>/g)) {
    const url = /\b(?:href|src)="([^"]*)"/.exec(attributes)?.[1];
    if (url === undefined || /^(#|data:|mailto:)/.test(url)) continue;
    // The address of the page itself and of the site map are names, not files.
    if (tag === "link" && /rel="(canonical|sitemap|alternate)"/.test(attributes)) continue;
    if (/^(https?:)?\/\//.test(url)) {
      if (tag !== "a") faults.add(`${name}: ${tag} loads ${url} from another host`);
    } else if (!`${url}/`.startsWith(BASE)) faults.add(`${name}: ${url} is not below ${BASE}`);
    else if (!isThere(url === BASE.slice(0, -1) ? BASE : url)) faults.add(`${name}: ${url} does not exist`);
  }
  const text = html.replace(/<(script|style)\b[\s\S]*?<\/\1>/g, "");
  for (const [id] of text.matchAll(/\b[A-Z]{3}-FR-[0-9A-Z]+\b/g)) faults.add(`${name}: requirement ID ${id} in the text`);
}
for (const file of files.filter((path) => path.endsWith(".css"))) {
  for (const [, url] of readFileSync(file, "utf8").matchAll(/(?:url\(|@import\s+)["']?((?:https?:)?\/\/[^"')\s]+)/g)) {
    faults.add(`${relative(DIST, file)}: loads ${url} from another host`);
  }
}

for (const fault of faults) console.error(fault);
console.log(`${pages.length} built pages, ${faults.size} faults`);
process.exitCode = faults.size > 0 || pages.length === 0 ? 1 : 0;
