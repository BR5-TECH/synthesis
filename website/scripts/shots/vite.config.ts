/**
 * The harness of the `engineer` skill, with the sample data of the site
 * (DOC-FR-WETK, DOC-FR-XAQB). `screenshots.mjs` starts it from the root of the
 * repository, because the user interface and its packages are there.
 */
import path from "node:path";
import { fileURLToPath } from "node:url";
import harness from "../../../.claude/skills/engineer/harness/vite.config";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const alias = (harness.resolve?.alias ?? []) as { find: RegExp; replacement: string }[];

export default {
  ...harness,
  resolve: {
    alias: alias.map((entry) =>
      entry.find.test("@tauri-apps/api/core") ? { ...entry, replacement: path.join(HERE, "demo-core.ts") } : entry,
    ),
  },
  cacheDir: path.join(HERE, "../../node_modules/.vite-shots"),
};
