//! The run start checks of a stage that names a protocol agent backend
//! (GSU-FR-LWDT, GSU-FR-DWFQ, GSU-FR-BOZQ, GSU-FR-SQRC).

use super::*;
use crate::agent_protocols::{
    CodeExchange, NoSecrets, Protocol, ProtocolBackendRecord, ProtocolBackends, StageBinding,
    Stages, Transport,
};

impl Fixture {
    /// Make the protocol backends readable, with `records` in the registry.
    /// They hold no bearer secret, so each one uses `none`.
    pub(super) fn protocol_backends(&self, records: Vec<ProtocolBackendRecord>) {
        self.app.manage(ProtocolBackends::new(
            std::sync::Arc::new(NoSecrets),
            Box::new(UnreachableCards),
            Box::new(|_: &crate::global_settings::GlobalSettingsStore| -> Box<dyn crate::protocol_exec::acp::connect::AcpConnector> {
                Box::new(crate::protocol_exec::acp::connect::TransportConnector {
                    launcher: crate::protocol_exec::acp::container::production_launcher(
                        &crate::global_settings::GlobalSettingsStore::in_memory(),
                    ),
                })
            }),
        ));
        let store = self.app.state::<crate::global_settings::GlobalSettingsStore>();
        store.save_protocol_registry(records).expect("a registry");
    }

    fn name_backend(&self, stage: &str, id: &str) {
        let store = self.app.state::<crate::global_settings::GlobalSettingsStore>();
        let key = super::super::queue::project_key(&self.app);
        store
            .save_agentic_stage_override(&key, stage, Some(&format!("protocol:{id}")))
            .expect("a stage override");
    }

    pub(super) fn add_origin(&self, url: &str) {
        let repo = git2::Repository::open(self.root()).expect("a repository");
        repo.remote("origin", url).expect("a remote");
    }
}

struct UnreachableCards;

impl crate::agent_protocols::CardFetcher for UnreachableCards {
    fn fetch(
        &self,
        _url: &str,
        _bearer: Option<&str>,
        _timeout: std::time::Duration,
    ) -> Result<String, String> {
        Err("unreachable".into())
    }
}

/// A verified ACP backend that serves `work`.
fn acp_backend(id: &str, transport: Transport, exchange: CodeExchange) -> ProtocolBackendRecord {
    ProtocolBackendRecord {
        id: id.into(),
        name: id.into(),
        protocol: Protocol::Acp,
        transport,
        url: (transport != Transport::AcpStdio).then(|| "wss://acp.example/ws".to_string()),
        image: (transport == Transport::AcpStdio).then(|| "example/agent:1".to_string()),
        command: if transport == Transport::AcpStdio { vec!["agent".into()] } else { Vec::new() },
        code_exchange: exchange,
        verified_at: Some("2026-12-18T10:00:00Z".into()),
        stages: Stages { work: Some(StageBinding::default()), review: None },
        ..ProtocolBackendRecord::default()
    }
}

// GSU-FR-LWDT: a stage on a verified backend that serves it needs no vendor
// image of its own.
#[test]
fn a_stage_on_a_serving_backend_passes_without_an_image() {
    let fx = Fixture::new();
    fx.allow_execution();
    fx.protocol_backends(vec![acp_backend(
        "pab-1",
        Transport::AcpWebsocket,
        CodeExchange::ServedWorkspace,
    )]);
    fx.name_backend("work", "pab-1");
    assert_eq!(crate::graduation::image_preflight(&fx.app), Ok(()));
}

// GSU-FR-LWDT / GSU-FR-BOZQ: a backend that is not verified, one that does not
// serve the stage, and one the registry does not hold refuse the start with
// the code, the stage, and the backend.
#[test]
fn a_backend_that_cannot_run_the_stage_refuses_the_start() {
    let fx = Fixture::new();
    fx.allow_execution();
    let mut unverified =
        acp_backend("pab-new", Transport::AcpWebsocket, CodeExchange::ServedWorkspace);
    unverified.verified_at = None;
    fx.protocol_backends(vec![
        unverified,
        acp_backend("pab-work", Transport::AcpWebsocket, CodeExchange::ServedWorkspace),
    ]);
    fx.name_backend("work", "pab-new");
    assert_eq!(
        crate::graduation::image_preflight(&fx.app),
        Err("backend_not_verified:work:pab-new".to_string())
    );
    fx.name_backend("work", "pab-work");
    fx.name_backend("review", "pab-work");
    assert_eq!(
        crate::graduation::image_preflight(&fx.app),
        Err("stage_not_served:review:pab-work".to_string())
    );
    fx.name_backend("review", "pab-gone");
    assert_eq!(
        crate::graduation::image_preflight(&fx.app),
        Err("backend_not_verified:review:pab-gone".to_string())
    );
}

// GSU-FR-BOZQ: an `acp_stdio` backend with an empty image refuses the start.
#[test]
fn a_stdio_backend_without_an_image_refuses_the_start() {
    let fx = Fixture::new();
    fx.allow_execution();
    let mut stdio = acp_backend("pab-local", Transport::AcpStdio, CodeExchange::ServedWorkspace);
    stdio.image = Some("  ".into());
    fx.protocol_backends(vec![stdio]);
    fx.name_backend("work", "pab-local");
    assert_eq!(
        crate::graduation::image_preflight(&fx.app),
        Err("image_empty:work:pab-local".to_string())
    );
}

// GSU-FR-DWFQ / GBX-FR-QOAP: a `git_branch` backend needs a GitHub `origin`
// remote, and then a token for its host.
#[test]
fn a_git_branch_backend_needs_a_github_origin_and_a_token() {
    let fx = Fixture::new();
    fx.allow_execution();
    fx.protocol_backends(vec![acp_backend(
        "pab-git",
        Transport::AcpWebsocket,
        CodeExchange::GitBranch,
    )]);
    fx.name_backend("work", "pab-git");
    assert_eq!(
        crate::graduation::image_preflight(&fx.app),
        Err("exchange_no_remote:work:pab-git".to_string())
    );
    fx.add_origin("https://gitlab.example/acme/widgets.git");
    assert_eq!(
        crate::graduation::image_preflight(&fx.app),
        Err("exchange_no_remote:work:pab-git".to_string()),
        "an origin that is not on GitHub is no exchange remote"
    );
    let repo = git2::Repository::open(fx.root()).unwrap();
    repo.remote_set_url("origin", "https://github.com/acme/widgets.git").unwrap();
    assert_eq!(
        crate::graduation::image_preflight(&fx.app),
        Err("exchange_no_token:work:pab-git".to_string())
    );
}
