/**
 * CVP-FR-YITW, CMP-FR-27: publish the documents of the collection to the owner
 * facts, so a document discussion carries the file name of its document and
 * reads as unavailable once its document is not an available document.
 *
 * One `"list documents"` call per project fills the facts, and
 * `"documents changed"` keeps them current. A failed list publishes nothing,
 * so every document owner stays available rather than orphaned on a guess.
 * The collection belongs to the project, not to a worktree, so a teardown of
 * the owner facts while the project stays open publishes the last list again.
 */
import { useEffect, useRef } from "react";
import * as api from "../api";
import { onDocumentsChanged } from "../events";
import { logDebug } from "../logging";
import {
  documentsPublished,
  publishKnownDocuments,
  subscribeOwnerFacts,
} from "../state/ownerAvailability";
import { documentErrorCode } from "../state/documentErrors";
import type { DocumentEntry } from "../types";
import { onResync } from "../state/resync";

export function useKnownDocuments(projectPath: string | null | undefined): void {
  const last = useRef<readonly DocumentEntry[] | null>(null);

  useEffect(() => {
    last.current = null;
    if (!projectPath) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    let followed = false;
    const publish = (documents: readonly DocumentEntry[]) => {
      last.current = documents;
      publishKnownDocuments(documents);
    };
    void onDocumentsChanged((snapshot) => {
      if (cancelled) return;
      followed = true;
      publish(snapshot.documents);
    })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    const read = () => {
      followed = false;
      api
        .listDocuments()
        .then((snapshot) => {
          // A payload of the event is newer than the answer of the list.
          if (!cancelled && !followed && snapshot) publish(snapshot.documents);
        })
        .catch((error: unknown) => {
          logDebug(["frontend"], "documents could not be listed for discussion owners", {
            reason: documentErrorCode(error) ?? "unknown",
          });
        });
    };
    read();
    const stopResync = onResync(read);
    return () => {
      cancelled = true;
      unlisten?.();
      stopResync();
    };
  }, [projectPath]);

  useEffect(
    () =>
      subscribeOwnerFacts(() => {
        if (last.current !== null && !documentsPublished()) publishKnownDocuments(last.current);
      }),
    [],
  );
}
