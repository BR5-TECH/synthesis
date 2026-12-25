/**
 * The create dialog of the change request tab (`CRA-change-request-approval.md`
 * CRA-FR-UZPE to CRA-FR-IVNM): the author confirms the order of the change
 * requests that have no task yet, and one action creates their tasks.
 *
 * The dialog shows the set as it was when it opened, so a read of the state
 * while the action runs moves nothing under the author. An answer that is not
 * complete keeps the dialog open, and **Continue** makes the same call again.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import type { FeatureTasksAnswer } from "../../../types/factory";
import { Modal } from "../../DraftsPanelParts";
import { createRefusal, createTasksLabel } from "./craModel";

/** One change request with no task yet, or whose creation did not end. */
export interface PendingChange {
  draftId: string;
  title: string;
  after: string[];
  itemId: string | null;
  /** What the stored order names outside the feature: a plan item, or a change request with no task. They stay choices, so no order goes without a word. */
  outside: { itemId: string; title: string }[];
}

export interface CreateTasksDialogProps {
  featureId: string;
  featureName: string;
  featureApproved: boolean;
  /** CRA-FR-PPQR: an approved task that waits for nothing starts at once. */
  startsAtOnce: boolean;
  changes: readonly PendingChange[];
  /** The open tasks of the feature, which a change request can wait for. */
  tasks: readonly { itemId: string; title: string }[];
  planRevision: string;
  onClose: () => void;
  /** The state changed: the tab reads it again. */
  onChanged: () => void;
  /** CRA-FR-KQLN: the whole action ended. */
  onCreated: (answer: FeatureTasksAnswer, approved: boolean) => void;
  returnFocus?: HTMLElement | null;
}

export function CreateTasksDialog(props: CreateTasksDialogProps) {
  const { featureId, onClose, onChanged, onCreated } = props;
  const [changes, setChanges] = useState(() => props.changes.map((c) => ({ ...c })));
  const [tasks] = useState(props.tasks);
  const [order, setOrder] = useState(() => {
    const known = new Set([...props.changes.map((c) => c.draftId), ...props.tasks.map((t) => t.itemId)]);
    const names = (c: PendingChange, id: string) => known.has(id) || c.outside.some((o) => o.itemId === id);
    return new Map(props.changes.map((c) => [c.draftId, c.after.filter((id) => id !== c.draftId && names(c, id))]));
  });
  const [approve, setApprove] = useState(true);
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  // A call was made and did not end the action, so the next one reads the revision first.
  const [again, setAgain] = useState(false);
  // CRA-FR-DKZS: an answer came that is not complete.
  const [partial, setPartial] = useState(false);

  // The button is disabled while the call runs, so it loses the focus. A call that
  // did not end the action gives it back: the next act of the author is there.
  const act = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (refusal !== null && !busy) act.current?.focus();
  }, [refusal, busy]);

  const toggle = (draftId: string, id: string) =>
    setOrder((held) => {
      const now = held.get(draftId) ?? [];
      return new Map(held).set(draftId, now.includes(id) ? now.filter((x) => x !== id) : [...now, id]);
    });

  const create = async () => {
    if (busy) return;
    setBusy(true);
    setRefusal(null);
    const fields = { featureId, count: changes.length, approve };
    try {
      // CRA-FR-DKZS: a second call names the plan as it is after the first one.
      const revision = again ? (await api.getFactoryState()).planRevision : props.planRevision;
      const answer = await api.createFeatureTasks(
        featureId,
        revision,
        changes.map((c) => ({ draftId: c.draftId, after: order.get(c.draftId) ?? [] })),
        approve,
      );
      if (answer.complete) {
        logInfo(["frontend"], "feature tasks created", { ...fields, outcome: "created" });
        onCreated(answer, approve);
        return;
      }
      logWarn(["frontend"], "feature tasks not complete", { ...fields, outcome: answer.error?.code ?? "unknown" });
      const made = new Map(answer.tasks.map((t) => [t.draftId, t.itemId]));
      setChanges((held) => held.map((c) => ({ ...c, itemId: made.get(c.draftId) ?? c.itemId })));
      setPartial(true);
      setRefusal(createRefusal(answer.error));
    } catch (e) {
      logWarn(["frontend"], "feature tasks refused", { ...fields, outcome: factoryErrorCode(e) });
      setRefusal(createRefusal(e));
    }
    setAgain(true);
    setBusy(false);
    onChanged();
  };

  // CRA-FR-DKZS: the answer shows here, so the dialog stays while the call runs.
  const close = () => {
    if (!busy) onClose();
  };

  const title = `${createTasksLabel(changes.length, false).replace("…", "")} of ${props.featureName}`;
  return (
    <Modal label={title} onClose={close} returnFocus={props.returnFocus} closeOnScrim={false}>
      <div className="fac-create" data-testid="cra-create-dialog">
        <div className="modal__head">
          <h2 className="modal__title">{title}</h2>
        </div>
        <div className="modal__body fac-create__body">
          <ul className="fac-create__list">
            {changes.map((change) => {
              const options = [
                ...changes.filter((c) => c.draftId !== change.draftId).map((c) => ({ id: c.draftId, name: c.title })),
                ...tasks.filter((t) => t.itemId !== change.itemId).map((t) => ({ id: t.itemId, name: t.title })),
                ...change.outside.map((t) => ({ id: t.itemId, name: t.title })),
              ];
              const waits = order.get(change.draftId) ?? [];
              return (
                <li key={change.draftId} className="fac-create__change" data-testid={`cra-create-${change.draftId}`}>
                  <p className="fac-create__name">
                    <span>{change.title}</span>
                    {change.itemId && <span className="badge badge--ok">created</span>}
                  </p>
                  {options.length > 0 && (
                    <fieldset className="fac-create__waits" disabled={busy}>
                      <legend>
                        Waits for<span className="pp-sr-only"> ({change.title})</span>
                      </legend>
                      {options.map((o) => (
                        <label key={o.id} className="fac-link__choice">
                          <input type="checkbox" checked={waits.includes(o.id)} onChange={() => toggle(change.draftId, o.id)} />
                          <span className="fac-link__name" title={o.name}>
                            {o.name}
                          </span>
                        </label>
                      ))}
                    </fieldset>
                  )}
                </li>
              );
            })}
          </ul>
        </div>
        <div className="fac-create__foot">
          <label className="fac-link__choice">
            <input type="checkbox" checked={approve} disabled={busy} onChange={(e) => setApprove(e.target.checked)} />
            <span>Approve the tasks</span>
          </label>
          {approve && !props.featureApproved && (
            <p className="fac-link__note">The feature is not approved. This approves it too.</p>
          )}
          {approve && props.startsAtOnce && (
            <p className="fac-create__starts">The tasks that wait for nothing start at once.</p>
          )}
          {refusal && (
            <p className="fac-link__error" role="alert" data-testid="cra-create-refusal">
              {refusal}
            </p>
          )}
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--ghost" disabled={busy} onClick={close}>
            {partial ? "Close" : "Cancel"}
          </button>
          <button ref={act} type="button" className="btn btn--primary" disabled={busy} onClick={() => void create()}>
            {busy ? "Creating…" : partial ? "Continue" : createTasksLabel(changes.length, false).replace("…", "")}
          </button>
        </div>
      </div>
    </Modal>
  );
}
