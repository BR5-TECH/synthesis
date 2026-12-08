// The module stores the Document tab reader touches. Kept apart from
// `viewerFixtures.ts`: these stores import the `invoke` module, and the mock of
// that module imports the fixtures, so one file that holds both never loads.
import { documentReaderSessions } from "../../state/documentReader";
import { resetDocumentRoutes } from "../../state/documentRoutes";
import { resetDiscussionColumns } from "../../state/discussionColumn";
import { resetOwnerAvailability } from "../../state/ownerAvailability";
import { clearAllDiscussionSessions } from "../../state/discussionSession";
import { resetDiscussionFocus } from "../../state/discussionFocus";

/** Empty every store, so nothing goes from one test to the next. */
export function resetReaderStores(): void {
  for (const key of documentReaderSessions.allIds()) documentReaderSessions.forget(key);
  resetDocumentRoutes();
  resetDiscussionColumns();
  resetOwnerAvailability();
  clearAllDiscussionSessions();
  resetDiscussionFocus();
}
