/**
 * Global settings → **Isolation** (GLS-FR-YAEA through GLS-FR-GHYV).
 *
 * Whether the agents of graduation runs run inside a Microsandbox micro VM,
 * and with how many CPU cores, how much RAM, and what local network access.
 * The mode governs stream runs, direct runs, and merge runs, and no other
 * agentic CLI launch.
 *
 * Every change applies at once through "save isolation settings", so the
 * section holds no dirty state and contributes nothing to the save-before-close
 * sweep of GLS-FR-13. A refused save keeps the previous value in the control
 * and renders the refusal inline. Mounting reads the stored record and the
 * facts of this machine, and boots no VM.
 */
import {
  SettingsCard,
  SettingsError,
  SettingsMore,
  SettingsRange,
  SettingsRow,
  SettingsSegments,
} from "./settings/SettingsRow";
import { isImeComposing } from "../imeComposition";
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import type {
  IsolationMode,
  IsolationSettings as IsolationRecord,
  IsolationState,
  IsolationUnsupportedReason,
} from "../types";

/** GLS-FR-YAEA: the two choices, in order. */
export const ISOLATION_MODE_CHOICES: [IsolationMode, string][] = [
  ["none", "None"],
  ["microsandbox", "Microsandbox"],
];

/** GLS-FR-EZRL: the reason this machine cannot run Microsandbox, in words. */
export function unsupportedReasonMessage(
  reason: IsolationUnsupportedReason | null,
): string {
  switch (reason) {
    case "unsupported_platform":
      return "Microsandbox runs on Linux and macOS only. This platform cannot run it.";
    case "apple_silicon_required":
      return "Microsandbox needs a Mac with Apple Silicon. This Mac cannot run it.";
    case "kvm_missing":
      return "Microsandbox needs hardware virtualisation, and KVM (/dev/kvm) is missing on this machine.";
    case "kvm_inaccessible":
      return "Microsandbox needs hardware virtualisation, and your user cannot open KVM (/dev/kvm). Add your user to the group that owns it, then open this section again.";
    default:
      return "This machine cannot run Microsandbox.";
  }
}

/** GSS-FR-OAKR / GSS-FR-BVHS: a save's typed refusal, in words. */
export function isolationRefusalMessage(error: unknown): string {
  const raw = String(error instanceof Error ? error.message : (error ?? ""));
  if (raw.includes("isolation_unsupported")) {
    return "This machine cannot run Microsandbox. Nothing was saved.";
  }
  if (raw.includes("cpus_out_of_range")) {
    return "The CPU count must be between 1 and the CPU cores of this machine. Nothing was saved.";
  }
  if (raw.includes("memory_out_of_range")) {
    return "The RAM must be between 1 GB and the RAM of this machine. Nothing was saved.";
  }
  if (raw.includes("disk_out_of_range")) {
    return "The disk must be between 8 GB, or the disk size on a smaller disk, and the size of this disk. Nothing was saved.";
  }
  if (raw.includes("allowed_hosts_too_many")) {
    return "The list holds at most 64 entries. Nothing was saved.";
  }
  if (raw.includes("allowed_host_duplicate")) {
    return "The list already holds that entry. Nothing was saved.";
  }
  if (raw.includes("allowed_host_invalid")) {
    return "That is not an IP address, a CIDR range, or a host name. Nothing was saved.";
  }
  return raw || "That could not be saved. Nothing was changed.";
}

/** The code of a refusal alone: an entry the author typed can name a host. */
function refusalCode(error: unknown): string {
  const raw = String(error instanceof Error ? error.message : (error ?? ""));
  return raw.split(":")[0] || "unknown";
}

const IPV4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/;
const HOST_LABEL = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?$/;

function isIpv6(text: string): boolean {
  if (!text.includes(":") || !/^[0-9A-Fa-f:.]+$/.test(text)) return false;
  const parts = text.split("::");
  if (parts.length > 2) return false;
  const groups = text.split(":").filter((g) => g !== "");
  return groups.length <= 8 && groups.every((g) => g.length <= 4 || IPV4.test(g));
}

function isHostName(text: string): boolean {
  const name = text.endsWith(".") ? text.slice(0, -1) : text;
  if (name === "" || name.length > 253) return false;
  return name.split(".").every((label) => HOST_LABEL.test(label));
}

/**
 * GLS-FR-QFWZ: the inline check of one entry, the same forms GSS-FR-BVHS
 * accepts. Returns the reason an entry is refused, or `null` for a valid one.
 */
export function allowedHostProblem(entry: string, list: string[]): string | null {
  const text = entry.trim();
  if (text === "") return "Type an IP address, a CIDR range, or a host name.";
  if (list.some((existing) => existing.toLowerCase() === text.toLowerCase())) {
    return "The list already holds that entry.";
  }
  if (list.length >= 64) return "The list holds at most 64 entries.";
  const slash = text.indexOf("/");
  if (slash >= 0) {
    const address = text.slice(0, slash);
    const prefix = text.slice(slash + 1);
    if (!/^\d{1,3}$/.test(prefix)) return "That is not a CIDR range.";
    const bits = Number(prefix);
    if (IPV4.test(address) && bits <= 32) return null;
    if (isIpv6(address) && bits <= 128) return null;
    return "That is not a CIDR range.";
  }
  if (IPV4.test(text) || isIpv6(text) || isHostName(text)) return null;
  return "That is not an IP address, a CIDR range, or a host name.";
}

/** One change: the fields it sets, or a function of the record it edits. */
type IsolationChange =
  | Partial<IsolationRecord>
  | ((base: IsolationRecord) => Partial<IsolationRecord>);

export function IsolationSettings() {
  const [state, setState] = useState<IsolationState | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [entry, setEntry] = useState("");
  const [entryProblem, setEntryProblem] = useState<string | null>(null);
  /** The slider values while they move, so a drag does not write each step. */
  const [cpusDraft, setCpusDraft] = useState<number | null>(null);
  const [memoryDraft, setMemoryDraft] = useState<number | null>(null);
  const [diskDraft, setDiskDraft] = useState<number | null>(null);
  const mounted = useRef(true);
  /** Writes go one after another, so the last change is the last write. */
  const chain = useRef<Promise<unknown>>(Promise.resolve());
  /**
   * GLS-FR-GHYV: the record the backend holds after the last write. Each write
   * starts from it when its turn comes, so it carries every earlier change.
   */
  const held = useRef<IsolationState | null>(null);

  useEffect(() => {
    mounted.current = true;
    void api
      .loadIsolationSettings()
      .then((loaded) => {
        if (!mounted.current) return;
        held.current = loaded;
        setState(loaded);
      })
      .catch((e) => {
        const message = e instanceof Error ? e.message : String(e);
        if (mounted.current) setLoadError(message);
        logWarn(["frontend"], "isolation settings could not be read", {
          error: message,
        });
      });
    return () => {
      mounted.current = false;
    };
  }, []);

  /**
   * GLS-FR-GHYV: every change persists at once. A refused save keeps the value
   * the backend holds and renders the refusal inline. The record to write is
   * built when the write's turn comes, from the record the earlier writes
   * left, so two quick changes are both kept. A list edit passes a function
   * of that record, so it edits the list the earlier writes left.
   */
  const persist = useCallback((change: IsolationChange) => {
    if (!held.current) return;
    setError(null);
    chain.current = chain.current.then(async () => {
      const base = held.current?.settings;
      if (!base) return;
      const next: IsolationRecord = {
        ...base,
        ...(typeof change === "function" ? change(base) : change),
      };
      try {
        const saved = await api.saveIsolationSettings(next);
        held.current = saved;
        if (!mounted.current) return;
        setState(saved);
        logInfo(["frontend"], "isolation settings changed", {
          mode: saved.settings.mode,
          cpus: saved.effectiveCpus,
          memoryGib: saved.effectiveMemoryGib,
          diskGib: saved.effectiveDiskGib,
          blockLocalNetwork: saved.settings.blockLocalNetwork,
          allowedHosts: saved.settings.allowedLocalHosts.length,
        });
      } catch (e) {
        if (!mounted.current) return;
        setError(isolationRefusalMessage(e));
        logWarn(["frontend"], "isolation settings not saved", {
          reason: refusalCode(e),
        });
      }
    });
  }, []);

  if (loadError) {
    return (
      <div>
        <p className="t-p" style={{ marginBottom: 20 }}>
          How the agents of implementation runs are contained on this machine.
        </p>
        <p className="t-p" role="alert">
          {loadError}
        </p>
      </div>
    );
  }
  if (!state) {
    return (
      <div>
        <p className="t-p" style={{ marginBottom: 20 }}>
          How the agents of implementation runs are contained on this machine.
        </p>
        <p className="t-p set-loading">Reading the isolation settings…</p>
      </div>
    );
  }

  const { settings, host } = state;
  const unsupported = !host.microsandboxSupported;
  const sandboxed = settings.mode === "microsandbox";
  const cpus = cpusDraft ?? state.effectiveCpus;
  const memory = memoryDraft ?? state.effectiveMemoryGib;
  const disk = diskDraft ?? state.effectiveDiskGib;
  // GLS-FR-PVQT: from 8 GB, or from the disk size on a disk smaller than that.
  const diskMin = Math.min(8, host.diskGib);

  /**
   * GLS-FR-USNH / GLS-FR-GHYV: a slider writes once, when the author lets go
   * of it, rather than once for each step of a drag.
   */
  const commitCpus = () => {
    // Every drag writes, also one that ends at the value on screen: a write
    // still in progress can change that value, so it is not compared.
    if (cpusDraft !== null) {
      persist({ cpus: cpusDraft });
    }
    setCpusDraft(null);
  };
  const commitMemory = () => {
    if (memoryDraft !== null) {
      persist({ memoryGib: memoryDraft });
    }
    setMemoryDraft(null);
  };
  const commitDisk = () => {
    if (diskDraft !== null) {
      persist({ diskGib: diskDraft });
    }
    setDiskDraft(null);
  };

  const addEntry = () => {
    const problem = allowedHostProblem(entry, settings.allowedLocalHosts);
    setEntryProblem(problem);
    if (problem) return;
    const added = entry.trim();
    // An add still waiting for its write is not in the list on screen, so the
    // list the earlier writes left is checked again when this write's turn
    // comes. A repeated entry then adds nothing.
    persist((base) =>
      allowedHostProblem(added, base.allowedLocalHosts) === null
        ? { allowedLocalHosts: [...base.allowedLocalHosts, added] }
        : {},
    );
    setEntry("");
  };

  return (
    <div>
      <SettingsCard>
        <SettingsRow
          setting="global/isolation:mode"
          note={
            sandboxed
              ? "Each work stream runs its agents in one micro VM, booted from the Docker image the agent is configured with."
              : "Agents run in their Docker containers as they always have."
          }
          below={
            unsupported && (
              <span data-testid="isolation-unsupported">
                {unsupportedReasonMessage(host.unsupportedReason)}
              </span>
            )
          }
        >
          <SettingsSegments
            name="isolation-mode"
            label="Isolation"
            value={settings.mode}
            choices={ISOLATION_MODE_CHOICES.map(([value, label]) => ({
              value,
              label,
              disabled: value === "microsandbox" && unsupported,
            }))}
            onChange={(mode) => persist({ mode })}
          />
        </SettingsRow>
        <SettingsMore summary="Which runs this applies to, and Docker-in-Docker">
          <p>
            The choice applies to stream, direct, and merge runs, and to no other agent call. It
            belongs to you and this machine — a project never carries it.
          </p>
          {/* GLS-FR-WLJL: a dev container project is outside this choice. */}
          <p data-testid="isolation-devcontainer-note">
            The mode does not apply to a project whose agent environment is a dev container: that
            project&apos;s agents run in its dev container on the host Docker.
          </p>
          {/* GLS-FR-WAGX: how Microsandbox meets a project's Docker-in-Docker. */}
          <p>
            Where a project uses Docker-in-Docker, the VM runs a Docker daemon of its own by
            default, and the project&apos;s image must hold dockerd. In Project settings, a project
            can use the host Docker socket instead, which gives up the isolation for its
            implementation runs.
          </p>
        </SettingsMore>
      </SettingsCard>

      {sandboxed && (
        <>
          <SettingsCard title="VM size">
            <SettingsRow setting="global/isolation:cpus" htmlFor="isolation-cpus">
              <SettingsRange
                id="isolation-cpus"
                min={1}
                max={host.logicalCpus}
                value={cpus}
                text={`${cpus} of ${host.logicalCpus}`}
                valueText={`${cpus} of ${host.logicalCpus} cores`}
                onChange={setCpusDraft}
                onCommit={commitCpus}
              />
            </SettingsRow>
            <SettingsRow setting="global/isolation:ram" htmlFor="isolation-memory">
              <SettingsRange
                id="isolation-memory"
                min={1}
                max={host.totalMemoryGib}
                value={memory}
                text={`${memory} of ${host.totalMemoryGib} GB`}
                onChange={setMemoryDraft}
                onCommit={commitMemory}
              />
            </SettingsRow>
            <SettingsRow
              setting="global/isolation:disk"
              htmlFor="isolation-disk"
              noteId="isolation-disk-note"
            >
              <SettingsRange
                id="isolation-disk"
                min={diskMin}
                max={host.diskGib}
                value={disk}
                text={`${disk} of ${host.diskGib} GB`}
                describedBy="isolation-disk-note isolation-disk-more"
                onChange={setDiskDraft}
                onCommit={commitDisk}
              />
            </SettingsRow>
            <SettingsMore summary="What counts against the disk" textId="isolation-disk-more">
              <p>
                The value sizes the sandbox&apos;s own disk. The writable folders it caps include
                the working copy. Images that tests pull into the Docker daemon of the VM count
                against this disk.
              </p>
            </SettingsMore>
          </SettingsCard>

          <SettingsCard title="Network">
            <SettingsRow
              setting="global/isolation:block-local-network"
              htmlFor="isolation-block-local"
            >
              <input
                id="isolation-block-local"
                className="set-switch"
                type="checkbox"
                role="switch"
                checked={settings.blockLocalNetwork}
                onChange={(e) => persist({ blockLocalNetwork: e.target.checked })}
              />
            </SettingsRow>
            <SettingsRow
              setting="global/isolation:allowed-hosts"
              wide
              note={
                settings.allowedLocalHosts.length === 0
                  ? "No local host is allowed."
                  : "These hosts stay reachable."
              }
              below={
                <>
                  {entryProblem && <SettingsError>{entryProblem}</SettingsError>}
                  <span data-testid="isolation-gateway-warning">
                    Your Custom Gateway is always reachable: the application adds its host for you.
                    Add every other local host the agent needs to this list. Inside a sandbox,
                    localhost is the sandbox itself, not this computer.
                  </span>
                </>
              }
            >
              <fieldset
                className="isolation-hosts"
                aria-label="Allowed local hosts"
                disabled={!settings.blockLocalNetwork}
              >
                {settings.allowedLocalHosts.length > 0 && (
                  <ul aria-label="Allowed local hosts">
                    {settings.allowedLocalHosts.map((allowed) => (
                      <li key={allowed}>
                        <span className="t-code">{allowed}</span>
                        <button
                          type="button"
                          className="btn btn--ghost btn--sm"
                          aria-label={`Remove ${allowed}`}
                          onClick={() =>
                            persist((base) => ({
                              allowedLocalHosts: base.allowedLocalHosts.filter(
                                (h) => h !== allowed,
                              ),
                            }))
                          }
                        >
                          Remove
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
                <div className="set-field">
                  <input
                    type="text"
                    className="input input--mono"
                    aria-label="Allowed local host"
                    spellCheck={false}
                    autoComplete="off"
                    value={entry}
                    placeholder="192.168.1.20, 10.0.0.0/8, or gateway.lan"
                    aria-invalid={entryProblem !== null}
                    onChange={(e) => {
                      setEntry(e.target.value);
                      setEntryProblem(null);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !isImeComposing(e)) addEntry();
                    }}
                  />
                  <button type="button" className="btn btn--default" onClick={addEntry}>
                    Add
                  </button>
                </div>
              </fieldset>
            </SettingsRow>
          </SettingsCard>
        </>
      )}

      {error && <SettingsError>{error}</SettingsError>}
    </div>
  );
}
