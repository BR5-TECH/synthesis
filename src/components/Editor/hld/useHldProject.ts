/**
 * What the HLD editor (`HLE-hld-editor.md`) and the HLD panel
 * (`HPN-hld-panel.md`) read of the project: the HLD index, the gaps, the
 * Factory state, the plan, the agents of the role slots, and the request of
 * **Plan this**.
 */
import { useCallback } from "react";

import * as api from "../../../api";
import type { EditSessionStore } from "../../../state/editSessions";
import { loadFactoryPlan, type FactoryPlan } from "../../../state/factoryPlan";
import { useHldIndex } from "../../../state/hldIndex";
import type { FactoryState, HldGaps, HldIndex, ProjectAgent } from "../../../types";
import { useFactoryLoad, type FactoryLoad } from "../../Factory/useFactoryLoad";
import { linkedItems } from "./hldModel";
import { planHld } from "./planHld";

/**
 * FDS-FR-DIKX: the nickname of the agent of a slot. A slot that holds null
 * resolves to the default agent.
 */
export function nicknameOf(agents: readonly ProjectAgent[], id: string | null): string | null {
  const entry = id
    ? agents.find((a) => a.agent.id === id)
    : agents.find((a) => a.scope === "builtin");
  return entry?.agent.nickname ?? null;
}

export interface HldProject {
  index: HldIndex;
  gaps: FactoryLoad<HldGaps>;
  state: FactoryLoad<FactoryState>;
  plan: FactoryLoad<FactoryPlan | null>;
  /** HLE-FR-TVLF, HLE-FR-AIDV: the nickname of the agent of a slot, or null. */
  planner: string | null;
  architect: string | null;
  /** HLE-FR-TVLF: plan a part of an HLD file, or the text of no part. */
  planPart: (path: string, part: string | null, text?: string) => void;
}

/** HLE-FR-FJSB, HPN-FR-HUVN: each value follows its event. With `enabled` false nothing but the held index is read. */
export function useHldProject(input: {
  /** Whether the caller is a reader of the index. */
  index: boolean;
  enabled: (index: HldIndex) => boolean;
  agents: readonly ProjectAgent[];
  sessions: EditSessionStore;
}): HldProject {
  const { agents, sessions } = input;
  const index = useHldIndex(input.index);
  const enabled = input.enabled(index);
  const gaps = useFactoryLoad("hld_gaps", api.loadHldGaps, { enabled, events: ["hld", "factory"] });
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled, events: ["factory"] });
  const gapData = gaps.data;
  const stateData = state.data;
  const planData = plan.data;
  const planPart = useCallback(
    (path: string, part: string | null, text = "") => {
      const linked = part === null ? [] : linkedItems(gapData, part);
      void planHld({ path, part, text, linked, sessions, plan: planData, state: stateData });
    },
    [gapData, sessions, planData, stateData],
  );
  const roles = stateData?.roles ?? null;
  return {
    index,
    gaps,
    state,
    plan,
    planner: nicknameOf(agents, roles?.planning ?? null),
    architect: nicknameOf(agents, roles?.architecture ?? null),
    planPart,
  };
}
