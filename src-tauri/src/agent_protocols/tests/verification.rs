//! `verify_protocol_backend` (PAB-FR-AXLN, PAB-FR-TLAY, PAB-FR-INUJ,
//! PAB-FR-CNTI, PAB-FR-BIGE, PAB-FR-SDWL, PAB-FR-RLOE, PAB-FR-MYFC).

use super::*;

// PAB-FR-AXLN / PAB-FR-PEXH / PAB-FR-YIRK / PAB-FR-NYOG / PAB-FR-INUJ: a new
// bearer A2A backend reads the card with the secret, stores the summary, and
// writes the secret to the vault after the verification.
#[test]
fn a_new_a2a_backend_is_verified_and_committed() {
    let h = harness();
    let backend = h.create("Remote coder", &a2a_config(Some(SECRET)));
    assert_eq!(backend.state, BackendState::Verified);
    assert_eq!(backend.key_state, KeyState::Set);
    assert_eq!(backend.auth.kind, AUTH_BEARER);
    assert!(backend.verified_at.is_some());
    assert_eq!(backend.card.as_ref().unwrap().skills.len(), 2);
    assert_eq!(
        h.fetcher.calls(),
        vec![(
            "https://agent.example/.well-known/agent-card.json".to_string(),
            Some(SECRET.to_string())
        )]
    );
    assert_eq!(h.secrets.stored(&backend.id).as_deref(), Some(SECRET));
    assert_eq!(h.records().len(), 1);
}

// PAB-FR-ZBRD / PAB-FR-OWCZ / PAB-FR-HBOP: a new backend serves no stage,
// asks the author, and an A2A one exchanges code through a branch, an ACP
// one through the served workspace.
#[test]
fn a_new_backend_has_the_defaults() {
    let h = harness();
    let a2a = h.create("A", &a2a_config(None));
    assert_eq!(a2a.stages, Stages::default());
    assert_eq!(a2a.permission_policy, PermissionPolicy::AskAuthor);
    assert_eq!(a2a.code_exchange, CodeExchange::GitBranch);
    let acp = h.create("B", &ws_config());
    assert_eq!(acp.code_exchange, CodeExchange::ServedWorkspace);
    assert_eq!(acp.suitability.work.cause, Some(SuitabilityCause::StageNotBound));
}

// PAB-FR-KQWT: a new backend needs a free name; the name of an existing one is
// ignored.
#[test]
fn a_new_backend_needs_a_free_name() {
    let h = harness();
    let first = h.create("Coder", &ws_config());
    assert_eq!(
        verify_impl(&h.store, &h.backends, None, Some(" coder "), &ws_config()),
        Err(ERR_NAME_TAKEN.into())
    );
    assert_eq!(
        verify_impl(&h.store, &h.backends, None, None, &ws_config()),
        Err(ERR_NAME_EMPTY.into())
    );
    let again =
        verify_impl(&h.store, &h.backends, Some(&first.id), Some("Ignored"), &ws_config()).unwrap();
    assert_eq!(again.name, "Coder");
}

// PAB-FR-AXLN: a re-verification keeps the id, the name, the stages, and the
// policy, and replaces the config.
#[test]
fn a_re_verification_keeps_identity_stages_and_policy() {
    let h = harness();
    let created = h.create("Coder", &ws_config());
    let settings = ProtocolBackendSettings {
        stages: Some(Stages { work: Some(StageBinding::default()), review: None }),
        permission_policy: Some(PermissionPolicy::AllowInScope),
        ..ProtocolBackendSettings::default()
    };
    update_settings_impl(&h.store, &h.backends, &created.id, &settings).unwrap();
    let mut config = ws_config();
    config.url = Some("wss://other.example/ws".into());
    let again = verify_impl(&h.store, &h.backends, Some(&created.id), None, &config).unwrap();
    assert_eq!(again.id, created.id);
    assert_eq!(again.url.as_deref(), Some("wss://other.example/ws"));
    assert!(again.stages.work.is_some());
    assert_eq!(again.permission_policy, PermissionPolicy::AllowInScope);
    assert!(again.suitability.work.serves);
    assert_eq!(h.records().len(), 1);
}

// PAB-FR-AXLN: a failed verification of any cause stores nothing and leaves
// the vault as it was.
#[test]
fn a_failed_verification_stores_nothing() {
    let h = harness();
    let created = h.create("Coder", &a2a_config(Some(SECRET)));
    let before = h.records();
    h.fetcher.answering(Err(ERR_UNREACHABLE.into()));
    let mut config = a2a_config(Some("another-secret-9999"));
    config.url = Some("https://moved.example".into());
    assert_eq!(
        verify_impl(&h.store, &h.backends, Some(&created.id), None, &config),
        Err(ERR_UNREACHABLE.into())
    );
    assert_eq!(h.records(), before);
    assert_eq!(h.secrets.stored(&created.id).as_deref(), Some(SECRET));
    assert_eq!(h.secrets.calls(), vec![("set", created.id.clone())]);

    h.connector.script(AgentScript::OpenFails(TransportError::Rejected));
    assert_eq!(
        verify_impl(&h.store, &h.backends, None, Some("New"), &ws_config()),
        Err(ERR_REJECTED.into())
    );
    assert_eq!(h.records().len(), 1);
}

// PAB-FR-TLAY: a bearer config without a secret keeps the stored one and is
// `token_missing` where none is stored; a malformed secret is refused before
// any request.
#[test]
fn a_bearer_config_without_a_secret_keeps_the_stored_one() {
    let h = harness();
    assert_eq!(
        verify_impl(&h.store, &h.backends, None, Some("A"), &a2a_config(None).with_bearer(None)),
        Err(ERR_TOKEN_MISSING.into())
    );
    assert_eq!(
        verify_impl(&h.store, &h.backends, None, Some("A"), &a2a_config(Some("bad secret"))),
        Err(ERR_TOKEN_MALFORMED.into())
    );
    assert!(h.fetcher.calls().is_empty());

    let created = h.create("A", &a2a_config(Some(SECRET)));
    let kept = verify_impl(
        &h.store,
        &h.backends,
        Some(&created.id),
        None,
        &a2a_config(None).with_bearer(None),
    )
    .unwrap();
    assert_eq!(kept.key_state, KeyState::Set);
    assert_eq!(h.fetcher.calls().last().unwrap().1.as_deref(), Some(SECRET));

    h.secrets.entries.lock().unwrap().clear();
    assert_eq!(
        verify_impl(
            &h.store,
            &h.backends,
            Some(&created.id),
            None,
            &a2a_config(None).with_bearer(None)
        ),
        Err(ERR_TOKEN_MISSING.into())
    );
    h.secrets.lock_it();
    assert_eq!(
        verify_impl(
            &h.store,
            &h.backends,
            Some(&created.id),
            None,
            &a2a_config(None).with_bearer(None)
        ),
        Err(ERR_KEYCHAIN_UNAVAILABLE.into())
    );
}

// PAB-FR-INUJ: a verification that commits `none` removes the stored secret;
// a vault that refuses the write stores nothing.
#[test]
fn committing_none_removes_the_secret_and_a_refused_write_stores_nothing() {
    let h = harness();
    let created = h.create("A", &a2a_config(Some(SECRET)));
    let open =
        verify_impl(&h.store, &h.backends, Some(&created.id), None, &a2a_config(None)).unwrap();
    assert_eq!(open.auth.kind, AUTH_NONE);
    assert_eq!(open.masked_hint, None);
    assert_eq!(h.secrets.stored(&created.id), None);

    h.secrets.lock_it();
    assert_eq!(
        verify_impl(&h.store, &h.backends, None, Some("B"), &a2a_config(Some(SECRET))),
        Err(ERR_KEYCHAIN_UNAVAILABLE.into())
    );
    assert_eq!(h.records().len(), 1);
}

// PAB-FR-MYFC: the masked hint holds the last four characters of a secret of
// eight or more (exactly eight included), and is null for a shorter one; no
// record carries the secret.
#[test]
fn only_the_masked_hint_of_a_secret_leaves_the_backend() {
    let h = harness();
    let long = h.create("A", &a2a_config(Some(SECRET)));
    assert_eq!(long.masked_hint.as_deref(), Some("0001"));
    let short = h.create("B", &a2a_config(Some("abc1234")));
    assert_eq!(short.masked_hint, None);
    // Exactly eight characters is long enough for the hint.
    let eight = h.create("C", &a2a_config(Some("abcd5678")));
    assert_eq!(eight.masked_hint.as_deref(), Some("5678"));
    let wire = serde_json::to_string(&list_impl(&h.store, &h.backends).unwrap()).unwrap();
    assert!(!wire.contains(SECRET) && !wire.contains("abc1234"));
    let stored = toml::to_string(&h.records()[0]).unwrap();
    assert!(!stored.contains(SECRET));
    let config = format!("{:?}", a2a_config(Some(SECRET)));
    assert!(!config.contains(SECRET));
}

// PAB-FR-CNTI / PAB-FR-SDWL / PAB-FR-NYOG: an ACP backend opens its
// transport with the bearer, sends `initialize`, closes, and stores the
// agent summary.
#[test]
fn an_acp_backend_stores_the_agent_summary() {
    let h = harness();
    let mut config = ws_config();
    config.auth = ConfigAuth { kind: AUTH_BEARER.into(), secret: Some(SECRET.into()) };
    let backend = h.create("Coder", &config);
    let agent = backend.agent.unwrap();
    assert_eq!(agent.name, "coder");
    assert_eq!(agent.title.as_deref(), Some("Coder"));
    assert_eq!(agent.version.as_deref(), Some("1.2.0"));
    assert_eq!(agent.protocol_version, 1);
    assert!(agent.load_session && agent.close_session && !agent.resume_session);
    assert_eq!(
        agent.auth_methods,
        vec![AuthMethod { id: "device".into(), name: "Device login".into() }]
    );
    assert!(backend.card.is_none());
    let opens = h.connector.opens();
    assert_eq!(opens.len(), 1);
    assert_eq!(opens[0].0, AcpEndpoint::WebSocket { url: "wss://acp.example/ws".into() });
    assert_eq!(opens[0].1.as_deref(), Some(SECRET));
    assert_eq!(h.connector.closes.load(Ordering::SeqCst), 1);
}

// PAB-FR-BIGE: a stdio backend starts one container of its image with its
// command and variables, and a runtime refusal is `image_unavailable` with
// its message.
#[test]
fn a_stdio_backend_starts_its_image() {
    let h = harness();
    let backend = h.create("Local", &stdio_config());
    assert_eq!(backend.image.as_deref(), Some("example/agent:1"));
    assert_eq!(backend.env_vars, vec!["MODE=test"]);
    match &h.connector.opens()[0].0 {
        AcpEndpoint::Stdio { spec } => {
            assert_eq!(spec.image, "example/agent:1");
            assert_eq!(spec.command, vec!["agent", "--acp"]);
            assert_eq!(spec.env_vars, vec!["MODE=test"]);
        }
        other => panic!("not a stdio endpoint: {other:?}"),
    }
    h.connector.script(AgentScript::OpenFails(TransportError::ImageUnavailable(
        "pull access denied".into(),
    )));
    assert_eq!(
        verify_impl(&h.store, &h.backends, None, Some("Other"), &stdio_config()),
        Err("image_unavailable:pull access denied".into())
    );
}

// PAB-FR-CNTI / PAB-FR-RLOE: an agent of another version, and each transport
// failure, has its own typed error.
#[test]
fn each_acp_failure_is_typed() {
    let h = harness();
    h.connector.script(AgentScript::Answer(json!({ "protocolVersion": 2 })));
    assert_eq!(
        verify_impl(&h.store, &h.backends, None, Some("A"), &ws_config()),
        Err(ERR_PROTOCOL_VERSION_UNSUPPORTED.into())
    );
    for (error, code) in [
        (TransportError::Unreachable, ERR_UNREACHABLE.to_string()),
        (TransportError::TimedOut, ERR_TIMED_OUT.to_string()),
        (TransportError::Rejected, ERR_REJECTED.to_string()),
        (
            TransportError::Tls(crate::tls::TlsFailure::new(
                "acp.example",
                crate::tls::TlsCause::UnknownIssuer,
            )),
            "tls_untrusted:unknown_issuer:acp.example".to_string(),
        ),
    ] {
        h.connector.script(AgentScript::OpenFails(error));
        assert_eq!(verify_impl(&h.store, &h.backends, None, Some("A"), &ws_config()), Err(code));
    }
    assert!(h.records().is_empty());
}

// PAB-FR-QXIR / PAB-FR-AXLN / PAB-FR-OQZB: a backend keeps its protocol; a
// config of the other protocol for a known id is refused.
#[test]
fn a_backend_keeps_its_protocol() {
    let h = harness();
    let created = h.create("A", &ws_config());
    assert_eq!(
        verify_impl(&h.store, &h.backends, Some(&created.id), None, &a2a_config(None)),
        Err(ERR_WRONG_CONFIG_KIND.into())
    );
    assert_eq!(
        verify_impl(&h.store, &h.backends, Some("pab-missing"), None, &ws_config()),
        Err(ERR_NOT_FOUND.into())
    );
}

// PAB-FR-WMQE: a card whose requirements the auth kind does not satisfy
// stores the warning and still serves.
#[test]
fn a_mismatched_card_verifies_with_the_warning() {
    let h = harness();
    let backend = h.create("A", &a2a_config(None));
    assert_eq!(backend.warnings, vec![WARNING_AUTH_SCHEME_MISMATCH]);
    let settings = ProtocolBackendSettings {
        stages: Some(Stages {
            work: Some(StageBinding { skill_id: Some("code".into()) }),
            review: None,
        }),
        ..ProtocolBackendSettings::default()
    };
    let bound = update_settings_impl(&h.store, &h.backends, &backend.id, &settings).unwrap();
    assert!(bound.suitability.work.serves);
}

trait WithBearer {
    fn with_bearer(self, secret: Option<&str>) -> Self;
}

impl WithBearer for ProtocolBackendConfig {
    /// A `bearer` config with this secret, or with none to keep the stored one.
    fn with_bearer(mut self, secret: Option<&str>) -> Self {
        self.auth = ConfigAuth { kind: AUTH_BEARER.into(), secret: secret.map(str::to_string) };
        self
    }
}
