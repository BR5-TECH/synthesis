/**
 * The move dialog as the shell mounts it: what the end of a move does to this
 * window (`../../../specifications/ui/MPU-move-project-ui.md` MPU-FR-NLYY,
 * MPU-FR-RTHN).
 */
import { parseAddress, shownPath } from "../../state/environmentAddress";
import { environmentNameOf, useEnvironments } from "../../state/environments";
import { showProjectMoved } from "../../state/moveToast";
import type { ToastRow } from "../../state/toasts";
import { releaseWorkspaceSave } from "../../state/workspaceSave";
import type { SettingsLeft } from "../../types";
import { leftText } from "../environments/environmentText";
import { MoveProject } from "./MoveProject";
import { leftRow } from "./moveText";

interface MoveLayerProps {
  projectId: string;
  projectName: string;
  flush: () => Promise<boolean>;
  moveHere: (projectId: string) => Promise<void>;
  onBusy: (busy: boolean) => void;
  onOpenRun: (runId: string) => void;
  onCommit: () => void;
  openSettings: (scope: "global" | "project", section: string) => void;
  onClose: () => void;
}

export function MoveLayer({
  projectId,
  projectName,
  flush,
  moveHere,
  onBusy,
  onOpenRun,
  onCommit,
  openSettings,
  onClose,
}: MoveLayerProps) {
  const environments = useEnvironments();
  const beforeMove = async () => {
    const isWritten = await flush();
    // The window keeps the project, so its strip is saved as before.
    releaseWorkspaceSave();
    // The write that failed shows its editor, which this dialog covers.
    if (!isWritten) onClose();
    return isWritten;
  };
  const rowOf = (left: SettingsLeft): ToastRow => {
    const row = leftRow(left);
    return row
      ? {
          text: row.text,
          button: row.button,
          onActivate: () => openSettings(row.to.scope, row.to.section),
        }
      : {
          text: leftText(left),
          button: "Open settings…",
          onActivate: () => openSettings("global", sectionOf(left)),
        };
  };
  return (
    <MoveProject
      projectId={projectId}
      projectName={projectName}
      beforeMove={beforeMove}
      onBusy={onBusy}
      onOpenRun={(runId) => {
        onClose();
        onOpenRun(runId);
      }}
      onCommit={() => {
        onClose();
        onCommit();
      }}
      onClose={onClose}
      onMoved={async ({ project, place, left }) => {
        const source = environmentNameOf(projectId, environments);
        const where = shownPath(projectId);
        showProjectMoved({
          project,
          name: projectName,
          place: place ?? "this computer",
          body: [
            parseAddress(project) && "Runs continue there while this computer sleeps.",
            source
              ? `The copy on ${source} is still in ${where}.`
              : `The copy on this computer is still in ${where}.`,
          ]
            .filter(Boolean)
            .join(" "),
          rows: left.map(rowOf),
        });
        await moveHere(project);
      }}
    />
  );
}

/** The section of the settings that corrects what did not go along. */
function sectionOf({ reason }: SettingsLeft): string {
  if (reason.startsWith("docker_")) return "docker";
  if (reason === "path_empty" || reason === "not_found") return "ai-agentic";
  return "compute";
}
