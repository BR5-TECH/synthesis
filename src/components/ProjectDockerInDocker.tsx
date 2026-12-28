/**
 * Project settings → Docker → **Docker-in-Docker** (SET-FR-21, SET-FR-NXDV,
 * SET-FR-JMHE, SET-FR-PQLA, SET-FR-PMHB, SET-FR-HVDC).
 *
 * One checkbox above the vendor tabs, because the setting belongs to the whole
 * project and not to one vendor. Under Microsandbox, a selector follows it that
 * chooses between a Docker daemon in the VM and the host Docker socket. While
 * the host socket applies, a socket path field and a Host gateway toggle
 * follow. Every change persists at once through
 * "save docker in docker settings", so the controls hold no dirty state and take
 * no part in the per-section save model of SET-FR-08.
 *
 * The section checks nothing about the socket and reaches no daemon. The socket
 * is checked when a run starts and when a container launches.
 */
import { SettingsCard, SettingsError, SettingsRow } from "./settings/SettingsRow";
import { isImeComposing } from "../imeComposition";
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import type { DockerInDockerSettings, DockerInDockerState, UnderMicrosandbox } from "../types";

const NOT_READ_MESSAGE =
  "The Docker-in-Docker settings could not be read, so nothing is shown and nothing was changed.";

/** PSS-FR-VRHC: a save's typed refusal, in words that say what to do. */
export function dockerInDockerRefusalMessage(error: unknown): string {
  const raw = String(error instanceof Error ? error.message : (error ?? ""));
  if (raw.includes("docker_socket_path_invalid")) {
    return "The socket path must be a full path, such as /var/run/docker.sock. It must not hold a comma or a line break. Nothing was saved.";
  }
  if (raw.includes("docker_in_docker_unsupported")) {
    return "Docker-in-Docker is not available on this platform. Nothing was saved.";
  }
  if (raw.includes("underMicrosandbox") || raw.includes("unknown variant")) {
    return "That choice for Microsandbox is not known. Nothing was saved.";
  }
  return raw || "That could not be saved. Nothing was changed.";
}

/** SET-FR-PMHB: the two choices under Microsandbox, with their trade-off. */
export const UNDER_MICROSANDBOX_CHOICES: [UnderMicrosandbox, string, string][] = [
  [
    "vm_daemon",
    "Docker daemon in the VM",
    "Keeps the microVM isolation. The VM starts a Docker daemon of its own, so the project's image must hold dockerd.",
  ],
  [
    "host_socket",
    "No isolation: use the host Docker socket",
    "Gives up the isolation for the implementation runs of this project. Their agents run in a Docker container with the host Docker socket, as with Isolation None.",
  ],
];

/**
 * SET-FR-HVDC: what the project's image must hold for each way the agent gets
 * Docker, with one example Dockerfile line (EAC-FR-MRTJ). The host socket
 * shape needs the Docker CLI and `stat`. The VM daemon shape needs `dockerd`,
 * `iptables` and the Docker CLI.
 */
export const IMAGE_REQUIREMENTS: Record<"host_socket" | "vm_daemon", [string, string]> = {
  host_socket: [
    "The project's image must hold the Docker CLI (docker) and stat. Without the Docker CLI, the agent finds no docker command. For example, add this line to the Dockerfile:",
    "COPY --from=docker:29-cli /usr/local/bin/docker /usr/local/bin/docker",
  ],
  vm_daemon: [
    "The project's image must hold dockerd, iptables and the Docker CLI (docker). On Debian 13, the Docker CLI is the package docker-cli, which docker.io does not install alone. For example, add this line to the Dockerfile:",
    "RUN apt-get update && apt-get install -y --no-install-recommends docker.io docker-cli iptables",
  ],
};

/** The code of a refusal alone: the path a refusal carries is the author's own. */
function refusalCode(error: unknown): string {
  const raw = String(error instanceof Error ? error.message : (error ?? ""));
  const match = /docker_socket_path_invalid|docker_in_docker_unsupported/.exec(raw);
  return match ? match[0] : "unknown";
}

export function ProjectDockerInDocker() {
  const [state, setState] = useState<DockerInDockerState | null>(null);
  const [loadFailed, setLoadFailed] = useState(false);
  const [pathDraft, setPathDraft] = useState("");
  const [error, setError] = useState<string | null>(null);
  const mounted = useRef(true);
  /** What the backend holds, as far as this window knows. */
  const confirmed = useRef<DockerInDockerSettings | null>(null);
  /**
   * What the controls ask for: every change lands here at once, so two changes
   * made before the first write returns are two writes of one record and the
   * later one carries the earlier one.
   */
  const desired = useRef<DockerInDockerSettings | null>(null);
  /** Writes go one after another, so the last change is the last write. */
  const chain = useRef<Promise<unknown>>(Promise.resolve());
  /**
   * SET-FR-PMHB: whether the machine's isolation is Microsandbox, under which
   * the selector shows. Read once on mount; `null` until it has landed, so no
   * control shows that the mode would hide, and `false` where it cannot be
   * read.
   */
  const [sandboxed, setSandboxed] = useState<boolean | null>(null);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useEffect(() => {
    let live = true;
    api
      .loadIsolationSettings()
      .then((loaded) => {
        if (live) setSandboxed(loaded?.settings.mode === "microsandbox");
      })
      .catch((reason) => {
        logWarn(["frontend"], "the isolation mode could not be read", {
          code: refusalCode(reason),
        });
        if (live) setSandboxed(false);
      });
    return () => {
      live = false;
    };
  }, []);

  useEffect(() => {
    let live = true;
    api
      .loadDockerInDockerSettings()
      .then((loaded) => {
        if (!live) return;
        // A backend that answers nothing is read as the defaults it would hold.
        const found: DockerInDockerState = loaded ?? {
          enabled: false,
          socketPath: "",
          hostGateway: false,
          underMicrosandbox: "vm_daemon",
          defaultSocketPath: "",
          support: "supported",
        };
        confirmed.current = {
          enabled: found.enabled,
          socketPath: found.socketPath,
          hostGateway: found.hostGateway,
          // An older backend that holds no choice reads as the default.
          underMicrosandbox: found.underMicrosandbox ?? "vm_daemon",
        };
        desired.current = confirmed.current;
        setState({ ...found, underMicrosandbox: confirmed.current.underMicrosandbox });
        setPathDraft(found.socketPath);
      })
      .catch((reason) => {
        if (!live) return;
        setLoadFailed(true);
        logWarn(["frontend"], "the docker-in-docker settings could not be read", {
          code: refusalCode(reason),
        });
      });
    return () => {
      live = false;
    };
  }, []);

  /**
   * SET-FR-NXDV: persist the whole record at once. A change is a patch on what
   * the controls already ask for; a refusal restores the control to what the
   * backend holds.
   */
  const persist = useCallback((patch: Partial<DockerInDockerSettings>) => {
    const base = desired.current;
    if (!base) return Promise.resolve();
    const next: DockerInDockerSettings = {
      ...base,
      ...patch,
      socketPath: (patch.socketPath ?? base.socketPath).trim(),
    };
    desired.current = next;
    setState((current) => (current ? { ...current, ...next } : current));
    const write = chain.current.then(async () => {
      try {
        await api.saveDockerInDockerSettings(next);
        confirmed.current = next;
        if (!mounted.current) return;
        // Only the last write of a burst reports success, so an earlier one
        // does not clear a refusal that a later one is about to raise.
        if (desired.current === next) setError(null);
        setPathDraft((draft) => (draft.trim() === next.socketPath ? next.socketPath : draft));
        logInfo(["frontend"], "docker-in-docker settings saved", {
          enabled: next.enabled,
          hostGateway: next.hostGateway,
          underMicrosandbox: next.underMicrosandbox,
        });
      } catch (reason) {
        logWarn(["frontend"], "docker-in-docker settings were refused", {
          code: refusalCode(reason),
        });
        const held = confirmed.current;
        if (held) desired.current = held;
        if (!mounted.current) return;
        setError(dockerInDockerRefusalMessage(reason));
        if (held) {
          setState((current) => (current ? { ...current, ...held } : current));
          setPathDraft(held.socketPath);
        }
      }
    });
    chain.current = write;
    return write;
  }, []);

  if (loadFailed) {
    return (
      <p className="docker-alert" role="alert">
        {NOT_READ_MESSAGE}
      </p>
    );
  }
  if (!state || sandboxed === null) {
    return (
      <p className="docker-state" style={{ margin: 0 }}>
        Reading the Docker-in-Docker settings…
      </p>
    );
  }

  const unsupported = state.support === "unsupported";
  const active = state.enabled && !unsupported;
  // SET-FR-JMHE: the host socket applies while the isolation is None, and
  // under Microsandbox only where the project selects it.
  const hostSocket = !sandboxed || state.underMicrosandbox === "host_socket";
  const commitPath = () => {
    if (pathDraft.trim() === state.socketPath) return;
    void persist({ socketPath: pathDraft });
  };

  return (
    <SettingsCard>
      <SettingsRow
        setting="project/docker:docker-in-docker"
        htmlFor="docker-in-docker"
        note="Gives the agent container access to this machine's Docker daemon, so that it can start containers of its own. Kept on this machine, and not committed with the project."
        below={
          <>
            {unsupported && (
              <p className="docker-state docker-in-docker__note" data-platform="unsupported">
                Docker-in-Docker is not available on Windows. A named pipe cannot be mounted into
                the agent container.
              </p>
            )}
            {state.support === "best_effort" && (
              <p className="docker-state docker-in-docker__note" data-platform="best-effort">
                On macOS, access is best effort. The agent gets the group that the socket has in a
                container. The application reads that group with stat in the image, so an image with
                no stat may give the agent no access to the daemon.
              </p>
            )}
            {sandboxed && active && (
              <fieldset className="docker-in-docker__choices" data-isolation="microsandbox">
                <legend className="docker-in-docker__legend">
                  Isolation is Microsandbox in Settings → Runs → Isolation. Choose how the agent
                  gets Docker:
                </legend>
                {UNDER_MICROSANDBOX_CHOICES.map(([value, label, tradeOff]) => (
                  <label key={value} className="docker-in-docker__choice">
                    <input
                      type="radio"
                      name="docker-in-docker-under-microsandbox"
                      value={value}
                      checked={state.underMicrosandbox === value}
                      aria-describedby={`docker-in-docker-${value}-note`}
                      onChange={() => void persist({ underMicrosandbox: value })}
                    />
                    <span>
                      <span className="docker-in-docker__choice-label">{label}</span>
                      <span
                        id={`docker-in-docker-${value}-note`}
                        className="docker-state docker-in-docker__note"
                      >
                        {tradeOff}
                      </span>
                    </span>
                  </label>
                ))}
              </fieldset>
            )}
            {active && (
              <div
                className="docker-in-docker__image"
                data-shape={hostSocket ? "host-socket" : "vm-daemon"}
              >
                <p className="docker-state docker-in-docker__note">
                  {IMAGE_REQUIREMENTS[hostSocket ? "host_socket" : "vm_daemon"][0]}
                </p>
                <code className="docker-in-docker__dockerfile">
                  {IMAGE_REQUIREMENTS[hostSocket ? "host_socket" : "vm_daemon"][1]}
                </code>
              </div>
            )}
            {error && <SettingsError>{error}</SettingsError>}
          </>
        }
      >
        <input
          id="docker-in-docker"
          className="set-switch"
          type="checkbox"
          checked={state.enabled && !unsupported}
          disabled={unsupported}
          onChange={(e) => void persist({ enabled: e.target.checked })}
        />
      </SettingsRow>
      {active && hostSocket && (
        <>
          <SettingsRow
            setting="project/docker:docker-socket"
            htmlFor="docker-in-docker-socket"
            wide
            note={`An empty field means the default${
              state.defaultSocketPath ? `, ${state.defaultSocketPath}` : ""
            }. The container always sees the socket at /var/run/docker.sock.`}
          >
            <input
              id="docker-in-docker-socket"
              className="input input--mono"
              type="text"
              spellCheck={false}
              autoComplete="off"
              value={pathDraft}
              placeholder={state.defaultSocketPath}
              onChange={(e) => setPathDraft(e.target.value)}
              onBlur={commitPath}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !isImeComposing(e)) commitPath();
              }}
            />
          </SettingsRow>
          <SettingsRow setting="project/docker:host-gateway" htmlFor="docker-host-gateway">
            <input
              id="docker-host-gateway"
              className="set-switch"
              type="checkbox"
              role="switch"
              checked={state.hostGateway}
              onChange={(e) => void persist({ hostGateway: e.target.checked })}
            />
          </SettingsRow>
        </>
      )}
    </SettingsCard>
  );
}
