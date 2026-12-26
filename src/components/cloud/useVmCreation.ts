/**
 * The creation of one cloud host
 * (`../../../specifications/core/CLH-cloud-hosts.md` CLH-FR-YNAF, CLH-FR-BUPP).
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { refreshCloudHosts, useCloudHosts } from "../../state/cloudHosts";
import type { CloudHost, CreatedCloudHost, HostNeed } from "../../types";
import { computeErrorCode, computeErrorMessage } from "../compute/computeText";
import type { ChosenOffer } from "./useNeed";

interface Making {
  name: string;
  chosen: ChosenOffer;
  /** The hosts that were there before. */
  before: ReadonlySet<string>;
}

export interface VmFailure {
  code: string;
  message: string;
}

export function useVmCreation() {
  const hosts = useCloudHosts();
  const [making, setMaking] = useState<Making | null>(null);
  const [failure, setFailure] = useState<VmFailure | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const wasCancelled = useRef(false);
  const ids = useRef(hosts);
  ids.current = hosts;

  /** The new record, once the backend told of it. */
  const host: CloudHost | null =
    (making &&
      hosts.find(
        (one) =>
          !making.before.has(one.id) &&
          one.name === making.name &&
          one.providerId === making.chosen.providerId,
      )) ??
    null;

  const create = async (
    chosen: ChosenOffer,
    name: string,
    need: HostNeed | null,
    project: string | null,
  ): Promise<CreatedCloudHost | null> => {
    wasCancelled.current = false;
    setCancelling(false);
    setFailure(null);
    setMaking({ name, chosen, before: new Set(ids.current.map((one) => one.id)) });
    try {
      const made = await api.createCloudHost(chosen.providerId, chosen.offer, name, need, project);
      logInfo(["frontend", "remote"], "a cloud host is ready", {});
      if (!wasCancelled.current) return made;
      // The cancel came after the last step.
      await api.deleteCloudHost(made.host.id);
      return null;
    } catch (reason) {
      const code = computeErrorCode(reason);
      logWarn(["frontend", "remote"], "a cloud host was not created", { code });
      // A cancel that also deleted the VM has nothing more to say.
      if (!wasCancelled.current || code !== "cancelled")
        setFailure({ code, message: computeErrorMessage(reason) });
      return null;
    } finally {
      setMaking(null);
      setCancelling(false);
      void refreshCloudHosts();
    }
  };

  const cancel = () => {
    wasCancelled.current = true;
    setCancelling(true);
  };
  // The record has no id until the backend tells of it.
  const hostId = host?.id;
  useEffect(() => {
    if (!cancelling || !hostId) return;
    void api.cancelCloudHostCreation(hostId).catch((reason) => {
      logWarn(["frontend", "remote"], "the creation of a cloud host was not cancelled", {
        code: computeErrorCode(reason),
      });
    });
  }, [cancelling, hostId]);

  return {
    /** The VM that is made now. */
    making,
    host,
    phase: host?.phase ?? "create_vm",
    detail: host?.detail,
    failure,
    clear: () => setFailure(null),
    cancelling,
    create,
    cancel,
  };
}
