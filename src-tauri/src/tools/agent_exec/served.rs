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
    pub(super) port: u16,
}

impl Served {
    /// AME-FR-TPCE: the token, for the launch environment alone.
    pub(super) fn token(&self) -> &crate::agentic::SecretString {
        self.grant.token()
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
    )?;
    add_token(sink, &served, env_names, env, masked_env);
    Some(served)
}

fn start<S>(
    sink: &S,
    attaches: bool,
    seed: Option<MilestoneState>,
    addressable: Vec<String>,
) -> Option<Served>
where
    S: LogSink + Clone + Send + 'static,
{
    if !attaches {
        return None;
    }
    let started = agent_mcp::agent_mcp_endpoint().and_then(|endpoint| {
        let tools = Arc::new(MilestoneTools::new(seed, addressable));
        let grant = endpoint.grant(tools.clone())?;
        Ok(Served { grant, tools, port: endpoint.port() })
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
        let served = start(&Unpublished, true, None, Vec::new()).expect("the endpoint runs");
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

    // EAC-FR-HRTK: a turn that attaches no served tools gets no grant.
    #[test]
    fn a_turn_without_served_tools_gets_no_grant() {
        assert!(start(&Unpublished, false, None, Vec::new()).is_none());
    }
}
