import { expect } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

/**
 * Choose **Running stream** in the open start dialog, which rests on New stream
 * (GSD-FR-BZHW).
 *
 * The dialog sets its first focus when its reads arrive (GSD-FR-QVYA). The
 * helper waits for that, so a late focus move does not take the keys of a test.
 */
export async function chooseRunningStream(): Promise<void> {
  const dialog = await screen.findByTestId("graduation-start");
  await within(dialog).findByTestId("graduation-destination");
  await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));
  await userEvent.click(within(dialog).getByRole("radio", { name: "Running stream" }));
  await within(dialog).findByRole("combobox", { name: "Work stream" });
}
