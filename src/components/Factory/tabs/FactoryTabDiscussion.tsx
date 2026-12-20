/**
 * The discussion column of a Factory tab (`CRA-change-request-approval.md`
 * CRA-FR-SHLH, `BTD-batch-decision.md` BTD-FR-FXAZ, `FRT-factory-run-tab.md`
 * FRT-FR-VCUS): the Factory discussion of one surface, with its Sees line, on
 * the terms of the roadmap discussion (`../../Roadmap/RoadmapDiscussion.tsx`).
 *
 * The column is the shared discussion column (`DDS-draft-discussion.md`), so
 * its toggle, its presets, its accelerator, and the proposal cards of its
 * comments are those of each other discussion column.
 */
import { useEffect, useMemo, type ReactNode } from "react";

import { identityBlockFor } from "../../../hooks/useComments";
import { useDiscussions } from "../../../hooks/useDiscussions";
import { logDebug } from "../../../logging";
import { requestPendingFocus } from "../../../state/discussionFocus";
import { setComposerBody } from "../../../state/discussionSession";
import { useRailSelection, type ColumnKey } from "../../../state/discussionColumn";
import type { Discussion, FactoryDiscussionTarget, FactorySeesEntry, FactorySelection } from "../../../types";
import { DiscussionColumn, discussionsLoadFailures } from "../../DraftDiscussion/DiscussionColumn";
import { SeesLine, useFactorySees } from "../../Roadmap/SeesLine";

export interface FactoryTabDiscussionProps {
  target: FactoryDiscussionTarget;
  column: ColumnKey;
  selection: FactorySelection;
  fallbackSees: FactorySeesEntry[];
  hidden: boolean;
  focusSignal: number;
  /** The word of the subject in the column's own sentences. */
  noun: string;
  ownerLabel: string;
  placeholder: string;
  testId: string;
  /** FRT-FR-BJLJ: what the composer carries, from the threads of the column. */
  accessory?: (threads: readonly Discussion[], selected: string | null) => ReactNode;
  /** CRA-FR-MBBV: a text that the composer takes, once for each nonce. Nothing is sent. */
  seed?: { text: string; nonce: number } | null;
}

/** The session key of the unsent first message of a surface. */
export function openingKey(target: FactoryDiscussionTarget): string {
  return `factory-opening:${target.surface}:${target.subject ?? ""}`;
}

export function FactoryTabDiscussion({
  target,
  column,
  selection,
  fallbackSees,
  hidden,
  focusSignal,
  noun,
  ownerLabel,
  placeholder,
  testId,
  accessory,
  seed = null,
}: FactoryTabDiscussionProps) {
  const discussions = useDiscussions(target, true);
  const threads = useMemo(() => discussions.discussions.map((d) => d.thread), [discussions.discussions]);
  const [selected, setSelected] = useRailSelection(column);
  const sees = useFactorySees(target, selection, fallbackSees);
  const identityBlock = identityBlockFor(discussions.identityError);
  const shownThread = selected ?? threads[0]?.id ?? null;
  const opening = openingKey(target);

  // CRA-FR-MBBV: the seed goes into the composer of the shown thread, or of the first message.
  const nonce = seed?.nonce ?? 0;
  useEffect(() => {
    if (!seed) return;
    setComposerBody(shownThread ?? opening, seed.text);
    if (shownThread) requestPendingFocus(shownThread, "composer");
    // The nonce names the seed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nonce]);

  return (
    <div className="rmp-column" hidden={hidden} data-testid={testId}>
      <div className="rmp-column__head">
        <SeesLine entries={sees} testId={`${testId}-sees`} />
      </div>
      <DiscussionColumn
        column={column}
        target={target}
        noun={noun}
        material={noun}
        testId={`${testId}-column`}
        discussions={threads}
        selectedThreadId={shownThread}
        onSelectThread={setSelected}
        identity={discussions.identity}
        identityBlock={identityBlock ? { message: identityBlock.message, route: identityBlock.route } : null}
        agents={discussions.agents}
        onReply={discussions.reply}
        onSetResolved={discussions.setResolved}
        errors={discussions.errors}
        blocked={false}
        anchor={null}
        onOpenDiscussion={(request) => discussions.open(request.body, request.attachments, null)}
        onOpened={(created) => {
          logDebug(["frontend"], "factory tab discussion opened", { surface: target.surface });
          requestPendingFocus(created.id, "composer");
          setSelected(created.id);
        }}
        ownerLabel={ownerLabel}
        focusSignal={focusSignal}
        opening={{ placeholder, sessionKey: opening }}
        composerAccessory={accessory ? accessory(threads, shownThread) : undefined}
        loadFailures={discussionsLoadFailures(discussions)}
      />
    </div>
  );
}
