//! The served tools of a launch (`EAC-execute-agent-cli.md` EAC-FR-HRTK,
//! EAC-FR-MGZO, EAC-FR-QOWE, EAC-FR-AOOJ, EAC-FR-ZCNC, EAC-FR-PSOV,
//! EAC-FR-GPVY).
//!
//! A launch of a work, review, merge work, or merge review turn gets a grant
//! of the agent MCP endpoint, bound to milestone tools of its own. The grant
//! ends when the launch drops this value.

use std::sync::Arc;

use crate::agent_mcp::{self, LaunchGrant, ServedTools};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};
use crate::tools::author_tools::{AuthorDesk, LaunchTools};
use crate::tools::milestone_tool::{MilestoneState, MilestoneTools};
use crate::tools::pull_request_tools::{PullRequestDesk, PullRequestTools};

/// EAC contract surface: the host alias a Docker or dev container launch
/// reaches this machine by.
pub(super) const DOCKER_HOST_ALIAS: &str = "host.docker.internal";
/// EAC contract surface: the host alias a sandbox launch reaches this machine
/// by.
pub(super) const SANDBOX_HOST_ALIAS: &str = super::sandbox::gateway::HOST_ALIAS;

/// AME-FR-PHOG: the aliases that a launch reaches this machine by.
pub fn host_aliases() -> impl Iterator<Item = &'static str> {
    [DOCKER_HOST_ALIAS, SANDBOX_HOST_ALIAS].into_iter()
}

/// The served tools of one launch, while it runs.
pub(super) struct Served {
    /// EAC-FR-ZCNC: ends the grant when the launch drops it.
    grant: LaunchGrant,
    pub(super) tools: Arc<MilestoneTools>,
    /// EAC-FR-KQQR / EAC-FR-MSFR: the author channel, where the launch has one.
    pub(super) desk: Option<Arc<dyn AuthorDesk>>,
    /// EAC-FR-RUZC: whether the launch has the pull request tools.
    pull_requests: bool,
    /// EAC-FR-ELDP: the digest of the tool set.
    pub(super) digest: String,
    pub(super) port: u16,
}

/// EAC-FR-WKZD: the least tool timeout of a launch with the pull request tools.
const PULL_REQUEST_TIMEOUT_MS: u64 = 360_000;

impl Served {
    /// AME-FR-TPCE: the token, for the launch environment alone.
    pub(super) fn token(&self) -> &crate::agentic::SecretString {
        self.grant.token()
    }

    /// EAC-FR-QFQT: the vendor's MCP tool timeout, where the launch has the
    /// author tools.
    pub(super) fn tool_timeout(&self) -> Option<u64> {
        timeout_of(self.desk.as_ref().map(|desk| desk.question_wait()), self.pull_requests)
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
    longest_call_ms: Option<u64>,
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
        Desks {
            author: request.author_desk.clone(),
            pull_requests: request.pull_request_desk.clone(),
            longest_call: longest_call_ms.map(std::time::Duration::from_millis),
        },
    )?;
    // EAC-FR-OPPF: the wait ends before the CLI cancels its call.
    if let (Some(longest), Some(desk)) = (longest_call_ms, served.desk.as_ref()) {
        desk.limit_question_wait(longest_wait(longest));
    }
    add_token(sink, &served, env_names, env, masked_env);
    Some(served)
}

/// What the caller of a launch binds its served tools to.
#[derive(Default)]
struct Desks {
    author: Option<Arc<dyn AuthorDesk>>,
    pull_requests: Option<PullRequestDesk>,
    /// EAC-FR-OPPF: the limit of the CLI for one call.
    longest_call: Option<std::time::Duration>,
}

fn start<S>(
    sink: &S,
    attaches: bool,
    seed: Option<MilestoneState>,
    addressable: Vec<String>,
    desks: Desks,
) -> Option<Served>
where
    S: LogSink + Clone + Send + 'static,
{
    if !attaches {
        return None;
    }
    let Desks { author: desk, pull_requests, longest_call } = desks;
    let has_pull_requests = pull_requests.is_some();
    let started = agent_mcp::agent_mcp_endpoint().and_then(|endpoint| {
        let tools = Arc::new(MilestoneTools::new(seed, addressable));
        // EAC-FR-HRTK / EAC-FR-KQQR: the milestone tools, and the author
        // tools where the request carries a desk.
        let launch = Arc::new(LaunchTools {
            milestones: tools.clone(),
            desk: desk.clone(),
            // EAC-FR-RUZC: the pull request tools of the caller's desk.
            pull_requests: pull_requests.map(PullRequestTools::new),
            longest_call,
        });
        let digest = digest_of(&launch.definitions());
        let grant = endpoint.grant(launch)?;
        // RST-FR-PPUU: the desk learns that its tools reach the agent.
        if let Some(desk) = desk.as_ref() {
            desk.tools_attached();
        }
        Ok(Served {
            grant,
            tools,
            desk,
            pull_requests: has_pull_requests,
            digest,
            port: endpoint.port(),
        })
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

/// EAC-FR-QFQT, EAC-FR-WKZD: the timeout for a launch with this question wait,
/// where it has the author tools. A push must end inside its call.
fn timeout_of(question_wait: Option<std::time::Duration>, pull_requests: bool) -> Option<u64> {
    let asks = question_wait.map(tool_timeout_ms);
    match pull_requests {
        true => Some(asks.unwrap_or_default().max(PULL_REQUEST_TIMEOUT_MS)),
        false => asks,
    }
}

/// EAC-FR-ELDP: the first 16 hexadecimal characters of the SHA-256 of a tool set.
fn digest_of(definitions: &[serde_json::Value]) -> String {
    use sha2::{Digest, Sha256};
    let text = serde_json::to_vec(definitions).unwrap_or_default();
    Sha256::digest(text).iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}

/// EAC-FR-OPPF: how much earlier than the longest call of the CLI a wait ends.
const CALL_MARGIN_MS: u64 = 15_000;

/// EAC-FR-OPPF: the longest question wait of a CLI that holds a served call for
/// `longest_call_ms`.
fn longest_wait(longest_call_ms: u64) -> std::time::Duration {
    std::time::Duration::from_millis(longest_call_ms.saturating_sub(CALL_MARGIN_MS))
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
        let served = start(&Unpublished, true, None, Vec::new(), Desks::default())
            .expect("the endpoint runs");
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

    // EAC-FR-ELDP: the digest follows the tools of the launch and nothing else.
    #[test]
    fn the_digest_names_the_tool_set() {
        use crate::tools::pull_request_tools::{tests::a_desk, Access};
        let digest = |access: Option<Access>| {
            let pull_requests = access.map(|access| {
                let mut desk = a_desk();
                desk.binding.access = access;
                desk
            });
            let desks = Desks { pull_requests, ..Default::default() };
            start(&Unpublished, true, None, Vec::new(), desks).expect("it runs").digest
        };
        let all = [None, Some(Access::Read), Some(Access::Full)].map(digest);
        assert_eq!(all[2], digest(Some(Access::Full)), "the same tools, another launch");
        assert_eq!(all[2].len(), 16);
        assert!(all[0] != all[1] && all[1] != all[2] && all[0] != all[2]);
    }

    // EAC-FR-OPPF: the wait ends 15 seconds before the CLI cancels its call.
    #[test]
    fn the_longest_wait_ends_before_the_longest_call() {
        use std::time::Duration;
        assert_eq!(longest_wait(20_000), Duration::from_secs(5));
        assert_eq!(longest_wait(5_000), Duration::ZERO);
    }

    // EAC-FR-HRTK: a turn that attaches no served tools gets no grant.
    #[test]
    fn a_turn_without_served_tools_gets_no_grant() {
        assert!(start(&Unpublished, false, None, Vec::new(), Desks::default()).is_none());
    }

    // EAC-FR-RUZC: the endpoint serves the pull request tools of the desk to the
    // grant of the launch, and none where the launch has no desk.
    #[test]
    fn the_endpoint_serves_the_tools_of_the_desk() {
        use crate::tools::pull_request_tools::{tests::a_desk, Access};
        let names = |pull_requests: Option<PullRequestDesk>| -> Vec<String> {
            let desks = Desks { pull_requests, ..Default::default() };
            let served = start(&Unpublished, true, None, Vec::new(), desks).expect("it runs");
            let auth = format!("Bearer {}", served.token().expose());
            let body = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
            let (status, reply) = crate::agent_mcp::tests::post(served.port, Some(&auth), body);
            assert_eq!(status, 200, "{reply}");
            let reply = &reply[reply.find('{').expect("a body")..];
            let reply: serde_json::Value = serde_json::from_str(reply).expect("json");
            let tools = reply["result"]["tools"].as_array().expect("tools").clone();
            tools.iter().skip(2).map(|t| t["name"].as_str().unwrap().to_string()).collect()
        };
        let mut read = a_desk();
        read.binding.access = Access::Read;
        assert_eq!(names(None), Vec::<String>::new());
        assert_eq!(names(Some(read)), ["get_pull_request"]);
        assert_eq!(names(Some(a_desk())).len(), 4);
    }

    // EAC-FR-WKZD, EAC-FR-QFQT: the longer of the push and the question wait.
    #[test]
    fn the_tool_timeout_covers_a_push() {
        let ms = |wait: Option<u64>, pull_requests| {
            timeout_of(wait.map(std::time::Duration::from_secs), pull_requests)
        };
        assert_eq!(ms(None, false), None);
        assert_eq!(ms(None, true), Some(360_000));
        assert_eq!(ms(Some(0), true), Some(360_000));
        assert_eq!(ms(Some(0), false), Some(120_000));
        assert_eq!(ms(Some(1800), true), Some(1_920_000));
    }
}
