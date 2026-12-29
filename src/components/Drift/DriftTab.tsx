/** DRV-FR-EFCV: the review in a tab of its own. */
import { askDriftFocus } from "../../state/driftChecks";
import { useDefaultAgentName } from "../../state/defaultAgentName";
import { closeFactoryTab, openFactoryTab, openProjectFile } from "../../state/factoryTabs";
import { DriftPage } from "./DriftPage";

export function DriftTab({ checkId }: { checkId: string }) {
  const agent = useDefaultAgentName();
  return (
    <div className="drift-tab" data-testid="drift-tab">
      <DriftPage
        checkId={checkId}
        agent={agent}
        onShowFile={openProjectFile}
        onShowCheck={(next) => {
          askDriftFocus(next);
          openFactoryTab({ kind: "drift", checkId: next });
          closeFactoryTab({ kind: "drift", checkId });
        }}
      />
    </div>
  );
}
