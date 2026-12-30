/**
 * What a list in the side remembers while the side stays open, so that **Back**
 * returns to it as the author left it (`AFT-all-features.md` AFT-FR-CUPL).
 */
import { createContext, useContext, useEffect, useState, type Dispatch, type SetStateAction } from "react";

export const SideMemory = createContext<Map<string, unknown> | null>(null);

export function useKept<T>(key: string, initial: T): [T, Dispatch<SetStateAction<T>>] {
  const memory = useContext(SideMemory);
  const [value, setValue] = useState<T>(() => (memory?.has(key) ? (memory.get(key) as T) : initial));
  useEffect(() => {
    memory?.set(key, value);
  }, [memory, key, value]);
  return [value, setValue];
}
