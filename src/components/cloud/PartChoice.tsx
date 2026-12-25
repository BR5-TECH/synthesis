/**
 * The two kinds of destination: a computer that is there, or a new VM
 * (`../../../specifications/ui/MPU-move-project-ui.md` MPU-FR-GMOC,
 * `../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-QILF).
 */
import { useId } from "react";

export type Part = "computers" | "vm";

const PARTS: readonly [Part, string][] = [
  ["computers", "Your computers"],
  ["vm", "New VM"],
];

export function PartChoice({ part, onChange }: { part: Part; onChange: (part: Part) => void }) {
  const id = useId();
  return (
    <div className="set-segments move-parts" role="radiogroup" aria-label="Kind of destination">
      {PARTS.map(([key, text]) => (
        <label key={key} className="set-segments__choice">
          <input
            type="radio"
            name={`${id}-part`}
            checked={part === key}
            onChange={() => onChange(key)}
          />
          <span>{text}</span>
        </label>
      ))}
    </div>
  );
}
