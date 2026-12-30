import { beforeEach, expect, it } from "vitest";

import { showEditPushFailed } from "./editPushToast";
import { resetToasts, visibleToasts } from "./toasts";

beforeEach(resetToasts);

it("PCR-FR-UPZE, EDN-FR-DZOC: a push that failed is one error for its branch, with the reason in words", () => {
  const failed = { name: "Card form", branch: "stream/card-form", reason: "no_token" } as const;
  showEditPushFailed(failed);
  showEditPushFailed(failed);
  const shown = visibleToasts();
  expect(shown).toHaveLength(1);
  expect(shown[0]).toMatchObject({ level: "Error", title: "The edit is not in the pull request yet" });
  expect(shown[0].body).toContain("stream/card-form of Card form");
  expect(shown[0].body).toContain("no GitHub token is set");
});
