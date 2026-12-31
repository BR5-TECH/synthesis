//! The pure rules of the registry: what a config may hold, what state a
//! record stands in, and which stage it serves (`PAB-protocol-agent-backends.md`).

use super::*;

/// PAB-FR-KQWT: a trimmed, non-empty name, unique without regard to case.
/// `except` is the id of the backend being renamed, whose own name is no clash.
pub fn check_name(
    records: &[ProtocolBackendRecord],
    name: &str,
    except: Option<&str>,
) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(ERR_NAME_EMPTY.into());
    }
    let lower = trimmed.to_lowercase();
    let taken = records
        .iter()
        .any(|r| Some(r.id.as_str()) != except && r.name.trim().to_lowercase() == lower);
    if taken {
        return Err(ERR_NAME_TAKEN.into());
    }
    Ok(trimmed.to_string())
}

/// Whether `host` is a loopback host.
fn is_loopback(host: &url::Host<&str>) -> bool {
    match host {
        url::Host::Domain(name) => name.eq_ignore_ascii_case("localhost"),
        url::Host::Ipv4(address) => address.is_loopback(),
        url::Host::Ipv6(address) => address.is_loopback(),
    }
}

/// PAB-FR-DHXN: the URL of a remote transport, trimmed, or the typed refusal.
///
/// A WebSocket backend takes `wss` or `ws`. The other remote transports take
/// `https` or `http`. The URL holds no user info, no query, and no fragment.
/// [`is_plain_remote`] tells a URL that is not encrypted.
pub fn check_url(raw: Option<&str>, transport: Transport) -> Result<String, String> {
    let trimmed = raw.map(str::trim).unwrap_or("");
    if trimmed.is_empty() {
        return Err(ERR_URL_EMPTY.into());
    }
    let parsed = url::Url::parse(trimmed).map_err(|_| ERR_URL_INVALID.to_string())?;
    let (secure, plain) = match transport {
        Transport::AcpWebsocket => ("wss", "ws"),
        _ => ("https", "http"),
    };
    parsed.host().ok_or(ERR_URL_INVALID)?;
    let scheme_ok = parsed.scheme() == secure || parsed.scheme() == plain;
    let clean = parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.query().is_none()
        && parsed.fragment().is_none();
    if !scheme_ok || !clean {
        return Err(ERR_URL_INVALID.into());
    }
    Ok(trimmed.to_string())
}

/// RMA-FR-JKFE, PAB-FR-XUEH: whether `url` sends its data, the token too, over
/// a network with no encryption: `http` or `ws` to a host that is not a
/// loopback host. `isPlainRemote` of the frontend is the same rule.
pub fn is_plain_remote(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url.trim()) else { return false };
    matches!(parsed.scheme(), "http" | "ws") && parsed.host().is_some_and(|h| !is_loopback(&h))
}

/// PAB-FR-TLAY: the longest bearer secret accepted, in bytes.
pub const BEARER_MAX_BYTES: usize = 16384;

/// PAB-FR-TLAY: a supplied bearer secret, trimmed, or `token_malformed`.
pub fn check_secret(raw: &str) -> Result<String, String> {
    let trimmed = crate::agentic::trim_codex_access_token(raw);
    let shaped = !trimmed.is_empty()
        && trimmed.len() <= BEARER_MAX_BYTES
        && !trimmed.chars().any(|c| crate::agentic::is_token_space(c) || c.is_control());
    if !shaped {
        return Err(ERR_TOKEN_MALFORMED.into());
    }
    Ok(trimmed.to_string())
}

/// The connection part of a config, checked and normalised. The secret is
/// not here: it is settled apart, because only a bearer config carries one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedConnection {
    pub protocol: Protocol,
    pub transport: Transport,
    pub url: Option<String>,
    pub image: Option<String>,
    pub command: Vec<String>,
    pub env_vars: Vec<String>,
    pub bearer: bool,
}

/// PAB-FR-MZRA to PAB-FR-ECTM: check every field of a config that needs no
/// vault and no network.
pub fn check_connection(config: &ProtocolBackendConfig) -> Result<CheckedConnection, String> {
    // PAB-FR-MZRA: a transport of the other protocol.
    if config.transport.protocol() != config.protocol {
        return Err(ERR_WRONG_CONFIG_KIND.into());
    }
    // PAB-FR-SJLE / PAB-FR-WFPG.
    let bearer = match config.auth.kind.as_str() {
        AUTH_NONE => false,
        AUTH_BEARER if config.transport.is_remote() => true,
        _ => return Err(ERR_AUTH_UNSUPPORTED.into()),
    };
    if !bearer && config.auth.secret.is_some() {
        return Err(ERR_WRONG_CONFIG_KIND.into());
    }
    let env_vars = config.env_vars.clone().unwrap_or_default();
    if config.transport.is_remote() {
        // PAB-FR-ECTM / PAB-FR-VCUB: the container fields belong to stdio.
        let has_command = config.command.as_ref().is_some_and(|c| !c.is_empty());
        let has_image = config.image.as_deref().is_some_and(|i| !i.trim().is_empty());
        if !env_vars.is_empty() || has_command || has_image {
            return Err(ERR_WRONG_CONFIG_KIND.into());
        }
        let url = check_url(config.url.as_deref(), config.transport)?;
        return Ok(CheckedConnection {
            protocol: config.protocol,
            transport: config.transport,
            url: Some(url),
            image: None,
            command: Vec::new(),
            env_vars,
            bearer,
        });
    }
    if config.url.as_deref().is_some_and(|u| !u.trim().is_empty()) {
        return Err(ERR_WRONG_CONFIG_KIND.into());
    }
    // PAB-FR-VCUB.
    let image = config.image.as_deref().map(str::trim).unwrap_or("");
    if image.is_empty() {
        return Err(ERR_IMAGE_EMPTY.into());
    }
    let command: Vec<String> = config.command.clone().unwrap_or_default();
    if command.is_empty() || command.iter().all(|arg| arg.trim().is_empty()) {
        return Err(ERR_COMMAND_EMPTY.into());
    }
    // PAB-FR-ECTM: the rules of AIC-FR-XTEZ and AIC-FR-SXVA.
    crate::agentic::validate_env_vars(&env_vars)?;
    Ok(CheckedConnection {
        protocol: config.protocol,
        transport: config.transport,
        url: None,
        image: Some(image.to_string()),
        command,
        env_vars,
        bearer,
    })
}

/// PAB-FR-ZOVN: a record's state. `key_present` is the vault's answer for its
/// bearer secret, `false` where the vault cannot answer.
pub fn state_of(record: &ProtocolBackendRecord, key_present: bool) -> BackendState {
    if !record.auth.is_known() {
        return BackendState::AuthUnsupported;
    }
    if record.verified_at.is_none() {
        return BackendState::Unverified;
    }
    if record.auth.is_bearer() && !key_present {
        return BackendState::KeyUnavailable;
    }
    BackendState::Verified
}

/// PAB-FR-FUAV / PAB-FR-UBFS: whether the record serves `stage`.
pub fn suitability_of(
    record: &ProtocolBackendRecord,
    state: BackendState,
    stage: &str,
) -> Suitability {
    let refuse = |cause| Suitability { serves: false, cause: Some(cause) };
    if state != BackendState::Verified {
        return refuse(SuitabilityCause::NotVerified);
    }
    let Some(binding) = record.stages.get(stage) else {
        return refuse(SuitabilityCause::StageNotBound);
    };
    if record.protocol == Protocol::A2a {
        let card = record.card.as_ref();
        let skill_known = binding
            .skill_id
            .as_deref()
            .is_some_and(|id| card.is_some_and(|c| c.skills.iter().any(|s| s.id == id)));
        if !skill_known {
            return refuse(SuitabilityCause::SkillMissing);
        }
        if !card.is_some_and(|c| c.streaming) {
            return refuse(SuitabilityCause::StreamingUnsupported);
        }
    }
    Suitability { serves: true, cause: None }
}

/// PAB-FR-ZOVN / PAB-FR-MYFC: the outbound record.
pub fn backend_from(record: &ProtocolBackendRecord, key_present: bool) -> ProtocolBackend {
    let state = state_of(record, key_present);
    let key_state = match (record.auth.is_bearer(), key_present) {
        (false, _) => KeyState::Unset,
        (true, true) => KeyState::Set,
        (true, false) => KeyState::Unavailable,
    };
    ProtocolBackend {
        id: record.id.clone(),
        name: record.name.clone(),
        protocol: record.protocol,
        transport: record.transport,
        url: record.url.clone(),
        image: record.image.clone(),
        command: record.command.clone(),
        env_vars: record.env_vars.clone(),
        auth: AuthKind { kind: record.auth.kind.clone() },
        key_state,
        masked_hint: if record.auth.is_bearer() { record.masked_hint.clone() } else { None },
        code_exchange: record.code_exchange,
        workspace_image: record.workspace_image.clone(),
        permission_policy: record.permission_policy,
        stages: record.stages.clone(),
        suitability: StageSuitability {
            work: suitability_of(record, state, "work"),
            review: suitability_of(record, state, "review"),
        },
        state,
        warnings: record.warnings.clone(),
        verified_at: record.verified_at.clone(),
        card: record.card.clone(),
        agent: record.agent.clone(),
    }
}

/// PAB-FR-HRAT: every bearer secret's presence, asked of the vault once. A
/// vault that cannot answer reads as no secret at all.
pub fn bearer_presence(
    secrets: &dyn SecretStore,
    records: &[ProtocolBackendRecord],
) -> crate::ai_shared::KeyPresence {
    let ids: Vec<&str> =
        records.iter().filter(|r| r.auth.is_bearer()).map(|r| r.id.as_str()).collect();
    if ids.is_empty() {
        return crate::ai_shared::KeyPresence::from_pairs(std::iter::empty());
    }
    crate::ai_shared::KeyPresence::resolve(secrets, &ids)
}

/// PAB-FR-HRAT: the outbound records, ordered by name.
pub fn backends_from(
    records: &[ProtocolBackendRecord],
    presence: &crate::ai_shared::KeyPresence,
) -> Vec<ProtocolBackend> {
    let mut backends: Vec<ProtocolBackend> =
        records.iter().map(|r| backend_from(r, presence.has(&r.id))).collect();
    backends.sort_by(|a, b| {
        a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id))
    });
    backends
}

/// PAB-FR-GKMY / PAB-FR-ZBRD: check the stage bindings of a settings change.
/// An `a2a` binding names a skill of the stored card; an `acp` binding holds
/// no skill.
pub fn check_stages(record: &ProtocolBackendRecord, stages: &Stages) -> Result<Stages, String> {
    let check = |binding: &Option<StageBinding>| -> Result<Option<StageBinding>, String> {
        let Some(binding) = binding else {
            return Ok(None);
        };
        match record.protocol {
            Protocol::Acp => Ok(Some(StageBinding { skill_id: None })),
            Protocol::A2a => {
                let id = binding.skill_id.as_deref().ok_or(ERR_UNKNOWN_SKILL)?;
                let known =
                    record.card.as_ref().is_some_and(|c| c.skills.iter().any(|s| s.id == id));
                if !known {
                    return Err(ERR_UNKNOWN_SKILL.into());
                }
                Ok(Some(StageBinding { skill_id: Some(id.to_string()) }))
            }
        }
    };
    Ok(Stages { work: check(&stages.work)?, review: check(&stages.review)? })
}

/// A fresh, opaque, never-reused backend id (PAB-FR-KQWT). It is also a vault
/// key, so reuse would give a new backend the secret of an old one.
pub fn new_backend_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("pab-{nanos:x}-{seq:x}")
}
