/**
 * One read of a list for all the surfaces of a window that ask for it
 * (`../../specifications/ui/GRU-graduation-runs.md`, "Non-functional requirements").
 *
 * Each surface reads the list again on the same event. On a slow connection the
 * reads would pile up. So while one runs, no second one starts. Who asks in the
 * meantime gets the read that follows it, because the one that runs can be older
 * than the change.
 *
 * `scope` names what the read is about, which is the project of the window. A read
 * of one project does not hold up that of the next one.
 */
const resets = new Set<() => void>();

interface Slot<T> {
  running: Promise<T> | null;
  next: Promise<T> | null;
}

export function sharedRead<T>(read: () => Promise<T>, scope: () => string | null): () => Promise<T> {
  let current: string | null = null;
  let slot: Slot<T> = { running: null, next: null };
  resets.add(() => {
    slot = { running: null, next: null };
  });
  const start = (own: Slot<T>): Promise<T> => {
    const mine = read();
    own.running = mine;
    const done = () => {
      if (own.running === mine) own.running = null;
    };
    void mine.then(done, done);
    return mine;
  };
  return () => {
    const now = scope();
    if (now !== current) {
      current = now;
      slot = { running: null, next: null };
    }
    const own = slot;
    const before = own.running;
    if (!before) return start(own);
    own.next ??= before
      .then(() => {}, () => {})
      .then(() => {
        own.next = null;
        // The window has another project now, and nobody waits for this one.
        return own === slot && scope() === now ? start(own) : before;
      });
    return own.next;
  };
}

/** A read that a test left open must not hold up the next test. */
export function resetSharedReadsForTest(): void {
  resets.forEach((reset) => reset());
}
