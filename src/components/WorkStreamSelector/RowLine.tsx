/**
 * One line under the facts of a stream row, with the control that belongs to it
 * at its end (`../../../specifications/ui/WSS-work-stream-selector.md`
 * WSS-FR-SJKS). Every line of a row is this one, so all of them share one left
 * edge, one size and one gap.
 */

import type { ReactNode } from "react";

export function RowLine({
  children,
  action,
  testId,
  title,
  announced = true,
}: {
  children: ReactNode;
  /** The control at the end of the line. */
  action?: ReactNode;
  testId?: string;
  title?: string;
  /** WSS-FR-RWLB: a line that says a state is announced when it changes. */
  announced?: boolean;
}) {
  return (
    <div className="stream-select__line">
      <p role={announced ? "status" : undefined} data-testid={testId} title={title}>
        {children}
      </p>
      {action}
    </div>
  );
}
