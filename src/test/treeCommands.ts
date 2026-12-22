/**
 * Test-side answers to the tree reads of ASC-artifact-scanning.md, read from one
 * nested `TreeNode` fixture.
 *
 * The answers hold the fixture nodes in the order of the fixture. This file
 * holds no copy of the rules of the project index. The Rust tests of the index
 * (`src-tauri/src/scanning/tests/index_query.rs`) prove the tree order, the
 * type lens, the limit and its `truncated` flag, and the form of a path. A test
 * that needs a truncated or a lens-filtered answer gives that answer itself.
 *
 * A test keeps its nested fixture, and its `invoke` mock asks
 * `treeCommand(cmd, args, tree)` first: a tree read gets its answer, and any
 * other command gets `undefined`, which leaves it to the mock.
 */
import type { ArtifactType, FilterResult, FolderChildren, PathSearch, TreeNode } from "../types";

/** The tree reads this helper answers. */
export const TREE_COMMANDS = new Set([
  "list_tree_children",
  "list_tree_path",
  "filter_project_tree",
  "list_project_artifacts",
  "search_project_paths",
  "existing_project_paths",
  "rescan_project_tree",
]);

/** The types in a folder's subtree, its own assignment included. */
function subtreeTypes(node: TreeNode): ArtifactType[] {
  const found = new Set<ArtifactType>();
  const walk = (n: TreeNode) => {
    if (n.artifactType) found.add(n.artifactType);
    for (const c of n.children ?? []) walk(c);
  };
  walk(node);
  return [...found];
}

/**
 * The wire node of one fixture node: no `children`, and the folder flags
 * read from the subtree (ASC-FR-08, ASC-FR-OGRB, ASC-FR-YSWU), so a fixture that
 * gains a child in the middle of a test does not have to state them again.
 */
export function wireNode(node: TreeNode): TreeNode {
  const { children, ...rest } = node;
  if (node.nodeKind !== "folder") return rest;
  const types = subtreeTypes(node);
  return {
    ...rest,
    hasArtifacts: types.length > 0,
    subtreeTypes: types,
    hasChildren: (children ?? []).length > 0,
  };
}

function find(tree: TreeNode, id: string): TreeNode | null {
  if (id === "" || id === tree.id) return tree;
  for (const c of tree.children ?? []) {
    const hit = find(c, id);
    if (hit) return hit;
  }
  return null;
}

function visit(tree: TreeNode, f: (n: TreeNode) => void) {
  for (const c of tree.children ?? []) {
    f(c);
    if (c.nodeKind === "folder") visit(c, f);
  }
}

/**
 * The fixture nodes whose name holds `text`, under their folders. The type lens
 * has no effect here, and the answer is never cut: the rules of the lens and of
 * the limit belong to the index.
 */
function matching(folder: TreeNode, text: string): TreeNode[] {
  return (folder.children ?? []).flatMap((c) => {
    const kids = matching(c, text);
    if (!c.name.toLowerCase().includes(text) && kids.length === 0) return [];
    return [c.nodeKind === "folder" ? { ...wireNode(c), children: kids } : wireNode(c)];
  });
}

/**
 * The answer of one tree read against `tree`, or `undefined` when `cmd` is not
 * a tree read. A folder the fixture does not hold rejects with
 * `path_not_in_tree`, as the command does.
 */
export function treeCommand(
  cmd: string,
  args: unknown,
  tree: TreeNode,
): Promise<unknown> | undefined {
  if (!TREE_COMMANDS.has(cmd)) return undefined;
  const a = (args ?? {}) as Record<string, unknown>;
  switch (cmd) {
    case "list_tree_children":
    case "rescan_project_tree": {
      // The command takes a path; a mock that drops the arguments must not
      // read as a request for the root.
      if (cmd === "list_tree_children" && typeof a.path !== "string") {
        return Promise.reject("list_tree_children: no path");
      }
      const path = cmd === "rescan_project_tree" ? "" : (a.path as string);
      const node = find(tree, path);
      if (!node || node.nodeKind !== "folder") return Promise.reject("path_not_in_tree");
      return Promise.resolve((node.children ?? []).map(wireNode));
    }
    case "list_tree_path": {
      const id = String(a.path ?? "");
      const node = find(tree, id);
      if (!node) return Promise.resolve(null);
      const folders: string[] = [""];
      const segs = id.split("/").filter(Boolean);
      const depth = node.nodeKind === "folder" ? segs.length : segs.length - 1;
      for (let i = 1; i <= depth; i++) folders.push(segs.slice(0, i).join("/"));
      const out: FolderChildren[] = folders.map((folder) => ({
        folder,
        children: (find(tree, folder)?.children ?? []).map(wireNode),
      }));
      return Promise.resolve(out);
    }
    case "filter_project_tree":
      // The command has no default for any argument.
      if (typeof a.text !== "string" || typeof a.lens !== "string" || typeof a.limit !== "number") {
        return Promise.reject("filter_project_tree: missing argument");
      }
      return Promise.resolve({
        root: matching(tree, a.text.trim().toLowerCase()),
        truncated: false,
      } satisfies FilterResult);
    case "list_project_artifacts": {
      const out: TreeNode[] = [];
      visit(tree, (n) => {
        if (n.artifactType) out.push(wireNode(n));
      });
      return Promise.resolve(out);
    }
    case "search_project_paths": {
      const needle = String(a.text ?? "").trim().toLowerCase();
      if (typeof a.text !== "string" || typeof a.kind !== "string") {
        return Promise.reject("search_project_paths: missing argument");
      }
      const kind = a.kind;
      const paths: string[] = [];
      visit(tree, (n) => {
        const kindOk = kind === "any" || n.nodeKind === kind;
        if (!kindOk || (needle && !n.path.toLowerCase().includes(needle))) return;
        paths.push(n.path);
      });
      const result: PathSearch = { paths, truncated: false };
      return Promise.resolve(result);
    }
    case "existing_project_paths": {
      const asked = (a.paths as string[] | undefined) ?? [];
      return Promise.resolve(asked.filter((p) => find(tree, p) !== null));
    }
  }
  return undefined;
}
