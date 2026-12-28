/**
 * What the shell does for the project's delivery while a project is open
 * (`MDL-map-delivery-lens.md`, `SMP-specification-map.md`):
 *
 * - MDL-FR-YSMB: it keeps the resolved delivery source in the map
 *   session, so a request to open the delivery's Flow file is routed to the
 *   Map tab at once.
 * - MDL-FR-DZTN: it says one time that the plan of an older version moved.
 * - SMP-FR-SWUL / SNV-FR-GNQB: the Map tab's dirty indicator and its Save follow
 *   the delivery's Flow file. The shell does this and not the lens, because the
 *   lens unmounts on a tab switch and a write can land after that.
 */
import { useEffect } from "react";
import * as api from "../../api";
import { listenProject } from "../../projectEvents";

import * as events from "../../events";
import { errorLogCode } from "../../errorLogCode";
import { logInfo, logWarn } from "../../logging";
import { onResync } from "../../state/resync";
import { showToast } from "../../state/toasts";
import type { FlowSessionStore } from "../../state/flowSessions";
import type { SpecMapSessionStore } from "../../state/specMap/session";
import type { DeliverySource } from "../../types/delivery";

/** MDL-FR-YSMB: the Flow file that is the project's delivery, or null. */
export function deliveryFlowId(source: DeliverySource | null): string | null {
  return source?.kind === "file" ? source.flowId : null;
}

export interface DeliveryShellDeps {
  /** A project is open in the main window. */
  active: boolean;
  projectKey: string;
  contentRootEpoch: number;
  specMap: SpecMapSessionStore;
  flows: FlowSessionStore;
}

export function useDeliveryShell(deps: DeliveryShellDeps): void {
  const { active, projectKey, contentRootEpoch, specMap, flows } = deps;

  // MDL-FR-YSMB: read the source when the project or its content root opens,
  // and again on each change of the settings or of the tree.
  useEffect(() => {
    if (!active) return;
    void specMap.resolveDeliverySource();
    let cancelled = false;
    const again = () => void specMap.resolveDeliverySource();
    const off: Array<() => void> = [onResync(again)];
    for (const pending of [listenProject(events.DELIVERY_SOURCE_CHANGED, again), events.onProjectTreeChanged(again)]) {
      void Promise.resolve(pending)
        .then((fn) => {
          if (typeof fn !== "function") return;
          if (cancelled) fn();
          else off.push(fn);
        })
        .catch(() => {});
    }
    return () => {
      cancelled = true;
      off.forEach((fn) => fn());
    };
  }, [active, projectKey, contentRootEpoch, specMap]);

  // MDL-FR-DZTN: the plan of an older version is in the plan file now. The
  // move can come before this window listens, so the window also asks one time.
  useEffect(() => {
    if (!active) return;
    const tell = async () => {
      try {
        const notice = await api.takeDeliveryPlanNotice();
        if (!notice) return;
        logInfo(["frontend"], "delivery plan moved", {});
        showToast({
          key: "delivery-plan-moved",
          level: "Info",
          title: "Your plan moved",
          body: notice.differs
            ? `Synthesis keeps the plan in its own storage now, and it took the plan of another computer. The file ${notice.from} has no function any more, but it can hold changes that are not in the plan.`
            : `Synthesis keeps the plan in its own storage now. The file ${notice.from} has no function any more, and you can delete it.`,
          address: null,
        });
      } catch (e) {
        logWarn(["frontend"], "delivery plan notice could not be read", { code: errorLogCode(e) });
      }
    };
    const pending = listenProject(events.DELIVERY_PLAN_MOVED, () => void tell());
    void tell();
    return () => {
      void pending.then((off) => off()).catch(() => {});
    };
  }, [active, projectKey]);

  // SMP-FR-SWUL / SNV-FR-GNQB: the dirty indicator and the Save of the Map tab.
  useEffect(() => {
    const update = () => {
      const flowId = deliveryFlowId(specMap.snapshot().deliverySource);
      const dirty = flowId !== null && flows.get(flowId)?.dirty === true;
      specMap.setDeliveryDirty(dirty);
      specMap.setDeliverySave(
        flowId
          ? async () => {
              await flows.flush(flowId);
            }
          : null,
      );
    };
    update();
    const offFlows = flows.subscribe(update);
    const offMap = specMap.subscribe(update);
    return () => {
      offFlows();
      offMap();
    };
  }, [flows, specMap]);
}
