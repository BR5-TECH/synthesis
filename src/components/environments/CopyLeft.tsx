/**
 * What did not go along with the settings, or does not work on the host yet
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-CKAT). Where
 * Docker is the reason, one press installs it.
 */
import { useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import type { EnvironmentInstall, SettingsLeft } from "../../types";
import { InstallTools } from "../hosts/InstallTools";
import { codeOf, leftText, needsDocker, sentenceOf } from "./environmentText";

/** One installation on the host of an environment, on an act of the author. */
export function useEnvironmentInstall(environment: string, what: "docker" | "linger") {
  const [answer, setAnswer] = useState<EnvironmentInstall | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const install = async (password?: string): Promise<EnvironmentInstall | null> => {
    setBusy(true);
    setError("");
    try {
      const made = await api.installEnvironmentTools(environment, what, password);
      logInfo(["frontend"], "an installation on a host ended", { what, state: made.state });
      setAnswer(made);
      return made;
    } catch (reason) {
      logWarn(["frontend"], "an installation on a host failed", { what, code: codeOf(reason) });
      setError(sentenceOf(reason));
      return null;
    } finally {
      setBusy(false);
    }
  };
  return { answer, busy, error, install };
}

/** Not where the author must still do something for it. */
export const isInstalled = (answer: EnvironmentInstall | null) =>
  answer?.state === "installed" || answer?.state === "waits";

export type EnvironmentInstallState = ReturnType<typeof useEnvironmentInstall>;

const hasSame = (list: readonly SettingsLeft[], one: SettingsLeft) =>
  list.some((other) => other.name === one.name && other.reason === one.reason);

interface CopyLeftProps {
  name: string;
  /**
   * Held by the surface, so that its answer stays while the surface changes.
   * Absent where another part of the surface has the installation.
   */
  docker?: EnvironmentInstallState;
  onInstalled?: () => void;
  left: readonly SettingsLeft[];
}

export function CopyLeft({ name, docker, left, onInstalled }: CopyLeftProps) {
  const answer = docker?.answer ?? null;
  const isDone = isInstalled(answer);
  // What did not go along stays, and the host says again what does not work.
  const shown = isDone && answer
    ? [...left.filter((one) => !needsDocker(one) && !hasSame(answer.left, one)), ...answer.left]
    : left;
  const isWaiting = answer?.state === "waits";
  const lacksDocker = shown.some(needsDocker) && !isWaiting;
  const install = async (password?: string) => {
    const made = await docker?.install(password);
    if (made && isInstalled(made)) onInstalled?.();
  };
  if (shown.length === 0 && !answer) return null;
  return (
    <div className="env-left-box">
      {isDone && (
        <p className="env-note" role="status">
          Docker is on {name} now.
          {isWaiting && " The agents can use it after the work on the host ends."}
        </p>
      )}
      {shown.length > 0 && (
        <ul className="env-left">
          {shown.map((one) => (
            <li key={`${one.name}:${one.reason}`}>{leftText(one)}</li>
          ))}
        </ul>
      )}
      {docker && lacksDocker && (
        <InstallTools
          host={name}
          tools={["docker"]}
          byHand={answer?.state === "by_hand"}
          password={answer?.state === "needs_password" ? "asked" : "no"}
          command={answer?.command}
          busy={docker.busy}
          onInstall={(password) => void install(password)}
          onCheck={() => void install()}
        />
      )}
      {docker?.error && (
        <p className="env-note env-note--error" role="alert">
          {docker.error}
        </p>
      )}
    </div>
  );
}
