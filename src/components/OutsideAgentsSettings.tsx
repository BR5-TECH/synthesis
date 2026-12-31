/**
 * Project settings → **Remote agents** (`RAS-remote-agents-settings.md`
 * RAS-FR-AWJB): the agents outside Synthesis, in one group for each direction.
 */
import type { ReactNode } from "react";

import { ExternalAgentsSettings } from "./ExternalAgentsSettings";
import { RemoteAgentsSettings } from "./RemoteAgentsSettings";
import { useSectionFrame } from "./settings/settingsView";

/** One direction. A settings search hides a group whose setting is no result. */
function Group({ title, item, children }: { title: string; item: string; children: ReactNode }) {
  const { shown } = useSectionFrame();
  return (
    <section
      className="outside-agents__group"
      aria-label={title}
      hidden={shown !== null && !shown.has(item)}
    >
      <h3 className="outside-agents__title">{title}</h3>
      {children}
    </section>
  );
}

export function OutsideAgentsSettings() {
  return (
    <div className="outside-agents">
      <Group title="Agents that send requests to Synthesis" item="connect">
        <ExternalAgentsSettings />
      </Group>
      <Group title="Agents that Synthesis calls" item="address">
        {/* RAS-FR-HQZD */}
        <p className="t-ui-sm outside-agents__sentence">
          Agents outside Synthesis that the agents of this project can give work to, and that you
          can call in conversations. The list is saved in the project and shared with the team.
        </p>
        <RemoteAgentsSettings />
      </Group>
    </div>
  );
}
