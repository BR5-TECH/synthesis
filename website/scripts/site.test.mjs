import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";
import { affectedBy } from "./affected.mjs";
import { faultsOf } from "./check-pages.mjs";
import { parsePage, readPages, REPO } from "./pages.mjs";
import { SHOTS } from "./shots/list.mjs";
import { MOVED } from "../src/data/nav.mjs";
import { settingsModel } from "../src/data/settingsModel.mjs";

const page = (front, body = "Text.", id = "start/a") => parsePage(`website/src/content/docs/${id}.mdx`, `---\n${front}\n---\n\n${body}\n`);

test("DOC-FR-IKZR, DOC-FR-YCUF: the page check names each fault", () => {
  const codes = new Set(["DRP"]);
  const listed = new Set(["start/a"]);
  for (const [front, body, faults] of [
    ["description: D\nspecs: [DRP]", "Text.", []],
    ["description: D\nspecs: []", "Text.", []],
    ["specs: [DRP]", "Text.", ["no description"]],
    ["description: See DRP-FR-01\nspecs: []", "Text.", ["DRP-FR-01"]],
    ["description: D", "Text.", ["no specs"]],
    ["description: D\nspecs: [ZZZ]", "Text.", ["unknown specification ZZZ"]],
    ["description: D\nspecs: []", "See DRP-FR-01 and DRP-FR-QJZM.", ["DRP-FR-01", "DRP-FR-QJZM"]],
  ]) {
    const found = faultsOf(page(front, body), codes, listed);
    assert.equal(found.length, faults.length, `${front}: ${found}`);
    faults.forEach((fault, i) => assert.ok(found[i].includes(fault), `${front}: ${found}`));
  }
  const good = "description: D\nspecs: []";
  assert.deepEqual(faultsOf(page(good, "Text.", "index"), codes, listed), []);
  assert.deepEqual(faultsOf(page(good, "Text.", "start/b"), codes, listed), ["in no section of src/data/nav.mjs"]);
});

test("DOC-FR-RNKH: the old address of a page that moved leads to a page, and is free", () => {
  const ids = new Set(readPages().map(({ path }) => path.replace(/^.*content\/docs\/|\.mdx?$/g, "")));
  for (const [from, to] of MOVED) assert.deepEqual([ids.has(from), ids.has(to)], [false, true], `${from} -> ${to}`);
});

test("DOC-FR-CMYH: the affected pages and the specifications that no page names", () => {
  const specs = ["DRP", "GIT", "LOG"].map((code) => ({ code, path: `specifications/ui/${code}.md` }));
  const pages = [
    { path: "one", data: { specs: ["DRP", "GIT"] } },
    { path: "two", data: { specs: ["GIT"] } },
    { path: "three", data: {} },
  ];
  assert.deepEqual(affectedBy(["specifications/ui/DRP.md", "specifications/ui/LOG.md", "src/a.ts"], specs, pages), {
    pages: [{ path: "one", codes: ["DRP"] }],
    unnamed: [specs[2]],
  });
});

test("DOC-FR-SUGC, DOC-FR-PLMX: each setting has one text, from the catalog or from the site", () => {
  const section = (scope, settings) => ({ scope, section: "s", label: `S ${scope}`, sentence: "Says.", settings });
  const topics = (settings, more = []) => [
    { key: "t", label: "T", sections: [section("global", settings), section("project", more)] },
  ];
  const noted = { item: "a", label: "A", note: "Note." };
  const bare = { item: "b", label: "B", when: { text: "Shown while A." } };
  const shown = { sentence: "Says.", words: "" };
  assert.deepEqual(settingsModel(topics([noted, bare], [noted]), { "global/s/b": "Text." }), [
    {
      id: "t",
      label: "T",
      sections: [
        {
          ...shown,
          id: "global-s",
          label: "S global",
          scope: "For all projects on this computer",
          settings: [
            { label: "A", text: "Note.", words: "" },
            { label: "B", text: "Text. Shown while A.", words: "" },
          ],
        },
        {
          ...shown,
          id: "project-s",
          label: "S project",
          scope: "For this project",
          settings: [{ label: "A", text: "Note.", words: "" }],
        },
      ],
    },
  ]);
  assert.throws(() => settingsModel(topics([bare]), {}), /Add a text.*global\/s\/b/);
  assert.throws(() => settingsModel(topics([noted]), { "global/s/a": "Text." }), /Remove.*global\/s\/a/);
  assert.throws(() => settingsModel(topics([noted]), { "global/s/z": "Text." }), /Remove.*global\/s\/z/);
});

test("the colours of the site are the colours of the application", () => {
  // The dark block comes second in both files.
  const blocks = (path) => {
    const css = readFileSync(join(REPO, path), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
    const dark = css.search(/\[data-theme="dark"\]\s*\{/);
    return [css.slice(css.indexOf('[data-theme="light"]'), dark), css.slice(dark)];
  };
  const valuesOf = (css) => new Map([...css.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
  const app = blocks("src/styles/colors_and_type.css").map(valuesOf);
  blocks("website/src/styles/tokens.css").forEach((css, i) => {
    const site = valuesOf(css);
    assert.ok(site.size > 20);
    for (const [name, value] of site) assert.equal(value, app[i].get(name), name);
  });
});

test("DOC-FR-DRJV: the pictures are those of the list, each in both themes", () => {
  const wanted = Object.keys(SHOTS).flatMap((name) => [`${name}-dark.webp`, `${name}-light.webp`]);
  assert.deepEqual(readdirSync(join(REPO, "website/src/assets/shots")).sort(), wanted.sort());
});

test("DOC-FR-GJPS: docs/ holds the HLD alone", () => {
  // Git, not the folder: a system can put a file of its own there.
  const files = execFileSync("git", ["ls-files", "docs"], { cwd: REPO, encoding: "utf8" });
  assert.equal(files.trim(), "docs/HLD.md");
});
