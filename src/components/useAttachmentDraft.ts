/**
 * What a comment composer has chosen to attach but not yet posted
 * (`CMT-comments.md` CMT-FR-46). Nothing has been sent anywhere while these are
 * held, so removing one invokes nothing and cancelling the composer discards
 * the lot.
 */
import { useRef, useState } from "react";
import { fileToInput, guessMediaType } from "./attachmentInput";
import type { AttachmentInput } from "../types";

/** A pending attachment, with the label the strip shows for it. */
export interface PendingAttachment {
  input: AttachmentInput;
  name: string;
}

export interface AttachmentDraft {
  pending: PendingAttachment[];
  addFiles: (files: readonly File[]) => Promise<void>;
  addLink: (url: string, label: string) => void;
  removeAt: (index: number) => void;
  clear: () => void;
  /** What a post carries; empty is the ordinary case (CMT-FR-47). */
  inputs: AttachmentInput[];
}

/**
 * CMT-FR-46: what a composer has queued, held until the comment is posted.
 *
 * `controlled` hands the strip to an owner outside this component. A conversation
 * the author has moved out of its rail keeps its pending attachments through
 * every mode change and through the surface it was in being unmounted
 * (`CVP-conversation-presentation.md` CVP-FR-47), which local state cannot do —
 * so its presentation instance holds them and passes them in here. Every composer
 * of a conversation nobody has moved passes nothing and keeps its own state,
 * which is what makes the registry cost such a conversation nothing.
 */
export function useAttachmentDraft(controlled?: {
  pending: readonly PendingAttachment[];
  onChange: (next: PendingAttachment[]) => void;
}): AttachmentDraft {
  const [local, setLocal] = useState<PendingAttachment[]>([]);
  const pending = controlled ? [...controlled.pending] : local;
  // Read through a ref so two files dropped in one gesture do not each start
  // from the same stale list, as `useDiscussionComposer` does for the same reason.
  const pendingRef = useRef(pending);
  pendingRef.current = pending;
  const setPending = (
    update: (prev: PendingAttachment[]) => PendingAttachment[],
  ) => {
    if (controlled) controlled.onChange(update(pendingRef.current));
    else setLocal(update);
  };

  const addFiles = async (files: readonly File[]) => {
    const encoded = await Promise.all(
      files.map(async (file) => ({
        input: await fileToInput(file),
        name: file.name !== "" ? file.name : "attachment",
      })),
    );
    setPending((prev) => [...prev, ...encoded]);
  };

  const addLink = (url: string, label: string) => {
    const trimmed = url.trim();
    if (trimmed === "") return;
    const name = label.trim();
    setPending((prev) => [
      ...prev,
      {
        input: {
          kind: "url",
          url: trimmed,
          mediaType: guessMediaType(trimmed),
          ...(name === "" ? {} : { label: name }),
        },
        name: name === "" ? trimmed : name,
      },
    ]);
  };

  return {
    pending,
    addFiles,
    addLink,
    removeAt: (index) => setPending((prev) => prev.filter((_, i) => i !== index)),
    clear: () => setPending(() => []),
    inputs: pending.map((p) => p.input),
  };
}
