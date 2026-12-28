/**
 * The library tree, the files in it, and what creates one.
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type {
  ArtifactContents,
  ArtifactType,
  AssignScope,
  FilterResult,
  FolderChildren,
  OpenedArtifact,
  FlowValidationReport,
  PathSearch,
  SaveResult,
  TreeLens,
  TreeNode,
} from "../types";

// --- Library tree (library.rs) --------------------------------------------

/** ASC-FR-KVIE: the direct children of one folder; `""` is the project root. */
export const listTreeChildren = (path: string) =>
  invoke<TreeNode[]>("list_tree_children", { path });

/** ASC-FR-AGGG: the children of each folder on the way to `path`, or null. */
export const listTreePath = (path: string) =>
  invoke<FolderChildren[] | null>("list_tree_path", { path });

/** ASC-FR-SKRN: the nodes that match a text under a lens, with ancestors. */
export const filterProjectTree = (text: string, lens: TreeLens, limit: number) =>
  invoke<FilterResult>("filter_project_tree", { text, lens, limit });

/** ASC-FR-YNJR: every typed file and every typed folder, flat. */
export const listProjectArtifacts = () => invoke<TreeNode[]>("list_project_artifacts");

/**
 * A list of nodes as the children of one synthetic root, for the helpers that
 * walk a tree (`flowFiles`, `artifactTargets`, `dockerfileCandidates`).
 */
export const asTreeRoot = (children: TreeNode[]): TreeNode => ({
  id: "",
  name: "",
  path: "",
  nodeKind: "folder",
  children,
});

/** ASC-FR-YNJR: the typed nodes, as the children of one synthetic root. */
export const loadProjectArtifactsTree = async () => asTreeRoot(await listProjectArtifacts());

/** ASC-FR-AVVY: the project paths of a kind that hold `text`. */
export const searchProjectPaths = (
  text: string,
  kind: "file" | "folder" | "any",
  limit?: number,
) => invoke<PathSearch>("search_project_paths", { text, kind, limit: limit ?? null });

/** ASC-FR-QKXR: the paths of `paths` that the project index holds. */
export const existingProjectPaths = (paths: string[]) =>
  invoke<string[]>("existing_project_paths", { paths });

/** ASC-FR-11: build the index again and return the children of the root. */
export const rescanProjectTree = () => invoke<TreeNode[]>("rescan_project_tree");

/** The error a tree read gives for a folder the index does not hold. */
export const ERR_PATH_NOT_IN_TREE = "path_not_in_tree";

export const assignArtifactType = (
  path: string,
  artifactType: ArtifactType,
  scope: AssignScope,
) => invoke<TreeNode>("assign_artifact_type", { path, artifactType, scope });

export const clearArtifactType = (path: string) =>
  invoke<TreeNode>("clear_artifact_type", { path });

// --- Library file operations (library.rs) ---------------------------------

/**
 * PST-FR-18 (`"delete path (path, recursive)"`).
 *
 * `recursive = false` is both the narrow delete and the emptiness probe: a
 * folder holding anything rejects with `ERR_NOT_EMPTY` and removes nothing,
 * which is how the Library learns it must ask before taking a subtree
 * (LCM-FR-11). Emptiness is decided by the backend against the filesystem, so it
 * counts entries the tree never showed.
 */
export const deletePath = (path: string, recursive: boolean) =>
  invoke<void>("delete_path", { path, recursive });

/**
 * The typed backend error a non-recursive delete returns for a folder that
 * still holds entries (PST-FR-18). Matched rather than parsed for prose, so the
 * confirmation is raised by the contract and not by an error message's wording.
 */
export const ERR_NOT_EMPTY = "directory not empty";

/**
 * PST-FR-19: the typed error for a rename to the name the entry already has.
 * The Library rejects this client-side (LCM-FR-12) so it normally never reaches
 * the backend; this is the backstop for any other caller.
 */
export const ERR_UNCHANGED_NAME = "unchanged name";

export const renamePath = (path: string, newName: string) =>
  invoke<void>("rename_path", { path, newName });

export const copyPathIntoFolder = (sourcePath: string, destFolder: string) =>
  invoke<void>("copy_path_into_folder", { sourcePath, destFolder });

// --- Outside-app hand-offs (open_in.rs) -------------------------------------

/** PST-FR-JJGI: the typed error when no system terminal application starts. */
export const ERR_NO_TERMINAL_FOUND = "no_terminal_found";

/** PST-FR-JJGI, PST-FR-ZGNE: the typed error for a path that is not on disk. */
export const ERR_PATH_NOT_FOUND = "path not found";

/** PST-FR-JJGI: start the system terminal in the folder of `path`. */
export const openInSystemTerminal = (path: string) => invoke<void>("open_in_system_terminal", { path });

/** PST-FR-ZGNE: show `path` selected in the platform file manager. */
export const revealInFileManager = (path: string) => invoke<void>("reveal_in_file_manager", { path });

// --- Plain-file creation (library.rs) -------------------------------------

// PST-FR-26 / NFI-new-file.md: create an empty plain file and return its node so
// the UI can open and reveal it. `location` unset (null) creates at the project
// root; `name` is the file's complete basename, extension included, and no
// extension is required or appended (NFI-FR-05).
//
// Deliberately not `createArtifact` with defaults: this operation records no type
// assignment at any scope, writes no body, and carries no AI prompt — the new
// file's type is left entirely to inference and folder-scope inheritance
// (NFI-FR-11).
export const createFile = (args: { location: string | null; name: string }) =>
  invoke<TreeNode>("create_file", args);

// --- Folder creation (library.rs) -----------------------------------------

// PST-FR-25 / NFW-new-folder.md: create a new folder and return its node so the
// UI can reveal it. `location` unset (null) creates at the project root;
// `artifactType` set records a FOLDER-scope assignment the folder's future
// contents inherit, and unset records nothing.
export const createFolder = (args: {
  location: string | null;
  name: string;
  artifactType: ArtifactType | null;
}) => invoke<TreeNode>("create_folder", args);

// --- Typed-artifact creation (library.rs) ---------------------------------

/**
 * PST-FR-29 / NTA-new-typed-artifact.md: create one empty file **and** record
 * the chosen type as that file's file-scope assignment, as one creation
 * transaction, and return the new node so the UI can open, reveal, and select
 * it (NTA-FR-13).
 *
 * `location` unset (null) creates at the project root; `name` is the file's
 * complete basename, extension included, with nothing appended and no extension
 * derived from the type (NTA-FR-05); `artifactType` is required (NTA-FR-06).
 *
 * Either both the file and its assignment survive the call or neither does, so
 * a failure is retried against the project exactly as the first attempt found
 * it (NTA-FR-16). Distinct from `createFile`, whose files carry no assignment
 * at all (NFI-FR-11) — and from `createDraft`, which this never reaches:
 * nothing is written under `.synthesis/drafts/` and no draft template is read
 * (NTA-FR-14).
 */
export const createTypedFile = (args: {
  location: string | null;
  name: string;
  artifactType: ArtifactType;
}) => invoke<TreeNode>("create_typed_file", args);

// --- Artifact contents (artifacts.rs) -------------------------------------

export const loadArtifactContentsById = (id: string, streamId?: string) =>
  invoke<ArtifactContents>("load_artifact_contents_by_id", streamId ? { id, streamId } : { id });

/**
 * PST-FR-08 / PST-FR-24: the stable key plus the routing hint for an id the UI
 * is about to open. `kind: "text"` names a file the scan surfaces with no
 * artifact type, which the Editor opens as a plain text file (ESH-FR-ATDS).
 */
export const openArtifactById = (id: string) =>
  invoke<OpenedArtifact>("open_artifact_by_id", { id });

/** `base` is the text that the body of a plan started from (PST-FR-HQXB). */
export const saveArtifactContents = (id: string, body: string, streamId?: string, base?: string) =>
  invoke<SaveResult>("save_artifact_contents", {
    id,
    body,
    ...(streamId ? { streamId } : {}),
    ...(base === undefined ? {} : { base }),
  });

/**
 * FGV-FR-02: judge a body against the Flow schema and the graph's structural
 * rules, returning every violation it carries.
 *
 * Pure on the backend — it reads no file and opens no project — so it is safe to
 * call on a body that has never been on disk and on one about to replace one.
 * The Flow tab calls it on load (FLO-FR-46) and before a write (FLO-FR-47); the
 * same validation runs inside `save_artifact_contents` for a `flow`-typed
 * artifact (PST-FR-28), which is what makes it authoritative rather than
 * advisory.
 */
export const validateFlowDocument = (body: string) =>
  invoke<FlowValidationReport>("validate_flow_document", { body });
