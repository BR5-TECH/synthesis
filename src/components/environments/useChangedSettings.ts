/** The settings that changed on this computer after their copy (RNV-FR-CHNG). */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import type { SettingsGroup } from "../../types";

/** The groups, and the way to read them again. A read that fails names none. */
export function useChangedSettings(
  environment: string,
): readonly [readonly SettingsGroup[], () => void] {
  const [changed, setChanged] = useState<readonly SettingsGroup[]>([]);
  const latest = useRef(0);
  const read = useCallback(() => {
    const mine = ++latest.current;
    void api
      .listChangedSettings(environment)
      .then((groups) => mine === latest.current && setChanged(groups ?? []))
      .catch(() => {});
  }, [environment]);
  useEffect(() => {
    read();
    return () => {
      latest.current += 1;
    };
  }, [read]);
  return [changed, read];
}
