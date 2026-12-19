//! `update_protocol_backend_settings` (PAB-FR-KXGH, PAB-FR-GKMY, PAB-FR-HBOP,
//! PAB-FR-JVKC, PAB-FR-OWCZ, PAB-FR-QXIR).

use super::*;

fn bind(work: Option<&str>, review: Option<&str>) -> ProtocolBackendSettings {
    ProtocolBackendSettings {
        stages: Some(Stages {
            work: work.map(|s| StageBinding { skill_id: Some(s.into()) }),
            review: review.map(|s| StageBinding { skill_id: Some(s.into()) }),
        }),
        ..ProtocolBackendSettings::default()
    }
}

// PAB-FR-KXGH: the name, the stages, the policy, the code exchange, and the
// terminal image change at once, without a verification.
#[test]
fn every_setting_changes_at_once_without_a_verification() {
    let h = harness();
    let created = h.create("Coder", &ws_config());
    let opens = h.connector.opens().len();
    let settings = ProtocolBackendSettings {
        name: Some("  Renamed ".into()),
        stages: Some(Stages {
            work: Some(StageBinding::default()),
            review: Some(StageBinding::default()),
        }),
        permission_policy: Some(PermissionPolicy::AllowInScope),
        code_exchange: Some(CodeExchange::GitBranch),
        workspace_image: Some(" example/tools:2 ".into()),
    };
    let updated = update_settings_impl(&h.store, &h.backends, &created.id, &settings).unwrap();
    assert_eq!(updated.name, "Renamed");
    assert!(updated.suitability.work.serves && updated.suitability.review.serves);
    assert_eq!(updated.permission_policy, PermissionPolicy::AllowInScope);
    assert_eq!(updated.code_exchange, CodeExchange::GitBranch);
    assert_eq!(updated.workspace_image.as_deref(), Some("example/tools:2"));
    assert_eq!(h.connector.opens().len(), opens);
    assert_eq!(h.records()[0].name, "Renamed");
}

// PAB-FR-KXGH / PAB-FR-JVKC: a change of code exchange keeps the terminal
// image, and `""` clears it.
#[test]
fn a_code_exchange_change_keeps_the_image_and_empty_clears_it() {
    let h = harness();
    let created = h.create("Coder", &ws_config());
    let with_image = ProtocolBackendSettings {
        workspace_image: Some("example/tools:2".into()),
        ..ProtocolBackendSettings::default()
    };
    update_settings_impl(&h.store, &h.backends, &created.id, &with_image).unwrap();
    let exchange = ProtocolBackendSettings {
        code_exchange: Some(CodeExchange::GitBranch),
        ..ProtocolBackendSettings::default()
    };
    let switched = update_settings_impl(&h.store, &h.backends, &created.id, &exchange).unwrap();
    assert_eq!(switched.workspace_image.as_deref(), Some("example/tools:2"));
    let clear = ProtocolBackendSettings {
        workspace_image: Some(String::new()),
        ..ProtocolBackendSettings::default()
    };
    let cleared = update_settings_impl(&h.store, &h.backends, &created.id, &clear).unwrap();
    assert_eq!(cleared.workspace_image, None);
}

// PAB-FR-GKMY: an A2A binding names a skill of the stored card; any other
// skill is `unknown_skill` and stores nothing. An ACP binding holds no skill.
#[test]
fn a_stage_binding_names_a_skill_of_the_card() {
    let h = harness();
    let a2a = h.create("Remote", &a2a_config(Some(SECRET)));
    let bound =
        update_settings_impl(&h.store, &h.backends, &a2a.id, &bind(Some("code"), Some("review")))
            .unwrap();
    assert_eq!(bound.stages.work.unwrap().skill_id.as_deref(), Some("code"));
    assert!(bound.suitability.review.serves);
    let before = h.records();
    assert_eq!(
        update_settings_impl(&h.store, &h.backends, &a2a.id, &bind(Some("deploy"), None)),
        Err(ERR_UNKNOWN_SKILL.into())
    );
    assert_eq!(
        update_settings_impl(
            &h.store,
            &h.backends,
            &a2a.id,
            &bind(None, None).with_null_skill_work()
        ),
        Err(ERR_UNKNOWN_SKILL.into())
    );
    assert_eq!(h.records(), before);

    let acp = h.create("Local", &ws_config());
    let acp_bound =
        update_settings_impl(&h.store, &h.backends, &acp.id, &bind(Some("anything"), None))
            .unwrap();
    assert_eq!(acp_bound.stages.work.unwrap().skill_id, None);
}

// PAB-FR-HBOP / PAB-FR-JVKC: an A2A backend holds `git_branch` alone, and a
// terminal image belongs to a remote ACP backend.
#[test]
fn settings_of_the_wrong_kind_are_refused() {
    let h = harness();
    let a2a = h.create("Remote", &a2a_config(None));
    let served = ProtocolBackendSettings {
        code_exchange: Some(CodeExchange::ServedWorkspace),
        ..ProtocolBackendSettings::default()
    };
    assert_eq!(
        update_settings_impl(&h.store, &h.backends, &a2a.id, &served),
        Err(ERR_WRONG_CONFIG_KIND.into())
    );
    let image = ProtocolBackendSettings {
        workspace_image: Some("example/tools:2".into()),
        ..ProtocolBackendSettings::default()
    };
    assert_eq!(
        update_settings_impl(&h.store, &h.backends, &a2a.id, &image),
        Err(ERR_WRONG_CONFIG_KIND.into())
    );
    let stdio = h.create("Local", &stdio_config());
    assert_eq!(
        update_settings_impl(&h.store, &h.backends, &stdio.id, &image),
        Err(ERR_WRONG_CONFIG_KIND.into())
    );
}

// PAB-FR-KQWT / PAB-FR-KXGH: a refused name stores nothing, and an unknown
// id is `not_found`.
#[test]
fn a_refused_value_stores_nothing() {
    let h = harness();
    h.create("Coder", &ws_config());
    let other = h.create("Reviewer", &ws_config());
    let settings = ProtocolBackendSettings {
        name: Some("CODER".into()),
        permission_policy: Some(PermissionPolicy::AllowInScope),
        ..ProtocolBackendSettings::default()
    };
    let before = h.records();
    assert_eq!(
        update_settings_impl(&h.store, &h.backends, &other.id, &settings),
        Err(ERR_NAME_TAKEN.into())
    );
    assert_eq!(h.records(), before);
    assert_eq!(
        update_settings_impl(
            &h.store,
            &h.backends,
            "pab-missing",
            &ProtocolBackendSettings::default()
        ),
        Err(ERR_NOT_FOUND.into())
    );
}

// PAB-FR-QXIR: a stored auth kind this build does not know is kept, with its
// fields, across a settings write.
#[test]
fn an_unknown_auth_kind_survives_a_settings_write() {
    let h = harness();
    let created = h.create("Coder", &ws_config());
    let mut records = h.records();
    let mut auth = StoredAuth::of_kind("oauth_device");
    auth.other.insert("issuer".into(), toml::Value::String("https://id.example".into()));
    records[0].auth = auth.clone();
    h.store.save_protocol_registry(records).unwrap();
    let renamed =
        ProtocolBackendSettings { name: Some("New".into()), ..ProtocolBackendSettings::default() };
    let updated = update_settings_impl(&h.store, &h.backends, &created.id, &renamed).unwrap();
    assert_eq!(updated.state, BackendState::AuthUnsupported);
    assert_eq!(h.records()[0].auth, auth);
}

trait NullSkill {
    fn with_null_skill_work(self) -> Self;
}

impl NullSkill for ProtocolBackendSettings {
    /// A `work` binding with no skill, which an A2A backend refuses.
    fn with_null_skill_work(mut self) -> Self {
        self.stages = Some(Stages { work: Some(StageBinding { skill_id: None }), review: None });
        self
    }
}
