/**
 * WSS-FR-DGAG: the resting label of the control names how many live streams
 * the project holds, and how many of them are busy.
 *
 * WSS-FR-UTJN: while the newest listing failed, the label gives no count,
 * because a failed listing does not say that the project holds no stream.
 */
export function streamsChromeLabel(live: number, busy: number, listingFailed: boolean): string {
  if (listingFailed) return "Streams unavailable";
  const count = `${live} stream${live === 1 ? "" : "s"}`;
  return busy > 0 ? `${count} · ${busy} busy` : count;
}
