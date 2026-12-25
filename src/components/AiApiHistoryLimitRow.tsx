import * as api from "../api";
import { AiApiPercentLimitRow, type PercentLimitConfig } from "./AiApiPercentLimitRow";

const HISTORY_LIMIT: PercentLimitConfig = {
  setting: "global/ai-api:history-limit",
  idPrefix: "ai-api-history-limit",
  logName: "history size limit",
  load: () => api.loadHistoryLimitPercent(),
  save: (percent) => api.saveHistoryLimitPercent(percent),
};

/**
 * GLS-FR-UTNL / GLS-FR-QHNI: the AI API section's **History size limit**, one
 * setting for every provider, below the Document size limit.
 */
export function AiApiHistoryLimitRow() {
  return <AiApiPercentLimitRow config={HISTORY_LIMIT} />;
}
