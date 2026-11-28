/**
 * The failure line of a read (`LoadFailureLine.tsx`): after a Retry that
 * succeeds, the line and its Retry button go away, and the focus stays in the
 * surface (CMT-FR-ESNG, SET-FR-XEAU).
 */
import { afterEach, describe, expect, it } from "vitest";
import { useState } from "react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

import { LoadFailureLine } from "./LoadFailureLine";

afterEach(cleanup);

/**
 * A surface whose read fails `failures` times. The content after the read is
 * a button, or text alone with `withControl` false.
 */
function Surface({
  failures,
  withControl = true,
  withHeader = true,
}: {
  failures: number;
  withControl?: boolean;
  withHeader?: boolean;
}) {
  const [left, setLeft] = useState(failures);
  return (
    <section aria-label="Surface">
      {withHeader && <button>Header</button>}
      <div data-testid="body">
        {left > 0 ? (
          <div className="wrapper">
            <LoadFailureLine line="Discussions could not be loaded." onRetry={() => setLeft((n) => n - 1)} />
          </div>
        ) : withControl ? (
          <button>First thread</button>
        ) : (
          <p>No control here</p>
        )}
      </div>
    </section>
  );
}

const retry = () => screen.getByRole("button", { name: "Retry" });

describe("the focus after a Retry", () => {
  it("CMT-FR-ESNG, SET-FR-XEAU: a Retry that succeeds gives the focus to the first control of the surface that replaced the line", () => {
    render(<Surface failures={1} />);
    retry().focus();
    fireEvent.click(retry());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "First thread" })).toHaveFocus();
  });

  it("ACT-FR-KWTE: with no control after the read, the first control of an outer container takes the focus", () => {
    render(<Surface failures={1} withControl={false} />);
    retry().focus();
    fireEvent.click(retry());
    expect(screen.getByRole("button", { name: "Header" })).toHaveFocus();
  });

  it("CMT-FR-ESNG: with no control in the surface at all, the container of the line takes the focus", () => {
    render(<Surface failures={1} withControl={false} withHeader={false} />);
    retry().focus();
    fireEvent.click(retry());
    const body = screen.getByTestId("body");
    expect(body).toHaveFocus();
    expect(body).toHaveAttribute("tabindex", "-1");
  });

  it("CMT-FR-ESNG: a Retry that fails again keeps the focus on Retry", () => {
    render(<Surface failures={2} />);
    retry().focus();
    fireEvent.click(retry());
    expect(screen.getByRole("alert")).toHaveTextContent("Discussions could not be loaded.");
    expect(retry()).toHaveFocus();
  });

  it("CMT-FR-ESNG: a Retry that did not have the focus moves no focus", () => {
    render(<Surface failures={1} />);
    const header = screen.getByRole("button", { name: "Header" });
    header.focus();
    // A mouse click in WebKit does not focus the button.
    fireEvent.click(retry());
    expect(header).toHaveFocus();
    expect(screen.getByRole("button", { name: "First thread" })).not.toHaveFocus();
  });
});
