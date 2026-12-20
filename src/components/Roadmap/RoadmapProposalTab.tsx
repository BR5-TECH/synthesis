/**
 * The roadmap proposal tab (`RMP-roadmap-proposal.md`): the plan proposals of
 * the roadmap discussion as a roadmap, grouped by release and milestone, with
 * one feature card for each feature row, the discussion column of the
 * `planning` slot with its Coverage view, and the full feature view over the
 * content of the tab.
 */
import { useEffect, useMemo, useRef, useState } from "react";

import { logDebug } from "../../logging";
import { setComposerBody } from "../../state/discussionSession";
import { requestPendingFocus } from "../../state/discussionFocus";
import { factoryColumn, factoryKindColumn } from "../../state/discussionColumn";
import { openFactoryTab, relabelFactoryTab, roadmapTarget } from "../../state/factoryTabs";
import type { FactoryTabTarget } from "../../types";
import { Splitter, useDiscussionSplit } from "../DraftDiscussion";
import { SplitControls } from "../DraftDiscussion/SplitControls";
import { gridTemplate } from "../DraftDiscussion/ratio";
import { nicknameOf } from "../Editor/hld/useHldEditor";
import { FeatureCard } from "./FeatureCard";
import { RoadmapDiscussion } from "./RoadmapDiscussion";
import { RowFeatureView } from "./RowFeatureView";
import { coverageLine, decidedLine, groupCards, roadmapLabel, type FeatureCard as Card } from "./roadmapModel";
import { useRoadmap } from "./useRoadmap";
import { useProjectAgents } from "../../state/agentRegistry";

type RoadmapTarget = Extract<FactoryTabTarget, { kind: "roadmap" }>;

export function RoadmapProposalTab({ target }: { target: RoadmapTarget }) {
  const roadmap = useRoadmap(target.discussionId);
  const discussionTarget = useMemo(() => roadmapTarget(target.subject), [target.subject]);
  const column = factoryColumn(`roadmap:${target.discussionId}`);
  // FFL-FR-OOPM / FFL-FR-GXXV: the split and the hidden state are kept per surface kind.
  const split = useDiscussionSplit(factoryKindColumn("roadmap"));
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
  const [focus, setFocus] = useState(0);
  const body = useRef<HTMLDivElement>(null);
  const agents = useProjectAgents();

  const states = useMemo(
    () => new Map((roadmap.milestones.data?.milestones ?? []).map((m) => [m.itemId, m.state as string])),
    [roadmap.milestones.data],
  );
  const groups = useMemo(() => groupCards(roadmap.cards, roadmap.plan.data, states), [roadmap.cards, roadmap.plan.data, states]);
  const selected = roadmap.cards.find((c) => c.id === selectedId) ?? null;
  const planner = nicknameOf(agents, roadmap.state.data?.roles.planning ?? null);

  // RMP-FR-KSLV: the label names the one milestone of the pending cards.
  const label = roadmapLabel(roadmap.cards);
  useEffect(() => relabelFactoryTab(target, label), [target, label]);

  // RMP-FR-HUZJ: Discuss focuses the composer with a reference to the card.
  const discuss = (card: Card) => {
    setComposerBody(target.discussionId, `About ${card.label} ${card.name}: `);
    requestPendingFocus(target.discussionId, "composer");
    if (split.view.hidden) split.toggleDiscussion();
    setFocus((n) => n + 1);
    logDebug(["frontend"], "roadmap card discussed", {});
  };

  // RMP-FR-DXVQ: Escape returns the focus to the card.
  const closeView = () => {
    const id = openId;
    setOpenId(null);
    if (id) {
      requestAnimationFrame(() => {
        body.current?.querySelector<HTMLElement>(`[data-card-id="${CSS.escape(id)}"]`)?.focus();
      });
    }
  };

  const open = openId ? roadmap.cards.find((c) => c.id === openId) ?? null : null;
  const coverage = coverageLine(roadmap.index, roadmap.gaps.data);

  return (
    <div className="rmp-tab" data-testid="roadmap-proposal-tab">
      <div className="editor__toolbar rmp-tab__toolbar">
        <div className="editor__band-surface" />
        <div className="editor__actions">
          <SplitControls
            ratio={split.view.ratio}
            hidden={split.view.hidden}
            onRatioChange={split.setRatio}
            onToggle={split.toggleDiscussion}
            toggleTestId="rmp-discussion-toggle"
          />
        </div>
      </div>
      <div
        className="dds-split rmp-tab__split"
        ref={split.splitRef}
        style={{ gridTemplateColumns: split.view.hidden ? "1fr" : gridTemplate(split.view.ratio) }}
        data-discussion={split.view.hidden ? "hidden" : "shown"}
      >
        <div className="rmp-tab__doc">
          <div className="rmp-tab__body" ref={body}>
            <header className="rmp-head">
              <h2 className="rmp-head__title">Roadmap proposal</h2>
              {planner && <span className="rmp-head__agent">@{planner}</span>}
              <span className="rmp-head__reads">read HLD, specs, plan · no source code</span>
              <span className="rmp-head__spacer" />
              {coverage && <span className="badge badge--warn">{coverage}</span>}
              <span className="badge">{decidedLine(roadmap.cards)}</span>
            </header>
            {roadmap.proposals === null && (
              <p className="rmp-note" role="status">
                {roadmap.unavailable ? "The roadmap proposal could not be read." : "Reading the roadmap proposal…"}
              </p>
            )}
            {roadmap.proposals !== null && roadmap.cards.length === 0 && (
              <p className="rmp-note">No feature is proposed yet. Ask the planner in the discussion.</p>
            )}
            {groups.map((release, ri) => (
              <section key={`${release.release ?? ""}:${ri}`} className="rmp-release" aria-label={release.release ? `Release ${release.release}` : "Milestones"}>
                {release.release && <p className="t-eyebrow rmp-release__label">Release {release.release} · group of milestones</p>}
                {release.milestones.map((m) =>
                  m.context ? (
                    <div key={m.key} className="rmp-milestone rmp-milestone--context">
                      <span className="rmp-milestone__caret" aria-hidden="true">▸</span>
                      <span className="rmp-milestone__title">{m.title}</span>
                      <span className="rmp-milestone__meta">
                        {m.state && `${m.state.replace(/_/g, " ")} · `}
                        {m.planFeatures} {m.planFeatures === 1 ? "feature" : "features"}
                      </span>
                    </div>
                  ) : (
                    <section key={m.key} className="rmp-milestone" aria-label={m.title}>
                      <div className="rmp-milestone__head">
                        <span className="rmp-milestone__caret" aria-hidden="true">▾</span>
                        <span className="rmp-milestone__title">{m.title}</span>
                        <span className="rmp-milestone__meta">
                          {m.state && `${m.state.replace(/_/g, " ")} · `}
                          {m.cards.length} {m.cards.length === 1 ? "feature" : "features"} · this review
                        </span>
                      </div>
                      {m.cards.map((card) => (
                        <FeatureCard
                          key={card.id}
                          card={card}
                          roadmap={roadmap}
                          selected={card.id === selectedId}
                          onSelect={() => setSelectedId(card.id)}
                          onOpen={() => {
                            setSelectedId(card.id);
                            setOpenId(card.id);
                          }}
                          onDiscuss={() => discuss(card)}
                        />
                      ))}
                    </section>
                  ),
                )}
              </section>
            ))}
            <p className="rmp-foot">A feature that you do not accept gets no tasks and no runs.</p>
          </div>
        </div>
        <Splitter ratio={split.view.ratio} onChange={split.setRatio} boundsRef={split.splitRef} hidden={split.view.hidden} />
        {/* CVP-FR-02: one surface shows a discussion. While the full feature
            view is open, its own column shows the thread. */}
        {openId ? (
          <div className="rmp-column" hidden={split.view.hidden} />
        ) : (
          <RoadmapDiscussion
            target={discussionTarget}
            column={column}
            discussionId={target.discussionId}
            roadmap={roadmap}
            selection={{
              ...(selected?.itemId ? { itemId: selected.itemId } : {}),
              ...(selected?.cites[0] ? { featureId: selected.cites[0] } : {}),
            }}
            fallbackSees={[
              { kind: "plan", label: label === "Roadmap proposal" ? "roadmap proposal" : label.replace("Roadmap proposal · ", "roadmap proposal "), ref: null },
              ...(selected ? [{ kind: "item", label: `${selected.label} selected`, ref: selected.id }] : []),
              ...(coverage ? [{ kind: "coverage", label: `HLD coverage ${coverage.split(" HLD")[0].replace(" of ", "/")}`, ref: null }] : []),
              { kind: "plan", label: "plan", ref: null },
              { kind: "isolation", label: "no source code", ref: null },
            ]}
            hidden={split.view.hidden}
            focusSignal={focus}
            onShowCard={(card) => {
              setSelectedId(card.id);
              body.current?.querySelector<HTMLElement>(`[data-card-id="${CSS.escape(card.id)}"]`)?.focus();
            }}
          />
        )}
      </div>
      {/* RMP-FR-DXVQ: the full feature view over the content of the tab, with its own discussion column. */}
      {openId && (
        <div className="rmp-tab__scrim">
          <RowFeatureView
            roadmap={roadmap}
            card={open}
            cards={roadmap.cards}
            target={discussionTarget}
            agent={planner}
            overlay
            onShow={(card) => {
              setSelectedId(card.id);
              setOpenId(card.id);
            }}
            onClose={closeView}
            onOpenAsTab={
              open
                ? () => {
                    // RMP-FR-DNBG: the same view as a feature tab, and the overlay closes.
                    setOpenId(null);
                    openFactoryTab(
                      { kind: "feature", discussionId: open.discussionId, rowKey: open.id },
                      `${open.label} ${open.name}`,
                    );
                  }
                : undefined
            }
          />
        </div>
      )}
    </div>
  );
}
