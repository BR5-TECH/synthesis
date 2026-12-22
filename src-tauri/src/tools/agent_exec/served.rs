//! The served tools of a launch (`EAC-execute-agent-cli.md` EAC-FR-HRTK,
//! EAC-FR-MGZO, EAC-FR-QOWE, EAC-FR-AOOJ, EAC-FR-ZCNC, EAC-FR-PSOV,
//! EAC-FR-GPVY).
//!
//! A launch of a work, review, merge work, or merge review turn gets a grant
//! of the agent MCP endpoint, bound to milestone tools of its own. The grant
//! ends when the launch drops this value.

use std::sync::Arc;

use crate::agent_mcp::{self, LaunchGrant};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};
use crate::tools::author_tools::{AuthorDesk, LaunchTools};
use crate::tools::milestone_tool::{MilestoneState, MilestoneTools};

/// EAC contract surface: the host alias a Docker or dev container launch
/// reaches this machine by.
pub(super) const DOCKER_HOST_ALIAS: &str = "host.docker.internal";
/// EAC contract surface: the host alias a sandbox launch reaches this machine
/// by.
pub(super) const SANDBOX_HOST_ALIAS: &str = super::sandbox::gateway::HOST_ALIAS;

/// The served tools of one launch, while it runs.
pub(super) struct Served {
    /// EAC-FR-ZCNC: ends the grant when the launch drops it.
    grant: LaunchGrant,
    pub(super) tools: Arc<MilestoneTools>,
    /// EAC-FR-KQQR / EAC-FR-MSFR: the author channel, where the launch has one.
    pub(super) desk: Option<Arc<dyn AuthorDesk>>,
    pub(super) port: u16,
}

impl Served {
    /// AME-FR-TPCE: the token, for the launch environment alone.
    pub(super) fn token(&self) -> &crate::agentic::SecretString {
        self.grant.token()
    }

    /// EAC-FR-QFQT: the vendor's MCP tool timeout, where the launch has the
    /// author tools.
    pub(super) fn tool_timeout(&self) -> Option<u64> {
        self.desk.as_ref().map(|desk| tool_timeout_ms(desk.question_wait()))
    }

    /// EAC-FR-MSFR: the clock of the waits of the launch, where it has a desk.
    pub(super) fn clock(&self) -> Option<&crate::tools::author_tools::WaitClock> {
        self.desk.as_ref().map(|desk| desk.clock())
    }

    /// EAC-FR-PSOV: the endpoint URL for a runtime that names this machine by
    /// `alias`.
    pub(super) fn url(&self, alias: &str) -> String {
        format!("http://{alias}:{}{}", self.port, agent_mcp::MCP_PATH)
    }

    /// EAC-FR-PSOV / EAC-FR-GPVY: the endpoint URL of a sandbox launch or of a
    /// Docker or dev container launch. A Docker launch on Linux gets the host
    /// gateway mapping, which Docker Engine needs for the alias.
    pub(super) fn wire(
        &self,
        sandboxed: bool,
        devcontainer: bool,
        extra_hosts: &mut Vec<String>,
    ) -> String {
        if sandboxed {
            return self.url(SANDBOX_HOST_ALIAS);
        }
        let mapping = super::descriptor::DOCKER_HOST_GATEWAY_MAPPING;
        if !devcontainer && docker_needs_host_mapping() && !extra_hosts.iter().any(|h| h == mapping)
        {
            extra_hosts.push(mapping.to_string());
        }
        self.url(DOCKER_HOST_ALIAS)
    }
}

/// EAC-FR-HRTK / EAC-FR-QOWE / EAC-FR-AOOJ: the served tools of a launch,
/// with their token added to the launch environment, or `None` where the turn
/// attaches none or the endpoint is not running.
pub(super) fn attach<S>(
    sink: &S,
    request: &super::AgentExecutionRequest,
    env_names: &mut Vec<String>,
    env: &mut std::collections::BTreeMap<String, crate::agentic::SecretString>,
    masked_env: &mut std::collections::BTreeSet<String>,
) -> Option<Served>
where
    S: LogSink + Clone + Send + 'static,
{
    let served = start(
        sink,
        request.turn_kind.announces_milestones(),
        request.milestone_seed.clone(),
        request.addressable_ids.clone(),
        request.author_desk.clone(),
    )?;
    add_token(sink, &served, env_names, env, masked_env);
    Some(served)
}

fn start<S>(
    sink: &S,
    attaches: bool,
    seed: Option<MilestoneState>,
    addressable: Vec<String>,
    desk: Option<Arc<dyn AuthorDesk>>,
) -> Option<Served>
where
    S: LogSink + Clone + Send + 'static,
{
    if !attaches {
        return None;
    }
    let started = agent_mcp::agent_mcp_endpoint().and_then(|endpoint| {
        let tools = Arc::new(MilestoneTools::new(seed, addressable));
        // EAC-FR-HRTK / EAC-FR-KQQR: the milestone tools, and the author
        // tools where the request carries a desk.
        let launch = Arc::new(LaunchTools { milestones: tools.clone(), desk: desk.clone() });
        let grant = endpoint.grant(launch)?;
        // RST-FR-PPUU: the desk learns that its tools reach the agent.
        if let Some(desk) = desk.as_ref() {
            desk.tools_attached();
        }
        Ok(Served { grant, tools, desk, port: endpoint.port() })
    });
    match started {
        Ok(served) => Some(served),
        Err(unavailable) => {
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent launch attaches no milestone tools: the endpoint is not running",
                log_fields! { "cause" => unavailable.cause.as_str() },
            );
            None
        }
    }
}

/// EAC-FR-QFQT: the vendor's MCP tool timeout of a launch with the author
/// tools: the question wait plus 120 seconds.
pub(super) fn tool_timeout_ms(question_wait: std::time::Duration) -> u64 {
    u64::try_from(question_wait.as_millis()).unwrap_or(u64::MAX).saturating_add(120_000)
}

/// EAC-FR-GPVY: whether a Docker launch needs the host gateway mapping to
/// reach this machine. Docker Desktop resolves the alias by itself.
pub(super) fn docker_needs_host_mapping() -> bool {
    cfg!(target_os = "linux")
}

/// EAC-FR-AOOJ: the token reaches the launch environment by name, masked in
/// every record. A variable of the same name that the caller's environment
/// holds is not passed, with one `WARN` record that names it (EAC-FR-OWPP).
fn add_token<S>(
    sink: &S,
    served: &Served,
    env_names: &mut Vec<String>,
    env: &mut std::collections::BTreeMap<String, crate::agentic::SecretString>,
    masked_env: &mut std::collections::BTreeSet<String>,
) where
    S: LogSink + Clone + Send + 'static,
{
    let name = agent_mcp::TOKEN_ENV.to_string();
    if env_names.contains(&name) || env.contains_key(&name) {
        logging::log_warn(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent launch variable not passed because the executor sets it",
            log_fields! { "variables" => name.as_str() },
        );
        env_names.retain(|existing| existing != &name);
    }
    env_names.push(name.clone());
    env.insert(
        name.clone(),
        crate::agentic::SecretString::new(served.token().expose().to_string()),
    );
    masked_env.insert(name);
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::agentic::SecretString;
    use crate::logging::Unpublished;

    // EAC-FR-AOOJ, EAC-FR-OWPP: a caller variable of the token's name is not
    // passed; the token of the grant takes its place, named once and masked.
    #[test]
    fn the_token_replaces_a_caller_variable_of_its_name() {
        let served = start(&Unpublished, true, None, Vec::new(), None).expect("the endpoint runs");
        let name = agent_mcp::TOKEN_ENV.to_string();
        let mut names = vec!["A".to_string(), name.clone()];
        let mut env = BTreeMap::from([
            ("A".to_string(), SecretString::new("a".into())),
            (name.clone(), SecretString::new("caller-value".into())),
        ]);
        let mut masked = BTreeSet::new();
        add_token(&Unpublished, &served, &mut names, &mut env, &mut masked);
        assert_eq!(names.iter().filter(|n| **n == name).count(), 1);
        assert_eq!(env[&name].expose(), served.token().expose());
        assert!(masked.contains(&name));
    }

    // EAC-FR-QFQT: the tool timeout is the question wait plus 120 seconds.
    #[test]
    fn the_tool_timeout_is_the_question_wait_plus_two_minutes() {
        use std::time::Duration;
        assert_eq!(tool_timeout_ms(Duration::from_secs(1800)), 1_920_000);
        assert_eq!(tool_timeout_ms(Duration::ZERO), 120_000);
    }

    // EAC-FR-HRTK: a turn that attaches no served tools gets no grant.
    #[test]
    fn a_turn_without_served_tools_gets_no_grant() {
        assert!(start(&Unpublished, false, None, Vec::new(), None).is_none());
    }
}
