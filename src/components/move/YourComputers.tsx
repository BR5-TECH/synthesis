/**
 * The part **Your computers** of the move dialog
 * (`../../../specifications/ui/MPU-move-project-ui.md` MPU-FR-CQCS,
 * MPU-FR-QVKR).
 */
import { useMemo, useState, type ReactNode } from "react";

import { useCloudHosts } from "../../state/cloudHosts";
import { shownPath } from "../../state/environmentAddress";
import type { CloudHost, Environment, MoveCheck } from "../../types";
import { useLaptopHosts } from "../environments/ConnectHost";
import { STATE_TEXT, TRANSPORT_TEXT } from "../environments/environmentText";
import { CopyOptions, copyText, type CopyChoice } from "../environments/FirstSetup";
import { HostList, useHostPick, type HostPick } from "../hosts/HostList";
import type { HostChoice, HostSources, KnownPlace } from "../hosts/hostModel";

/** The state of an environment, as a row says it. */
export function placeText(environment: Environment, cloud: CloudHost | undefined): string {
  const { state, transport } = environment;
  if (state !== "connected" && cloud?.state === "stopped")
    return "Stopped. It starts when you connect";
  return `${STATE_TEXT[state]}${state === "connected" && transport ? ` over ${TRANSPORT_TEXT[transport]}` : ""}`;
}

function laptopText(copy: MoveCheck["laptopCopy"]): string {
  if (!copy) return "No copy yet";
  const { path, behind } = copy;
  const commits =
    behind === 0 ? "with each commit" : `${behind} ${behind === 1 ? "commit" : "commits"} behind`;
  return `${shownPath(path)}, ${commits}`;
}

export interface Destinations {
  sources: HostSources;
  pick: HostPick;
  /** The hosts of the laptop are read. */
  read: boolean;
  /** The connection copies the settings, so the author reads what goes along. */
  isNew: boolean;
}

interface DestinationsOptions {
  environments: readonly Environment[];
  /** The environment that has the project now, or `null` for this computer. */
  from: string | null;
  laptopCopy: MoveCheck["laptopCopy"];
  /** The environment of the last move. */
  last: string;
  /** The row that the author chose before the dialog closed for a blocker. */
  kept: string | null;
}

export function useDestinations({
  environments,
  from,
  laptopCopy,
  last,
  kept,
}: DestinationsOptions): Destinations {
  const [hosts, read] = useLaptopHosts();
  const cloud = useCloudHosts();
  const sources = useMemo<HostSources>(() => {
    const others = environments.filter((one) => one.id !== from);
    const known: KnownPlace[] = others.map((one) => ({
      kind: "environment",
      id: one.id,
      name: one.name,
      text: placeText(
        one,
        cloud.find((host) => host.environment === one.id),
      ),
      sshHost: one.sshHost,
    }));
    if (from)
      known.unshift({
        kind: "laptop",
        id: "laptop",
        name: "This computer",
        text: laptopText(laptopCopy),
      });
    // The host that has the project is no destination.
    const own = environments.find((one) => one.id === from)?.sshHost;
    return { ...hosts, saved: hosts.saved.filter((host) => host.id !== own), known };
  }, [environments, from, laptopCopy, hosts, cloud]);
  const connected = environments.find((one) => one.id !== from && one.state === "connected");
  const isKnown = environments.some((one) => one.id === last && one.id !== from);
  const first = isKnown ? last : from ? null : connected?.id;
  const pick = useHostPick(
    sources,
    undefined,
    kept ?? (first ? `environment:${first}` : from ? "laptop:laptop" : undefined),
  );
  const isNew = pick.choice !== null && !["laptop", "environment"].includes(pick.choice.kind);
  return { sources, pick, read, isNew };
}

export const isOf = (choice: HostChoice | null, id: string) =>
  choice?.kind === "environment" && choice.id === id;

interface YourComputersProps {
  destinations: Destinations;
  onPair: () => void;
}

export function YourComputers({ destinations, onPair }: YourComputersProps) {
  const { sources, pick, read } = destinations;
  if (!read) return <p className="env-note" role="status">Reading the hosts of this computer…</p>;
  return (
    <HostList
      pick={pick}
      sources={sources}
      from={null}
      actions={
        <button type="button" className="btn btn--ghost btn--sm" onClick={onPair}>
          Pairing code…
        </button>
      }
    />
  );
}

interface CopyConsentProps {
  copy: CopyChoice;
  /** What Synthesis also does on the host. */
  children?: ReactNode;
}

/** RNU-FR-FRST: what goes from this computer to a host with no environment. */
export function CopyConsent({ copy, children }: CopyConsentProps) {
  const [changing, setChanging] = useState(false);
  return (
    <div className="move-consent">
      <div className="move-consent__line">
        <p className="env-note">
          Synthesis {children}
          {copyText(copy)}.
        </p>
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          aria-expanded={changing}
          onClick={() => setChanging((prev) => !prev)}
        >
          {changing ? "Hide" : "Change…"}
        </button>
      </div>
      {changing && <CopyOptions choice={copy} />}
    </div>
  );
}
