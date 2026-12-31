import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { appErrorMessage, appProblems, GithubApps } from "./GithubApps";
import { resetLogBufferForTest } from "../logging";
import { otherCommand } from "../test/invokeMocks";
import { GITHUB_APP_ERRORS, GITHUB_TOKEN_ERRORS, type GithubAppInstallation, type GithubAppRecord } from "../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const KEY = "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY-----\n";

const openUrlMock = vi.fn((_url: string) => Promise.resolve());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (url: string) => openUrlMock(url) }));

function installation(over: Partial<GithubAppInstallation> = {}): GithubAppInstallation {
  return {
    account: "acme",
    url: "https://github.com/settings/installations/7",
    suspended: false,
    missingPermissions: [],
    ...over,
  };
}

function app(over: Partial<GithubAppRecord> = {}): GithubAppRecord {
  return {
    id: "a1",
    label: "Helper",
    host: "github.com",
    appId: 42,
    slug: "acme-helper",
    name: "Acme helper",
    permissions: {},
    missingPermissions: [],
    installations: [installation()],
    permissionsUrl: "https://github.com/settings/apps/acme-helper/permissions",
    installUrl: "https://github.com/apps/acme-helper/installations/new",
    addedAt: "2026-12-20T10:00:00Z",
    lastVerifiedAt: "2026-12-20T10:00:00Z",
    state: "valid",
    ...over,
  };
}

function backend(
  apps: GithubAppRecord[],
  overrides: Record<string, (args: Record<string, unknown>) => unknown> = {},
) {
  invokeMock.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
    if (overrides[cmd]) return overrides[cmd](args);
    return cmd === "list_github_apps" ? apps : otherCommand(cmd);
  });
}

const callsOf = (cmd: string) => invokeMock.mock.calls.filter(([name]) => name === cmd);

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  openUrlMock.mockClear();
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

async function openDialog(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Add GitHub App" }));
  return within(screen.getByRole("dialog", { name: "Add GitHub App" }));
}

describe("the list of GitHub Apps", () => {
  it("GHA-FR-YUNI: an empty list says that runs and agents act as the author", async () => {
    backend([]);
    render(<GithubApps />);
    expect(await screen.findByTestId("github-apps-empty")).toHaveTextContent("runs and agents act as you");
  });

  it("GHA-FR-JGNE, GHA-FR-YYXP, GHA-FR-SXSW: a row names the App and what it lacks", async () => {
    backend([
      app(),
      app({
        id: "a2",
        label: "Work",
        host: "acme.ghe.com",
        state: "invalid",
        missingPermissions: ["pull_requests:write", "checks:read"],
      }),
    ]);
    render(<GithubApps />);
    const [first, second] = await screen.findAllByTestId("github-app-row");
    expect(within(first).getByText("valid")).toBeInTheDocument();
    for (const text of ["Helper", "acme-helper[bot]", "App 42", "added 2026-12-20"]) {
      expect(first).toHaveTextContent(text);
    }
    expect(first).not.toHaveTextContent("github.com");
    expect(within(first).queryByTestId("github-app-problems")).toBeNull();
    expect(second).toHaveTextContent("acme.ghe.com");
    expect(within(second).getByTestId("github-app-problems")).toHaveTextContent(
      "Pull requests: write, Checks: read",
    );
  });

  it("GHA-FR-YUNI: a list that cannot be read shows the failure and reads again", async () => {
    let fail = true;
    backend([], {
      list_github_apps: () => (fail ? Promise.reject("store is locked") : [app()]),
    });
    render(<GithubApps />);
    expect(await screen.findByTestId("github-apps-load-failed")).toHaveTextContent("locked");
    expect(screen.queryByTestId("github-apps-empty")).toBeNull();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByTestId("github-app-row")).toBeInTheDocument();
  });

  it("GHA-FR-YBZV: verify updates the row, and a failure is shown", async () => {
    const user = userEvent.setup();
    let answer: () => unknown = () => app({ state: "invalid" });
    backend([app()], { verify_github_app: () => answer() });
    render(<GithubApps />);
    await user.click(await screen.findByRole("button", { name: "Verify Helper" }));
    await waitFor(() => expect(screen.getByTestId("github-app-row")).toHaveTextContent("invalid"));
    answer = () => Promise.reject(GITHUB_TOKEN_ERRORS.githubUnreachable);
    await user.click(screen.getByRole("button", { name: "Verify Helper" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not reach GitHub");
  });

  it("GHA-FR-YBZV: rename keeps the dialog open on a refusal", async () => {
    const user = userEvent.setup();
    let refuse = true;
    backend([app()], {
      rename_github_app: (a) =>
        refuse ? Promise.reject("duplicate_label") : app({ label: String(a.label) }),
    });
    render(<GithubApps />);
    await user.click(await screen.findByRole("button", { name: "Rename Helper" }));
    const dialog = screen.getByRole("dialog");
    await user.clear(within(dialog).getByRole("textbox"));
    await user.type(within(dialog).getByRole("textbox"), "Bot");
    await user.click(within(dialog).getByRole("button", { name: "Rename" }));
    expect(await within(dialog).findByText(/Another App already uses/)).toBeInTheDocument();
    refuse = false;
    await user.click(within(dialog).getByRole("button", { name: "Rename" }));
    await waitFor(() => expect(screen.getByTestId("github-app-row")).toHaveTextContent("Bot"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("GHA-FR-YBZV: remove asks first and says what changes", async () => {
    const user = userEvent.setup();
    backend([app()], { remove_github_app: () => undefined });
    render(<GithubApps />);
    await user.click(await screen.findByRole("button", { name: "Remove Helper" }));
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent("Runs and agents then act as you");
    expect(callsOf("remove_github_app")).toHaveLength(0);
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    expect(await screen.findByTestId("github-apps-empty")).toBeInTheDocument();
    expect(callsOf("remove_github_app")).toEqual([["remove_github_app", { id: "a1" }]]);
  });
});

describe("the Add GitHub App dialog", () => {
  it("GHA-FR-KMMK: Add needs the App ID and the key, and the permissions are listed", async () => {
    const user = userEvent.setup();
    backend([], { add_github_app: () => app() });
    render(<GithubApps />);
    const dialog = await openDialog(user);
    const permissions = dialog.getByTestId("gh-app-permissions");
    for (const text of [
      "Pull requests: write",
      "Issues: write",
      "Contents: write",
      "Checks: read",
      "Commit statuses: read",
    ]) {
      expect(permissions).toHaveTextContent(text);
    }
    const fields = [...screen.getByRole("dialog").querySelectorAll("label")];
    expect(fields.map((label) => label.textContent)).toEqual([
      "Domain",
      "App ID",
      "Private key",
      "Label (optional)",
    ]);
    const add = dialog.getByRole("button", { name: "Add" });
    expect(add).toBeDisabled();
    await user.type(dialog.getByLabelText("App ID"), " 42 ");
    expect(add).toBeDisabled();
    await user.click(dialog.getByLabelText("Private key"));
    await user.paste(KEY);
    await user.click(add);
    expect(await screen.findByTestId("github-app-row")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(callsOf("add_github_app")).toEqual([
      ["add_github_app", { label: "", appId: "42", privateKey: KEY, host: "" }],
    ]);
  });

  it("GHA-FR-XHSD: a .pem file fills the key, and a large file is not read", async () => {
    const user = userEvent.setup();
    backend([]);
    render(<GithubApps />);
    const dialog = await openDialog(user);
    const picker = dialog.getByTestId("gh-app-key-file");
    await user.upload(picker, new File([KEY], "key.pem"));
    await waitFor(() => expect(dialog.getByLabelText("Private key")).toHaveValue(KEY));
    const large = new File(["x".repeat(64 * 1024 + 1)], "large.pem");
    const read = vi.spyOn(large, "text");
    await user.upload(picker, large);
    expect(await dialog.findByRole("alert")).toHaveTextContent("too large");
    expect(read).not.toHaveBeenCalled();
    expect(dialog.getByLabelText("Private key")).toHaveValue(KEY);
    expect(dialog.getByLabelText("Private key")).toHaveClass("github-app__key");
  });

  it("GHA-FR-MRGG, GHA-FR-TUGA: a refusal clears the key alone, and close drops it", async () => {
    const user = userEvent.setup();
    backend([], { add_github_app: () => Promise.reject(GITHUB_APP_ERRORS.rejected) });
    render(<GithubApps />);
    let dialog = await openDialog(user);
    await user.type(dialog.getByLabelText("Domain"), "acme.ghe.com");
    await user.type(dialog.getByLabelText("App ID"), "42");
    await user.type(dialog.getByLabelText(/Label/), "Bot");
    await user.click(dialog.getByLabelText("Private key"));
    await user.paste(KEY);
    await user.click(dialog.getByRole("button", { name: "Add" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent("clock");
    expect(dialog.getByLabelText("Private key")).toHaveValue("");
    expect(dialog.getByLabelText("Private key")).toHaveFocus();
    expect(dialog.getByLabelText("App ID")).toHaveValue("42");
    expect(dialog.getByLabelText("Domain")).toHaveValue("acme.ghe.com");
    expect(dialog.getByLabelText(/Label/)).toHaveValue("Bot");

    await user.click(dialog.getByLabelText("Private key"));
    await user.paste(KEY);
    await user.click(dialog.getByRole("button", { name: "Cancel" }));
    dialog = await openDialog(user);
    expect(dialog.getByLabelText("Private key")).toHaveValue("");
  });

  it("GHA-FR-TUGA: each error has its own words", () => {
    const codes = [
      ...Object.values(GITHUB_APP_ERRORS),
      GITHUB_TOKEN_ERRORS.duplicateLabel,
      GITHUB_TOKEN_ERRORS.githubUnreachable,
      GITHUB_TOKEN_ERRORS.keychainUnavailable,
      GITHUB_TOKEN_ERRORS.invalidHost,
    ];
    const texts = codes.map((code) => appErrorMessage(code));
    expect(new Set(texts).size).toBe(codes.length);
    texts.forEach((text, i) => expect(text).not.toContain(codes[i]));
  });

  it("GHA-FR-DXUF: an App with a problem keeps the dialog open until it is solved", async () => {
    const user = userEvent.setup();
    let checked = app({ installations: [installation({ missingPermissions: ["contents:write"] })] });
    backend([], { add_github_app: () => checked, verify_github_app: () => checked });
    render(<GithubApps />);
    const form = await openDialog(user);
    await user.type(form.getByLabelText("App ID"), "42");
    await user.click(form.getByLabelText("Private key"));
    await user.paste(KEY);
    await user.click(form.getByRole("button", { name: "Add" }));

    const dialog = within(await screen.findByRole("dialog", { name: "Helper is not ready yet" }));
    expect(dialog.getByTestId("github-app-problems")).toHaveTextContent(
      "acme has not accepted: Contents: write.",
    );
    expect(dialog.queryByLabelText("Private key")).toBeNull();
    expect(dialog.getByRole("button", { name: "Check again" })).toHaveFocus();
    await user.click(dialog.getByRole("button", { name: "Review request" }));
    expect(openUrlMock).toHaveBeenCalledWith("https://github.com/settings/installations/7");

    await user.click(dialog.getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(callsOf("verify_github_app")).toHaveLength(1));
    // The check has ended when the button takes a click again.
    await waitFor(() =>
      expect(dialog.getByRole("button", { name: "Check again" })).toHaveAttribute(
        "aria-disabled",
        "false",
      ),
    );
    expect(dialog.getByTestId("github-app-problems")).toHaveTextContent("acme has not accepted");
    checked = app();
    await user.click(dialog.getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getAllByTestId("github-app-row")).toHaveLength(1);
    expect(screen.queryByTestId("github-app-problems")).toBeNull();
  });

  it("GHA-FR-SXSW: each problem has its words and its page", () => {
    const of = (over: Partial<GithubAppRecord>) =>
      appProblems(app(over)).map((p) => [p.text, p.url.split("github.com/")[1]]);
    expect(of({})).toEqual([]);
    expect(of({ installations: [] })).toEqual([
      ["The App is not installed on an account, so runs and agents act as you.", "apps/acme-helper/installations/new"],
    ]);
    expect(of({ installations: [installation({ suspended: true })] })).toEqual([
      ["The installation on acme is suspended.", "settings/installations/7"],
    ]);
    // What the App lacks is not said again for its installation.
    expect(
      of({
        missingPermissions: ["checks:read"],
        installations: [installation({ missingPermissions: ["checks:read"] })],
      }),
    ).toEqual([["The App does not have: Checks: read.", "settings/apps/acme-helper/permissions"]]);
  });
});
