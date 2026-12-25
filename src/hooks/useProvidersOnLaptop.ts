/**
 * While the caller is mounted, the commands of the compute providers run on the
 * laptop, also in a window of an environment: a cloud host belongs to the laptop
 * (`../../specifications/core/CLH-cloud-hosts.md` CLH-FR-ZFCF). Call it before
 * the hooks that read the providers.
 */
import { useEffect } from "react";

import { runProvidersOnLaptop } from "../api/invoke";

export function useProvidersOnLaptop(): void {
  useEffect(() => runProvidersOnLaptop(), []);
}
