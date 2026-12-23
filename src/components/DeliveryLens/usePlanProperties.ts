/**
 * The property edits of a GitHub plan (`MIV-map-issue-view.md` MIV-FR-KKWN ..
 * MIV-FR-ODWE): the lists of the pickers, and the edits through the plan
 * session. The rows of the issue view and the cards of the board read them
 * from `PlanPropertiesContext`.
 */
import { useCallback, useMemo, useRef, useState } from "react";

import { getReadyEffect, readMapPlanCatalog } from "../../api";
import { errorLogCode } from "../../errorLogCode";
import { logInfo, logWarn } from "../../logging";
import { setItemDescription } from "../../state/flowDocument";
import type { GithubPlanSession } from "../../state/delivery/githubPlan";
import { propertyKey, type PropertyField } from "../../state/delivery/propertyEdits";
import { factoryErrorCode } from "../../state/factoryErrors";
import type { ReadyEffect } from "../../types/factory";
import type { PlanCatalog } from "../../types/mapPlan";
import type { PlanProperties } from "../Flow/properties/context";

/** The session sets the `updatedAt` of an edit when it sends it. */
const NOW = "";

export function useGithubPlanProperties(session: GithubPlanSession, onChangeToken?: () => void): PlanProperties {
  const { properties, writeForbidden } = session.snapshot();
  const [catalog, setCatalog] = useState<PlanCatalog | null>(null);
  const [failed, setFailed] = useState(false);
  const reading = useRef(false);
  const held = useRef<PlanCatalog | null>(null);
  const readCatalog = useCallback((again = false) => {
    if (reading.current || (!again && held.current !== null)) return;
    reading.current = true;
    setFailed(false);
    readMapPlanCatalog()
      .then((read) => {
        held.current = read;
        setCatalog(read);
        logInfo(["frontend", "remote"], "plan catalog read for the property pickers", {
          labels: read.labels?.length ?? -1,
          people: read.assignees?.length ?? -1,
        });
      })
      .catch((e: unknown) => {
        logWarn(["frontend", "remote"], "plan catalog could not be read for the property pickers", {
          code: errorLogCode(e),
        });
        setFailed(true);
      })
      .finally(() => {
        reading.current = false;
      });
  }, []);

  // MIV-FR-ZFFS: the effect for the item whose status picker opened last.
  const [effect, setEffect] = useState<{ itemId: string; is: ReadyEffect } | null>(null);
  const effectSeq = useRef(0);
  const readReadyEffect = useCallback((itemId: string) => {
    const mine = ++effectSeq.current;
    setEffect(null);
    getReadyEffect(itemId)
      .then((is) => {
        if (mine === effectSeq.current) setEffect({ itemId, is });
      })
      .catch((e: unknown) => {
        logWarn(["frontend"], "ready effect could not be read", { code: factoryErrorCode(e) });
      });
  }, []);

  return useMemo<PlanProperties>(() => {
    const at = { updatedAt: NOW };
    return {
      tracker: "GitHub",
      stateOf: (itemId: string, field: PropertyField) => properties[propertyKey({ itemId, field })],
      catalog,
      catalogFailed: failed,
      readCatalog,
      readyEffect: (itemId) => (effect?.itemId === itemId ? effect.is : undefined),
      readReadyEffect,
      forbidden: writeForbidden,
      ...(onChangeToken ? { onChangeToken } : {}),
      setStatus: (itemId, status) => void session.changeFacts({ kind: "set_status", itemId, status, ...at }),
      setAssignees: (itemId, add, remove) => void session.changeFacts({ kind: "set_assignees", itemId, add, remove, ...at }),
      setLabels: (itemId, add, remove) => void session.changeFacts({ kind: "set_labels", itemId, add, remove, ...at }),
      createLabel: (itemId, name) => {
        // The new name is one of the names once GitHub has it, so the picker offers no second create.
        void session.changeFacts({ kind: "create_label", itemId, name, ...at })?.then((answer) => {
          if (!answer.ok || !held.current?.labels || held.current.labels.includes(name)) return;
          held.current = { ...held.current, labels: [...held.current.labels, name] };
          setCatalog(held.current);
        });
      },
      setMilestone: (itemId, milestoneId) => void session.changeFacts({ kind: "set_milestone", itemId, milestoneId, ...at }),
      describe: (itemId, text, base) => {
        const shown = session.snapshot().shown;
        if (!shown) return;
        void session.change(
          {
            edits: [{ kind: "set_description", itemId, description: text, ...at }],
            next: setItemDescription(shown, itemId, text),
            itemIds: [itemId],
          },
          { property: { itemId, field: "description" }, seen: { value: base === "" ? null : base } },
        );
      },
      sendAgain: (itemId, field) => session.sendAgain({ itemId, field }),
      keepTracker: (itemId, field) => session.keepTracker({ itemId, field }),
    };
  }, [session, properties, writeForbidden, catalog, failed, readCatalog, effect, readReadyEffect, onChangeToken]);
}
