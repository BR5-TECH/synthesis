import * as api from "../api";
import { AiApiPercentLimitRow, type PercentLimitConfig } from "./AiApiPercentLimitRow";

/** GLS-FR-GLFQ: the smallest limit, in kilobytes. */
export const EXTRACTED_TEXT_LIMIT_MIN = 1;
/** GLS-FR-GLFQ: the largest limit, in kilobytes. */
export const EXTRACTED_TEXT_LIMIT_MAX = 10240;

const EXTRACTED_TEXT_LIMIT: PercentLimitConfig = {
  setting: "global/ai-api:extracted-text-limit",
  idPrefix: "ai-api-extracted-text-limit",
  logName: "extracted text limit",
  load: () => api.loadExtractedTextLimitKb(),
  save: (kb) => api.saveExtractedTextLimitKb(kb),
  min: EXTRACTED_TEXT_LIMIT_MIN,
  max: EXTRACTED_TEXT_LIMIT_MAX,
  suffix: "KB",
  refusalCode: "kilobytes_out_of_range",
};

/**
 * GLS-FR-GLFQ / GLS-FR-LZLG: the AI API section's **Extracted text limit**,
 * one setting for every provider, below the History size limit.
 */
export function AiApiExtractedTextLimitRow() {
  return <AiApiPercentLimitRow config={EXTRACTED_TEXT_LIMIT} />;
}
