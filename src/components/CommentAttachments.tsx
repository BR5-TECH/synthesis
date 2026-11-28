/**
 * Attachments in the comment rail (`CMT-comments.md` CMT-FR-45 … CMT-FR-51).
 *
 * Three things live here, in the order a picture travels through the rail:
 *
 * 1. {@link useAttachmentDraft} — what a composer has chosen but not yet posted.
 *    Nothing has been sent anywhere while these are held, so removing one
 *    invokes nothing and cancelling the composer discards the lot (CMT-FR-46).
 * 2. {@link AttachControl} and {@link PendingAttachmentStrip} — the affordance
 *    that adds one and the strip that shows what is queued (CMT-FR-45).
 * 3. {@link CommentAttachmentList} — what a posted comment renders, an image as
 *    a thumbnail and anything else as a named chip (CMT-FR-48).
 *
 * This module only re-exports them, so importers do not change. The pure
 * helpers are in `attachmentInput.ts`, the draft in `useAttachmentDraft.ts`,
 * the composer controls in `AttachComposerControls.tsx`, and the posted list in
 * `CommentAttachmentList.tsx`.
 */
export * from "./attachmentInput";
export * from "./useAttachmentDraft";
export * from "./AttachComposerControls";
export * from "./CommentAttachmentList";
