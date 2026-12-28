import { cleanup, fireEvent, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const platform = vi.hoisted(() => ({ mac: true }));
vi.mock("../../platform", () => ({ isMacPlatform: () => platform.mac }));

import { useBottomPanelShortcut } from "./useBottomPanelShortcut";

const onToggle = vi.fn();
const mount = (over: { active?: boolean; visible?: boolean; canOpen?: boolean } = {}) =>
  renderHook(() =>
    useBottomPanelShortcut({ active: true, visible: false, canOpen: true, onToggle, ...over }),
  );
const press = (init: KeyboardEventInit) => fireEvent.keyDown(document.body, { key: "j", ...init });

beforeEach(() => {
  platform.mac = true;
  onToggle.mockReset();
});
afterEach(() => {
  cleanup();
  document.body.replaceChildren();
});

describe("the shortcut of the bottom panel (SNV-FR-KQWD)", () => {
  const cases: [string, boolean, KeyboardEventInit, boolean][] = [
    ["⌘J on macOS", true, { metaKey: true }, true],
    ["Ctrl+J on macOS", true, { ctrlKey: true }, false],
    ["Ctrl+J elsewhere", false, { ctrlKey: true }, true],
    ["⌘J elsewhere", false, { metaKey: true }, false],
    ["⇧⌘J", true, { metaKey: true, shiftKey: true }, false],
    ["a held key", true, { metaKey: true, repeat: true }, false],
    ["J alone", true, {}, false],
  ];
  it.each(cases)("SNV-FR-KQWD: %s", (_name, mac, init, toggles) => {
    platform.mac = mac;
    mount();
    press(init);
    expect(onToggle).toHaveBeenCalledTimes(toggles ? 1 : 0);
  });

  it("SNV-FR-KQWD, SNV-FR-48: a stored surface that cannot open stays closed, and a panel that shows always closes", () => {
    const hidden = mount({ canOpen: false });
    press({ metaKey: true });
    expect(onToggle).not.toHaveBeenCalled();
    hidden.unmount();
    mount({ canOpen: false, visible: true });
    press({ metaKey: true });
    expect(onToggle).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["role", "dialog"],
    ["role", "alertdialog"],
    ["role", "menu"],
    ["class", "menu"],
    ["data-floating-overlay", ""],
  ])("SNV-FR-KQWD, SNV-FR-56: a mounted overlay with %s=%s keeps the keyboard", (attribute, value) => {
    mount();
    const overlay = document.createElement("div");
    overlay.setAttribute(attribute, value);
    document.body.append(overlay);
    press({ metaKey: true });
    expect(onToggle).not.toHaveBeenCalled();
  });

  it.each(["action-control__panel", "draft-composer", "miv-sheet"])("SNV-FR-KQWD: %s is a part of its tab, so the shortcut works", (name) => {
    mount();
    const part = document.createElement("div");
    part.setAttribute("role", "dialog");
    part.className = name;
    document.body.append(part);
    press({ metaKey: true });
    expect(onToggle).toHaveBeenCalledTimes(1);
  });

  it("SNV-FR-KQWD: with no project the window binds nothing", () => {
    mount({ active: false });
    press({ metaKey: true });
    expect(onToggle).not.toHaveBeenCalled();
  });
});
