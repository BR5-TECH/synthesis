/**
 * DRV-FR-ZKWM: the difference that is open or asked is the subject of the
 * composer beside the page. A subject that the author chose stays.
 */
import { useEffect, useRef } from "react";

import { readMessageSubject, setMessageSubject, type MessageSubject } from "../../state/messageSubject";
import type { DriftDifference } from "../../types";

export function subjectOf(checkId: string, { id, kind, question, statement }: DriftDifference): MessageSubject {
  return {
    label: kind === "your_call" ? question : statement,
    // The agent reads the difference by these ids.
    quote: { text: statement, from: `The difference ${id} of the drift check ${checkId}` },
  };
}

export function useDriftSubject(checkId: string, difference: DriftDifference | null, sent: number | undefined): void {
  const own = useRef<MessageSubject | null>(null);
  const latest = useRef(difference);
  latest.current = difference;
  const isOn = sent !== undefined;
  const key = difference ? `${difference.id} ${difference.kind} ${difference.basis}` : null;
  useEffect(() => {
    const held = readMessageSubject();
    const isOwn = held !== null && held === own.current;
    if (!isOn || (held !== null && !isOwn)) return;
    own.current = latest.current ? subjectOf(checkId, latest.current) : null;
    setMessageSubject(own.current);
  }, [checkId, key, isOn, sent]);
  useEffect(
    () => () => {
      if (own.current !== null && readMessageSubject() === own.current) setMessageSubject(null);
    },
    [],
  );
}
