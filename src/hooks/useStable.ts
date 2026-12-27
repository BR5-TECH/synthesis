import { useCallback, useLayoutEffect, useRef } from "react";

/**
 * One function for the life of the component, which calls the newest `handler`. It is for
 * a handler that a memoised child gets, and it is called from an event or from a render of
 * that child, never during the render that made it.
 */
export function useStable<A extends unknown[], R>(handler: (...args: A) => R): (...args: A) => R {
  const newest = useRef(handler);
  useLayoutEffect(() => {
    newest.current = handler;
  });
  return useCallback((...args: A) => newest.current(...args), []);
}
