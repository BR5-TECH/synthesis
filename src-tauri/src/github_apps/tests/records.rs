//! The records: add, verify, rename, remove, and what they hold.

use super::*;

// GAC-FR-IDRH, GAC-FR-ZDUZ, GAC-FR-SNEK: a checked App is stored, its key is
// in the vault alone, and the record holds nothing of the key.
#[test]
fn an_added_app_keeps_its_key_in_the_vault_alone() {
    let h = harness();
    let record = h.add(" 42 ", "").unwrap();
    assert_eq!((record.app_id, record.slug.as_str()), (42, "helper"));
    assert_eq!(record.host, "github.com");
    assert_eq!(record.state, AppState::Valid);
    assert_eq!(h.vault.ids(), vec![record.id.clone()]);
    let stored = serde_json::to_string(&h.store.load_github_app_registry().unwrap()).unwrap();
    assert!(!stored.contains("PRIVATE KEY"));
    let line = PKCS1.lines().nth(3).unwrap();
    assert!(!stored.contains(line));
}

// GAC-FR-QPWD: both PEM forms are read, and other text sends no request.
#[test]
fn both_key_forms_are_read_and_other_text_is_refused() {
    let h = harness();
    let add = |id: &str, key: &str| {
        add_app(&h.store, &h.apps, "", id, SecretString::new(key.into()), "").map(|r| r.app_id)
    };
    assert_eq!(add("1", PKCS1), Ok(1));
    assert_eq!(add("2", PKCS8), Ok(2));
    let before = h.api.app_reads.load(AtomicOrdering::SeqCst);
    let cut = &PKCS1[..PKCS1.len() / 2];
    for bad in ["", "ghp_not_a_key", cut] {
        assert_eq!(add("3", bad), Err(ERR_APP_KEY_INVALID.to_string()), "{bad:.20}");
    }
    assert_eq!(h.api.app_reads.load(AtomicOrdering::SeqCst), before);
}

// GAC-FR-ZXSR, GAC-FR-CHIY: a bad or known App ID and a known label are
// refused before a request.
#[test]
fn a_bad_id_a_known_app_and_a_known_label_are_refused_before_a_request() {
    let h = harness();
    h.add("42", "Bot").unwrap();
    let before = h.api.app_reads.load(AtomicOrdering::SeqCst);
    for bad in ["", "0", "-4", "Iv1.abc"] {
        assert_eq!(h.add(bad, "").unwrap_err(), ERR_APP_ID_INVALID, "{bad}");
    }
    assert_eq!(h.add("42", "Other").unwrap_err(), ERR_DUPLICATE_APP);
    assert_eq!(h.add("43", " bot ").unwrap_err(), ERR_DUPLICATE_LABEL);
    assert_eq!(h.api.app_reads.load(AtomicOrdering::SeqCst), before);
}

// GAC-FR-ZXSR: the same App ID on another host is another App.
#[test]
fn an_app_id_is_known_per_host() {
    let h = harness();
    h.add("42", "").unwrap();
    let key = SecretString::new(PKCS1.into());
    let other = add_app(&h.store, &h.apps, "", "42", key, "https://Acme.ghe.com/").unwrap();
    assert_eq!(other.host, "acme.ghe.com");
    assert_eq!(other.label, "The helper (2)");
}

// GAC-FR-IDRH, GAC-FR-TIIW: a failed add leaves no key and no record.
#[test]
fn a_failed_add_leaves_nothing() {
    let h = harness();
    for (answer, code) in [
        (AppApiError::Rejected, ERR_APP_REJECTED),
        (AppApiError::Unreachable, ERR_GITHUB_UNREACHABLE),
    ] {
        *locked(&h.api.app) = Err(answer);
        assert_eq!(h.add("42", "").unwrap_err(), code);
    }
    *locked(&h.api.app) = Ok(facts("helper"));
    h.vault.broken.store(true, AtomicOrdering::SeqCst);
    assert_eq!(h.add("42", "").unwrap_err(), ERR_KEYCHAIN_UNAVAILABLE);
    assert!(h.vault.ids().is_empty());
    assert!(h.store.load_github_app_registry().unwrap().is_empty());
}

// GAC-FR-YBEK: a permission below the needed level is missing, and a higher
// level is enough.
#[test]
fn missing_permissions_compare_the_levels() {
    let granted = |all: &[(&str, &str)]| {
        all.iter().map(|(n, l)| (n.to_string(), l.to_string())).collect::<BTreeMap<_, _>>()
    };
    assert_eq!(missing_permissions(&granted(NEEDED_PERMISSIONS)), Vec::<String>::new());
    assert_eq!(
        missing_permissions(&granted(&[
            ("pull_requests", "read"),
            ("issues", "admin"),
            ("contents", "read"),
            ("checks", "write"),
        ])),
        vec!["pull_requests:write", "contents:write", "statuses:read"]
    );
}

// GAC-FR-VLOJ: a verify writes the new facts, a refused App stays as invalid,
// and an unreachable GitHub changes nothing.
#[test]
fn verify_writes_what_github_said() {
    let h = harness();
    let id = h.add("42", "Bot").unwrap().id;
    *locked(&h.api.app) = Ok(AppFacts { permissions: BTreeMap::new(), ..facts("renamed") });
    let record = verify_app(&h.store, &h.apps, &id).unwrap();
    assert_eq!((record.slug.as_str(), record.label.as_str()), ("renamed", "Bot"));
    assert_eq!(record.missing_permissions.len(), NEEDED_PERMISSIONS.len());

    *locked(&h.api.app) = Err(AppApiError::Unreachable);
    assert_eq!(verify_app(&h.store, &h.apps, &id).unwrap_err(), ERR_GITHUB_UNREACHABLE);
    assert_eq!(h.store.load_github_app_registry().unwrap(), vec![record]);

    *locked(&h.api.app) = Err(AppApiError::Rejected);
    assert_eq!(verify_app(&h.store, &h.apps, &id).unwrap().state, AppState::Invalid);
    assert_eq!(h.store.load_github_app_registry().unwrap()[0].state, AppState::Invalid);
    assert_eq!(verify_app(&h.store, &h.apps, "nope").unwrap_err(), ERR_UNKNOWN_APP);
}

// GAC-FR-SUQS: a key that is gone, or a locked vault, reads as unavailable,
// and the list makes no request.
#[test]
fn a_record_without_a_key_reads_as_unavailable() {
    let h = harness();
    let id = h.add("42", "").unwrap().id;
    let before = h.api.app_reads.load(AtomicOrdering::SeqCst);
    assert_eq!(list_apps(&h.store, &h.apps).unwrap()[0].state, AppState::Valid);
    h.vault.delete(&id).unwrap();
    assert_eq!(list_apps(&h.store, &h.apps).unwrap()[0].state, AppState::Unavailable);
    h.vault.broken.store(true, AtomicOrdering::SeqCst);
    assert_eq!(list_apps(&h.store, &h.apps).unwrap()[0].state, AppState::Unavailable);
    assert_eq!(h.api.app_reads.load(AtomicOrdering::SeqCst), before);
}

// GAC-FR-CHIY, GAC-FR-LCZS: rename keeps labels unique, and remove works twice.
#[test]
fn rename_keeps_labels_unique_and_remove_works_twice() {
    let h = harness();
    let first = h.add("1", "One").unwrap().id;
    h.add("2", "Two").unwrap();
    assert_eq!(rename_app(&h.store, &h.apps, &first, "two").unwrap_err(), ERR_DUPLICATE_LABEL);
    assert_eq!(rename_app(&h.store, &h.apps, &first, " ONE ").unwrap().label, "ONE");
    for _ in 0..2 {
        remove_app(&h.store, &h.apps, &first).unwrap();
    }
    assert_eq!(h.vault.ids().len(), 1);
    assert_eq!(h.store.load_github_app_registry().unwrap().len(), 1);
}

// GAC-FR-IDRH: a record that cannot be saved leaves no key, and it does not
// come back with a later save.
#[test]
fn an_app_that_cannot_be_saved_leaves_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let blocker = directory.path().join("blocker");
    std::fs::write(&blocker, b"not a folder").unwrap();
    let mut h = harness();
    h.store = GlobalSettingsStore::with_path(blocker.join("store").join("synthesis.toml"));
    assert!(h.add("42", "").is_err());
    assert!(h.vault.ids().is_empty());
    assert!(h.store.load_github_app_registry().unwrap().is_empty());
}

// GAC-FR-VLOJ, GAC-FR-LCZS: a vault that does not answer keeps the record, and
// a good verify makes an invalid App valid again.
#[test]
fn a_locked_vault_keeps_the_record() {
    let h = harness();
    let id = h.add("42", "").unwrap().id;
    *locked(&h.api.app) = Err(AppApiError::Rejected);
    verify_app(&h.store, &h.apps, &id).unwrap();
    *locked(&h.api.app) = Ok(facts("helper"));
    assert_eq!(verify_app(&h.store, &h.apps, &id).unwrap().state, AppState::Valid);
    h.vault.broken.store(true, AtomicOrdering::SeqCst);
    assert_eq!(verify_app(&h.store, &h.apps, &id).unwrap_err(), ERR_KEYCHAIN_UNAVAILABLE);
    assert_eq!(remove_app(&h.store, &h.apps, &id).unwrap_err(), ERR_KEYCHAIN_UNAVAILABLE);
    assert_eq!(h.store.load_github_app_registry().unwrap().len(), 1);
}

// GAC-FR-OSVB: an App changes nothing about the token of a project.
#[test]
fn an_app_changes_no_token_resolution() {
    use crate::github_tokens::{get_binding_impl, GithubTokenRecord};
    let h = harness();
    let token = GithubTokenRecord { id: "t".into(), ..Default::default() };
    h.store.save_github_token_registry(vec![token]).unwrap();
    let before = get_binding_impl(&h.store, "p").unwrap();
    h.add("42", "").unwrap();
    assert_eq!(get_binding_impl(&h.store, "p").unwrap(), before);
    assert_eq!(h.store.load_github_token_registry().unwrap().len(), 1);
}

// GSS-FR-DBCD: the records survive the file of the store, and a store that was
// written without them loads.
#[test]
fn the_records_survive_the_store_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("synthesis.toml");
    let mut h = harness();
    h.store = GlobalSettingsStore::with_path(path.clone());
    let record = h.add("42", "").unwrap();
    let again = GlobalSettingsStore::with_path(path.clone());
    assert_eq!(again.load_github_app_registry().unwrap(), vec![record]);
    assert!(!std::fs::read_to_string(&path).unwrap().contains("PRIVATE"));

    std::fs::write(&path, "[app_preferences]\n").unwrap();
    let old = GlobalSettingsStore::with_path(path);
    assert!(old.load_github_app_registry().unwrap().is_empty());
}

// GAC-FR-ZDUZ: the names on the wire are those of `src/types/github.ts`.
#[test]
fn the_wire_shape_is_the_one_of_the_frontend() {
    let h = harness();
    h.add("42", "").unwrap();
    h.vault.broken.store(true, AtomicOrdering::SeqCst);
    let wire = serde_json::to_value(&list_apps(&h.store, &h.apps).unwrap()[0]).unwrap();
    let mut keys: Vec<_> = wire.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    let expected = [
        "addedAt",
        "appId",
        "host",
        "id",
        "installUrl",
        "installations",
        "label",
        "lastVerifiedAt",
        "missingPermissions",
        "name",
        "permissions",
        "permissionsUrl",
        "slug",
        "state",
    ];
    assert_eq!(keys, expected);
    assert_eq!(wire["state"], "unavailable");
}

// GAC-FR-DLXI, GAC-FR-SNEK: the record of an operation names the App, the
// host, the result, and the time.
#[test]
fn an_operation_logs_its_facts() {
    use crate::github_apps::commands::log_outcome;
    let h = harness();
    let record = h.add("42", "log-label").unwrap();
    let started = std::time::Instant::now();
    let sink = crate::logging::Unpublished;
    log_outcome(&sink, "verify", Some(&record), "", started, Some(ERR_GITHUB_UNREACHABLE));
    log_outcome(&sink, "add", None, "log.example", started, Some(ERR_APP_REJECTED));
    let filter = crate::logging::LogFilter {
        min_level: crate::logging::LogLevel::Debug,
        ..crate::logging::LogFilter::default()
    };
    let all = BUFFER.query(&filter, None, 5000).unwrap().records;
    let with = |key: &str, value: &str| {
        let found = all.iter().find(|r| r.fields.get(key).and_then(|v| v.as_str()) == Some(value));
        found.expect("a record").fields.clone()
    };
    let verify = with("app_record_id", &record.id);
    assert_eq!(
        (&verify["host"], &verify["result"]),
        (&"github.com".into(), &"github_unreachable".into())
    );
    assert_eq!(with("host", "log.example")["result"], "github_app_rejected");
    assert!(verify.contains_key("duration_ms"));
    let text = serde_json::to_string(&all).unwrap();
    assert!(!text.contains("PRIVATE") && !text.contains("log-label"));
}

// GAC-FR-XIKQ: an installation that did not accept a permission is named also where
// the App itself is complete, and a later check sees that it is solved.
#[test]
fn an_installation_that_did_not_accept_is_named() {
    let on = |account: &str, url: &str, permissions: BTreeMap<String, String>| InstalledOn {
        account: account.into(),
        url: url.into(),
        suspended: false,
        permissions,
    };
    let all = facts("x").permissions;
    let mut old = all.clone();
    old.insert("contents".into(), "read".into());
    let h = harness();
    let page = "https://github.com/settings/installations/7";
    *locked(&h.api.accounts) =
        Ok(vec![on("ann", page, old), on("bob", "https://evil.example/x", all.clone())]);
    let record = h.add("42", "").unwrap();
    assert!(record.missing_permissions.is_empty());
    assert_eq!(record.installations[0].missing_permissions, ["contents:write"]);
    assert_eq!(record.installations[0].url, page);
    assert!(record.installations[1].missing_permissions.is_empty());
    assert_eq!(record.installations[1].url, "https://github.com/apps/helper/installations/new");
    assert_eq!(record.permissions_url, "https://github.com/settings/apps/helper/permissions");

    *locked(&h.api.accounts) = Ok(vec![on("ann", page, all)]);
    *locked(&h.api.app) = Ok(AppFacts { organization: Some("acme".into()), ..facts("helper") });
    let record = verify_app(&h.store, &h.apps, &record.id).unwrap();
    assert!(record.installations[0].missing_permissions.is_empty());
    assert_eq!(
        record.permissions_url,
        "https://github.com/organizations/acme/settings/apps/helper/permissions"
    );

    // GAC-FR-IDRH: a failed read of the installations stores nothing.
    *locked(&h.api.accounts) = Err(AppApiError::Unreachable);
    assert_eq!(h.add("43", "").unwrap_err(), ERR_GITHUB_UNREACHABLE);
    assert_eq!(h.vault.ids().len(), 1);
}
