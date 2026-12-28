import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";
import { affectedBy } from "./affected.mjs";
import { faultsOf } from "./check-pages.mjs";
import { parsePage, REPO } from "./pages.mjs";
import { settingsModel } from "../src/data/settingsModel.mjs";

const page = (front, body = "Text.") => parsePage("a.mdx", `---\n${front}\n---\n\n${body}\n`);

test("DOC-FR-IKZR: the page check names each fault", () => {
  const codes = new Set(["DRP"]);
  for (const [front, body, faults] of [
    ["description: D\nspecs: [DRP]", "Text.", []],
    ["description: D\nspecs: []", "Text.", []],
    ["specs: [DRP]", "Text.", ["no description"]],
    ["description: D", "Text.", ["no specs"]],
    ["description: D\nspecs: [ZZZ]", "Text.", ["unknown specification ZZZ"]],
    ["description: D\nspecs: []", "See DRP-FR-01 and DRP-FR-QJZM.", ["DRP-FR-01", "DRP-FR-QJZM"]],
  ]) {
    const found = faultsOf(page(front, body), codes);
    assert.equal(found.length, faults.length, `${front}: ${found}`);
    faults.forEach((fault, i) => assert.ok(found[i].includes(fault), `${front}: ${found}`));
  }
  assert.deepEqual(faultsOf(parsePage("b.mdx", "No frontmatter."), codes), ["no description", "no specs"]);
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
  assert.deepEqual(affectedBy(["src/a.ts"], specs, pages), { pages: [], unnamed: [] });
});

test("DOC-FR-PLMX: each setting has one text, from the catalog or from the site", () => {
  const topics = (settings) => [
    { key: "t", label: "T", sections: [{ scope: "global", section: "s", label: "S", sentence: "", settings }] },
  ];
  const noted = { item: "a", label: "A", note: "Note." };
  const bare = { item: "b", label: "B", when: { text: "Shown while A." } };
  const model = settingsModel(topics([noted, bare]), { "global/s/b": "Text." });
  assert.deepEqual(
    model[0].sections[0].settings.map((setting) => setting.text),
    ["Note.", "Text. Shown while A."],
  );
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
