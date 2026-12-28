/** Reads the pages of the site and the codes of the specifications. */
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { parse } from "yaml";

export const REPO = fileURLToPath(new URL("../..", import.meta.url));
export const PAGES = join(REPO, "website/src/content/docs");

const filesBelow = (dir) =>
  readdirSync(dir, { withFileTypes: true, recursive: true })
    .filter((entry) => entry.isFile())
    .map((entry) => join(entry.parentPath, entry.name));

/** The frontmatter and the body of one page. Pure. */
export function parsePage(path, text) {
  const match = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(text);
  return { path, data: match ? (parse(match[1]) ?? {}) : {}, body: match ? match[2] : text };
}

export const readPages = () =>
  filesBelow(PAGES)
    .filter((file) => /\.mdx?$/.test(file))
    .sort()
    .map((file) => parsePage(relative(REPO, file), readFileSync(file, "utf8")));

/** Each specification: its code and its path in the repository. */
export const readSpecs = () =>
  filesBelow(join(REPO, "specifications"))
    .filter((file) => file.endsWith(".md"))
    .flatMap((file) => {
      const code = /^\*\*Spec code:\*\* `([A-Z]{3})`/m.exec(readFileSync(file, "utf8"))?.[1];
      return code && code !== "XXX" ? [{ code, path: relative(REPO, file) }] : [];
    });
