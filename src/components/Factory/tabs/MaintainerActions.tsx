/**
 * FRT-FR-IONJ: what the Maintainer did on the selected run, above the live
 * output. The text is of an agent, so it renders as plain text.
 */
import * as api from "../../../api";
import { clockOf } from "../../AgentActivityLine";
import { actionWord } from "../floor/maintainerModel";
import { useFactoryLoad } from "../useFactoryLoad";

export function MaintainerActions({ runId }: { runId: string }) {
  const { data } = useFactoryLoad("maintainer_actions", () => api.listMaintainerActions(runId), {
    enabled: true,
    key: runId,
    events: ["maintainer"],
  });
  if (!data || data.length === 0) return null;
  return (
    <section className="fac-mnt" aria-label="Maintainer" data-testid="frt-maintainer">
      <h3 className="fac-mnt__title">Maintainer</h3>
      <ol className="fac-mnt__rows">
        {data.map((action) => (
          <li key={action.id} className="fac-mnt__row">
            <time className="fac-mnt__at" dateTime={action.at}>
              {clockOf(action.at)}
            </time>
            <span className="fac-mnt__kind">{actionWord(action)}</span>
            <span className="fac-mnt__text">{action.reason}</span>
          </li>
        ))}
      </ol>
    </section>
  );
}
