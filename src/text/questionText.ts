/**
 * DQA-FR-JADB: a recorded text of a question set as a person reads it, with no
 * provider citation marker and no spoken part. The question, its context, its
 * labels, and its descriptions all use it. The recorded text does not change.
 */
import { stripCitationMarkers } from "./citationMarkers";
import { visibleBody } from "./spokenPart";

export function questionText(recorded: string): string {
  return visibleBody(stripCitationMarkers(recorded));
}
