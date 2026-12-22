/**
 * CIP-FR-RDCY: the four areas of the frontend suite. `vitest.config.ts` makes
 * one Vitest project of each area, and CI runs each area as one check
 * (CIP-FR-VRPM). Every test file is in exactly one area. A `.test.ts` file is in
 * `logic`. Of the `.test.tsx` files, `components` is what `editor and documents`
 * does not hold under `src/components/`, and `app and state` is what is outside
 * `src/components/`.
 */

const TEST_FILE = "*.test.tsx";

/**
 * The components of the editor and of the views around a document. A name
 * holds the files `Name*.test.tsx` and the folders `Name*` under
 * `src/components/`.
 */
const EDITOR_AND_DOCUMENT_COMPONENTS = [
  "Editor",
  "DiffView",
  "NewArtifactWorkspace",
  "Flow",
  "Notes",
  "notes",
  "DraftDiscussion",
  "discussion",
  "DiscussionQuestions",
  "Comment",
  "comment",
  "Document",
  "PdfViewer",
  "markdown",
  "findHighlight",
];

const editorAndDocuments = EDITOR_AND_DOCUMENT_COMPONENTS.flatMap((name) => [
  `src/components/${name}${TEST_FILE}`,
  `src/components/${name}*/**/${TEST_FILE}`,
]);

export interface TestArea {
  /** The Vitest project name, and the name in the CI check. */
  name: string;
  include: string[];
  exclude: string[];
  environment: "jsdom" | "node";
}

export const TEST_AREAS: TestArea[] = [
  {
    // Start of jsdom takes approximately 0.6 s for each file in CI, so a test of
    // logic runs without it. A file that needs a DOM names it in its first line:
    // `// @vitest-environment jsdom`.
    name: "logic",
    include: ["src/**/*.test.ts"],
    exclude: [],
    environment: "node",
  },
  {
    name: "editor and documents",
    include: editorAndDocuments,
    exclude: [],
    environment: "jsdom",
  },
  {
    name: "components",
    include: [`src/components/**/${TEST_FILE}`],
    exclude: editorAndDocuments,
    environment: "jsdom",
  },
  {
    name: "app and state",
    include: [`src/**/${TEST_FILE}`],
    exclude: ["src/components/**"],
    environment: "jsdom",
  },
];
