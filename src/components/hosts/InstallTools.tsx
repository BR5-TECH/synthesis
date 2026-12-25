/**
 * The tools that a host misses, and the one act that installs them
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-PEMA,
 * `../../../specifications/core/REX-remote-execution.md` REX-FR-TWCI).
 */
import { CopyableText } from "./CopyableText";

const NAMES: Record<string, string> = { docker: "Docker", git: "Git" };

export function toolNames(tools: readonly string[]): string {
  const names = tools.map((tool) => NAMES[tool] ?? tool);
  return names.length < 2
    ? names.join("")
    : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

interface InstallToolsProps {
  host: string;
  tools: readonly string[];
  /** The application cannot do it, and the author runs `command`. */
  byHand: boolean;
  command?: string | null;
  busy: boolean;
  /** The installation is the next step of the surface. */
  primary?: boolean;
  onInstall: () => void;
  onCheck: () => void;
}

export function InstallTools({
  host,
  tools,
  byHand,
  command,
  busy,
  primary = false,
  onInstall,
  onCheck,
}: InstallToolsProps) {
  const names = toolNames(tools);
  if (byHand) {
    return (
      <div className="compute-confirm">
        <p className="env-note">
          Synthesis cannot install {names} on {host} by itself. It needs <code>sudo</code> with no
          password, and <code>apt-get</code>. Run this on the host:
        </p>
        {command && <CopyableText text={command} />}
        <button
          type="button"
          className="btn btn--default btn--sm"
          aria-disabled={busy}
          onClick={() => !busy && onCheck()}
        >
          {busy ? "Checking…" : "Check again"}
        </button>
      </div>
    );
  }
  return (
    <div className="compute-confirm">
      <p className="env-note">
        This installs {names} on {host} with <code>sudo</code>, and starts Docker. It adds your user
        to the <code>docker</code> group. A member of this group has the rights of an administrator of
        the host.
      </p>
      <button
        type="button"
        className={`btn ${primary ? "btn--primary" : "btn--default"} btn--sm`}
        aria-disabled={busy}
        onClick={() => !busy && onInstall()}
      >
        {busy ? `Installing on ${host}…` : `Install on ${host}`}
      </button>
    </div>
  );
}
