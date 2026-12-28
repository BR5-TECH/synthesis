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
/** The time in each picture, so that "2 hours ago" is the same each time. */
const NOW = new Date("2026-12-28T10:30:00Z");

async function startHarness() {
  // Another server on this port would give pictures of another user interface.
  if (await fetch(`http://localhost:${PORT}`).catch(() => null)) {
    throw new Error(`Port ${PORT} is in use. Stop the server there, and try again.`);
  }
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
  // The server has a process group of its own, so Ctrl+C does not reach it.
  for (const signal of ["SIGINT", "SIGTERM"]) {
    process.once(signal, () => {
      stop();
      process.exit(1);
    });
  }
  for (let i = 0; i < 100; i += 1) {
    if (ended) throw new Error("The harness did not start. Run `pnpm install` at the root of the repository.");
    const answer = await fetch(`http://localhost:${PORT}`).catch(() => null);
    if (answer?.ok) return stop;
    await new Promise((done) => setTimeout(done, 200));
  }
  stop();
  throw new Error("The harness did not answer.");
}

/** Cut the round corners of a dialog, so that no corner of the window behind it stays. */
async function cutCorners(image, part) {
  const radius = 2 * (await part.evaluate((element) => parseFloat(getComputedStyle(element).borderTopLeftRadius) || 0));
  if (!radius) return image;
  const { width, height } = await image.metadata();
  const shape = `<svg width="${width}" height="${height}"><rect width="${width}" height="${height}" rx="${radius}"/></svg>`;
  return image.ensureAlpha().composite([{ input: Buffer.from(shape), blend: "dest-in" }]);
}

/** One picture, at two device pixels for one CSS pixel. */
async function take(browser, name, shot, theme) {
  const page = await browser.newPage({
    viewport: { width: shot.width ?? 1280, height: shot.height ?? 760 },
    deviceScaleFactor: 2,
    colorScheme: theme,
    reducedMotion: "reduce",
    timezoneId: "UTC",
    locale: "en-US",
  });
  await page.clock.setFixedTime(NOW);
  page.setDefaultTimeout(10_000);
  try {
    const query = new URLSearchParams({ ...shot.query, theme });
    await page.goto(`http://localhost:${PORT}/?${query}`);
    // The steps return an element, an area of the window, or nothing for all of it.
    const part = await shot.steps(page);
    await page.mouse.move(2, 2);
    if (!shot.focus) await page.evaluate(() => document.activeElement?.blur());
    await page.waitForTimeout(400);
    const options = { animations: "disabled", caret: "hide" };
    const image = part?.screenshot
      ? await cutCorners(sharp(await part.screenshot(options)), part)
      : sharp(await page.screenshot({ ...options, clip: part }));
    await image.webp({ quality: 86 }).toFile(join(OUT, `${name}-${theme}.webp`));
  } finally {
    await page.close();
  }
}

const asked = process.argv.slice(2);
const unknown = asked.filter((name) => !(name in SHOTS));
if (unknown.length > 0) throw new Error(`No such screenshot: ${unknown.join(", ")}`);
mkdirSync(OUT, { recursive: true });
const stop = await startHarness();
let browser;
let failed = 0;
try {
  browser = await chromium.launch();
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
  await browser?.close();
  stop();
}
process.exitCode = failed > 0 ? 1 : 0;
