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
import { LOCAL, type Present } from "./facts";

export function usePresentPerson(): Present {
  const [present, setPresent] = useState<Present>(null);
  useEffect(() => {
    let live = true;
    const read = () => {
      resolveCommentAuthorIdentity().then(
        (identity) => {
          if (!live || identity.kind !== "human") return;
          // ACI-FR-ICXK: an account whose number is not known yet has its login as the id.
          const id = identity.accountId ?? `@${identity.login}`;
          setPresent(isLocalParticipant(identity) ? LOCAL : id);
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
