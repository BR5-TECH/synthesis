/**
 * The mark of the default agent (`GPR-gerald-presence.md` GPR-FR-PJDT): one cube
 * of the mark of the application. With `quiet` it is an outline.
 */
export function AgentMark({ size = 14, quiet = false, works = false }: { size?: number; quiet?: boolean; works?: boolean }) {
  if (quiet) {
    return (
      <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinejoin="round" aria-hidden="true">
        <path d="m12 2.5 8.5 4.75v9.5L12 21.5l-8.5-4.75v-9.5L12 2.5Z" />
        <path d="M3.5 7.25 12 12l8.5-4.75M12 12v9.5" />
      </svg>
    );
  }
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <path d="m12 2 9 5-9 5-9-5 9-5Z" fill="var(--accent)" fillOpacity="0.45" />
      <path d="m3 7 9 5v10l-9-5V7Z" fill="var(--accent)" />
      <path d="m21 7-9 5v10l9-5V7Z" fill={works ? "var(--live)" : "var(--accent)"} fillOpacity={works ? "0.65" : "0.7"} />
    </svg>
  );
}
