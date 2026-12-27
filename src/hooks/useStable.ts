import { useCallback, useRef } from "react";

/**
 * One function for the life of the component, which calls the newest `handler`. It is for
 * a handler that a memoised child gets. The handler only reads.
 */
export function useStable<A extends unknown[], R>(handler: (...args: A) => R): (...args: A) => R {
  const newest = useRef(handler);
  // A child calls it while it renders, which is before an effect of this component runs.
  newest.current = handler;
  return useCallback((...args: A) => newest.current(...args), []);
}
