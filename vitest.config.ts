import { fileURLToPath } from "node:url";
import { configDefaults, defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

import { TEST_AREAS } from "./src/test/testAreas";

export default defineConfig({
  plugins: [react()],
  resolve: {
    // Under the `node` condition, `swagger-ui-react` loads a bundle that holds
    // a React of its own. The application build takes the browser core, which
    // uses the React of the application. The tests take the same core.
    alias: [
      {
        find: /^#swagger-ui$/,
        replacement: fileURLToPath(
          new URL("./node_modules/swagger-ui-react/swagger-ui-es-bundle-core.js", import.meta.url),
        ),
      },
    ],
  },
  test: {
    server: { deps: { inline: ["swagger-ui-react"] } },
    setupFiles: ["./src/test/setup.ts"],
    css: false,
    // Worker threads start faster than child processes: the full suite takes
    // 57 s instead of 65 s on a 16-core machine.
    pool: "threads",
    // Node 25 and later puts its own `localStorage` and `sessionStorage` on the
    // global. Without `--localstorage-file`, they are `undefined`. Vitest does
    // not replace a global that already exists, so the tests do not get the
    // jsdom storage. This flag removes the Node storage from the test workers.
    execArgv: ["--no-experimental-webstorage"],
    // CIP-FR-EEVU: every test and hook runs under a time limit, so one that
    // stops making progress fails under its own name. A test may name a longer
    // limit of its own, and never removes the limit.
    testTimeout: 5_000,
    hookTimeout: 10_000,
    teardownTimeout: 10_000,
    // CIP-FR-RDCY: one project for each area of the suite. `pnpm test` runs
    // all of them; CI runs each one as its own check.
    projects: TEST_AREAS.map((area) => ({
      extends: true,
      test: {
        name: area.name,
        include: area.include,
        exclude: [...configDefaults.exclude, ...area.exclude],
        environment: area.environment,
      },
    })),
  },
});
