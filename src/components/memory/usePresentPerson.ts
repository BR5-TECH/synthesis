/**
 * Who works in the project now, as far as the memory names people (`MMU-memory-ui.md`
 * MMU-FR-GFME, MMU-FR-DNFB). Null while nobody can tell, such as with several tokens
 * and no choice.
 */
import { useEffect, useState } from "react";

import { resolveCommentAuthorIdentity } from "../../api";
import { onGithubTokensChanged } from "../../events";
import { logDebug } from "../../logging";
import { isLocalParticipant } from "../../types";
import type { Present } from "./facts";

export function usePresentPerson(): Present {
  const [present, setPresent] = useState<Present>(null);
  useEffect(() => {
    let live = true;
    const read = () => {
      resolveCommentAuthorIdentity().then(
        (identity) => {
          if (!live || identity.kind !== "human") return;
          setPresent(isLocalParticipant(identity) ? "local" : { login: identity.login });
        },
        (error: unknown) => {
          if (live) setPresent(null);
          logDebug(["frontend"], "the present person is not known", { error: String(error) });
        },
      );
    };
    read();
    const listening = onGithubTokensChanged(read);
    return () => {
      live = false;
      void listening.then((stop) => stop()).catch(() => undefined);
    };
  }, []);
  return present;
}
