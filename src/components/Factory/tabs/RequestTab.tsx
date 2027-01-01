/**
 * The request tab (`RQT-request-tab.md`): what somebody asked for in another tool,
 * what became of it, and the thread in which the agent asks and proposes. The Go
 * stands on the card of the package in that thread.
 */
import { useCallback, useEffect } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import * as api from "../../../api";
import { logDebug, logWarn } from "../../../logging";
import { useProjectAgents } from "../../../state/agentRegistry";
import { factoryColumn, factoryKindColumn } from "../../../state/discussionColumn";
import { readDefaultAgentName } from "../../../state/defaultAgentName";
import { loadFactoryPlan } from "../../../state/factoryPlan";
import { openFactoryTab, relabelFactoryTab } from "../../../state/factoryTabs";
import type { FactoryDiscussionTarget, FactoryTabTarget, RequestWork } from "../../../types";
import { DocumentMarkdown } from "../../DocumentViewer/DocumentMarkdown";
import { Splitter, useDiscussionSplit } from "../../TaskDiscussion";
import { SplitControls } from "../../TaskDiscussion/SplitControls";
import { gridTemplate } from "../../TaskDiscussion/ratio";
import { MapPlanReviewLayer } from "../../MapPlanProposal";
import { nicknameOf } from "../../Editor/hld/useHldProject";
import { FactoryFloorColumn } from "../floor/FactoryFloorColumn";
import { useFactoryLoad } from "../useFactoryLoad";
import { isAddress, pullRequestWords, stateTone, stateWords, WORK_KIND, workWords } from "./rqtModel";

type RequestTarget = Extract<FactoryTabTarget, { kind: "request" }>;

const UNKNOWN = "This request does not exist on this computer.";

function open(url: string) {
  void Promise.resolve()
    .then(() => openUrl(url))
    .catch(() => logWarn(["frontend"], "request link could not be opened", {}));
}

function openWork(work: RequestWork) {
  if (work.kind === "feature") openFactoryTab({ kind: "plan_feature", itemId: work.id });
  else openFactoryTab({ kind: "change_request", itemId: work.id });
}

export function RequestTab({ target }: { target: RequestTarget }) {
  const { requestId } = target;
  /** RQT-FR-ZQCA: a request of another computer is no failed read. */
  const load = useCallback(
    () =>
      api.getIntakeRequest(requestId).catch((e: unknown) => {
        if ((e as { code?: unknown } | null)?.code === "unknown_request") return "unknown" as const;
        throw e;
      }),
    [requestId],
  );
  const read = useFactoryLoad("intake_request", load, { enabled: true, key: requestId, events: ["intake", "factory", "proposals"] });
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  const agents = useProjectAgents();
  const agent = nicknameOf(agents, state.data?.roles.planning ?? null) ?? readDefaultAgentName();
  const split = useDiscussionSplit(factoryKindColumn("intake"));
  const request = read.data === "unknown" ? null : read.data;
  const title = request?.title;

  // RQT-FR-YWYL: a failed read is logged by the loader.
  useEffect(() => logDebug(["frontend"], "request tab opened", { requestId }), [requestId]);
  useEffect(() => {
    if (title) relabelFactoryTab({ kind: "request", requestId }, title);
  }, [requestId, title]);

  const labelOf = (id: string) => plan.data?.byId.get(id)?.name ?? id;
  const itemOf = (id: string) => state.data?.items.find((i) => i.itemId === id) ?? null;
  const tone = request ? stateTone(request.state) : null;
  const thread: FactoryDiscussionTarget = { kind: "factory", surface: "intake", subject: requestId };

  return (
    <div className="rmp-tab fac-rqt" data-testid="request-tab">
      <div className="editor__toolbar rmp-tab__toolbar">
        <div className="editor__band-surface fac-mgd__band">
          <span className="chip-type">Request</span>
        </div>
        <div className="editor__actions">
          <SplitControls
            ratio={split.view.ratio}
            hidden={split.view.hidden}
            onRatioChange={split.setRatio}
            onToggle={split.toggleDiscussion}
            toggleTestId="rqt-discussion-toggle"
          />
        </div>
      </div>
      <div
        className="dds-split rmp-tab__split"
        ref={split.splitRef}
        style={{ gridTemplateColumns: split.view.hidden ? "1fr" : gridTemplate(split.view.ratio) }}
        data-discussion={split.view.hidden ? "hidden" : "shown"}
      >
        <div className="rmp-tab__doc" data-testid="rqt-doc">
          <div className="fac-rqt__doc" tabIndex={0} role="region" aria-label="Request">
            {request ? (
              <article className="fac-rqt__page">
                <h2 className="fac-rqt__title">{request.title}</h2>
                <p className="fac-rqt__from">
                  <span>From {request.source.name}</span>
                  <time dateTime={request.createdAt}>{new Date(request.createdAt).toLocaleDateString()}</time>
                  <span className={`badge${tone ? ` badge--${tone}` : ""}`} data-testid="rqt-state">
                    {stateWords(request, agent)}
                  </span>
                </p>
                <div className="doc fac-rqt__text">
                  <DocumentMarkdown text={request.text} />
                </div>
                {request.links.length > 0 && (
                  <section className="fac-rqt__part" aria-labelledby="rqt-links">
                    <h3 id="rqt-links" className="fac-rqt__heading">
                      Links
                    </h3>
                    <ul className="fac-rqt__list">
                      {request.links.map((link) => (
                        <li key={link}>
                          {isAddress(link) ? (
                            <button type="button" className="dash-link" onClick={() => open(link)}>
                              {link}
                            </button>
                          ) : (
                            link
                          )}
                        </li>
                      ))}
                    </ul>
                  </section>
                )}
                {request.work.length > 0 && (
                  <section className="fac-rqt__part" aria-labelledby="rqt-work">
                    <h3 id="rqt-work" className="fac-rqt__heading">
                      Work
                    </h3>
                    <ul className="fac-rqt__list" data-testid="rqt-work">
                      {request.work.map((work) => (
                        <li key={work.id} className="fac-rqt__row">
                          <span className="fac-rqt__kind">{WORK_KIND[work.kind]}</span>
                          {/* A task that is not in the plan has no tab of its own. */}
                          {work.status === "not_in_plan" ? (
                            <span>{work.title}</span>
                          ) : (
                            <button type="button" className="dash-link" onClick={() => openWork(work)}>
                              {work.title}
                            </button>
                          )}
                          <span className="fac-rqt__status">{workWords(work, itemOf(work.id), labelOf)}</span>
                          {work.pullRequest && (
                            <button type="button" className="dash-link" onClick={() => open(work.pullRequest!.url)}>
                              {pullRequestWords(work.pullRequest)}
                            </button>
                          )}
                        </li>
                      ))}
                    </ul>
                  </section>
                )}
              </article>
            ) : (
              <div className="fac-rqt__page">
                <p className="rmp-note" role={read.error ? "alert" : undefined}>
                  {read.data === "unknown" ? UNKNOWN : (read.error ?? "Reading the request…")}
                </p>
                {read.error && (
                  <button type="button" className="btn btn--default btn--sm" onClick={read.refresh}>
                    Try again
                  </button>
                )}
              </div>
            )}
          </div>
          {/* RQT-FR-MLWZ: the review sheet of a plan proposal, with its Go, over the request. */}
          <MapPlanReviewLayer placement="tab" />
        </div>
        <Splitter ratio={split.view.ratio} onChange={split.setRatio} boundsRef={split.splitRef} hidden={split.view.hidden} />
        {request && (
          <FactoryFloorColumn
            target={thread}
            column={factoryColumn(`intake:${requestId}`)}
            selection={{}}
            about={null}
            hidden={split.view.hidden}
            focusSignal={0}
            noun="request"
            ownerLabel={request.title}
            subject="this request"
            testId="rqt-discussion"
            initialThreadId={request.discussionId}
          />
        )}
      </div>
    </div>
  );
}
