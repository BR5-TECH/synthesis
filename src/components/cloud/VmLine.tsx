/**
 * The line of a window whose environment is on a cloud host with no connection
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-RCLK).
 */
import { useEffect, useState } from "react";

import * as api from "../../api";
import { getWindowProjectId } from "../../api/invoke";
import { useProvidersOnLaptop } from "../../hooks/useProvidersOnLaptop";
import { logWarn } from "../../logging";
import { formatSectionAddress } from "../../settingsWindow";
import { refreshCloudHosts } from "../../state/cloudHosts";
import type { CloudHost, Environment } from "../../types";
import { ComputeFix } from "../compute/ComputeFix";
import { computeErrorCode } from "../compute/computeText";
import { secondsUntil } from "../environments/environmentText";

const NEEDS_THE_AUTHOR = ["login_required", "permission_missing", "token_rejected"];

export type VmTrouble = "starts" | "stopped" | "author" | "capacity" | "gone";

/** What the VM has to do with the lost connection, or `null` for a usual one. */
export function vmTrouble(environment: Environment, host: CloudHost): VmTrouble | null {
  const code = environment.failure?.code ?? "";
  if (host.state === "gone" || code === "machine_destroyed") return "gone";
  if (NEEDS_THE_AUTHOR.includes(code)) return "author";
  if (code === "capacity_unavailable") return "capacity";
  if (environment.step === "start_machine" || host.state === "starting") return "starts";
  return host.state === "stopped" && environment.state === "disconnected" ? "stopped" : null;
}

interface VmLineProps {
  environment: Environment;
  host: CloudHost;
  trouble: VmTrouble;
  nowMs: number;
}

export function VmLine({ environment, host, trouble, nowMs }: VmLineProps) {
  useProvidersOnLaptop();
  const { name, failure, nextTryMs } = environment;
  const next = nextTryMs === null ? "Trying now." : `Next try in ${secondsUntil(nextTryMs, nowMs)} s.`;
  const text = {
    starts: `${name} was stopped. It starts now, and this window connects by itself.`,
    stopped: `${name} is stopped, so its runs wait.`,
    author: `${name} cannot start. ${failure?.message ?? ""}`,
    capacity: `${name} cannot start. ${failure?.message ?? "The provider has no free machine now."} ${next}`,
    gone: `${name} does not exist at the provider any more.`,
  }[trouble];
  const again = () => void api.retryEnvironment(environment.id).catch(() => {});
  return (
    <div className="env-line" role="status" data-state={trouble === "gone" ? "failed" : trouble}>
      <span className="env-line__text">{text.trim()}</span>
      {trouble === "author" && (
        <ComputeFix
          providerId={host.providerId}
          label={name}
          code={failure?.code}
          onFixed={again}
        />
      )}
      {(trouble === "capacity" || trouble === "stopped") && (
        <button type="button" className="btn btn--default btn--sm" onClick={again}>
          {trouble === "stopped" ? "Start and connect" : "Try now"}
        </button>
      )}
      {trouble === "capacity" && (
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          onClick={() =>
            void api
              .openSettingsWindow(formatSectionAddress("global", "environments"))
              .catch(() => {})
          }
        >
          Change the size…
        </button>
      )}
      {trouble === "starts" && (
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          onClick={() => void api.disconnectEnvironment(environment.id).catch(() => {})}
        >
          Cancel
        </button>
      )}
      {trouble === "gone" && <GoneActions host={host} />}
    </div>
  );
}

function GoneActions({ host }: { host: CloudHost }) {
  const [copy, setCopy] = useState<string | null>(null);
  useEffect(() => {
    const project = getWindowProjectId();
    if (!project) return;
    let live = true;
    void api
      .findLaptopCopy(project)
      .then((found) => live && setCopy(found ?? null))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  const act = (what: string, work: () => Promise<unknown>) => () =>
    void work().catch((reason: unknown) =>
      logWarn(["frontend", "remote"], "an act for a VM that is gone did not work", {
        what,
        code: computeErrorCode(reason),
      }),
    );
  return (
    <>
      {copy && (
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={act("open_copy", () => api.openProjectWindow(copy))}
        >
          Open the local copy
        </button>
      )}
      <button
        type="button"
        className="btn btn--ghost btn--sm"
        onClick={act("forget", () => api.forgetCloudHost(host.id).then(refreshCloudHosts))}
      >
        Remove the VM from the list
      </button>
    </>
  );
}
