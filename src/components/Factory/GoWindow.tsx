/**
 * The Go window (`BTD-batch-decision.md`): the one page where the author lets
 * the work of a scope run. It shows what `preview_factory_go` answers, and one
 * **Go** approves exactly that, less the rows that the author cleared.
 */
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { isMacPlatform } from "../../platform";
import { closeBatchDecision, type GoRequest } from "../../state/batchDecision";
import { factoryColumn } from "../../state/discussionColumn";
import { factoryErrorCode, factoryErrorMessage } from "../../state/factoryErrors";
import { loadFactoryPlan, milestoneOf, type FactoryPlan } from "../../state/factoryPlan";
import { showFactoryDone, showFactoryRefusal } from "../../state/factoryToasts";
import type { TaskOrder, TaskText, FactoryHold, GoAnswer, GoPreview, GoSeen, MergeRule } from "../../types";
import { Modal } from "../TasksPanelParts";
import { DocumentMarkdown } from "../DocumentViewer/DocumentMarkdown";
import { isSingle, newWorkWords } from "../Dashboard/side/waitsModel";
import { FactoryFloorColumn } from "./floor/FactoryFloorColumn";
import { useDefaultAgentName } from "../../state/defaultAgentName";
import { EntryRow, PlanCardContext, type PlanEntryProps } from "../MapPlanProposal/Entry";
import { ChangedText, ChangeLine, newNameOf, useGoChanges, type GoChange } from "./goChanges";
import { bodiesOf } from "../MapPlanProposal/BodyDiff";
import { GoFactCells, useGoFacts } from "./GoFacts";
import { GoOverlaps } from "./GoOverlaps";
import { freeSlots, holdList, limitLine, pausedLine, refusalWords, startedWords, type HoldChoice } from "./tabs/btdModel";
import { needsStart } from "./queueModel";
import { editTaskText, useCrText } from "./tabs/FeatureTaskDocument";
import { changedIds, goFeatures, goRows, goStarts, leftOutLines, seenOf, summaryLine, toggleRow, type GoRow } from "./tabs/goModel";
import { itemName, overlapsAmong, profileOf } from "./tabs/tabModel";
import { useFactoryLoad } from "./useFactoryLoad";
import { hldMark } from "../../state/hldLinks";

const RULE_WORDS: Readonly<Record<MergeRule, string>> = { ask: "Ask me", when_green: "Merge when green" };
/** BTD-FR-PFYA: `project` takes the rule of the project. */
type RuleChoice = MergeRule | "project";

/** BTD-FR-KNVT: the text of a task, read-only. It is read when the row opens. */
function RowText({ taskText }: { taskText: TaskText }) {
  const { text, error } = useCrText(taskText);
  if (error) return <p className="fac-go__note">{error}</p>;
  if (!text) return <p className="fac-go__note">Reading the task…</p>;
  return (
    <>
      <button
        type="button"
        className="btn btn--sm fac-go__edit"
        onClick={() => {
          closeBatchDecision();
          editTaskText(taskText);
        }}
      >
        Edit
      </button>
      {text.parts.map((part, i) => (
        <DocumentMarkdown key={`${part.heading ?? ""}:${i}`} text={part.text} />
      ))}
    </>
  );
}

/** BTD-FR-KNVT: a text that is read when the author opens it, and not before. */
function Opens({ summary, shown = false, children }: { summary: ReactNode; /** Open at first, and again when it turns true. */ shown?: boolean; children: () => ReactNode }) {
  const [open, setOpen] = useState(shown);
  useEffect(() => {
    if (shown) setOpen(true);
  }, [shown]);
  return (
    <details className="fac-go__text" open={open} onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary>{summary}</summary>
      {open && <div className="fac-go__open doc">{children()}</div>}
    </details>
  );
}

/** BTD-FR-KNVT: the stories of a feature of the plan. */
function FeatureStories({ itemId }: { itemId: string }) {
  const load = useCallback(() => api.loadFeatureStories(itemId), [itemId]);
  const stories = useFactoryLoad("go_stories", load, { enabled: true, key: itemId });
  if (stories.error) return <p className="fac-go__note">{stories.error}</p>;
  if (!stories.data) return <p className="fac-go__note">Reading the stories…</p>;
  if (stories.data.text.trim() === "") return <p className="fac-go__note">This feature has no stories.</p>;
  return <DocumentMarkdown text={stories.data.text} />;
}

/** The spend milestone of the scope, or null. */
function milestoneOfScope(go: GoRequest, preview: GoPreview | null, plan: FactoryPlan | null): string | null {
  if (go.scope.kind === "milestone") return go.scope.itemId;
  if (go.milestoneId) return go.milestoneId;
  if (!plan) return null;
  const first = go.scope.kind === "feature" ? go.scope.itemId : preview?.seen.find((s) => plan.byId.has(s.id))?.id;
  return first ? milestoneOf(plan, first) : null;
}

export function GoWindow({ go }: { go: GoRequest }) {
  const { scope, name, texts } = go;
  const isPackage = scope.kind === "package";
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  const integrations = useFactoryLoad("stage_integrations", api.getProjectAgenticStageIntegrations, { enabled: true });

  const [order, setOrder] = useState<TaskOrder[]>([]);
  const [cleared, setCleared] = useState<ReadonlySet<string>>(new Set());
  const [choices, setChoices] = useState(new Map<string, HoldChoice>());
  const [rule, setRule] = useState<RuleChoice | null>(null);
  const [changed, setChanged] = useState<ReadonlySet<string>>(new Set());
  const [refusal, setRefusal] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [discussion, setDiscussion] = useState(false);
  const frame = useRef<HTMLDivElement>(null);
  /** BTD-FR-LIFP: the Go that did not end. **Continue** makes the same call. */
  const [pending, setPending] = useState<{ args: Parameters<typeof api.goFactory>[0]; answer: GoAnswer } | null>(null);

  /** The last preview that the core answered, with the order that it has. */
  const good = useRef<{ preview: GoPreview; order: TaskOrder[] } | null>(null);
  const load = useCallback(
    () =>
      api.previewFactoryGo(scope, order).then(
        (next) => ({ order, preview: next as GoPreview | null, error: null as string | null }),
        (e: unknown) => {
          // BTD-FR-GKVX: a refusal belongs to the order that was read, for example a circle.
          if (good.current === null || good.current.order === order) throw e;
          return { order, preview: null, error: factoryErrorMessage(e) };
        },
      ),
    [scope, order],
  );
  const read = useFactoryLoad("go_preview", load, { enabled: pending === null, events: ["factory"] });
  // A change of the order reads the preview again, and the old rows stay until it comes.
  const refresh = read.refresh;
  const firstOrder = useRef(order);
  useEffect(() => {
    if (order !== firstOrder.current) refresh();
  }, [order, refresh]);
  const answer = read.data;
  if (answer?.preview) good.current = { preview: answer.preview, order: answer.order };
  const preview = good.current?.preview ?? null;
  const reading = good.current !== null && order !== good.current.order;
  useEffect(() => {
    if (!answer || answer.preview !== null || good.current === null) return;
    // The core refused the order, so the last one stays.
    setRefusal(answer.error);
    setOrder(good.current.order);
  }, [answer]);
  // The rows of a Go that did not end stay as the author gave it.
  const shown = useRef<GoPreview | null>(null);
  if (preview && pending === null) shown.current = preview;
  const now = shown.current;

  // SNV-FR-56: the search overlay (SCH-FR-BMTH) opens in place of the window.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((isMacPlatform() ? e.metaKey : e.ctrlKey) && e.key.toLowerCase() === "k") closeBatchDecision();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const features = useMemo(() => (now ? goFeatures(now, plan.data) : new Set<string>()), [now, plan.data]);
  const rows = useMemo(() => (now ? goRows(now, plan.data, features) : []), [now, plan.data, features]);
  const nameOf = (id: string) =>
    texts?.get(id)?.name ?? now?.creates.find((c) => c.id === id)?.name ?? itemName(plan.data, state.data, id);
  // BTD-FR-LZQE: a change of an agent to a task of the window shows in its row.
  const taskIdOf = (row: GoRow): string | undefined => {
    const text = state.data?.items.find((i) => i.itemId === row.id)?.taskText;
    return row.creates?.taskId ?? (text?.kind === "task" ? text.taskId : undefined);
  };
  const offered = useGoChanges((taskId) => rows.find((r) => taskIdOf(r) === taskId)?.id);
  const author = useDefaultAgentName();
  const changesOf = (id: string) => offered.changes.filter((c) => c.id === id);
  const kept = rows.filter((r) => !cleared.has(r.id));
  const taken = pending ? [] : offered.changes.filter((c) => !cleared.has(c.id));
  const ids = kept.map((r) => r.id);
  const overlaps = overlapsAmong(now?.overlaps ?? [], ids, [], ids);
  const hold: FactoryHold[] = holdList(overlaps, choices);
  const held = new Set(hold.map((h) => h.itemId));
  const milestone = milestoneOfScope(go, now, plan.data);
  const facts = useGoFacts(milestone, milestone ? itemName(plan.data, state.data, milestone) : "project");
  const starts = now ? goStarts(now, kept, held, freeSlots(facts.capacity)) : new Map<string, string>();
  const seen = now ? seenOf(now, rows, cleared, features) : [];
  const ready = kept.filter((r) => state.data?.items.some((i) => i.itemId === r.id && needsStart(i))).map((r) => r.id);
  const paused = state.data?.paused ?? null;
  const reached = facts.spend?.reached === true;

  const ownRule = scope.kind === "feature" ? state.data?.mergeRule.features.find((f) => f.itemId === scope.itemId)?.rule : undefined;
  const ruleChoice: RuleChoice = rule ?? ownRule ?? "project";
  const projectRule = state.data?.mergeRule.project ?? "ask";
  // FOR-FR-RJSG: a defect takes the rule of the project.
  const hasRule = scope.kind === "feature" || (isPackage && !isSingle(now?.makes));

  const approvedNow = (id: string) => {
    if (!pending) return false;
    return pending.answer.state.items.some(
      (i) =>
        i.approval === "approved" &&
        (i.itemId === id || (i.taskText?.kind === "task" && i.taskText.taskId === id)),
    );
  };

  const give = async () => {
    if (busy || !now) return;
    setBusy(true);
    setRefusal(null);
    let read = { planRevision: now.planRevision, seen };
    if (taken.length > 0) {
      const next = await takeChanges(now);
      if (!next) return setBusy(false);
      read = next;
    }
    const args = pending?.args ?? {
      scope,
      ...read,
      order,
      hold,
      mergeRule: ruleChoice === "project" ? null : ruleChoice,
    };
    const fields = { scope: scope.kind, seen: args.seen.length, held: args.hold.length };
    try {
      const answer = await api.goFactory(args);
      if (answer.complete) {
        // BTD-FR-PFYA: the rule of the project holds again for a feature that had
        // its own. A Go that is refused changes no rule.
        if (scope.kind === "feature" && rule === "project" && ownRule) await dropOwnRule(scope.itemId);
        logInfo(["frontend"], "go given", { ...fields, outcome: "complete", starts: args.seen.length });
        if (answer.statusError) {
          showFactoryRefusal("The work goes on, but GitHub did not take a status", answer.statusError);
        } else {
          showFactoryDone(paused ? "Approved. Nothing starts until you resume" : "The work goes on its own now");
        }
        closeBatchDecision();
        return;
      }
      const code = answer.error?.code ?? "";
      logWarn(["frontend"], "go not complete", { ...fields, step: answer.step ?? "", code });
      if (code === "scope_changed" || code === "stale_plan") {
        // BTD-FR-FWGD: the same call cannot go on, so the author looks again.
        await readAgain(args.seen, "The work changed while the Go ran, so it stopped. What is done stays done. Look at it again.");
        return;
      }
      setPending({ args, answer });
      const what = answer.error?.id ? `${nameOf(answer.error.id)}: ` : "";
      setRefusal(`${what}${factoryErrorMessage(answer.error)} What is done stays done.`);
    } catch (e) {
      const code = factoryErrorCode(e);
      logWarn(["frontend"], "go refused", { ...fields, code });
      if (code === "scope_changed" || code === "stale_plan") await readAgain(args.seen);
      else setRefusal(factoryErrorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  /** BTD-FR-SHWK: accept the changes that show, and read what the Go then approves. Null where there is no Go. */
  const takeChanges = async (before: GoPreview): Promise<Pick<GoPreview, "planRevision" | "seen"> | null> => {
    const why = await offered.take(taken);
    if (why) {
      setRefusal(`${why} No Go was given.`);
      return null;
    }
    try {
      const next = await api.previewFactoryGo(scope, order);
      const mine = new Set(taken.map((c) => c.id));
      const other = [...changedIds(before.seen, next.seen)].some((id) => !mine.has(id)) || before.seen.some((s) => !next.seen.some((n) => n.id === s.id));
      if (other) {
        await readAgain(seen);
        return null;
      }
      const shownRows = goRows(next, plan.data, features);
      return { planRevision: next.planRevision, seen: seenOf(next, shownRows, cleared, features) };
    } catch (e) {
      setRefusal(`The changes are accepted, and no Go was given. ${factoryErrorMessage(e)}`);
      return null;
    }
  };
  const undo = async (change: GoChange) => {
    setBusy(true);
    setRefusal(await offered.undo(change));
    setBusy(false);
  };
  /** BTD-FR-CJYU. */
  const showRow = (id: string) => {
    const row = frame.current?.querySelector<HTMLElement>(`[data-go-row="${CSS.escape(id)}"]`);
    row?.scrollIntoView?.({ block: "nearest" });
    row?.querySelector("summary")?.focus();
  };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const planCard = useCallback(
    (entry: PlanEntryProps) => {
      const own = offered.shown.get(entry.proposalId);
      return own ? <ChangeLine changes={own} onShow={showRow} /> : <EntryRow {...entry} />;
    },
    [offered],
  );

  /** BTD-FR-FWGD: show what is there now, with a mark on what changed. */
  const readAgain = async (
    before: GoSeen[],
    words = "Nothing was approved. The work changed while you read it. Look at it again.",
  ) => {
    setPending(null);
    try {
      const next = await api.previewFactoryGo(scope, order);
      setChanged(changedIds(before, next.seen));
      setRefusal(words);
      refresh();
    } catch (e) {
      setRefusal(factoryErrorMessage(e));
    }
  };

  /** BTD-FR-YIZK: start what is ready, and approve nothing. */
  const startReady = async () => {
    if (busy) return;
    setBusy(true);
    setRefusal(null);
    try {
      const result = await api.startFactoryRuns(ready, hold.filter((h) => ready.includes(h.itemId)));
      logInfo(["frontend"], "go window started ready items", { started: result.started.length, refused: result.refused.length });
      if (result.refused.length === 0) {
        showFactoryDone(startedWords(result));
        closeBatchDecision();
        return;
      }
      setRefusal(result.refused.map((r) => `${nameOf(r.itemId)}: ${refusalWords(r.reason)}`).join(" "));
    } catch (e) {
      setRefusal(factoryErrorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  /** The Go is given already, so a rule that does not go is said on its own. */
  const dropOwnRule = async (itemId: string) => {
    try {
      await api.setFactoryMergeRule({ kind: "item", itemId }, null);
    } catch (e) {
      logWarn(["frontend"], "own merge rule not removed", { code: factoryErrorCode(e) });
      showFactoryRefusal("The feature keeps its own merge rule", e);
    }
  };

  const setAfter = (id: string, after: string[]) => {
    setPending(null);
    setRefusal(null);
    setOrder((o) => [...o.filter((x) => x.taskId !== id), { taskId: id, after }]);
  };

  /** A changed text is read again, so the open text is the one that the Go approves. */
  const fingerprintOf = (id: string) => now?.seen.find((x) => x.id === id)?.fingerprint ?? "";

  const renderRow = (row: GoRow) => {
    const item = state.data?.items.find((i) => i.itemId === row.id) ?? null;
    const off = cleared.has(row.id);
    // BTD-FR-NBJL: the row of a defect opens the text of its one task.
    const own = isSingle(now?.makes) ? [...(texts ?? [])].find(([key]) => key !== row.id)?.[1] : texts?.get(row.id);
    const taskText: TaskText | null =
      item?.taskText ?? (row.creates?.taskId ? { kind: "task", taskId: row.creates.taskId } : null);
    const others = (now?.creates ?? []).filter((c) => c.featureId === row.featureId && c.id !== row.id);
    const areas = plan.data?.byId.get(row.id)?.footprint ?? [];
    // BTD-FR-SHWK: the Go takes each change, so each one shows.
    const changes = changesOf(row.id);
    const renamed = changes.flatMap((c) => newNameOf(c) ?? []).pop();
    const when = off ? "not in this Go" : starts.get(row.id) ?? "";
    return (
      <li key={row.id} className="fac-go__row" data-off={off ? "true" : undefined} data-go-row={row.id} data-testid={`go-row-${row.id}`}>
        {/* BTD-FR-SKQS: approved work starts with the scope, so there is nothing to clear. */}
        {now?.approves.includes(row.id) ? (
          <input
            type="checkbox"
            aria-label={`In this Go: ${nameOf(row.id)}`}
            checked={!off}
            disabled={busy || pending !== null}
            onChange={() => setCleared((c) => toggleRow(c, row.id, now?.creates ?? []))}
          />
        ) : (
          <span className="fac-go__approved" title="You approved it already" aria-hidden="true">
            ✓
          </span>
        )}
        <Opens
          shown={changes.length > 0}
          summary={
            <>
              <span className="fac-go__name">{renamed ?? nameOf(row.id)}</span>
              {changes.length > 0 && <span className="badge badge--warn">changed by {author}</span>}
              {changed.has(row.id) && <span className="badge badge--warn">changed</span>}
              {approvedNow(row.id) && <span className="badge badge--ok">done</span>}
            </>
          }
        >
          {() => {
            const text = own ? <DocumentMarkdown text={own.text} /> : taskText && <RowText key={fingerprintOf(row.id)} taskText={taskText} />;
            if (changes.length === 0) return text;
            return (
              <>
                {changes.map((change) => (
                  <ChangedText key={`${change.proposal.id} ${change.row.key}`} change={change} busy={busy} onUndo={() => void undo(change)} />
                ))}
                {changes.every((c) => bodiesOf(c.row) === null) && text}
              </>
            );
          }}
        </Opens>
        <span className={when === "now" ? "fac-go__when fac-go__when--now" : "fac-go__when"}>{when}</span>
        <span className="fac-go__facts">
          {/* BTD-FR-LYVK. */}
          {item && hldMark(item.hld) !== "" && <span className="fac-go__cites">{hldMark(item.hld)}</span>}
          {item && (
            <>
              {profileOf(item, "implementation", integrations.data).words}, review {profileOf(item, "review", integrations.data).words}
            </>
          )}
          {areas.length > 0 && <span className="fac-go__areas">{areas.join(", ")}</span>}
        </span>
        {/* BTD-FR-GKVX: only a task that is not in the plan has an order that is still open. */}
        {row.creates && !off && others.length > 0 && !(isPackage && row.creates.taskId === null) && (
          <details className="fac-go__waits">
            <summary>Waits for</summary>
            {others.map((other) => {
              const after = row.creates!.after;
              return (
                <label key={other.id} className="fac-link__choice">
                  <input
                    type="checkbox"
                    checked={after.includes(other.id)}
                    disabled={busy}
                    onChange={() =>
                      setAfter(row.id, after.includes(other.id) ? after.filter((a) => a !== other.id) : [...after, other.id])
                    }
                  />
                  <span className="fac-link__name">{other.name}</span>
                </label>
              );
            })}
          </details>
        )}
      </li>
    );
  };

  const groups = [...features].map((id) => ({ id, rows: rows.filter((r) => r.featureId === id) }));
  const loose = rows.filter((r) => r.featureId === null);
  const title = `Go: ${name}`;
  const blocked = busy || reading || !now || (!pending && seen.length === 0);
  return (
    <Modal label={title} onClose={closeBatchDecision} className={`modal--wide fac-btd${discussion ? " fac-btd--discussion" : ""}`}>
      <div className="fac-btd__frame" data-testid="go-window" ref={frame}>
        <div className="fac-btd__main">
          <div className="modal__head">
            <h2 className="modal__title">
              {title}
              {isPackage && " "}
              {isPackage && <span className="fac-go__new">· {newWorkWords(now ?? {})}{go.milestone ? `, new milestone ${go.milestone}` : ""}</span>}
            </h2>
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              aria-pressed={discussion}
              aria-label={discussion ? "Hide the discussion" : "Show the discussion"}
              onClick={() => setDiscussion((d) => !d)}
            >
              Discussion
            </button>
          </div>
          <div className="modal__body fac-btd__body">
            {!now && <p className="fac-go__note">{read.error ?? "Reading the work…"}</p>}
            {now && (
              <>
                <div className="fac-go__lead">
                  <p className="fac-go__summary" data-testid="go-summary">
                    {rows.length === 0 ? "This Go covers no work yet." : summaryLine(now, seen, features, starts)}
                  </p>
                  {taken.length > 0 && (
                    <p className="fac-go__note" data-testid="go-takes">
                      Takes {taken.length} {taken.length === 1 ? "change" : "changes"} of {author}.
                    </p>
                  )}
                  {rows.length > 0 && (
                    <p className="fac-go__note">Work that is ready later in this scope starts on its own. New items still need your approval.</p>
                  )}
                </div>
                {groups.map((group) => (
                  <section key={group.id} className="fac-go__feature" aria-label={nameOf(group.id)}>
                    <Opens
                      summary={
                        <>
                          <span className="fac-go__feature-name">{nameOf(group.id)}</span>
                          {changed.has(group.id) && <span className="badge badge--warn">changed</span>}
                          <span className="fac-go__hint">stories</span>
                        </>
                      }
                    >
                      {() =>
                        texts?.has(group.id) ? <DocumentMarkdown text={texts.get(group.id)!.text} /> : <FeatureStories itemId={group.id} />
                      }
                    </Opens>
                    <ul className="fac-go__rows">{group.rows.map(renderRow)}</ul>
                  </section>
                ))}
                {loose.length > 0 && <ul className="fac-go__rows">{loose.map(renderRow)}</ul>}
                {leftOutLines(now).map((line) => (
                  <details key={line.reason} className="fac-go__left" data-testid={`go-left-${line.reason}`}>
                    <summary>{line.line}</summary>
                    <ul>
                      {line.ids.map((id) => (
                        <li key={id}>{nameOf(id)}</li>
                      ))}
                    </ul>
                  </details>
                ))}
                <GoOverlaps
                  overlaps={overlaps}
                  choices={choices}
                  nameOf={nameOf}
                  onPick={(key, choice) => setChoices((m) => new Map(m).set(key, choice))}
                />
                {hasRule ? (
                  <fieldset className="fac-go__rule" disabled={busy || pending !== null}>
                    <legend>Merge</legend>
                    {(["project", "ask", "when_green"] as const).map((value) => (
                      <label key={value} className="fac-btd__choice">
                        <input type="radio" name="go-merge-rule" checked={ruleChoice === value} onChange={() => setRule(value)} />
                        {value === "project" ? `Project rule: ${RULE_WORDS[projectRule]}` : RULE_WORDS[value]}
                      </label>
                    ))}
                  </fieldset>
                ) : (
                  <p className="fac-go__note">Merge: {RULE_WORDS[projectRule]}, the rule of the project.</p>
                )}
                <GoFactCells facts={facts} />
              </>
            )}
          </div>
          {/* Under the rows and above the actions, so it is on screen also where the rows scroll. */}
          {(paused || reached || refusal) && (
            <div className="fac-go__status">
              {paused && (
                <p className="fac-btd__stop" role="status" data-testid="btd-paused">
                  {pausedLine(paused)} Nothing starts until you resume.
                </p>
              )}
              {reached && facts.spend && (
                <p className="fac-btd__stop" role="status" data-testid="btd-limit-reached">
                  {limitLine(facts.spend, facts.scopeName)}
                </p>
              )}
              {refusal && (
                <p className="fac-go__refusal" role="alert" data-testid="go-refusal">
                  {refusal}
                </p>
              )}
            </div>
          )}
          <div className="modal__actions fac-btd__actions">
            <p className="fac-btd__foot">Spend is reported after each turn.</p>
            <button type="button" className="btn" onClick={closeBatchDecision}>
              {pending ? "Close" : "Cancel"}
            </button>
            {ready.length > 0 && !pending && (
              <button type="button" className="btn" disabled={busy || paused !== null || reached} onClick={() => void startReady()}>
                Start ready only
              </button>
            )}
            <button type="button" className="btn btn--primary" disabled={blocked} onClick={() => void give()} data-testid="go-give">
              {pending ? "Continue" : "Go"}
            </button>
          </div>
        </div>
        {discussion && (
          <PlanCardContext.Provider value={planCard}>
          <FactoryFloorColumn
            target={{ kind: "factory", surface: "batch", subject: milestone }}
            column={factoryColumn(`batch:${milestone ?? "project"}`)}
            selection={milestone ? { itemId: milestone } : {}}
            about={null}
            hidden={false}
            focusSignal={0}
            noun="batch"
            ownerLabel="Go"
            subject="this Go"
            testId="btd-discussion"
          />
          </PlanCardContext.Provider>
        )}
      </div>
    </Modal>
  );
}
