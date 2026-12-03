/** The result of `"run diagnostics"` (`../../specifications/core/DGC-diagnostics-checks.md`). */

/** DGC-FR-LQZB: the status of one row. */
export type DiagnosticStatus = "ok" | "warn" | "fail" | "info";

export interface DiagnosticItem {
  label: string;
  /** DGC-FR-TFLX: redacted before it leaves the backend. */
  value: string;
  status: DiagnosticStatus;
}

export interface DiagnosticSection {
  id: string;
  title: string;
  items: DiagnosticItem[];
}
