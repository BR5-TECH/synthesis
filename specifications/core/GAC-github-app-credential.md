# GitHub App credential

**Spec code:** `GAC`

## Intent
A GitHub App is an identity of its own on GitHub: what it does belongs to `my-app[bot]` and not to a person. This module keeps the credentials of the Apps that the author owns, each one an App ID and a private key, and makes the short-lived installation tokens from them. An agent then works on a pull request as the App (per `../tools/PRT-pull-request-tools.md`), and the pull request that ends a run belongs to the App (per `RPR-run-pull-request.md`), while the author's own work continues with the author's token. It is the backend of the Apps list of `../ui/GHA-github-authentication.md`. Out of scope: any other use of an App, a sign-in through an App, and the registration of an App on GitHub.

## Functional requirements

### The record
1. **GAC-FR-ZDUZ** The user-global store holds one **App record** for each App (per `GSS-global-settings-storage.md` GSS-FR-DBCD), with the fields of the contract surface. A record holds no secret and nothing derived from one.
2. **GAC-FR-SNEK** The private key of an App is only in the application secret vault, at the path `["github", "apps", <id>]`. No command returns it, and no log record, error, or file holds it, a signed request token, or an installation token.
3. **GAC-FR-OSVB** An App record is not a token of `GTS-github-token-storage.md`. It is in no token list, it takes no part in the token binding of a project, and it changes no operation that uses the project's token.

### Add, verify, rename, remove
4. **GAC-FR-IDRH** `add_github_app` normalizes the host (per `GTS-github-token-storage.md` GTS-FR-BJCN), parses the key, and reads the App and its installations with it. Only then it writes the key, and after it the record. A failure leaves neither.
5. **GAC-FR-QPWD** The key is an RSA private key in PEM form, PKCS#1 or PKCS#8. Any other text returns `github_app_key_invalid`, and the module sends no request.
6. **GAC-FR-ZXSR** An App ID that is not a positive whole number returns `github_app_id_invalid`. An App ID that is stored already for the same host returns `duplicate_github_app`. Both send no request.
7. **GAC-FR-CHIY** A label follows the rules of `GTS-github-token-storage.md` GTS-FR-05 among the App records. An empty label becomes the name of the App on GitHub.
8. **GAC-FR-VLOJ** `verify_github_app` reads the App and its installations again and writes what they say, the state, and the time. An App that GitHub refuses becomes `invalid` and stays stored. An unreachable GitHub changes nothing.
9. **GAC-FR-SUQS** A record whose key the vault does not hold, or cannot answer for, reads with the state `unavailable`. `list_github_apps` makes no network request.
10. **GAC-FR-LCZS** `remove_github_app` removes the key and the record. It succeeds where either one is absent already.
11. **GAC-FR-YBEK** A record names in `missing_permissions` each permission of the contract surface that the App does not have at the needed level. `write` includes `read`.
12. **GAC-FR-XIKQ** `installations` names each installation of the App (`GET /app/installations`, up to 100): its account, its page on GitHub, if it is suspended, and the needed permissions that it does not give.
    - *Why:* GitHub gives a permission that the author adds to the App to an installation only after its owner accepts it, so the App alone can look complete.

### Installation tokens
12. **GAC-FR-ZREH** The module signs each App request with a JWT of the algorithm RS256. `iss` is the App ID, `iat` is 60 seconds before now, and `exp` is 9 minutes after now.
    - *Why:* GitHub refuses an `exp` more than 10 minutes ahead, and a clock that is a little fast must not reach that limit.
13. **GAC-FR-JEOI** `resolve_app_token(host, owner, repo)` takes the App records of the host in the order of `added_at`. It returns the token of the first App that is installed on the repository, or `None` where no App is.
14. **GAC-FR-RXDK** An App is installed on a repository where `GET /repos/{owner}/{repo}/installation` answers with an installation. An answer `404` means that it is not. The module keeps that `404` for 5 minutes.
15. **GAC-FR-GPFS** The module requests a token with `POST /app/installations/{id}/access_tokens`, limited to the one repository.
16. **GAC-FR-LOMM** The module keeps an installation token in process memory until less than 10 minutes of its life remain by the wall clock. The next read then requests a new one. GitHub gives no refresh token for it.
17. **GAC-FR-SKDB** Parallel reads for one App and one repository make one token request. Reads for other repositories do not wait for it.
18. **GAC-FR-VHJY** `verify_github_app` and `remove_github_app` drop each kept token and each kept `404` of that App. `add_github_app` drops each kept `404` of its host.
19. **GAC-FR-QKTD** `forget_app_tokens(owner, repo)` drops each kept token of one repository. A caller invokes it where GitHub refused such a token, so the next read requests a new one with the permissions that the App has then.
19. **GAC-FR-MWAM** An App that fails for any reason except "not installed" ends `resolve_app_token` with its typed error. The module does not continue with the next App, and it never answers `None` for such a failure.
    - *Why:* A caller that reads `None` acts as the author, and a broken key must not silently change who acts.
20. **GAC-FR-TIIW** GitHub's `401` is `github_app_rejected`. A suspended installation is `github_app_suspended`. A vault that does not answer, or holds no key for the record, is `keychain_unavailable`. A limit answer and a held request are `github_rate_limited` (per `GTC-git.md` GTC-FR-SQEX, GTC-FR-HZXW). A network failure and every other answer are `github_unreachable`.
21. **GAC-FR-OVBP** The module reads no meaning into the form or the length of an installation token.
22. **GAC-FR-DLXI** Each add, verify, remove, installation read, and token request logs one record with the App record id, the host, the result or the typed error, and the duration.

## Contract surface

### Tauri commands
Names match `../ui/GHA-github-authentication.md` byte-for-byte:

- `"list github apps"` → `list_github_apps()` → `GithubAppRecord[]`, ordered by `added_at`.
- `"add github app (label, app id, private key, host)"` → `add_github_app(label, app_id, private_key, host)` → `GithubAppRecord`. Errors: `invalid_host`, `github_app_id_invalid`, `github_app_key_invalid`, `duplicate_github_app`, `duplicate_label`, `github_app_rejected`, `github_rate_limited`, `github_unreachable`, `keychain_unavailable`.
- `"verify github app"` → `verify_github_app(id)` → `GithubAppRecord`. Errors: `unknown_github_app`, `github_rate_limited`, `github_unreachable`, `keychain_unavailable`.
- `"rename github app"` → `rename_github_app(id, label)` → `GithubAppRecord`. Errors: `unknown_github_app`, `duplicate_label`.
- `"remove github app"` → `remove_github_app(id)`. Errors: `keychain_unavailable`.

Internal, called by `../tools/PRT-pull-request-tools.md` and `RPR-run-pull-request.md` (RPR-FR-OQWT) alone:

- `resolve_app_token(host, owner, repo)` → `AppToken | None`. Errors: those of GAC-FR-TIIW.
- `forget_app_tokens(owner, repo)`. It has no error.

### Payload shapes
```
GithubAppRecord {                    // camelCase on the wire
  id:               string,          // opaque; the vault key
  label:            string,
  host:             string,          // normalized
  app_id:           integer,
  slug:             string,          // GitHub shows the App as <slug>[bot]
  name:             string,
  permissions:      { <name>: "read" | "write" | "admin" },
  missing_permissions: string[],     // for example "pull_requests:write"
  installations: {                    // GAC-FR-XIKQ
    account, url, suspended: boolean, missing_permissions: string[]
  }[],
  permissions_url:  string,          // where the owner changes the App's permissions
  install_url:      string,          // where the App is installed on an account
  added_at:         timestamp,
  last_verified_at: timestamp | null,
  state:            "valid" | "invalid" | "unavailable"
}

AppToken { secret, slug }            // never crosses the IPC boundary

needed permissions:
  pull_requests: write
  issues:        write
  contents:      write    // read: create a pull request; write: mark a draft as ready
  checks:        read
  statuses:      read
```

## Non-functional requirements
- A private key and an installation token are in a type that shows no value in debug output.
- The App ID and the slug are public facts on GitHub and are no secrets.
