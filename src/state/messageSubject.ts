/**
 * The subject of the next message in the Dashboard conversation
 * (`DSH-dashboard.md` DSH-FR-ODRO, `DSD-dashboard-side.md` DSD-FR-OWCO,
 * DSD-FR-NELW, `GPR-gerald-presence.md` GPR-FR-AAVO). One subject at a time,
 * outside React, because the Dashboard, a document tab, and the small window
 * of the agent show one conversation.
 */
import { useSyncExternalStore } from "react";

import type { AttachmentInput, FactorySelection } from "../types";

export interface MessageSubject {
  /** The name on the chip, and above the text of the sent message. */
  label: string;
  /** What the turn receives as the selection of the author. */
  selection?: FactorySelection;
  /** An edit, or one step of its drawing. */
  attachment?: AttachmentInput;
  /** A passage, with the place that it is from. */
  quote?: { text: string; from: string };
}

let subject: MessageSubject | null = null;
const listeners = new Set<() => void>();

export function setMessageSubject(next: MessageSubject | null): void {
  if (subject === next) return;
  subject = next;
  listeners.forEach((listener) => listener());
}

export const readMessageSubject = (): MessageSubject | null => subject;

export function useMessageSubject(): MessageSubject | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    readMessageSubject,
    readMessageSubject,
  );
}

/** The longest passage that goes with a message. */
const QUOTE_LIMIT = 1200;

/** DSD-FR-NELW: the text of a message with its passage above it, as a quote with its place. */
export function withQuote(body: string, held: MessageSubject | null): string {
  const quote = held?.quote;
  if (!quote) return body;
  const text = quote.text.length > QUOTE_LIMIT ? `${quote.text.slice(0, QUOTE_LIMIT)}…` : quote.text;
  // A subject with no passage is its place alone.
  const lines = text === "" ? [] : [...text.split("\n").map((line) => `> ${line}`), ">"];
  return `${[...lines, `> *${quote.from}*`].join("\n")}\n\n${body}`;
}
