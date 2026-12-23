/**
 * The HLD line of the Factory region (`FRG-factory-region.md` FRG-FR-LYUU,
 * FRG-FR-LJNN, FRG-FR-NNAN, FRG-FR-KQVD, FRG-FR-SMQR): six steps from the HLD to merged
 * work, joined by connectors. Each step opens its place.
 */
import type { HldStep } from "./factoryModel";

interface Props {
  steps: HldStep[];
  onActivate: (step: HldStep) => void;
  /** A part of the line could not be read. */
  error: string | null;
  loading: boolean;
}

export function HldLine({ steps, onActivate, error, loading }: Props) {
  return (
    <div className="fac-line" data-testid="factory-hld-line" aria-busy={loading || undefined}>
      {error !== null && (
        <div className="fac-line__error" role="alert">
          {error}
        </div>
      )}
      <ol className="fac-line__steps">
        {steps.map((step, i) => (
          <li key={step.key} className="fac-line__item">
            {i > 0 && <span className="fac-line__connector" aria-hidden="true" />}
            <button
              type="button"
              className="fac-step"
              data-testid={`factory-step-${step.key}`}
              data-warn={step.warn ? "true" : undefined}
              onClick={() => onActivate(step)}
            >
              <span className="fac-step__label">{step.label}</span>
              <span className="fac-step__count">{loading ? "–" : step.count}</span>
              {step.waiting && <span className="fac-step__waiting">{step.waiting}</span>}
              {step.note && <span className="fac-step__note">{step.note}</span>}
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}
