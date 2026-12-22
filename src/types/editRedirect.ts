/**
 * The edit redirect of the protected-branch edit session
 * (`../../specifications/core/ERS-edit-redirect-session.md`,
 * `../../specifications/ui/EDR-edit-redirect.md`).
 */

/** ERS-FR-IABE: where the edits of the open project go, as the backend keeps it. */
export type EditRedirect =
  | { kind: "stream"; streamId: string; streamName: string; streamBranch: string }
  | { kind: "direct" };

/** ERS-FR-QPLG: what the author chooses. */
export type EditRedirectChoice =
  | { kind: "new_stream"; name: string }
  | { kind: "stream"; streamId: string }
  | { kind: "direct" };

/** ERS-FR-NEOA / ERS-FR-QYPZ: the typed errors of the redirect operations. */
export const EDIT_REDIRECT_ERRORS = {
  unknownStream: "unknown_stream",
  streamMissing: "stream_missing",
  notApplicable: "edit_redirect_not_applicable",
} as const;

/** ERS-FR-UTOZ: what the `"edit redirect changed"` event carries. */
export interface EditRedirectChangedPayload {
  projectKey: string;
}
