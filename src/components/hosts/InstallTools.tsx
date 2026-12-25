/**
 * The tools that a host misses, and the one act that installs them
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-PEMA,
 * `../../../specifications/core/REX-remote-execution.md` REX-FR-TWCI).
 */
import { CopyableText } from "./CopyableText";
import { SudoPassword } from "./SudoPassword";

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
  /** RXU-FR-DGZL. `asked` where the author pressed the button already. */
  password?: "no" | "needed" | "asked";
  command?: string | null;
  busy: boolean;
  /** The installation is the next step of the surface. */
  primary?: boolean;
  onInstall: (password?: string) => void;
  onCheck: () => void;
}

export function InstallTools({
  host,
  tools,
  byHand,
  password = "no",
  command,
  busy,
  primary = false,
  onInstall,
  onCheck,
}: InstallToolsProps) {
  const names = toolNames(tools);
  const label = `Install on ${host}`;
  const doing = `Installing on ${host}…`;
  if (byHand) {
    return (
      <div className="compute-confirm">
        <p className="env-note">
          Synthesis cannot install {names} on {host} by itself. It needs <code>apt-get</code> and
          the rights of an administrator. Run this on the host:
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
      {password === "no" ? (
        <button
          type="button"
          className={`btn ${primary ? "btn--primary" : "btn--default"} btn--sm`}
          aria-disabled={busy}
          onClick={() => !busy && onInstall()}
        >
          {busy ? doing : label}
        </button>
      ) : (
        <SudoPassword
          host={host}
          command={command}
          busy={busy}
          label={label}
          doing={doing}
          primary={primary}
          autoFocus={password === "asked"}
          onSubmit={onInstall}
        />
      )}
    </div>
  );
}
