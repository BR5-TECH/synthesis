//! The vendor descriptors this module knows (`AIC-agentic-integration-config.md` AIC-FR-01).

use super::*;
use crate::tools::agent_exec::cli_agents::{self, mistral_vibe};

// ---------------------------------------------------------------------------
// Vendor descriptors (AIC-FR-01)
// ---------------------------------------------------------------------------

/// Everything the application knows about a vendor before the author touches
/// anything (AIC-FR-01). Application data, not author input: no command here
/// edits any of it.
#[derive(Clone, Debug)]
pub struct AgenticVendor {
    pub vendor: &'static str,
    pub display_name: &'static str,
    /// What detection looks for on `PATH` and in conventional locations.
    pub executable_names: &'static [&'static str],
    /// Passed to the binary to make it say what it is (AIC-FR-04).
    pub version_args: &'static [&'static str],
    /// Lowercase substrings that identify the vendor in a version
    /// banner (AIC-FR-05).
    pub identity_markers: &'static [&'static str],
    /// How to ask this installation which models it offers, when the
    /// vendor has such a subcommand at all (AIC-FR-08). `None` means the probe
    /// is unsupported and the bundled catalog is used.
    pub model_probe: Option<ModelProbe>,
    /// The credential that the vendor holds here (AIC-FR-20, AIC-FR-25).
    pub credential: CredentialKind,
    /// The bundled fallback list (AIC-FR-08). May be empty.
    pub model_catalog: &'static [(&'static str, &'static str)],
    /// AIC-FR-09 / AIC-FR-SFMS: the effort ladder each bundled model declares.
    /// A model with no entry here carries no ladder, and the vendor list
    /// applies to it. Empty for Claude Code and OpenCode.
    pub model_ladders: &'static [ModelLadder],
    /// Fixed per vendor (AIC-FR-09). May be empty, which is what renders no
    /// effort selector at all (`../ui/AII-ai-integrations.md` AII-FR-24).
    pub reasoning_efforts: &'static [(&'static str, &'static str)],
    /// Where this vendor's own login state lives, for a vendor that
    /// authenticates through a directory rather than through a credential this
    /// module holds (AIC-FR-30). `None` for every vendor but Codex.
    pub config_mount: Option<CliConfigMount>,
}

/// AIC-FR-20: what a vendor's vault entry holds, where it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialKind {
    /// Claude Code: an OAuth token, or a gateway token in an entry of its own.
    ClaudeToken,
    /// Codex: an optional access token, passed in `env` (AIC-FR-KAVY).
    CodexToken { env: &'static str },
    /// Mistral Vibe: a required API key, passed in `env` (AIC-FR-YOOD).
    ApiKey { env: &'static str },
    /// OpenCode: nothing.
    None,
}

/// How a vendor lists the models its installation offers (AIC-FR-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelProbe {
    /// The arguments print one model id per line (OpenCode).
    Lines(&'static [&'static str]),
    /// AIC-FR-TBTH: the arguments print the Codex `{"models":[...]}` document.
    CodexCatalog(&'static [&'static str]),
}

/// AIC-FR-09: the effort ladder one bundled model declares, and its default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelLadder {
    pub model: &'static str,
    pub efforts: &'static [&'static str],
    pub default_effort: &'static str,
}

/// Where a CLI's own login directory is, and where its pinned container
/// expects to find it. Application data: the author supplies neither, and no
/// caller may substitute either (AIC-FR-30).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CliConfigMount {
    /// Resolved against the machine user's home directory.
    pub host_home_relative: &'static str,
    /// The absolute path inside the container. Must match the home directory of
    /// the non-root user the vendor image declares
    /// (`../infra/AVI-agent-vendor-images.md` AVI-FR-03).
    pub container_target: &'static str,
}

/// AIC-FR-10 / AIC-FR-TGJV: the closed set of turn kinds an override may be
/// held against: `work`, `review`, `semantic_rebase`, `pr_maintenance`,
/// and `drift_check`.
///
/// They are the selection keys of `crate::implementation_agents::TurnKind`, which
/// is where a turn's kind is decided; this module only holds a selection against
/// one.
///
/// AIC-FR-QVWX: an override stored under a kind outside this set is dropped on
/// read, exactly as AIC-FR-11 drops a model the refreshed list no longer
/// offers, so a record written by an older build falls back rather than
/// resolving a kind this build cannot dispatch.
pub(super) const TURN_KINDS: &[&str] =
    &["work", "review", "semantic_rebase", "pr_maintenance", "drift_check"];

/// AIC-FR-QVWX: the overrides whose turn kind this build still offers.
pub(super) fn offered_kinds_only(
    stored: &std::collections::BTreeMap<String, String>,
) -> std::collections::BTreeMap<String, String> {
    stored
        .iter()
        .filter(|(kind, _)| TURN_KINDS.contains(&kind.as_str()))
        .map(|(kind, value)| (kind.clone(), value.clone()))
        .collect()
}

/// AIC-FR-09: the five levels Claude Code's pinned CLI accepts, as
/// `../infra/CCP-claude-code-cli-protocol.md` CCP-FR-05 states them.
///
/// Declaring fewer would put a level the executor can generate and the CLI would
/// honour beyond the author's reach — a setting nobody can choose and nothing
/// reports as missing.
pub(super) const EFFORTS_CLAUDE_CODE: &[(&str, &str)] = &[
    ("low", "Low"),
    ("medium", "Medium"),
    ("high", "High"),
    ("xhigh", "Extra high"),
    ("max", "Max"),
];

/// AIC-FR-09: the six levels the pinned Codex CLI accepts
/// (`../infra/CDX-codex-cli-protocol.md` CDX-FR-SDOV). Each model offers a part
/// of this list (AIC-FR-SFMS); the list is also where each level's label comes
/// from.
pub(super) const EFFORTS_CODEX: &[(&str, &str)] = &[
    ("low", "Low"),
    ("medium", "Medium"),
    ("high", "High"),
    ("xhigh", "Extra high"),
    ("max", "Max"),
    ("ultra", "Ultra"),
];

const CODEX_LADDER_FULL: &[&str] = &["low", "medium", "high", "xhigh", "max", "ultra"];
const CODEX_LADDER_NO_ULTRA: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const CODEX_LADDER_TO_XHIGH: &[&str] = &["low", "medium", "high", "xhigh"];

/// AIC-FR-09: the ladder of each bundled Codex model, as `codex-cli 0.172.0`
/// lists it (`AIC-agentic-integrations.md`, "The Codex model catalog").
///
/// The CLI accepts a level a model does not declare and reports no error
/// (CDX-FR-OOCJ), so this list is the only thing that keeps such a level out
/// of a run when the probe cannot answer.
const CODEX_LADDERS: &[ModelLadder] = &[
    ModelLadder { model: "gpt-6.2-sol", efforts: CODEX_LADDER_FULL, default_effort: "low" },
    ModelLadder { model: "gpt-6.2-astra", efforts: CODEX_LADDER_FULL, default_effort: "low" },
    ModelLadder { model: "gpt-6-astra", efforts: CODEX_LADDER_FULL, default_effort: "low" },
    ModelLadder { model: "gpt-6.1-sol", efforts: CODEX_LADDER_FULL, default_effort: "low" },
    ModelLadder { model: "gpt-6.1-terra", efforts: CODEX_LADDER_FULL, default_effort: "low" },
    ModelLadder { model: "gpt-6-sol", efforts: CODEX_LADDER_FULL, default_effort: "medium" },
    ModelLadder { model: "gpt-6-luna", efforts: CODEX_LADDER_NO_ULTRA, default_effort: "medium" },
    ModelLadder { model: "gpt-5.6-sol", efforts: CODEX_LADDER_FULL, default_effort: "low" },
    ModelLadder { model: "gpt-5.6-terra", efforts: CODEX_LADDER_FULL, default_effort: "medium" },
    ModelLadder { model: "gpt-5.6-luna", efforts: CODEX_LADDER_NO_ULTRA, default_effort: "medium" },
    ModelLadder { model: "gpt-5.5", efforts: CODEX_LADDER_TO_XHIGH, default_effort: "medium" },
];

/// The ladder of each Mistral Vibe model
/// (`../infra/MVC-mistral-vibe-cli-protocol.md`, "Models"). The CLI sends a level
/// that a model does not have to the API as it is (MVC-FR-EPOU).
const MISTRAL_VIBE_LADDERS: &[ModelLadder] = &[
    ModelLadder {
        model: "mistral-large-4-0",
        efforts: &["low", "medium", "high"],
        default_effort: "high",
    },
    ModelLadder {
        model: "mistral-5-flash",
        efforts: &["low", "high", "max"],
        default_effort: "high",
    },
];

/// The supported vendors, in the stable order `list_agentic_integrations`
/// returns them (AIC-FR-01, AIC-FR-02).
///
/// The catalogs and effort levels below are the *bundled fallback* — the thing a
/// probe replaces when a backend can enumerate its own models (AIC-FR-08). They
/// are the one part of this module that tracks a moving external target, so they
/// are grouped here rather than scattered.
pub const VENDORS: &[AgenticVendor] = &[
    AgenticVendor {
        vendor: cli_agents::claude_code::FACTS.id,
        display_name: cli_agents::claude_code::FACTS.display_name,
        executable_names: &[cli_agents::claude_code::FACTS.executable],
        version_args: &["--version"],
        identity_markers: &["claude"],
        // Claude Code has no model-enumeration subcommand, so the catalog is
        // authoritative for it rather than a fallback.
        model_probe: None,
        // AIC-FR-26: the one CLI vendor that holds a credential. It is expected
        // to run in an isolated container with no session of its own, so the
        // OAuth token is what makes the integration usable at all.
        credential: CredentialKind::ClaudeToken,
        model_catalog: &[("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku")],
        model_ladders: &[],
        reasoning_efforts: EFFORTS_CLAUDE_CODE,
        config_mount: None,
    },
    AgenticVendor {
        vendor: cli_agents::codex::FACTS.id,
        display_name: cli_agents::codex::FACTS.display_name,
        executable_names: &[cli_agents::codex::FACTS.executable],
        version_args: &["--version"],
        identity_markers: &["codex"],
        // AIC-FR-TBTH: the installation's own catalog, as JSON. It answers
        // with no login at all (`../infra/CDX-codex-cli-protocol.md`
        // CDX-FR-BQNL), so the probe carries no credential.
        model_probe: Some(ModelProbe::CodexCatalog(&["debug", "models"])),
        // AIC-FR-25: the access token is optional, so it is not "required".
        credential: CredentialKind::CodexToken { env: CODEX_ACCESS_TOKEN_ENV },
        model_catalog: &[
            ("gpt-6.2-sol", "GPT-6.2-Sol"),
            ("gpt-6.2-astra", "GPT-6.2-Astra"),
            ("gpt-6-astra", "GPT-6-Astra"),
            ("gpt-6.1-sol", "GPT-6.1-Sol"),
            ("gpt-6.1-terra", "GPT-6.1 Terra"),
            ("gpt-6-sol", "GPT-6-Sol"),
            ("gpt-6-luna", "GPT-6-Luna"),
            ("gpt-5.6-sol", "GPT-5.6-Sol"),
            ("gpt-5.6-terra", "GPT-5.6-Terra"),
            ("gpt-5.6-luna", "GPT-5.6-Luna"),
            ("gpt-5.5", "GPT-5.5"),
        ],
        model_ladders: CODEX_LADDERS,
        reasoning_efforts: EFFORTS_CODEX,
        config_mount: Some(CliConfigMount {
            host_home_relative: ".codex",
            container_target: "/home/agent/.codex",
        }),
    },
    AgenticVendor {
        vendor: mistral_vibe::FACTS.id,
        display_name: mistral_vibe::FACTS.display_name,
        executable_names: &[mistral_vibe::FACTS.executable],
        version_args: &["--version"],
        identity_markers: &["vibe"],
        // AIC-FR-GWAX: the CLI has no command that lists models.
        model_probe: None,
        credential: CredentialKind::ApiKey { env: mistral_vibe::API_KEY_ENV },
        model_catalog: mistral_vibe::MODELS,
        model_ladders: MISTRAL_VIBE_LADDERS,
        reasoning_efforts: mistral_vibe::EFFORT_LEVELS,
        config_mount: None,
    },
    AgenticVendor {
        vendor: cli_agents::OPENCODE_FACTS.id,
        display_name: cli_agents::OPENCODE_FACTS.display_name,
        executable_names: &[cli_agents::OPENCODE_FACTS.executable],
        version_args: &["--version"],
        identity_markers: &["opencode"],
        // OpenCode is provider-agnostic: which models exist depends entirely on
        // the author's configured providers, so the installation is the only
        // thing that can answer and there is nothing sensible to bundle.
        model_probe: Some(ModelProbe::Lines(&["models"])),
        credential: CredentialKind::None,
        model_catalog: &[],
        model_ladders: &[],
        reasoning_efforts: &[],
        config_mount: None,
    },
];

impl AgenticVendor {
    /// AIC-FR-26: does this vendor's configuration payload carry an OAuth token?
    /// Claude Code alone.
    pub fn requires_oauth_token(&self) -> bool {
        self.credential == CredentialKind::ClaudeToken
    }

    /// AIC-FR-25: whether the vendor cannot work without a credential held here.
    pub fn key_required(&self) -> bool {
        self.requires_oauth_token() || self.holds_api_key()
    }

    /// AIC-FR-GWAX: whether this vendor holds an API key. Mistral Vibe alone.
    pub fn holds_api_key(&self) -> bool {
        matches!(self.credential, CredentialKind::ApiKey { .. })
    }

    /// Whether this vendor can hold a credential in the vault at all, of any
    /// sort (AIC-FR-20). What decides whether `key_state` and `masked_hint` mean
    /// anything for its records (AIC-FR-25), and whether clearing it deletes a
    /// vault entry (AIC-FR-14).
    pub fn holds_credential(&self) -> bool {
        self.credential != CredentialKind::None
    }

    /// AIC-FR-UFYH: whether this vendor holds an optional access token, which
    /// it reads only in its `access_token` mode. Codex alone.
    pub fn holds_access_token(&self) -> bool {
        matches!(self.credential, CredentialKind::CodexToken { .. })
    }

    /// AIC-FR-32: whether an earlier keyring layout stored this vendor's
    /// credential. No earlier layout stored the Codex access token or an API key.
    pub fn had_legacy_credential(&self) -> bool {
        self.requires_oauth_token()
    }
}

/// Look up a vendor descriptor by id.
pub fn vendor_descriptor(vendor: &str) -> Option<&'static AgenticVendor> {
    VENDORS.iter().find(|v| v.vendor == vendor)
}

/// AIC-FR-08 / AIC-FR-09: the bundled list, each model carrying the ladder the
/// descriptor declares for it.
pub(super) fn catalog_models(descriptor: &AgenticVendor) -> Vec<ModelOption> {
    descriptor
        .model_catalog
        .iter()
        .map(|(id, label)| {
            let mut option = ModelOption::new(id, label);
            if let Some(ladder) = descriptor.model_ladders.iter().find(|l| l.model == *id) {
                option.reasoning = Some(ModelReasoning {
                    mandatory: true,
                    default_enabled: None,
                    supported_efforts: Some(ladder.efforts.iter().map(|e| e.to_string()).collect()),
                    default_effort: Some(ladder.default_effort.to_string()),
                });
            }
            option
        })
        .collect()
}

pub(super) fn declared_efforts(descriptor: &AgenticVendor) -> Vec<EffortOption> {
    descriptor.reasoning_efforts.iter().map(|(id, label)| EffortOption::new(id, label)).collect()
}
