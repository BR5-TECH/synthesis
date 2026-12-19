//! The listing, the states, the suitability, and the removal (PAB-FR-HRAT,
//! PAB-FR-ZOVN, PAB-FR-FUAV, PAB-FR-UBFS, PAB-FR-LPSA).

use super::*;

// PAB-FR-HRAT: every backend, ordered by name, with one vault access and no
// request.
#[test]
fn the_listing_is_ordered_by_name_and_asks_the_vault_once() {
    let h = harness();
    h.create("zeta", &a2a_config(Some(SECRET)));
    h.create("Alpha", &ws_config());
    let mut bearer_ws = ws_config();
    bearer_ws.auth = ConfigAuth { kind: AUTH_BEARER.into(), secret: Some(SECRET.into()) };
    h.create("beta", &bearer_ws);
    let (fetches, opens) = (h.fetcher.calls().len(), h.connector.opens().len());
    h.secrets.presence_calls.store(0, Ordering::SeqCst);
    let listed = list_impl(&h.store, &h.backends).unwrap();
    let names: Vec<&str> = listed.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, vec!["Alpha", "beta", "zeta"]);
    assert_eq!(h.secrets.presence_calls.load(Ordering::SeqCst), 1);
    assert_eq!(h.fetcher.calls().len(), fetches);
    assert_eq!(h.connector.opens().len(), opens);
}

// PAB-FR-ZOVN: unverified, verified, key_unavailable when the secret is gone
// or the vault cannot answer, and auth_unsupported for an unknown kind. A
// degraded backend keeps its config, stages, and policy.
#[test]
fn each_state_is_derived_on_read() {
    let h = harness();
    let bearer = h.create("Bearer", &a2a_config(Some(SECRET)));
    let settings = ProtocolBackendSettings {
        stages: Some(Stages {
            work: Some(StageBinding { skill_id: Some("code".into()) }),
            review: None,
        }),
        ..ProtocolBackendSettings::default()
    };
    update_settings_impl(&h.store, &h.backends, &bearer.id, &settings).unwrap();
    let mut records = h.records();
    records.push(ProtocolBackendRecord {
        id: "pab-new".into(),
        name: "Fresh".into(),
        ..ProtocolBackendRecord::default()
    });
    records.push(ProtocolBackendRecord {
        id: "pab-future".into(),
        name: "Future".into(),
        verified_at: Some("2026-12-18T10:00:00Z".into()),
        auth: StoredAuth::of_kind("oauth_device"),
        ..ProtocolBackendRecord::default()
    });
    h.store.save_protocol_registry(records).unwrap();
    let state = |name: &str| {
        let listed = list_impl(&h.store, &h.backends).unwrap();
        listed.into_iter().find(|b| b.name == name).unwrap()
    };
    assert_eq!(state("Bearer").state, BackendState::Verified);
    assert_eq!(state("Fresh").state, BackendState::Unverified);
    assert_eq!(state("Future").state, BackendState::AuthUnsupported);

    h.secrets.entries.lock().unwrap().clear();
    let degraded = state("Bearer");
    assert_eq!(degraded.state, BackendState::KeyUnavailable);
    assert_eq!(degraded.key_state, KeyState::Unavailable);
    assert!(degraded.stages.work.is_some());
    assert_eq!(degraded.suitability.work.cause, Some(SuitabilityCause::NotVerified));

    h.secrets.put(&bearer.id, SECRET);
    h.secrets.lock_it();
    assert_eq!(state("Bearer").state, BackendState::KeyUnavailable);
    h.secrets.unlock();
    assert_eq!(state("Bearer").state, BackendState::Verified);
}

// PAB-FR-FUAV: the first cause of a stage the backend does not serve.
#[test]
fn suitability_names_the_first_cause() {
    let record = ProtocolBackendRecord {
        protocol: Protocol::A2a,
        verified_at: Some("2026-12-18T10:00:00Z".into()),
        stages: Stages { work: Some(StageBinding { skill_id: Some("code".into()) }), review: None },
        card: Some(A2aCardSummary {
            streaming: false,
            skills: vec![CardSkill { id: "code".into(), ..CardSkill::default() }],
            ..A2aCardSummary::default()
        }),
        ..ProtocolBackendRecord::default()
    };
    let cause =
        |record: &ProtocolBackendRecord, state, stage| suitability_of(record, state, stage).cause;
    assert_eq!(
        cause(&record, BackendState::Unverified, "work"),
        Some(SuitabilityCause::NotVerified)
    );
    assert_eq!(
        cause(&record, BackendState::Verified, "review"),
        Some(SuitabilityCause::StageNotBound)
    );
    assert_eq!(
        cause(&record, BackendState::Verified, "work"),
        Some(SuitabilityCause::StreamingUnsupported)
    );
    let mut streaming = record.clone();
    streaming.card.as_mut().unwrap().streaming = true;
    assert!(suitability_of(&streaming, BackendState::Verified, "work").serves);
    let acp = ProtocolBackendRecord {
        protocol: Protocol::Acp,
        stages: Stages { work: Some(StageBinding::default()), review: None },
        ..ProtocolBackendRecord::default()
    };
    assert!(suitability_of(&acp, BackendState::Verified, "work").serves);
}

// PAB-FR-UBFS: a binding whose skill a re-verified card no longer holds is
// kept, and the stage reports `skill_missing`.
#[test]
fn a_binding_to_a_dropped_skill_is_kept_and_reports_skill_missing() {
    let h = harness();
    let created = h.create("Remote", &a2a_config(Some(SECRET)));
    let settings = ProtocolBackendSettings {
        stages: Some(Stages {
            work: Some(StageBinding { skill_id: Some("review".into()) }),
            review: None,
        }),
        ..ProtocolBackendSettings::default()
    };
    update_settings_impl(&h.store, &h.backends, &created.id, &settings).unwrap();
    let mut smaller = card();
    smaller["skills"] = json!([{ "id": "code", "name": "Code" }]);
    h.fetcher.answering(Ok(smaller.to_string()));
    let again =
        verify_impl(&h.store, &h.backends, Some(&created.id), None, &a2a_config(Some(SECRET)))
            .unwrap();
    assert_eq!(again.stages.work.as_ref().unwrap().skill_id.as_deref(), Some("review"));
    assert_eq!(again.suitability.work.cause, Some(SuitabilityCause::SkillMissing));
}

// PAB-FR-LPSA: a removal deletes the record and the vault path, and is
// idempotent; a vault that refuses keeps the record.
#[test]
fn a_removal_deletes_the_record_and_its_vault_path() {
    let h = harness();
    let created = h.create("Remote", &a2a_config(Some(SECRET)));
    h.create("Other", &ws_config());
    h.secrets.lock_it();
    assert_eq!(
        remove_impl(&h.store, &h.backends, &created.id),
        Err(ERR_KEYCHAIN_UNAVAILABLE.into())
    );
    assert_eq!(h.records().len(), 2);
    h.secrets.unlock();
    let left = remove_impl(&h.store, &h.backends, &created.id).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(h.secrets.stored(&created.id), None);
    let again = remove_impl(&h.store, &h.backends, &created.id).unwrap();
    assert_eq!(again.len(), 1);
}

// PAB-FR-NYOG / PAB-FR-LPSA: the vault store addresses the bearer leaf, and
// a delete removes the whole object of the backend.
#[test]
fn the_vault_paths_of_a_backend() {
    assert_eq!(bearer_path("pab-1"), vec!["agentic", "protocols", "pab-1", "bearer"]);
    assert_eq!(backend_path("pab-1"), vec!["agentic", "protocols", "pab-1"]);
}
