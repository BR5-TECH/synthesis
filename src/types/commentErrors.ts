// The refusals of the comment operations (CMS-comments-storage.md).
// Split out of `./comments`, which re-exports each name.

import { GITHUB_TOKEN_ERRORS } from "./github";

/**
 * The typed errors the comment commands reject with, mirroring the constants in
 * `src-tauri/src/comments.rs` and `src-tauri/src/github_tokens.rs`.
 *
 * These are matched on rather than merely displayed: a selection-required
 * identity opens the token picker (CMT-FR-25) while a missing one routes to
 * Global settings (CMT-FR-26), and a resolved discussion re-renders the card
 * (CMT-FR-34). A divergence from the Rust spelling is silent, which is why both
 * sides keep the list as named constants.
 */
export const COMMENT_ERRORS = {
  discussionNotFound: "discussion_not_found",
  /** FDS-FR-ZIGT: the Dashboard conversation takes no resolution. */
  discussionIsPermanent: "discussion_is_permanent",
  /** CMS-FR-17: the discussion is resolved and takes no further comment. */
  discussionResolved: "discussion_resolved",
  quotedCommentNotInDiscussion: "quoted_comment_not_in_discussion",
  invalidFragment: "invalid_fragment",
  /** CMS-FR-47: the media type is outside the set the backend accepts. */
  unsupportedMediaType: "unsupported_media_type",
  /** CMS-FR-47: the decoded file is past the backend's size bound. */
  attachmentTooLarge: "attachment_too_large",
  /** CMS-FR-47: the input did not parse — bad base64, or a malformed address. */
  malformedAttachment: "malformed_attachment",
  /** CMS-FR-48: the digest names no attachment in this discussion's scope. */
  attachmentNotFound: "attachment_not_found",
  /** CMS-FR-LZZV: a document or text file with no text. Sent as `<code>: <filename>`. */
  noTextExtracted: "no_text_extracted",
  /** CMS-FR-LZZV: a document or text file that cannot be read. Sent as `<code>: <filename>`. */
  documentUnreadable: "document_unreadable",
  /** CMS-FR-LZZV: a document whose text is above the Extracted text limit. */
  extractedTextTooLarge: "extracted_text_too_large",
  /** CMS-FR-57: the `taskId` names no task in the open project. */
  taskNotFound: "task_not_found",
  /** CMS-FR-57: a discussion target naming a path the project does not hold. */
  artifactNotFound: "artifact_not_found",
  /** CMS-FR-59: a fragment move asked of a discussion that has no fragment target. */
  notFragmentTargeted: "not_fragment_targeted",
  /** CMS-FR-62: the `noteId` names no note in the open project. */
  noteNotFound: "note_not_found",
  /** CMS-FR-FACZ: a change owner's stream is not a live stream of the project. */
  unknownStream: "unknown_stream",
  /** CMS-FR-FACZ: the change folder is not in the stream's working copy. */
  changeNotFound: "change_not_found",
  /** CMS-FR-NORF / CMS-FR-GGQZ: the document id is malformed or names no document of the collection. */
  documentNotFound: "document_not_found",
  /**
   * CMS-FR-57: an operation that cannot serve the target it was handed —
   * `open_discussion` on a note, which could open a second discussion on
   * a target that carries at most one.
   */
  notSupported: "not_supported",
  /** CMS-FR-62: an opening message with nothing in it (NTS-FR-27). */
  emptyBody: "empty_body",
  /**
   * CMS-FR-YQND: the repository machine store could not be resolved
   * (`RMS-repository-machine-storage.md` RMS-FR-WGQS). A read refuses on the
   * same terms a write does, so a conversation that could not be read is never
   * presented as one that holds nothing.
   */
  storeUnavailable: "store_unavailable",
  /**
   * CMS-FR-QLDW: the discussion already holds a question set waiting on the
   * author, so a second could not be recorded.
   */
  questionSetAlreadyPending: "question_set_already_pending",
  /**
   * CMS-FR-PJBV: the submission names a set this discussion does not hold and
   * has not already committed.
   */
  questionSetNotFound: "question_set_not_found",
  /**
   * CMS-FR-PJBV: the answers do not cover every recorded question exactly once,
   * or one of them names an option the record does not hold.
   */
  questionAnswersIncomplete: "question_answers_incomplete",
  /** FDS contract surface: a `factory` discussion target that names no known surface or subject. */
  invalidFactoryTarget: "invalid_factory_target",
} as const;

/**
 * Why the rail could not resolve an author, and what the user does about it
 * (CMT-FR-24–CMT-FR-26).
 *
 * These are the GitHub token vocabulary rather than a parallel list: identity
 * resolution *is* token resolution (CMS-FR-12), and a second spelling of the
 * same wire strings is exactly the drift `github-error-parity.test.ts` exists to
 * prevent. Each maps to a different thing for the author to do next, which is why
 * the rail matches on them instead of printing whatever came back.
 */
export const COMMENT_IDENTITY_ERRORS = {
  /** More than one token stored and none bound: the picker resolves it. */
  selectionRequired: GITHUB_TOKEN_ERRORS.selectionRequired,
  /** A token resolves but names no verified account. */
  unresolved: GITHUB_TOKEN_ERRORS.identityUnresolved,
  githubUnreachable: GITHUB_TOKEN_ERRORS.githubUnreachable,
  keychainUnavailable: GITHUB_TOKEN_ERRORS.keychainUnavailable,
} as const;
