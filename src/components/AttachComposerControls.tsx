/**
 * The Attach control of a comment composer and the strip that shows what is
 * queued (`CMT-comments.md` CMT-FR-45, CMT-FR-46, CMT-FR-HQDV).
 */
import { isImeComposing } from "../imeComposition";
import { useEffect, useRef, useState } from "react";
import {
  ATTACH_ACCEPT,
  base64ByteLength,
  formatByteSize,
  isDocumentMediaType,
} from "./commentDocuments";
import { Icon } from "./icons";
import type { PendingAttachment } from "./useAttachmentDraft";

/**
 * CMT-FR-45: the Attach control, offering a file and a link.
 *
 * Two entries rather than one because the protocol carries both kinds and each
 * is reached differently — a file comes from the machine, a link is typed. Drop
 * and paste are wired by the composer that owns this control rather than here,
 * since they are events on the text area, not on the button.
 */
export function AttachControl({
  disabled,
  onFiles,
  onLink,
  onOpen,
  dismissSignal,
  align = "trailing",
}: {
  disabled: boolean;
  onFiles: (files: readonly File[]) => void;
  onLink: (url: string, label: string) => void;
  /** CMT-FR-32: told when this surface opens, so the card can close its others. */
  onOpen?: () => void;
  /** CMT-FR-32: raised by the card when one of its *other* surfaces opened. */
  dismissSignal?: number;
  /**
   * Which of the control's own edges the menu hangs from — the edge that has
   * the composer behind it, so the menu opens across the field rather than out
   * of it. A control leading its field (`.comment-composer__row`) anchors
   * leading; one trailing a control row anchors trailing, the default.
   */
  align?: "leading" | "trailing";
}) {
  const [open, setOpen] = useState(false);
  const [linking, setLinking] = useState(false);
  const [url, setUrl] = useState("");
  const [label, setLabel] = useState("");
  const fileRef = useRef<HTMLInputElement>(null);
  const toggleRef = useRef<HTMLButtonElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);

  /**
   * Close, and put focus back where it came from.
   *
   * Without the second half, dismissing the menu drops focus to `<body>` and a
   * keyboard user's next Tab restarts from the top of the document rather than
   * from the composer they were working in.
   */
  const close = (restoreFocus: boolean) => {
    setOpen(false);
    setLinking(false);
    if (restoreFocus) toggleRef.current?.focus();
  };

  // CMT-FR-32: the card's other transient surfaces dismiss this one.
  useEffect(() => {
    if (dismissSignal === undefined) return;
    setOpen(false);
    setLinking(false);
  }, [dismissSignal]);

  // CMT-FR-32: Escape or an outside pointer-down closes it, and neither invokes
  // anything. `mousedown` rather than `click` so the surface is gone before
  // whatever was clicked acts — the same treatment the card's overflow menu has.
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || isImeComposing(e)) return;
      e.stopPropagation();
      close(true);
    };
    const onDown = (e: MouseEvent) => {
      if (!rootRef.current?.contains(e.target as Node)) close(false);
    };
    document.addEventListener("keydown", onKey);
    document.addEventListener("mousedown", onDown);
    return () => {
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("mousedown", onDown);
    };
  }, [open]);

  const confirmLink = () => {
    if (url.trim() === "") return;
    onLink(url, label);
    setUrl("");
    setLabel("");
    close(true);
  };

  return (
    <div
      className="comment-attach"
      data-align={align}
      /* CVP-FR-44: a surface that takes Escape for itself. The detached overlay
         minimizes on Escape, and its React handler runs at the root container —
         above this control but below the `document` listener that closes this
         menu — so nothing this control does to the event can stop it. The
         overlay reads this flag instead, and dismissing a menu never costs the
         author the conversation it was opened in. */
      data-surface-open={open ? "true" : undefined}
      ref={rootRef}
    >
      <button
        ref={toggleRef}
        className="btn btn--ghost btn--icon-sm"
        aria-label="Attach"
        title="Attach"
        aria-expanded={open}
        disabled={disabled}
        data-testid="comment-attach-button"
        onClick={() => {
          const next = !open;
          setOpen(next);
          setLinking(false);
          if (next) onOpen?.();
        }}
      >
        <Icon.Paperclip size={13} />
      </button>
      <input
        ref={fileRef}
        type="file"
        multiple
        hidden
        aria-hidden="true"
        tabIndex={-1}
        accept={ATTACH_ACCEPT}
        data-testid="comment-attach-file-input"
        onChange={(e) => {
          const files = Array.from(e.target.files ?? []);
          // Cleared so choosing the same file twice in a row still fires.
          e.target.value = "";
          if (files.length > 0) onFiles(files);
          close(false);
        }}
      />
      {open && !linking && (
        <div className="comment-attach__menu" role="menu">
          <button role="menuitem" onClick={() => fileRef.current?.click()}>
            Attach a file…
          </button>
          <button role="menuitem" onClick={() => setLinking(true)}>
            Attach a link…
          </button>
        </div>
      )}
      {open && linking && (
        <div className="comment-attach__menu comment-attach__link" role="group">
          <input
            className="input"
            aria-label="Attachment address"
            placeholder="Address of the image or file"
            value={url}
            autoFocus
            onChange={(e) => setUrl(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !isImeComposing(e)) {
                e.preventDefault();
                confirmLink();
              }
            }}
          />
          <input
            className="input"
            aria-label="Attachment label"
            placeholder="Label, optional"
            value={label}
            onChange={(e) => setLabel(e.target.value)}
          />
          <button
            className="btn btn--ghost"
            aria-label="Attach link"
            disabled={url.trim() === ""}
            onClick={confirmLink}
          >
            Attach link
          </button>
        </div>
      )}
    </div>
  );
}

/**
 * A key for a pending entry that stays with the entry when an earlier one is
 * removed. An index key would move each later chip's state, its focus included,
 * onto its neighbour. The entries are kept by reference from add to post, so
 * the object is the identity.
 */
const pendingKeys = new WeakMap<PendingAttachment, number>();
let nextPendingKey = 0;
function pendingKey(item: PendingAttachment): number {
  let key = pendingKeys.get(item);
  if (key === undefined) {
    key = ++nextPendingKey;
    pendingKeys.set(item, key);
  }
  return key;
}

/** CMT-FR-46: what is queued, each entry removable before the comment is posted. */
export function PendingAttachmentStrip({
  pending,
  onRemove,
}: {
  pending: readonly PendingAttachment[];
  onRemove: (index: number) => void;
}) {
  if (pending.length === 0) return null;
  return (
    <div className="comment-attach__pending" data-testid="comment-pending-attachments">
      {pending.map((item, i) => {
        const document = item.input.kind === "inline" && isDocumentMediaType(item.input.mediaType);
        return (
        <span
          key={pendingKey(item)}
          className={document ? "comment-attach__chip comment-attach__chip--document" : "comment-attach__chip"}
          // CMT-FR-HQDV: a document chip is keyboard reachable, named by its
          // filename, and has no view action.
          role={document ? "group" : undefined}
          aria-label={document ? item.name : undefined}
          tabIndex={document ? 0 : undefined}
          data-testid={document ? "comment-pending-document" : undefined}
        >
          {item.input.kind === "url" ? (
            <Icon.Link size={11} />
          ) : item.input.kind === "proposalHunk" ? (
            // PCR-FR-LKWR: the edit or the diagram step that the message is about.
            <Icon.Diff size={11} />
          ) : (
            <Icon.Paperclip size={11} />
          )}
          <span className="comment-attach__chip-name">{item.name}</span>
          {document && item.input.kind === "inline" && (
            <>
              <span className="comment-attach__chip-type" title={item.input.mediaType}>
                {item.input.mediaType}
              </span>
              <span className="comment-attach__chip-size">
                {formatByteSize(base64ByteLength(item.input.data))}
              </span>
            </>
          )}
          <button
            aria-label={`Remove attachment ${item.name}`}
            title="Remove attachment"
            onClick={() => onRemove(i)}
          >
            <Icon.X size={11} />
          </button>
        </span>
        );
      })}
    </div>
  );
}
