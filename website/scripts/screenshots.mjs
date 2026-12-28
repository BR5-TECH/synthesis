/**
 * DOC-FR-WETK: take the screenshots of the site. `pnpm shots` takes each one, and
 * `pnpm shots change runs` takes these ones. It needs the packages of the root
 * project (`pnpm install` there) and Chromium (`pnpm exec playwright install
 * chromium` here).
 */
import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "playwright";
import sharp from "sharp";
import { REPO } from "./pages.mjs";
import { SHOTS } from "./shots/list.mjs";

const PORT = 5197;
const OUT = join(REPO, "website/src/assets/shots");

async function startHarness() {
  const server = spawn(
    "pnpm",
    ["exec", "vite", "--config", "website/scripts/shots/vite.config.ts", "--port", String(PORT), "--strictPort"],
    { cwd: REPO, stdio: ["ignore", "ignore", "inherit"], detached: true },
  );
  const stop = () => {
    try {
      process.kill(-server.pid);
    } catch {
      // It ended before.
    }
  };
  let ended = false;
  server.on("exit", () => (ended = true));
  for (let i = 0; i < 100; i += 1) {
    if (ended) throw new Error(`The harness did not start. Is port ${PORT} in use?`);
    const answer = await fetch(`http://localhost:${PORT}`).catch(() => null);
    if (answer?.ok) return stop;
    await new Promise((done) => setTimeout(done, 200));
  }
  stop();
  throw new Error("The harness did not answer.");
}

/** One picture, at two device pixels for one CSS pixel. */
async function take(browser, name, shot, theme) {
  const page = await browser.newPage({
    viewport: { width: shot.width ?? 1280, height: shot.height ?? 760 },
    deviceScaleFactor: 2,
    colorScheme: theme,
    reducedMotion: "reduce",
  });
  page.setDefaultTimeout(10_000);
  try {
    const query = new URLSearchParams({ ...shot.query, theme });
    await page.goto(`http://localhost:${PORT}/?${query}`);
    const part = await shot.steps(page);
    await page.waitForTimeout(400);
    const png = await (part ?? page).screenshot({ animations: "disabled", caret: "hide" });
    await sharp(png).webp({ quality: 86 }).toFile(join(OUT, `${name}-${theme}.webp`));
  } finally {
    await page.close();
  }
}

const asked = process.argv.slice(2);
const unknown = asked.filter((name) => !(name in SHOTS));
if (unknown.length > 0) throw new Error(`No such screenshot: ${unknown.join(", ")}`);
mkdirSync(OUT, { recursive: true });
const stop = await startHarness();
const browser = await chromium.launch();
let failed = 0;
try {
  for (const name of asked.length > 0 ? asked : Object.keys(SHOTS)) {
    for (const theme of ["light", "dark"]) {
      try {
        await take(browser, name, SHOTS[name], theme);
        console.log(`${name}, ${theme}`);
      } catch (error) {
        failed += 1;
        console.error(`${name}, ${theme}: ${error.message.split("\n")[0]}`);
      }
    }
  }
} finally {
  await browser.close();
  stop();
}
process.exitCode = failed > 0 ? 1 : 0;
