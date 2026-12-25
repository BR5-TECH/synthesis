/**
 * Choose a project of a connected environment
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-BRWS,
 * RNU-FR-DVLH): one that the host has, or one of this computer that the host
 * clones.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { getWindowProjectId } from "../../api/invoke";
import { isFocusLost } from "../../hooks/lostFocus";
import { logWarn } from "../../logging";
import { addressOf, parseAddress } from "../../state/environmentAddress";
import type { CloneableProject, Environment, ProjectHandle, SettingsLeft } from "../../types";
import { ApprovalNotice } from "./ApprovalNotice";
import { ChooseFolder } from "./ChooseFolder";
import { CopyLeft, useEnvironmentInstall } from "./CopyLeft";
import { codeOf, sentenceOf, staysText } from "./environmentText";

interface HostProject {
  name: string;
  /** The path on the host. */
  path: string;
}

const nameOf = (path: string) => path.replace(/\/+$/, "").split("/").pop() || path;

/** The recent projects of the host, and then the ones that are open there. */
async function hostProjects(environment: string): Promise<HostProject[]> {
  const [recents, open] = await Promise.all([
    api.listRecentProjects().catch(() => []),
    api
      .environmentStatus(environment)
      .then((status) => status.openProjects)
      .catch(() => []),
  ]);
  const found = new Map<string, HostProject>();
  for (const recent of recents ?? []) {
    const address = parseAddress(recent.path);
    if (address?.environment === environment)
      found.set(address.path, { name: recent.name, path: address.path });
  }
  for (const path of open ?? []) {
    if (!found.has(path)) found.set(path, { name: nameOf(path), path });
  }
  return [...found.values()];
}

/** The project of the window stands first. */
async function ownProjects(): Promise<CloneableProject[]> {
  const list = (await api.listProjectsToClone()) ?? [];
  const here = getWindowProjectId();
  return [
    ...list.filter((project) => project.path === here),
    ...list.filter((project) => project.path !== here),
  ];
}

interface ChooseProjectProps {
  environment: Environment;
  /** RNU-FR-CKAT: what the copy of the settings left behind. */
  left: readonly SettingsLeft[];
  onOpen: (handle: ProjectHandle) => void;
  onBack: () => void;
}

export function ChooseProject({ environment, left, onOpen, onBack }: ChooseProjectProps) {
  const { id, name } = environment;
  const [there, setThere] = useState<readonly HostProject[] | null>(null);
  const [here, setHere] = useState<readonly CloneableProject[] | null>(null);
  const [browses, setBrowses] = useState(false);
  /** The project that opens now. */
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState("");
  const docker = useEnvironmentInstall(id, "docker");

  useEffect(() => {
    let live = true;
    void hostProjects(id).then((found) => live && setThere(found));
    void ownProjects()
      .catch((reason: unknown) => {
        logWarn(["frontend"], "the projects of this computer could not be read", {
          code: codeOf(reason),
        });
        return [];
      })
      .then((found) => live && setHere(found));
    return () => {
      live = false;
    };
  }, [id]);

  const isRead = there !== null && here !== null;
  const isEmpty = isRead && there.length === 0 && here.length === 0;
  const body = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (isRead && isFocusLost(body.current))
      body.current?.querySelector<HTMLElement>(".env-list button")?.focus();
  }, [isRead, browses]);

  const notes = (
    <>
      {/* CPV-FR-CLDC: the installation connects again, and the host can ask. */}
      {environment.approval && (
        <div role="status">
          <ApprovalNotice name={name} address={environment.approval} />
        </div>
      )}
      <CopyLeft name={name} docker={docker} left={left} />
    </>
  );
  if (browses || isEmpty) {
    return (
      <ChooseFolder
        environment={environment}
        onOpen={onOpen}
        onBack={isEmpty ? onBack : () => setBrowses(false)}
      >
        {(isEmpty || environment.approval) && notes}
      </ChooseFolder>
    );
  }

  const open = async (key: string, path: () => Promise<string>) => {
    if (busy) return;
    setBusy(key);
    setError("");
    try {
      onOpen(await api.resolveProjectAtPath(addressOf(id, await path())));
    } catch (reason) {
      logWarn(["frontend"], "a project of a host was not opened", { code: codeOf(reason) });
      setError(sentenceOf(reason));
    } finally {
      setBusy(null);
    }
  };
  const row = (
    key: string,
    project: { name: string },
    note: string,
    path: () => Promise<string>,
    doing: string,
    label = `Open ${project.name}`,
  ) => (
    <li key={key}>
      <span className="env-list__what">
        <span className="env-list__name">{project.name}</span>
        <span className="env-list__state">{busy === key ? doing : note}</span>
      </span>
      <button
        type="button"
        className="btn btn--default btn--sm"
        aria-label={label}
        aria-disabled={busy !== null}
        onClick={() => void open(key, path)}
      >
        Open
      </button>
    </li>
  );

  return (
    <>
      <div ref={body} className="modal__body env-dialog__scroll">
        {notes}
        {!isRead && (
          <p className="env-note" role="status">
            Looking for your projects…
          </p>
        )}
        {there !== null && there.length > 0 && (
          <section>
            <h3 className="env-heading">On {name}</h3>
            <ul className="env-list" aria-label={`Projects on ${name}`}>
              {there.map((project) =>
                row(`there:${project.path}`, project, project.path, async () => project.path, "Opening…"),
              )}
            </ul>
          </section>
        )}
        {here !== null && here.length > 0 && (
          <section>
            <h3 className="env-heading">Projects on this computer</h3>
            <p className="env-note">
              {name} clones the project from its Git remote, or opens the clone that it has.
            </p>
            <ul className="env-list" aria-label="Projects on this computer">
              {here.map((project) =>
                row(
                  `here:${project.path}`,
                  project,
                  staysText(project) ?? project.url,
                  async () => (await api.cloneEnvironmentRepository(id, project.url)).path,
                  "Cloning on the host…",
                  `Open ${project.name} of this computer on ${name}`,
                ),
              )}
            </ul>
          </section>
        )}
        {error && (
          <p className="env-note env-note--error" role="alert">
            {error}
          </p>
        )}
      </div>
      <div className="modal__actions env-dialog__actions">
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          disabled={busy !== null}
          onClick={onBack}
        >
          Back
        </button>
        <span className="env-dialog__gap" />
        <button
          type="button"
          className="btn btn--default btn--sm"
          disabled={busy !== null}
          onClick={() => setBrowses(true)}
        >
          Another folder…
        </button>
      </div>
    </>
  );
}
