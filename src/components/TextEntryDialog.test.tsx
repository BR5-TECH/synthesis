/**
 * The application's own one-field text dialog (`GHA-github-authentication.md`
 * GHA-FR-12, `GLS-global-settings.md` GLS-FR-FAEZ) and the IME rule
 * (`SNV-shell-navigation.md` SNV-FR-PZJJ).
 */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { TextEntryDialog } from "./TextEntryDialog";

afterEach(cleanup);

function renderDialog(onSubmit = vi.fn(async () => {})) {
  render(
    <TextEntryDialog
      title="Rename token"
      label="Token name"
      confirmLabel="Rename"
      initialValue="old"
      unchangedFrom="old"
      onCancel={() => {}}
      onSubmit={onSubmit}
    />,
  );
  const field = screen.getByLabelText("Token name");
  fireEvent.change(field, { target: { value: "新しい" } });
  return { field, onSubmit };
}

describe("TextEntryDialog Enter", () => {
  it("SNV-FR-PZJJ: the Enter that ends a WebKit composition (keyCode 229) does not submit", () => {
    const { field, onSubmit } = renderDialog();
    fireEvent.keyDown(field, { key: "Enter", keyCode: 229, isComposing: false });
    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("GLS-FR-FAEZ: a plain Enter submits the trimmed value", () => {
    const { field, onSubmit } = renderDialog();
    fireEvent.keyDown(field, { key: "Enter" });
    expect(onSubmit).toHaveBeenCalledWith("新しい");
  });
});
