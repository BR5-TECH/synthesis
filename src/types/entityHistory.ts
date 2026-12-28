import type { FileRevisions } from "./diff";

/** HIS-FR-KFYR: what a version did to the file. */
export type EntityVersionStatus = "added" | "modified" | "renamed" | "deleted";

/** HIS contract surface `EntityVersion`: one commit that changed the artifact. */
export interface EntityVersion {
  hash: string;
  shortHash: string;
  /** The first line of the commit message. */
  commitMessage: string;
  author: string;
  /** The commit time in Unix seconds. */
  timestamp: number;
  /** The project-relative path of the file in this version. */
  path: string;
  status: EntityVersionStatus;
  /** Whether the branch holds this content now. */
  isCurrent: boolean;
}

export interface EntityVersions {
  versions: EntityVersion[];
  /** HIS-FR-BXJM: a limit cut the list. */
  /** More versions exist than the list holds. */
  truncated: boolean;
  /** Older commits were not read, so older versions can exist. */
  unread: boolean;
  /** Absent on a detached `HEAD`. */
  branch?: string;
}

/** HIS-FR-05: one artifact a Flow names, and whether the version holds it. */
export interface VersionReference {
  id: string;
  present: boolean;
}

/** HIS contract surface: one version beside another. */
export interface VersionDetail {
  kind: "text" | "flow";
  version: EntityVersion;
  /** Absent for the current file, and where there is no earlier version. */
  other?: EntityVersion;
  /** HIS-FR-04: whether the other side is the newer one, which is on the right. */
  otherIsNewer: boolean;
  revisions: FileRevisions;
  /** The Flow of the version. */
  body?: string;
  references?: VersionReference[];
}

export interface RestoredVersion {
  commitId: string;
  shortId: string;
}

/** HVW-FR-03: the artifact and the version that a History detail tab shows. */
export interface HistoryVersionTarget {
  entityId: string;
  name: string;
  hash: string;
  shortHash: string;
}

/** HVW-FR-01: the artifact whose versions the History surface lists. */
export interface HistoryEntity {
  id: string;
  name: string;
  /** HVW-FR-UKSE: the tab edits the copy of a work stream. */
  inStream?: boolean;
  /** The version that the active History detail tab shows. */
  shownHash?: string;
}
