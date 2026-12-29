import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

import { FilterableSelect, type FilterableOption } from "./FilterableSelect";

afterEach(cleanup);

const option = (id: string, disabled = false): FilterableOption => ({
  id,
  label: `Model ${id}`,
  disabled,
});
const LIST = [option("a"), option("b"), option("c")];

/** An open panel whose highlight is one row down from the top, on "b". */
function openOnB() {
  const onChange = vi.fn();
  const element = (options: FilterableOption[]) => (
    <FilterableSelect options={options} value="" onChange={onChange} label="Model" testId="m" />
  );
  const view = render(element(LIST));
  fireEvent.click(screen.getByTestId("m"));
  const filter = screen.getByTestId("m-filter");
  fireEvent.change(filter, { target: { value: "model" } });
  fireEvent.keyDown(filter, { key: "ArrowDown" });
  return {
    onChange,
    filter,
    change: (options: FilterableOption[]) => view.rerender(element(options)),
  };
}

const highlighted = () =>
  screen
    .getAllByRole("option")
    .filter((row) => row.getAttribute("data-highlighted") === "true")
    .map((row) => row.getAttribute("data-testid"));

describe("FilterableSelect highlight (AII-FR-SSVL)", () => {
  it.each([
    {
      name: "a new option above the highlighted one",
      lists: [[option("new"), ...LIST]],
      expected: "b",
    },
    {
      name: "a removed option above the highlighted one",
      lists: [[option("b"), option("c")]],
      expected: "b",
    },
    {
      name: "the highlighted option leaves",
      lists: [[option("a"), option("c")]],
      expected: "a",
    },
    {
      name: "the option that left comes back",
      lists: [[option("a"), option("c")], LIST],
      expected: "a",
    },
    {
      name: "the highlighted option becomes unavailable",
      lists: [[option("a", true), option("b", true), option("c")]],
      expected: "c",
    },
  ])("$name: Enter commits the highlighted option", ({ lists, expected }) => {
    const { change, filter, onChange } = openOnB();
    lists.forEach(change);
    expect(highlighted()).toEqual([`m-option-${expected}`]);
    fireEvent.keyDown(filter, { key: "Enter" });
    expect(onChange).toHaveBeenCalledExactlyOnceWith(expected);
  });

  it("holds the first option too, which no key chose", () => {
    const onChange = vi.fn();
    const element = (options: FilterableOption[]) => (
      <FilterableSelect options={options} value="" onChange={onChange} label="Model" testId="m" />
    );
    const view = render(element(LIST));
    fireEvent.click(screen.getByTestId("m"));
    view.rerender(element([option("new"), ...LIST]));
    fireEvent.keyDown(screen.getByTestId("m-filter"), { key: "Enter" });
    expect(onChange).toHaveBeenCalledExactlyOnceWith("a");
  });

  it("a change of the filter goes to the first option that it shows", () => {
    const { filter } = openOnB();
    fireEvent.change(filter, { target: { value: "mod" } });
    expect(highlighted()).toEqual(["m-option-a"]);
  });

  it("a row that comes below a pointer at rest does not take the highlight", () => {
    openOnB();
    const c = screen.getByTestId("m-option-c");
    fireEvent.mouseEnter(c);
    expect(highlighted()).toEqual(["m-option-b"]);
    fireEvent.mouseMove(c);
    expect(highlighted()).toEqual(["m-option-c"]);
  });
});
