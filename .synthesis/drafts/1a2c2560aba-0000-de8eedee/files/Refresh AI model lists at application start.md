## Goal

The stored model list of each AI API provider refreshes automatically when the application starts. Today only Verify refreshes a list, so new models of a provider do not show until the author verifies again.

## Requirements

1. One time for each run of the application, at start, refresh the model list of each AI API provider that is configured and has a readable key. This includes providers that are not active.
2. The refresh runs in the background. It does not delay the start, a window, or a command.
3. A refresh reads the model list with the stored base URL and key. It gives the same model data as the probe of a verification (`specifications/core/AAP-ai-api-integrations.md`).
4. A refresh replaces a stored list only when the provider returns a valid list with one or more models. In each other case (network, TLS, key refused, timeout, malformed or empty answer, keychain not available) the stored list, the list origin, and the selections stay as they are. A refresh never replaces a list with the bundled catalog.
5. A successful refresh applies the same rules as a verification to a selected model or reasoning choice that the new list does not offer (AAP-FR-12, AAP-FR-29). Log each selection that it clears.
6. A refresh does not change the key, the base URL, the verification time, the active provider, or the other settings of a provider.
7. For `custom`, the refresh includes context size and capability detection. Where detection fails for a model that had detected values, keep those values.
8. If the author verifies or clears a provider while its refresh runs, the result of the author stays. Discard the refresh result.
9. Open settings and model selectors show the new list without a restart and without a reopen of the window. Agent availability uses the new list.
10. A failure shows no notification to the author. It writes one log record with the provider and the failure class. No log holds a key.

## Specifications

Update the specifications in the same work. AAP-FR-10 and the non-functional requirements of `AAP-ai-api-integrations.md` say that verification is the only refresh and the only network operation of the module. These statements must include the refresh at start.

## Out of scope

Periodic refresh, a manual refresh control, Agentic AI and Voice AI model lists, and the content of the bundled catalog.

## Acceptance checks

- A provider adds a model. After a restart, the selector offers it without Verify.
- With no network, a restart keeps the earlier list and selections.
- A restart with no configured provider makes no provider request and no keychain prompt.