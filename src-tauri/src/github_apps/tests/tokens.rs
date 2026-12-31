//! The request token and the installation tokens.

use super::*;
use ring::signature::{UnparsedPublicKey, RSA_PKCS1_2048_8192_SHA256};

// GAC-FR-ZREH: the claims, the algorithm, and a signature that the public key
// accepts.
#[test]
fn the_request_token_is_signed_and_short() {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let key = AppKey::parse(&SecretString::new(PKCS8.into())).unwrap();
    let jwt = key.request_token(42, NOW).unwrap();
    assert_eq!(claims(&jwt), serde_json::json!({ "iat": NOW - 60, "exp": NOW + 540, "iss": "42" }));
    let (signed, signature) = jwt.expose().rsplit_once('.').unwrap();
    let header = b64.decode(signed.split('.').next().unwrap()).unwrap();
    assert_eq!(header, br#"{"alg":"RS256","typ":"JWT"}"#);
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, key.public_key())
        .verify(signed.as_bytes(), &b64.decode(signature).unwrap())
        .unwrap();
}

// GAC-FR-LOMM: a token is used until less than 10 minutes remain.
#[test]
fn a_token_is_renewed_when_less_than_ten_minutes_remain() {
    let h = harness();
    h.add("42", "").unwrap();
    h.install(42);
    let read = || h.resolve("app").unwrap().unwrap().secret.expose().to_string();
    let first = read();
    h.clock.store(NOW + 3000, AtomicOrdering::SeqCst);
    assert_eq!(read(), first);
    assert_eq!(h.mints(), 1);
    h.clock.store(NOW + 3001, AtomicOrdering::SeqCst);
    assert_ne!(read(), first);
    assert_eq!(h.mints(), 2);
}

// GAC-FR-GPFS, GAC-FR-SKDB, GAC-FR-QKTD: each repository has its own token, and
// the case of a name makes no second one. A forgotten token is that of one
// repository alone.
#[test]
fn a_token_belongs_to_one_repository() {
    let h = harness();
    h.add("42", "").unwrap();
    h.install(42);
    for repo in ["app", "APP", "site"] {
        h.resolve(repo).unwrap().unwrap();
    }
    assert_eq!(*locked(&h.api.mints), vec!["42 420 app", "42 420 site"]);
    h.apps.forget_app_tokens("ACME", "App");
    for repo in ["app", "site"] {
        h.resolve(repo).unwrap().unwrap();
    }
    assert_eq!(*locked(&h.api.mints), vec!["42 420 app", "42 420 site", "42 420 app"]);
}

// GAC-FR-SKDB: the place of the token is held while its request runs, so a
// parallel read waits and then finds the token.
#[test]
fn a_parallel_read_waits_for_the_request() {
    let h = harness();
    let id = h.add("42", "").unwrap().id;
    h.install(42);
    let slot = h.apps.slot(&id, "acme/app");
    let held = Arc::new(Mutex::new(None));
    let (into, watched) = (held.clone(), slot.clone());
    *locked(&h.api.in_mint) = Some(Arc::new(move || {
        *locked(&into) = Some(watched.try_lock().is_err());
    }));
    h.resolve("app").unwrap().unwrap();
    assert_eq!(*locked(&held), Some(true));
    assert!(slot.try_lock().is_ok());
    h.resolve("app").unwrap().unwrap();
    assert_eq!(h.mints(), 1);
}

// GAC-FR-SKDB: a request for one repository holds up no other repository. The
// inner read runs inside the request of the outer one, so a shared lock would
// stop the test.
#[test]
fn a_request_holds_up_no_other_repository() {
    let h = Arc::new(harness());
    h.add("42", "").unwrap();
    h.install(42);
    let (inner, done) = (Arc::downgrade(&h), Arc::new(Mutex::new(false)));
    let once = done.clone();
    *locked(&h.api.in_mint) = Some(Arc::new(move || {
        if !std::mem::replace(&mut *locked(&once), true) {
            inner.upgrade().unwrap().resolve("site").unwrap().unwrap();
        }
    }));
    h.resolve("app").unwrap().unwrap();
    assert_eq!(*locked(&h.api.mints), vec!["42 420 site", "42 420 app"]);
}

// GAC-FR-JEOI: the first App in the order of add that is installed gives the
// token, and Apps of other hosts are not asked.
#[test]
fn the_first_installed_app_of_the_host_acts() {
    let h = harness();
    let mut records = Vec::new();
    for (id, host, at) in [(3, "github.com", "3"), (1, "ghe.acme.com", "1"), (2, "", "2")] {
        let record = h.add(&id.to_string(), "").unwrap();
        let slug = format!("app-{id}");
        records.push(GithubAppRecord { host: host.into(), added_at: at.into(), slug, ..record });
        h.install(id);
    }
    h.store.save_github_app_registry(records).unwrap();
    assert_eq!(h.resolve("app").unwrap().unwrap().slug, "app-2");
    locked(&h.api.installed).remove(&2);
    h.clock.store(NOW + 3300, AtomicOrdering::SeqCst);
    assert_eq!(h.resolve("app").unwrap().unwrap().slug, "app-3");
}

// GAC-FR-JEOI, GAC-FR-RXDK: an App that is not installed gives `None`, and
// GitHub is asked again only after 5 minutes.
#[test]
fn not_installed_is_kept_for_five_minutes() {
    let h = harness();
    assert!(h.resolve("app").unwrap().is_none());
    h.add("42", "").unwrap();
    assert!(h.resolve("app").unwrap().is_none());
    h.install(42);
    h.clock.store(NOW + 299, AtomicOrdering::SeqCst);
    assert!(h.resolve("app").unwrap().is_none());
    assert_eq!(locked(&h.api.lookups).len(), 1);
    h.clock.store(NOW + 300, AtomicOrdering::SeqCst);
    assert!(h.resolve("app").unwrap().is_some());
}

// GAC-FR-MWAM, GAC-FR-TIIW: a failure ends the search with its error. The next
// App, which would work, is not used, and the answer is never `None`.
#[test]
fn a_broken_app_is_an_error_and_not_the_next_app() {
    let h = harness();
    let first = h.add("1", "").unwrap();
    let second = h.add("2", "").unwrap();
    let at = |r: GithubAppRecord, t: &str| GithubAppRecord { added_at: t.into(), ..r };
    h.store.save_github_app_registry(vec![at(first.clone(), "1"), at(second, "2")]).unwrap();
    h.install(2);
    let suspended = Installation { id: 10, suspended: true };
    for (answer, code) in [
        (Err(AppApiError::Rejected), ERR_APP_REJECTED),
        (Err(AppApiError::Unreachable), ERR_GITHUB_UNREACHABLE),
        (Ok(suspended), ERR_APP_SUSPENDED),
    ] {
        locked(&h.api.installed).insert(1, answer);
        assert_eq!(h.resolve("app").unwrap_err(), code);
    }
    h.vault.delete(&first.id).unwrap();
    assert_eq!(h.resolve("app").unwrap_err(), ERR_KEYCHAIN_UNAVAILABLE);
    assert_eq!(h.mints(), 0);
}

// GAC-FR-VHJY: verify and remove drop what is kept for the App.
#[test]
fn verify_and_remove_drop_the_kept_token() {
    let h = harness();
    let id = h.add("42", "").unwrap().id;
    h.install(42);
    h.resolve("app").unwrap().unwrap();
    verify_app(&h.store, &h.apps, &id).unwrap();
    h.resolve("app").unwrap().unwrap();
    assert_eq!(h.mints(), 2);
    remove_app(&h.store, &h.apps, &id).unwrap();
    assert!(h.resolve("app").unwrap().is_none());
    assert!(locked(&h.apps.slots).is_empty());
}

// GAC-FR-VHJY: "not installed" is forgotten at a verify of the App and at an
// add for its host, and an add for another host keeps it.
#[test]
fn verify_and_add_drop_a_kept_not_installed() {
    let h = harness();
    let id = h.add("1", "").unwrap().id;
    let not_installed = || {
        locked(&h.api.installed).clear();
        h.apps.forget(&id);
        assert!(h.resolve("app").unwrap().is_none());
        h.install(1);
        assert!(h.resolve("app").unwrap().is_none());
    };
    not_installed();
    verify_app(&h.store, &h.apps, &id).unwrap();
    assert!(h.resolve("app").unwrap().is_some());

    not_installed();
    let key = || SecretString::new(PKCS1.into());
    add_app(&h.store, &h.apps, "", "9", key(), "acme.ghe.com").unwrap();
    assert!(h.resolve("app").unwrap().is_none());
    h.add("2", "").unwrap();
    assert_eq!(h.resolve("app").unwrap().unwrap().secret.expose().split('_').nth(1), Some("1"));
}

// GAC-FR-SNEK, GAC-FR-DLXI: no record of a request holds a key or a token.
#[test]
fn no_log_record_holds_a_secret() {
    let h = harness();
    let record = h.add("42", "").unwrap();
    h.install(42);
    let token = h.resolve("app").unwrap().unwrap();
    assert!(!format!("{token:?}").contains("ghs_42"));
    let filter = crate::logging::LogFilter {
        min_level: crate::logging::LogLevel::Debug,
        ..crate::logging::LogFilter::default()
    };
    let records = BUFFER.query(&filter, None, 5000).unwrap().records;
    let ours: Vec<_> = records
        .iter()
        .filter(|r| r.fields.get("app_record_id").and_then(|v| v.as_str()) == Some(&record.id))
        .collect();
    assert_eq!(ours.len(), 1);
    let text = serde_json::to_string(&ours).unwrap();
    assert!(text.contains("\"token\"") && !text.contains("ghs_") && !text.contains("PRIVATE"));
}
