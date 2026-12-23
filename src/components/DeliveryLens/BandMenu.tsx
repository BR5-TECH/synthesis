/**
 * The trailing end of the band of the Delivery lens (`MDL-map-delivery-lens.md`
 * MDL-FR-KKYH): the repository, the time of the last read, and **Refresh** of
 * a GitHub plan, and the band menu (MDL-FR-JRGK, MDL-FR-QIXG, MDL-FR-QAJN).
 */
import { openTrackerLink } from "../../api/delivery";
import { errorLogCode } from "../../errorLogCode";
import { logInfo, logWarn } from "../../logging";
import { deliveryErrorMessage } from "../../state/deliveryErrors";
import { showToast } from "../../state/toasts";
import { Icon } from "../icons";
import { OverflowMenu, type OverflowMenuEntry } from "../OverflowMenu";
import { readTimeText } from "./Notices";

/** MDL-FR-BZHY: the tooltip of the link to the GitHub Project. */
export const OPEN_PROJECT_TOOLTIP = "Open the GitHub Project";

/** MDL-FR-BZHY: open the GitHub Project; a refusal shows its error text in an Error toast. */
function openProject(url: string): void {
  logInfo(["frontend", "remote"], "delivery band opens the github project", {});
  void Promise.resolve()
    .then(() => openTrackerLink(url))
    .catch((e) => {
      logWarn(["frontend", "remote"], "github project link did not open", { code: errorLogCode(e) });
      showToast({
        key: "delivery-project-link",
        level: "Error",
        title: "Link not opened",
        body: deliveryErrorMessage(e),
        address: null,
      });
    });
}

/**
 * MDL-FR-DHHW: the Flow's path in the band of a file source. Activating it
 * reveals the file in the Project panel and opens no tab.
 */
export function FlowPathLink({ path, onReveal }: { path: string; onReveal?: () => void }) {
  return (
    <button
      type="button"
      className="dlens-band__repo dlens-band__link"
      data-testid="delivery-band-path"
      title="Show the Flow file in the Project panel"
      disabled={!onReveal}
      onClick={() => {
        logInfo(["frontend"], "delivery band reveals the flow file", {});
        onReveal?.();
      }}
    >
      {path}
    </button>
  );
}

export type BandMenuEntry = OverflowMenuEntry;

/** The band menu, a transient surface of the tab (ACT-FR-12). */
export function BandMenu({ entries }: { entries: BandMenuEntry[] }) {
  return <OverflowMenu label="Plan actions" entries={entries} />;
}

/** MDL-FR-KKYH: what the band of a GitHub plan adds before its menu. */
export function GithubBandFacts({
  repository,
  projectUrl,
  readAt,
  refreshing,
  onRefresh,
}: {
  repository: string;
  /** MDL-FR-BZHY: empty until the first GitHub read stores it; the link is disabled then. */
  projectUrl: string;
  readAt: string | null;
  refreshing: boolean;
  onRefresh: () => void;
}) {
  return (
    <>
      <button
        type="button"
        className="dlens-band__repo dlens-band__link"
        data-testid="delivery-band-repo"
        title={OPEN_PROJECT_TOOLTIP}
        aria-label={`${repository}: ${OPEN_PROJECT_TOOLTIP}`}
        disabled={projectUrl === ""}
        onClick={() => openProject(projectUrl)}
      >
        {repository}
        <Icon.ExternalLink />
      </button>
      {readAt && (
        <span
          className="dlens-band__read"
          data-testid="delivery-band-read"
          title={new Date(readAt).toLocaleString()}
        >
          {readTimeText(readAt, Date.now())}
        </span>
      )}
      <button
        type="button"
        className="btn btn--default btn--sm dlens-band__refresh"
        disabled={refreshing}
        onClick={onRefresh}
      >
        <Icon.Refresh size={12} /> {refreshing ? "Refreshing…" : "Refresh"}
      </button>
    </>
  );
}
