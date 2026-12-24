/**
 * One read of a list for all the surfaces of a window that ask for it
 * (`../../specifications/ui/GRU-graduation-runs.md`, "Non-functional requirements").
 *
 * Each surface reads the list again on the same event. On a slow connection the
 * reads would pile up. So while one runs, no second one starts. Who asks in the
 * meantime gets the read that follows it, because the one that runs can be older
 * than the change.
 */
const resets = new Set<() => void>();

export function sharedRead<T>(read: () => Promise<T>): () => Promise<T> {
  let running: Promise<T> | null = null;
  let next: Promise<T> | null = null;
  resets.add(() => {
    running = null;
    next = null;
  });
  const start = (): Promise<T> => {
    const mine = read();
    running = mine;
    const done = () => {
      if (running === mine) running = null;
    };
    void mine.then(done, done);
    return mine;
  };
  return () => {
    if (!running) return start();
    if (!next) {
      const before = running;
      const follows = before
        .then(() => {}, () => {})
        .then(() => {
          if (next === follows) next = null;
          return start();
        });
      next = follows;
    }
    return next;
  };
}

/** A read that a test left open must not hold up the next test. */
export function resetSharedReadsForTest(): void {
  resets.forEach((reset) => reset());
}
