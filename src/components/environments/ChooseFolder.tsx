/**
 * Another folder of a connected environment
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-YSNW): a
 * folder, a clone, or a new project.
 */
import { useEffect, useId, useRef, useState, type ReactNode } from "react";

import * as api from "../../api";
import { isFocusLost } from "../../hooks/lostFocus";
import { addressOf } from "../../state/environmentAddress";
import type { Environment, HostFolder, ProjectHandle } from "../../types";
import { sentenceOf } from "./environmentText";
import { HostFolderBrowser } from "./HostFolderBrowser";

interface ChooseFolderProps {
  environment: Environment;
  onOpen: (handle: ProjectHandle) => void;
  onBack: () => void;
  /** What stands above the folders. */
  children?: ReactNode;
}

type Making = "none" | "clone" | "new";

export function ChooseFolder({ environment, onOpen, onBack, children }: ChooseFolderProps) {
  const [folder, setFolder] = useState<HostFolder | null>(null);
  const [making, setMaking] = useState<Making>("none");
  const [text, setText] = useState("");
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const id = useId();
  const body = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (isFocusLost(body.current)) body.current?.querySelector("input")?.focus();
  }, []);

  const run = async (doing: string, make: () => Promise<ProjectHandle>) => {
    setBusy(doing);
    setError("");
    try {
      onOpen(await make());
    } catch (reason) {
      setError(sentenceOf(reason));
    } finally {
      setBusy("");
    }
  };

  const address = (path: string) => addressOf(environment.id, path);
  const open = () =>
    folder && run("Opening…", () => api.resolveProjectAtPath(address(folder.path)));
  const make = () => {
    if (!folder || !text.trim()) return;
    if (making === "clone") {
      void run("Cloning…", async () => {
        const { path } = await api.cloneEnvironmentRepository(
          environment.id,
          text.trim(),
          folder.path,
        );
        return api.resolveProjectAtPath(address(path));
      });
    } else {
      void run("Creating…", async () => {
        const { path } = await api.createEnvironmentFolder(
          environment.id,
          folder.path,
          text.trim(),
        );
        return api.resolveProjectAtPath(address(path));
      });
    }
  };

  return (
    <>
      <div ref={body} className="modal__body env-dialog__scroll">
        {children}
        <HostFolderBrowser environment={environment.id} onChange={setFolder} />
        {making !== "none" && (
          <form
            className="env-make"
            onSubmit={(event) => {
              event.preventDefault();
              make();
            }}
          >
            <div className="docker-field">
              <label className="t-label" htmlFor={`${id}-text`}>
                {making === "clone" ? "Git URL" : "Name of the new project"}
              </label>
              <input
                id={`${id}-text`}
                className={making === "clone" ? "input input--mono" : "input"}
                autoFocus
                value={text}
                placeholder={making === "clone" ? "git@github.com:org/repo.git" : "my-project"}
                onChange={(event) => setText(event.target.value)}
              />
            </div>
            <button
              type="submit"
              className="btn btn--primary btn--sm"
              disabled={!!busy || !folder || !text.trim()}
            >
              {making === "clone" ? "Clone into this folder" : "Create in this folder"}
            </button>
          </form>
        )}
        {error && (
          <p className="env-note env-note--error" role="alert">
            {error}
          </p>
        )}
        {busy && (
          <p className="env-note" role="status">
            {busy}
          </p>
        )}
      </div>
      <div className="modal__actions env-dialog__actions">
        <button type="button" className="btn btn--ghost btn--sm" disabled={!!busy} onClick={onBack}>
          Back
        </button>
        <span className="env-dialog__gap" />
        <button
          type="button"
          className="btn btn--default btn--sm"
          disabled={!!busy}
          aria-pressed={making === "clone"}
          onClick={() => {
            setMaking(making === "clone" ? "none" : "clone");
            setText("");
          }}
        >
          Clone a Git URL…
        </button>
        <button
          type="button"
          className="btn btn--default btn--sm"
          disabled={!!busy}
          aria-pressed={making === "new"}
          onClick={() => {
            setMaking(making === "new" ? "none" : "new");
            setText("");
          }}
        >
          New project…
        </button>
        <button
          type="button"
          className="btn btn--primary btn--sm"
          disabled={!!busy || !folder}
          onClick={() => void open()}
        >
          Open this folder
        </button>
      </div>
    </>
  );
}
