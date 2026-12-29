/**
 * The text of one part (`DPR-dashboard-proposal-review.md` DPR-FR-NFQX): rich
 * text, with each Gherkin scenario as a card of its name and its steps.
 */
import { Fragment } from "react";

import { DocumentMarkdown } from "../../DocumentViewer/DocumentMarkdown";
import { capital } from "./proposalModel";
import { separateFactLines, splitScenarios } from "../../Roadmap/featureBody";

const STEP = /^\s*(Given|When|Then|And|But)\s+(.*)$/;

function Scenario({ title, text }: { title: string; text: string }) {
  const lines = text.split("\n").filter((l) => l.trim() !== "" && !/^\s*(Scenario|@)/.test(l));
  return (
    <section className="card dash-scenario" aria-label={title}>
      <p className="dash-scenario__name">{capital(title)}</p>
      <dl>
        {lines.map((line, i) => {
          const step = STEP.exec(line);
          return (
            <Fragment key={i}>
              <dt>{step?.[1] ?? ""}</dt>
              <dd>{step?.[2] ?? line.trim()}</dd>
            </Fragment>
          );
        })}
      </dl>
    </section>
  );
}

export function PartText({ text }: { text: string }) {
  return (
    <div className="dash-part__text doc doc--ui">
      {splitScenarios(separateFactLines(text)).map((part, i) =>
        part.kind === "scenario" ? <Scenario key={i} title={part.title} text={part.text} /> : <DocumentMarkdown key={i} text={part.text} />,
      )}
    </div>
  );
}
