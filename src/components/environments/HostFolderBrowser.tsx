/**
 * The folder browser of a host
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-YSNW,
 * RNU-FR-PICK).
 */
import { useCallback, useEffect, useId, useRef, useState } from "react";

import * as api from "../../api";
import type { HostFolder } from "../../types";
import { Icon } from "../icons";
import { sentenceOf } from "./environmentText";

interface HostFolderBrowserProps {
  environment: string;
  /** Where it starts. Empty is the home folder of the user. */
  start?: string;
  /** Show files too, and let the author choose one. */
  files?: boolean;
  onChange: (folder: HostFolder | null) => void;
  /** A file was chosen. */
  onFile?: (path: string) => void;
}

const join = (folder: string, name: string) => (folder === "/" ? `/${name}` : `${folder}/${name}`);

export function HostFolderBrowser({
  environment,
  start = "",
  files = false,
  onChange,
  onFile,
}: HostFolderBrowserProps) {
  const [folder, setFolder] = useState<HostFolder | null>(null);
  const [typed, setTyped] = useState("");
  const [error, setError] = useState("");
  const id = useId();
  const latest = useRef(0);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  const open = useCallback(
    async (path: string) => {
      const mine = ++latest.current;
      try {
        const next = await api.listEnvironmentFolder(environment, path, files);
        if (mine !== latest.current) return;
        setFolder(next);
        setTyped(next.path);
        setError("");
        onChangeRef.current(next);
      } catch (reason) {
        if (mine === latest.current) setError(sentenceOf(reason));
      }
    },
    [environment, files],
  );

  useEffect(() => {
    void open(start);
    return () => {
      latest.current += 1;
    };
  }, [open, start]);

  return (
    <div className="host-browser">
      <form
        className="host-browser__path"
        onSubmit={(event) => {
          event.preventDefault();
          void open(typed);
        }}
      >
        <button
          type="button"
          className="btn btn--default btn--sm"
          disabled={!folder?.parent}
          onClick={() => folder?.parent && void open(folder.parent)}
        >
          Up
        </button>
        <input
          className="input input--mono"
          aria-label="Folder on the host"
          aria-describedby={error ? `${id}-error` : undefined}
          spellCheck={false}
          value={typed}
          onChange={(event) => setTyped(event.target.value)}
        />
      </form>
      {error && (
        <p className="env-note env-note--error" id={`${id}-error`} role="alert">
          {error}
        </p>
      )}
      <ul className="host-browser__list" aria-label="Folders" aria-busy={folder === null && !error}>
        {folder?.folders.map(({ name, repository }) => (
          <li key={name}>
            <button type="button" onClick={() => void open(join(folder.path, name))}>
              <Icon.Folder size={14} />
              <span className="host-browser__name">{name}</span>
              {repository && <span className="host-browser__mark">Git repository</span>}
            </button>
          </li>
        ))}
        {files &&
          folder?.files.map((name) => (
            <li key={`file:${name}`}>
              <button type="button" onClick={() => onFile?.(join(folder.path, name))}>
                <Icon.File size={14} />
                <span className="host-browser__name">{name}</span>
              </button>
            </li>
          ))}
        {folder && folder.folders.length === 0 && (!files || folder.files.length === 0) && (
          <li className="host-browser__empty">This folder has no folders in it.</li>
        )}
      </ul>
    </div>
  );
}
