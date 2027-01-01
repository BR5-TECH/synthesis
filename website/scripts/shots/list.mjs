/**
 * The screenshots of the site (DOC-FR-DRJV). Each one has the steps from the
 * project picker to the picture. `steps` returns the part of the page to take, or
 * nothing for the full window.
 */

/** Open the sample project, and close the messages that cover the window. */
export async function openProject(page) {
  await page.getByText(/acme/).first().click();
  await page.getByRole("button", { name: "Tasks", exact: true }).waitFor();
  await page.waitForTimeout(1500);
  await dismiss(page);
}

/** Close each message at the corner of the window. */
export async function dismiss(page) {
  for (const button of await page.getByRole("button", { name: "Dismiss" }).all()) {
    await button.click({ timeout: 1000 }).catch(() => {});
  }
}

const press = (page, name) => page.getByRole("button", { name, exact: true }).first().click();

/** Open one task from its panel. */
async function openTask(page, name) {
  await openProject(page);
  await press(page, "Tasks");
  await page.getByText(name, { exact: true }).first().click();
  await page.waitForTimeout(1500);
  await dismiss(page);
}

async function openMove(page) {
  await openProject(page);
  await press(page, "This computer");
  await page.getByText("Move project…").click();
  await page.waitForTimeout(1200);
}

/** Open the page of the drift check from its card. */
async function openDrift(page) {
  await openProject(page);
  await press(page, "Start");
  await page.getByTestId("drift-page").waitFor();
  await page.waitForTimeout(800);
  await dismiss(page);
}

/** What the terminal shows. */
const TEST_RUN = [
  "pnpm test refunds",
  "",
  " \x1b[32m✓\x1b[0m tests/refunds.test.ts (6 tests) 412ms",
  "   \x1b[32m✓\x1b[0m gives back a part of a payment",
  "   \x1b[32m✓\x1b[0m gives back all that is left with no amount",
  "   \x1b[32m✓\x1b[0m refuses an amount that is too large",
  "   \x1b[32m✓\x1b[0m keeps the currency of the payment",
  "   \x1b[32m✓\x1b[0m reserves the amount for two refunds at the same time",
  "   \x1b[32m✓\x1b[0m frees the amount when the bank rejects the refund",
  "",
  " Test Files  \x1b[32m1 passed\x1b[0m (1)",
  "      Tests  \x1b[32m6 passed\x1b[0m (6)",
  "",
  // The last code hides the cursor, which blinks and is not in each picture.
  "\x1b[32macme\x1b[0m $ \x1b[?25l",
].join("\r\n");

/** A section of the Settings window. */
const settings = (section, height = 720, more = async () => {}) => ({
  query: { settings: "1", section },
  width: 980,
  height,
  async steps(page) {
    await page.waitForTimeout(1200);
    return more(page);
  },
});

/** Move a separator between two parts of the window. */
async function drag(page, separator, pixels) {
  const { x, y, width, height } = await separator.boundingBox();
  await page.mouse.move(x + width / 2, y + height / 2);
  await page.mouse.down();
  await page.mouse.move(x + width / 2 + pixels, y + height / 2, { steps: 4 });
  await page.mouse.up();
}

/** One panel at the side, alone. */
const sidePanel = (name, height, query = {}) => ({
  query,
  width: 1180,
  height,
  async steps(page) {
    await openProject(page);
    await press(page, name);
    await page.waitForTimeout(1000);
    return page.locator(".vpanel");
  },
});

/** The panel at the bottom, alone. */
const bottomPanel = (name, height, more) => ({
  query: { panel: String(height) },
  width: 1080,
  height: Math.ceil(height / 0.75) + 40,
  async steps(page) {
    await openProject(page);
    await press(page, name);
    await page.waitForTimeout(800);
    await more?.(page);
    await page.waitForTimeout(600);
    return page.locator(".bottom-panel");
  },
});

/** One run in the Runs panel. */
const run = (name, height) =>
  bottomPanel("Runs", height, async (page) => {
    await drag(page, page.getByRole("separator", { name: "History width" }), 60);
    await page.getByText(name, { exact: true }).last().click();
  });

const dialog = (page) => page.getByRole("dialog").last();

export const SHOTS = {
  task: {
    query: { side: "0.22" },
    width: 1080,
    height: 800,
    steps: (page) => openTask(page, "Refunds in parts"),
  },
  dashboard: {
    query: { talkNow: "1", side: "0" },
    width: 1000,
    height: 930,
    steps: openProject,
  },
  report: {
    query: { talkNow: "1", side: "0", report: "" },
    width: 1000,
    height: 930,
    async steps(page) {
      await openProject(page);
      const card = page.locator(".surface-document-card").last();
      await card.scrollIntoViewIfNeeded();
      await page.waitForTimeout(1000);
      return card;
    },
  },
  conflicts: {
    query: { talkNow: "1", side: "0", conflicts: "" },
    width: 1180,
    height: 800,
    async steps(page) {
      await openProject(page);
      await page.getByRole("button", { name: "4 conflicts" }).click();
      await press(page, "Decide now");
      await page.waitForTimeout(800);
    },
  },
  "project-picker": {
    width: 900,
    height: 560,
    steps: (page) => page.waitForTimeout(1200),
  },
  "tasks-panel": sidePanel("Tasks", 600),
  edits: {
    query: { side: "0.2" },
    width: 960,
    height: 860,
    async steps(page) {
      await openTask(page, "Refunds in parts");
      await press(page, "Hide the discussion");
      await page.waitForTimeout(600);
      return page.locator(".task-workspace");
    },
  },
  question: {
    query: { asks: "1" },
    width: 1180,
    height: 760,
    async steps(page) {
      await openTask(page, "Refund emails");
      await page.getByText("When the bank accepts the refund").click();
      return page.locator(".dds-discussion");
    },
  },
  implement: {
    width: 1180,
    height: 860,
    async steps(page) {
      await openTask(page, "Refund emails");
      await page.locator(".task-actions__toggle").last().click();
      await page.getByText("Implement", { exact: true }).last().click();
      await page.waitForTimeout(1200);
      return dialog(page);
    },
  },
  run: run("Refund API", 860),
  "run-question": run("Refund window", 860),
  commits: {
    query: { side: "0.34" },
    width: 1180,
    height: 640,
    async steps(page) {
      await openProject(page);
      await press(page, "Commits");
      await page.waitForTimeout(800);
      await page.getByRole("checkbox").nth(2).click();
      await page.waitForTimeout(300);
      return page.locator(".vpanel");
    },
  },
  merge: {
    query: { side: "0" },
    width: 1100,
    height: 760,
    async steps(page) {
      await openProject(page);
      await page.getByRole("button", { name: /^Beta/ }).first().click();
      await page.waitForTimeout(800);
      await page.getByText("merge it", { exact: true }).first().click();
      await page.waitForTimeout(1200);
      return page.locator(".dash-card").last();
    },
  },
  drift: {
    query: { drift: "small", side: "0", activeBranch: "feature/partial-refunds" },
    width: 1240,
    height: 800,
    async steps(page) {
      await openDrift(page);
    },
  },
  "drift-question": {
    query: { drift: "small", side: "0", activeBranch: "feature/partial-refunds" },
    width: 1300,
    height: 800,
    async steps(page) {
      await openDrift(page);
      await page.getByRole("button", { name: /^Your call/ }).click();
      await page.waitForTimeout(500);
      return page.getByTestId("dashboard-side");
    },
  },
  "pull-request": {
    query: { activeBranch: "feature/partial-refunds" },
    width: 1080,
    height: 860,
    async steps(page) {
      await openProject(page);
      await press(page, "Commits");
      await press(page, "Create a PR");
      await page.waitForTimeout(9000);
      return dialog(page);
    },
  },
  "git-panel": bottomPanel("Git", 420, async (page) => {
    await page.getByText("Reserve the amount before a refund").first().click();
    await page.getByText("create.ts").first().click();
  }),
  terminals: {
    query: { terminalsSeeded: "1", side: "0.27" },
    width: 1000,
    height: 500,
    async steps(page) {
      await openProject(page);
      await press(page, "Terminals");
      await page.waitForTimeout(600);
      await page.getByText("Tests", { exact: true }).first().click();
      await page.waitForTimeout(1000);
      await page.evaluate((text) => window.__terminalOutput("t-1", text), TEST_RUN);
    },
  },
  "editor-diagram": {
    width: 1080,
    height: 700,
    async steps(page) {
      await openProject(page);
      await page.getByText("RET-vault-retries.md").first().dblclick();
      await page.waitForTimeout(1500);
      await press(page, "Hide the discussion");
      await page.waitForTimeout(1500);
    },
  },
  "editor-pages": {
    width: 1080,
    height: 760,
    async steps(page) {
      await openProject(page);
      await page.getByText("DLV-delivery-guide.md").first().dblclick();
      await page.waitForTimeout(1500);
      await press(page, "Hide the discussion");
      await press(page, "Show pages");
      await page.waitForTimeout(1500);
      // The end of the first page and the start of the second one.
      await page.locator(".pv-gap").first().evaluate((gap) => gap.scrollIntoView({ block: "center" }));
      await page.waitForTimeout(500);
    },
  },
  export: {
    width: 1080,
    height: 760,
    async steps(page) {
      await openProject(page);
      await page.getByText("flows", { exact: true }).first().click();
      await page.getByText("payments-hld.md").first().dblclick();
      await page.waitForTimeout(2000);
      await page.locator(".task-actions__toggle").last().click();
      await page.getByText("Export to...").last().click();
      await page.waitForTimeout(1200);
      await page.getByText("Choose…").click();
      await page.waitForTimeout(400);
      return dialog(page);
    },
  },
  notes: sidePanel("Notes", 600),
  documents: sidePanel("Documents", 400),
  search: {
    focus: true,
    width: 1100,
    height: 560,
    async steps(page) {
      await openProject(page);
      const field = page.getByLabel("Search", { exact: true });
      await field.click();
      await field.fill("refund");
      await page.waitForTimeout(1200);
    },
  },
  "settings-ai-api": settings("global/ai-api", 860, (page) => page.getByRole("tab", { name: /^Anthropic/ }).click()),
  "settings-coding-agents": settings("global/ai-agentic", 800),
  "settings-docker": settings("project/docker", 860),
  "settings-github": settings("global/github", 560),
  "factory-feature": {
    query: { side: "0" },
    width: 1140,
    height: 800,
    async steps(page) {
      await openProject(page);
      await page.getByRole("button", { name: /^Card capture/ }).first().click();
      await page.waitForTimeout(1200);
      await drag(page, page.locator('.dash-side [role="separator"], [role="separator"].dash-side__resizer').first(), -160);
    },
  },
  "factory-go": {
    width: 1080,
    height: 1100,
    async steps(page) {
      await openProject(page);
      await page.getByRole("button", { name: /^Card capture/ }).first().click();
      await page.waitForTimeout(1000);
      await page.getByRole("button", { name: /^Go/ }).last().click();
      await page.waitForTimeout(1200);
      return dialog(page);
    },
  },
  "factory-queue": {
    query: { side: "0" },
    width: 1140,
    height: 800,
    async steps(page) {
      await openProject(page);
      await page.getByRole("button", { name: /^Beta/ }).first().click();
      await page.waitForTimeout(1500);
    },
  },
  map: {
    query: { side: "0.2" },
    width: 1200,
    height: 800,
    async steps(page) {
      await openProject(page);
      await press(page, "View map");
      await page.waitForTimeout(1500);
      await press(page, "Discussion");
      await press(page, "Project");
      await page.waitForTimeout(1000);
    },
  },
  "openspec-change": {
    query: { openspec: "1", side: "0.24" },
    width: 1180,
    height: 800,
    async steps(page) {
      await openProject(page);
      await page.getByText("add-logout-3f2a").first().click();
      await page.getByText("proposal.md").first().dblclick();
      await page.waitForTimeout(1500);
      await page.getByText("specs", { exact: true }).last().click();
      await page.waitForTimeout(600);
    },
  },
  "connect-host": {
    width: 900,
    height: 780,
    async steps(page) {
      await page.waitForTimeout(800);
      await press(page, "Connect to a remote environment…");
      await page.waitForTimeout(600);
      await press(page, "Add an environment…");
      await page.waitForTimeout(1000);
      return dialog(page);
    },
  },
  "move-project": {
    width: 1000,
    height: 760,
    async steps(page) {
      await openMove(page);
      return dialog(page);
    },
  },
  "new-vm": {
    width: 1000,
    height: 930,
    async steps(page) {
      await openMove(page);
      await page.getByRole("radio", { name: "New VM" }).check({ force: true });
      await page.waitForTimeout(1500);
      return dialog(page);
    },
  },
  executors: settings("project/execution", 640),
  agents: settings("global/agents", 440),
  memory: settings("global/memory", 700),
  "mcp-servers": settings("project/mcp", 620),
  "external-agents": settings("project/remote-agents", 440),
};
