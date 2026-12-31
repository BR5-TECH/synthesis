//! The rules on a config that need no vault and no network (PAB-FR-KQWT to
//! PAB-FR-ECTM).

use super::*;

fn record(id: &str, name: &str) -> ProtocolBackendRecord {
    ProtocolBackendRecord { id: id.into(), name: name.into(), ..ProtocolBackendRecord::default() }
}

// PAB-FR-KQWT: a name is trimmed, not empty, and unique without regard to
// case; the backend being renamed does not clash with itself.
#[test]
fn a_name_is_trimmed_non_empty_and_unique_without_case() {
    let records = vec![record("a", "Remote Coder")];
    assert_eq!(check_name(&records, "  ", None), Err(ERR_NAME_EMPTY.into()));
    assert_eq!(check_name(&records, " remote coder ", None), Err(ERR_NAME_TAKEN.into()));
    assert_eq!(check_name(&records, "REMOTE CODER", Some("a")), Ok("REMOTE CODER".into()));
    assert_eq!(check_name(&records, "  Reviewer ", None), Ok("Reviewer".into()));
}

// PAB-FR-KQWT: each new id is fresh.
#[test]
fn each_backend_id_is_fresh() {
    let first = new_backend_id();
    let second = new_backend_id();
    assert_ne!(first, second);
    assert!(first.starts_with("pab-"));
}

// PAB-FR-MZRA: a transport of the other protocol is `wrong_config_kind`.
#[test]
fn a_transport_of_the_other_protocol_is_refused() {
    let mut config = ws_config();
    config.protocol = Protocol::A2a;
    assert_eq!(check_connection(&config), Err(ERR_WRONG_CONFIG_KIND.into()));
    let mut config = a2a_config(None);
    config.protocol = Protocol::Acp;
    assert_eq!(check_connection(&config), Err(ERR_WRONG_CONFIG_KIND.into()));
}

// PAB-FR-DHXN: the URL rules of every remote transport.
#[test]
fn the_url_of_a_remote_transport_follows_the_rules() {
    let http = Transport::A2aJsonrpc;
    let ws = Transport::AcpWebsocket;
    assert_eq!(check_url(None, http), Err(ERR_URL_EMPTY.into()));
    assert_eq!(check_url(Some("  "), Transport::AcpHttp), Err(ERR_URL_EMPTY.into()));
    assert_eq!(
        check_url(Some(" https://agent.example/a "), http),
        Ok("https://agent.example/a".into())
    );
    assert!(check_url(Some("http://agent.example:8080"), http).is_ok());
    assert!(check_url(Some("http://192.168.1.20"), Transport::AcpHttp).is_ok());
    assert!(check_url(Some("wss://acp.example/ws"), ws).is_ok());
    assert!(check_url(Some("ws://acp.example/ws"), ws).is_ok());
    for bad in [
        "https://user:pw@agent.example",
        "http://user@agent.example",
        "ws://acp.example/ws?token=x",
        "https://agent.example/?token=x",
        "https://agent.example/#part",
        "agent.example",
        "ftp://agent.example",
    ] {
        let transport = if bad.starts_with("ws") { ws } else { http };
        assert_eq!(check_url(Some(bad), transport), Err(ERR_URL_INVALID.into()), "{bad}");
    }
    for (other, transport) in [
        ("https://agent.example", ws),
        ("http://agent.example", ws),
        ("wss://acp.example", Transport::AcpHttp),
        ("ws://acp.example", Transport::AcpHttp),
    ] {
        assert_eq!(check_url(Some(other), transport), Err(ERR_URL_INVALID.into()), "{other}");
    }
}

// RMA-FR-JKFE: which address is not encrypted. The frontend reads the same
// cases, so its warning and the rules here agree.
#[test]
fn a_plain_address_of_another_computer_is_not_encrypted() {
    #[derive(serde::Deserialize)]
    struct Case {
        url: String,
        plain: bool,
    }
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../../../../src/plainHttp.cases.json")).unwrap();
    for case in cases {
        assert_eq!(is_plain_remote(&case.url), case.plain, "{:?}", case.url);
    }
}

// PAB-FR-VCUB: a stdio backend needs an image and a non-empty command.
#[test]
fn a_stdio_backend_needs_an_image_and_a_command() {
    let mut config = stdio_config();
    config.image = Some("  ".into());
    assert_eq!(check_connection(&config), Err(ERR_IMAGE_EMPTY.into()));
    let mut config = stdio_config();
    config.command = Some(Vec::new());
    assert_eq!(check_connection(&config), Err(ERR_COMMAND_EMPTY.into()));
    let mut config = stdio_config();
    config.command = Some(vec![" ".into()]);
    assert_eq!(check_connection(&config), Err(ERR_COMMAND_EMPTY.into()));
    let checked = check_connection(&stdio_config()).unwrap();
    assert_eq!(checked.image.as_deref(), Some("example/agent:1"));
    assert_eq!(checked.command, vec!["agent", "--acp"]);
}

// PAB-FR-SJLE / PAB-FR-WFPG: only `none` and `bearer` are known, and a stdio
// backend takes `none` alone.
#[test]
fn only_known_auth_kinds_are_accepted() {
    let mut config = ws_config();
    config.auth.kind = "oauth_device".into();
    assert_eq!(check_connection(&config), Err(ERR_AUTH_UNSUPPORTED.into()));
    let mut config = stdio_config();
    config.auth = ConfigAuth { kind: AUTH_BEARER.into(), secret: Some(SECRET.into()) };
    assert_eq!(check_connection(&config), Err(ERR_AUTH_UNSUPPORTED.into()));
    assert!(check_connection(&a2a_config(Some(SECRET))).unwrap().bearer);
}

// PAB-FR-ECTM: a remote backend holds no variables, and a stdio backend's
// variables follow AIC-FR-XTEZ.
#[test]
fn variables_belong_to_a_stdio_backend_and_follow_the_rules() {
    let mut config = ws_config();
    config.env_vars = Some(vec!["MODE=x".into()]);
    assert_eq!(check_connection(&config), Err(ERR_WRONG_CONFIG_KIND.into()));
    let mut config = a2a_config(None);
    config.image = Some("example/agent:1".into());
    assert_eq!(check_connection(&config), Err(ERR_WRONG_CONFIG_KIND.into()));
    let mut config = stdio_config();
    config.env_vars = Some(vec!["not a pair".into()]);
    assert!(check_connection(&config).unwrap_err().starts_with("env_var_invalid"));
    let mut config = stdio_config();
    config.env_vars = Some(vec!["DOCKER_HOST=x".into()]);
    assert!(check_connection(&config).unwrap_err().starts_with("env_var_reserved"));
    let mut config = stdio_config();
    config.url = Some("https://agent.example".into());
    assert_eq!(check_connection(&config), Err(ERR_WRONG_CONFIG_KIND.into()));
}

// PAB-FR-TLAY: a secret is trimmed; empty, too long, whitespace, or a control
// character is `token_malformed`.
#[test]
fn a_bearer_secret_is_trimmed_and_shaped() {
    assert_eq!(check_secret("  abc  "), Ok("abc".into()));
    assert_eq!(check_secret("   "), Err(ERR_TOKEN_MALFORMED.into()));
    assert_eq!(check_secret("a b"), Err(ERR_TOKEN_MALFORMED.into()));
    assert_eq!(check_secret("a\u{7}b"), Err(ERR_TOKEN_MALFORMED.into()));
    assert!(check_secret(&"x".repeat(BEARER_MAX_BYTES)).is_ok());
    assert_eq!(check_secret(&"x".repeat(BEARER_MAX_BYTES + 1)), Err(ERR_TOKEN_MALFORMED.into()));
}
