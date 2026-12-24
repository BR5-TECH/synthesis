//! The AWS sign-in and its credentials against a fake IAM Identity Center.

use std::sync::{Arc, Mutex};

use base64::Engine as _;
use serde_json::{json, Value};
use sha2::Digest as _;

use super::fake_api::{serve, Seen};
use super::{FixedConnector, LocalMachine, MemorySecrets};
use crate::compute::aws::login::{checked, sign_in, Endpoints, Login};
use crate::compute::aws::AwsSettings;
use crate::compute::commands::{run_sign_in, save_provider};
use crate::compute::ledger::{EndReason, EndRequest, Ledger, MachineRecord};
use crate::compute::manager::ComputeManager;
use crate::compute::notices::{notices, NoticeKind};
use crate::compute::provider::{ComputeProvider, PriceQuote};
use crate::compute::registry::{ProviderInput, ProviderKind, ProviderRecord, Registry};
use crate::compute::size::DiskSize;
use crate::compute::{
    ComputeError, ERR_CANCELLED, ERR_LOGIN, ERR_PROVIDER_INVALID, ERR_PROVIDER_IN_USE,
    ERR_PROVISIONING_FAILED, ERR_TOKEN_REJECTED,
};
use crate::global_settings::GlobalSettingsStore;

const START: &str = "https://acme.awsapps.com/start";
const YEAR_2100_MS: u64 = 4_102_444_800_000;

fn endpoints(base: &str) -> Endpoints {
    Endpoints { oidc: base.to_string(), portal: base.to_string() }
}

/// The answers of a sign-in service that accepts everything.
fn accepts(call: &Seen) -> (u16, String) {
    let body = match call.line.split('?').next().unwrap() {
        "POST /client/register" => json!({ "clientId": "client", "clientSecret": "c-secret" }),
        "POST /token" => {
            json!({ "accessToken": "access", "expiresIn": 3600, "refreshToken": "refresh-1" })
        }
        "GET /assignment/accounts" if call.line.contains("next_token=more") => {
            json!({ "accountList": [{ "accountId": "111111111111", "accountName": "Build" }] })
        }
        "GET /assignment/accounts" => json!({
            "accountList": [{ "accountId": "222222222222", "accountName": "Prod" }],
            "nextToken": "more",
        }),
        "GET /assignment/roles" => {
            json!({ "roleList": [{ "roleName": "Reader" }, { "roleName": "Admin" }] })
        }
        "GET /federation/credentials" => role_credentials("AKID"),
        _ => return (404, "{}".to_string()),
    };
    (200, body.to_string())
}

pub(super) fn role_credentials(key: &str) -> Value {
    json!({ "roleCredentials": {
        "accessKeyId": key, "secretAccessKey": "s3cret", "sessionToken": "session",
        "expiration": YEAR_2100_MS,
    } })
}

/// The text of a saved login.
pub(super) fn stored() -> String {
    json!({
        "startUrl": START, "region": "us-east-1", "clientId": "client",
        "clientSecret": "c-secret", "refreshToken": "refresh-0",
    })
    .to_string()
}

pub(super) fn login(base: &str, secrets: Arc<MemorySecrets>) -> Login {
    secrets.0.lock().unwrap().insert("cp-aws".to_string(), stored());
    Login::open((secrets, "cp-aws".to_string()), Some(&stored()), Some(endpoints(base)))
}

fn query(url: &str) -> std::collections::HashMap<String, String> {
    url::Url::parse(url).unwrap().query_pairs().into_owned().collect()
}

/// A browser that goes to the redirect of the page with these parameters.
fn browser(
    parameters: &'static str,
    page: Arc<Mutex<String>>,
) -> impl FnOnce(&str) -> Result<(), ()> {
    move |url| {
        *page.lock().unwrap() = url.to_string();
        let asked = query(url);
        let target = format!("{}?state={}&{parameters}", asked["redirect_uri"], asked["state"]);
        std::thread::spawn(move || {
            crate::http::Request::get(&target, std::time::Duration::from_secs(20)).send().unwrap()
        });
        Ok(())
    }
}

fn manager_over(registry: Registry) -> ComputeManager {
    ComputeManager::new(
        Arc::new(Ledger::in_memory()),
        registry,
        Arc::new(MemorySecrets::default()),
        FixedConnector::new(LocalMachine::new(Vec::new())),
    )
}

// AWP-FR-BUQT, AWP-FR-AQWX, AWP-FR-RIIF: the sign-in proves its code with PKCE,
// and gives the accounts of each page and the roles.
#[tokio::test]
async fn a_sign_in_gives_the_accounts_and_the_roles() {
    let (base, seen) = serve(accepts);
    let manager = manager_over(Registry::new(Arc::new(MemorySecrets::default())));
    let page = Arc::new(Mutex::new(String::new()));

    let open = browser("code=the-code", page.clone());
    let view = run_sign_in(&manager, endpoints(&base), START, "eu-west-1", open).await.unwrap();

    let accounts: Vec<_> = view.accounts.iter().map(|a| (&*a.name, &*a.id)).collect();
    assert_eq!(accounts, [("Build", "111111111111"), ("Prod", "222222222222")]);
    let login = manager.registry.held_sign_in(&view.sign_in_id).unwrap();
    assert_eq!(login.origin(), (START.to_string(), "eu-west-1".to_string()));
    let roles = tokio::task::spawn_blocking(move || login.roles("111111111111")).await.unwrap();
    assert_eq!(roles.unwrap(), ["Admin", "Reader"]);

    let page = page.lock().unwrap().clone();
    assert!(page.starts_with(&format!("{base}/authorize?")), "{page}");
    let asked = query(&page);
    assert!(asked["redirect_uri"].ends_with("/oauth/callback"));
    assert_eq!((&*asked["code_challenge_method"], &*asked["response_type"]), ("S256", "code"));
    let calls = seen.lock().unwrap().clone();
    let body = |line: &str| -> Value {
        serde_json::from_str(&calls.iter().find(|c| c.line == line).unwrap().body).unwrap()
    };
    let register = body("POST /client/register");
    assert_eq!(register["redirectUris"], json!(["http://127.0.0.1/oauth/callback"]));
    assert_eq!(
        (&register["issuerUrl"], &register["clientType"]),
        (&json!(START), &json!("public"))
    );
    let token = body("POST /token");
    assert_eq!(
        (&token["code"], &token["redirectUri"]),
        (&json!("the-code"), &json!(asked["redirect_uri"]))
    );
    let verifier = token["codeVerifier"].as_str().unwrap();
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(sha2::Sha256::digest(verifier.as_bytes()));
    assert_eq!(asked["code_challenge"], challenge);
}

// AWP-FR-BUQT, AWP-FR-GDXT: a refused start URL, a refusal in the browser, a
// refused code, and a cancel each have their code.
#[tokio::test]
async fn a_sign_in_that_does_not_complete_says_why() {
    let refuses = |path: &'static str| {
        serve(move |call| match call.line.ends_with(path) {
            true => (400, json!({ "error": "invalid_request" }).to_string()),
            false => accepts(call),
        })
        .0
    };
    let page = Arc::new(Mutex::new(String::new()));
    for (name, base, redirect, code) in [
        ("start URL", refuses("/client/register"), "code=a", ERR_PROVIDER_INVALID),
        ("browser", refuses("/none"), "error=access_denied", ERR_LOGIN),
        ("code", refuses("/token"), "code=a", ERR_LOGIN),
    ] {
        let open = browser(redirect, page.clone());
        let ended = sign_in(endpoints(&base), START, "us-east-1", open).await;
        assert_eq!(ended.err().map(|error| error.code), Some(code), "{name}");
    }

    let manager = manager_over(Registry::new(Arc::new(MemorySecrets::default())));
    let cancel = |_: &str| {
        manager.registry.sign_ins.cancel();
        Ok(())
    };
    let base = refuses("/none");
    let ended = run_sign_in(&manager, endpoints(&base), START, "us-east-1", cancel).await;
    assert_eq!(ended.unwrap_err().code, ERR_CANCELLED);
    let waits = manager.registry.sign_ins.begin();
    manager.registry.sign_ins.begin();
    assert!(waits.is_cancelled(), "a new sign-in ends the one that waits");
}

// AWP-FR-GDXT, CPV-FR-KCEX: a sign-in that nobody approves ends.
#[tokio::test(start_paused = true)]
async fn a_sign_in_that_nobody_approves_ends() {
    let (base, _) = serve(accepts);
    let manager = manager_over(Registry::new(Arc::new(MemorySecrets::default())));
    let ended = run_sign_in(&manager, endpoints(&base), START, "us-east-1", |_| Ok(())).await;
    let error = ended.unwrap_err();
    assert_eq!(error.code, ERR_LOGIN);
    assert!(error.message.contains("5 minutes"), "{error}");
    assert!(!error.is_transient(), "CPV-FR-KCEX");
}

// AWP-FR-BUQT, AWP-FR-OWLF: what the author enters goes into the address of a
// host, so only a region and an https URL pass.
#[test]
fn the_start_url_and_the_region_are_checked() {
    for (url, region, expected) in [
        ("https://acme.awsapps.com/start/#/", "us-east-1", Some(START)),
        (" https://acme.awsapps.com/start ", " eu-central-1 ", Some(START)),
        ("http://acme.awsapps.com/start", "us-east-1", None),
        ("acme", "us-east-1", None),
        (START, "", None),
        (START, "evil.example/x", None),
        (START, "cn-north-1", None),
        (START, "us-gov-west-1", None),
    ] {
        let found = checked(url, region).ok().map(|(url, _)| url);
        assert_eq!(found.as_deref(), expected, "{url} {region}");
    }
}

// AWP-FR-SIIM, AWP-FR-QVEK, AWP-FR-NKZY: what a refresh and the portal answer,
// and what the author hears. The vault holds a new refresh token at once.
#[test]
fn a_login_is_refreshed_until_aws_refuses_it() {
    let token = |refresh: Option<&str>| {
        let mut body = json!({ "accessToken": "access", "expiresIn": 3600 });
        if let Some(refresh) = refresh {
            body["refreshToken"] = json!(refresh);
        }
        (200, body)
    };
    let refused = || (400, json!({ "error": "invalid_grant" }));
    // The answers of the token service and of the portal, the code, whether the
    // login is refused, and the refresh token in the vault after it.
    for (name, token, portal, code, is_refused, kept) in [
        ("a new refresh token", token(Some("refresh-1")), 200, None, false, "refresh-1"),
        ("no new refresh token", token(None), 200, None, false, "refresh-0"),
        ("a refused refresh", refused(), 200, Some(ERR_LOGIN), true, "refresh-0"),
        ("a proxy", (400, json!({})), 200, Some(ERR_PROVISIONING_FAILED), false, "refresh-0"),
        ("a fault", (500, json!({})), 200, Some(ERR_PROVISIONING_FAILED), false, "refresh-0"),
        (
            "too many calls",
            (429, json!({ "error": "slow_down" })),
            200,
            Some(ERR_PROVISIONING_FAILED),
            false,
            "refresh-0",
        ),
        ("no answer", (0, json!({})), 200, Some(ERR_PROVISIONING_FAILED), false, "refresh-0"),
        ("a refused token", token(None), 401, Some(ERR_LOGIN), true, "refresh-0"),
        ("no such role", token(None), 403, Some(ERR_TOKEN_REJECTED), false, "refresh-0"),
    ] {
        let (base, seen) = serve(move |call| match call.line.as_str() {
            "POST /token" => (token.0, token.1.to_string()),
            _ if portal != 200 => (portal, "{}".to_string()),
            _ => accepts(call),
        });
        let secrets = Arc::new(MemorySecrets::default());
        let login = login(&base, secrets.clone());
        let got = login.credentials("111111111111", "Admin");
        assert_eq!(got.as_ref().err().map(|error| error.code), code, "{name}");
        assert_eq!(login.is_refused(), is_refused, "{name}");
        let vault: Value = serde_json::from_str(&secrets.0.lock().unwrap()["cp-aws"]).unwrap();
        assert_eq!(vault["refreshToken"], kept, "{name}");
        let mut names: Vec<_> = vault.as_object().unwrap().keys().cloned().collect();
        names.sort();
        let expected = ["clientId", "clientSecret", "refreshToken", "region", "startUrl"];
        assert_eq!(names, expected, "{name}: no token that ends is stored");

        let asked = seen.lock().unwrap().len();
        let again = login.credentials("111111111111", "Admin");
        if got.is_ok() || is_refused {
            assert_eq!(seen.lock().unwrap().len(), asked, "{name}: nothing is asked again");
        }
        assert_eq!(again.err().map(|error| error.code), code, "{name}");
    }
}

// AWP-FR-SIIM, AWP-FR-QVEK: one refused access token is replaced, and a login
// with no refresh token needs a new sign-in.
#[test]
fn a_refused_access_token_is_replaced_one_time() {
    let mut refused = false;
    let (base, seen) = serve(move |call| match call.line.starts_with("GET ") && !refused {
        true => {
            refused = true;
            (401, "{}".to_string())
        }
        false => accepts(call),
    });
    let login = login(&base, Arc::new(MemorySecrets::default()));
    assert_eq!(login.credentials("111111111111", "Admin").unwrap().access_key, "AKID");
    assert!(!login.is_refused());
    let tokens = seen.lock().unwrap().iter().filter(|c| c.line == "POST /token").count();
    assert_eq!(tokens, 2);

    let mut text: Value = serde_json::from_str(&stored()).unwrap();
    text["refreshToken"] = Value::Null;
    let place = (Arc::new(MemorySecrets::default()) as _, "cp".to_string());
    let bare = Login::open(place, Some(&text.to_string()), Some(endpoints(&base)));
    assert_eq!(bare.roles("111111111111").unwrap_err().code, ERR_LOGIN);
    assert!(bare.is_refused());
}

// AWP-FR-SIIM: a token that ends in less than 5 minutes is replaced.
#[test]
fn an_access_token_that_ends_soon_is_replaced() {
    let (base, seen) = serve(|call| match call.line.as_str() {
        "POST /token" => (200, json!({ "accessToken": "a", "expiresIn": 299 }).to_string()),
        _ => accepts(call),
    });
    let login = login(&base, Arc::new(MemorySecrets::default()));
    login.roles("111111111111").unwrap();
    login.roles("111111111111").unwrap();
    let refreshes = seen.lock().unwrap().iter().filter(|c| c.line == "POST /token").count();
    assert_eq!(refreshes, 2);
}

fn input(id: Option<String>, sign_in_id: Option<String>) -> ProviderInput {
    ProviderInput {
        id,
        sign_in_id,
        label: "AWS".to_string(),
        kind: ProviderKind::Aws,
        aws: Some(AwsSettings {
            account_id: "111111111111".to_string(),
            account_name: "Build".to_string(),
            role_name: "Admin".to_string(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A completed sign-in that waits, with `refresh` as its refresh token.
fn signed_in(registry: &Registry, base: &str) -> String {
    let place = (Arc::new(MemorySecrets::default()) as _, "other".to_string());
    let login = Login::open(place, Some(&stored()), Some(endpoints(base)));
    registry.sign_ins.hold(Arc::new(login))
}

// AWP-FR-WXNB, AWP-FR-OWLF, AWP-FR-WQQT, CPV-FR-VALT, CPV-FR-SPND: a provider
// needs a completed sign-in. The vault alone holds it, the record holds the
// defaults, and a change of what the price is for ends the confirmation.
#[test]
fn a_provider_is_saved_with_its_sign_in() {
    let secrets = Arc::new(MemorySecrets::default());
    let registry = Registry::new(secrets.clone());
    let settings = GlobalSettingsStore::in_memory();
    assert_eq!(registry.save(&settings, input(None, None)).unwrap_err().code, ERR_PROVIDER_INVALID);
    let gone = registry.save(&settings, input(None, Some("gone".to_string())));
    assert_eq!(gone.unwrap_err().code, ERR_LOGIN);

    let sign_in = signed_in(&registry, "http://127.0.0.1:9");
    let saved = registry.save(&settings, input(None, Some(sign_in.clone()))).unwrap();
    let aws = saved.aws.clone().unwrap();
    assert_eq!((&*saved.location, &*saved.server_type), ("us-east-1", "m7i-flex.xlarge"));
    let gb = saved.disk.map(|disk| disk.gb);
    assert_eq!((&*saved.image, gb, &*aws.start_url), ("ubuntu-24.04", Some(80), START));
    assert!(secrets.0.lock().unwrap()[&saved.id].contains("refresh-0"));
    let record = serde_json::to_string(&registry.list(&settings).unwrap()).unwrap();
    assert!(!record.contains("refresh-0") && !record.contains("c-secret"), "{record}");
    assert!(registry.held_sign_in(&sign_in).is_err(), "a sign-in is used one time");
    // A new process reads the login from the vault, and each adapter shares it.
    let restarted = Registry::new(secrets.clone());
    assert!(restarted.adapter(&saved).is_ok());
    let opened = || -> Result<Login, ()> { panic!("the login is here already") };
    let shared = restarted.sign_ins.of(&saved.id, opened).unwrap();
    assert_eq!(shared.origin().0, START);
    let empty = Registry::new(Arc::new(MemorySecrets::default()));
    assert_eq!(empty.adapter(&saved).err().map(|error| error.code), None);
    assert!(empty.view(saved.clone()).login_required, "a login that is gone needs a new one");

    let price = PriceQuote { hourly: 0.2, currency: "USD".to_string() };
    let confirm = || {
        registry.update(&settings, &saved.id, |r| r.confirmed_price = Some(price.clone())).unwrap()
    };
    let same = || input(Some(saved.id.clone()), None);
    let with = |change: fn(&mut AwsSettings)| {
        let mut input = same();
        change(input.aws.as_mut().unwrap());
        input
    };
    let on = |gb, iops| {
        let disk = Some(DiskSize { gb, iops, throughput_mib: None });
        ProviderInput { disk, ..same() }
    };
    for (name, next, confirmed) in [
        ("nothing", same(), true),
        ("an AMI", ProviderInput { image: "ami-7".to_string(), ..same() }, true),
        ("the subnet", with(|aws| aws.subnet_id = "subnet-1".to_string()), true),
        ("the disk", on(200, None), false),
        ("the disk speed", on(80, Some(4_000)), false),
        ("the account", with(|aws| aws.account_id = "222222222222".to_string()), false),
        ("the role", with(|aws| aws.role_name = "Reader".to_string()), false),
        ("the region", ProviderInput { location: "eu-west-1".to_string(), ..same() }, false),
    ] {
        registry.save(&settings, same()).unwrap();
        confirm();
        let changed = registry.save(&settings, next).unwrap();
        assert_eq!(changed.confirmed_price.is_some(), confirmed, "{name}");
    }

    for (name, bad) in [
        ("disk", on(19, None)),
        ("account", with(|aws| aws.account_id = "1".to_string())),
        ("role", with(|aws| aws.role_name = String::new())),
        ("subnet", with(|aws| aws.subnet_id = "vpc-1".to_string())),
        ("image", ProviderInput { image: "docker-ce".to_string(), ..same() }),
        ("region", ProviderInput { location: "fsn1".to_string(), ..same() }),
    ] {
        assert_eq!(registry.save(&settings, bad).unwrap_err().code, ERR_PROVIDER_INVALID, "{name}");
    }
    registry.remove(&settings, &saved.id).unwrap();
    assert!(secrets.0.lock().unwrap().is_empty());
}

// AWP-FR-SIIM, AWP-FR-WXNB: a login that another one replaced, or whose provider
// is removed, writes no more to the vault.
#[test]
fn an_old_login_does_not_replace_a_new_one() {
    let (base, _) = serve(accepts);
    let secrets = Arc::new(MemorySecrets::default());
    let registry = Registry::new(secrets.clone());
    let settings = GlobalSettingsStore::in_memory();
    let first = signed_in(&registry, &base);
    let old = registry.held_sign_in(&first).unwrap();
    let saved = registry.save(&settings, input(None, Some(first))).unwrap();
    let second = signed_in(&registry, &base);
    let new = registry.held_sign_in(&second).unwrap();
    registry.save(&settings, input(Some(saved.id.clone()), Some(second))).unwrap();

    old.roles("111111111111").unwrap();
    assert!(secrets.0.lock().unwrap()[&saved.id].contains("refresh-0"), "the new login stays");
    new.roles("111111111111").unwrap();
    assert!(secrets.0.lock().unwrap()[&saved.id].contains("refresh-1"));

    let third = signed_in(&registry, &base);
    let last = registry.held_sign_in(&third).unwrap();
    registry.save(&settings, input(Some(saved.id.clone()), Some(third))).unwrap();
    registry.remove(&settings, &saved.id).unwrap();
    last.roles("111111111111").unwrap();
    assert!(secrets.0.lock().unwrap().is_empty());
}

// AWP-FR-OFAX, CPV-FR-EDIT: a new sign-in or a new place must reach each held
// VM, and any other change is accepted with no call to AWS.
#[tokio::test]
async fn new_settings_must_reach_the_held_vms() {
    let vendor = Arc::new(super::FakeProvider::default());
    let mut registry = Registry::new(Arc::new(MemorySecrets::default()));
    // The VM is in one place, and only a login of one portal reaches it.
    registry.adapters = Arc::new({
        let vendor = vendor.clone();
        move |registry: &Registry, record: &ProviderRecord| {
            let aws = record.aws.clone().unwrap();
            let none = || Err(ComputeError::new(ERR_LOGIN, "No login."));
            let portal = registry.sign_ins.of(&record.id, none)?.origin().0;
            let here = (&*record.location, &*aws.account_id, &*aws.role_name, &*portal)
                == ("us-east-1", "111111111111", "Admin", START);
            Ok(if here { vendor.clone() } else { Arc::new(super::FakeProvider::default()) }
                as Arc<dyn ComputeProvider>)
        }
    });
    let manager = manager_over(registry);
    let settings = GlobalSettingsStore::in_memory();
    let sign_in = |portal: &str| {
        let text = stored().replace("acme", portal);
        let place = (Arc::new(MemorySecrets::default()) as _, "other".to_string());
        let login = Login::open(place, Some(&text), Some(endpoints("http://127.0.0.1:9")));
        manager.registry.sign_ins.hold(Arc::new(login))
    };
    let id =
        save_provider(&manager, &settings, input(None, Some(sign_in("acme")))).await.unwrap().id;
    let request = crate::compute::provider::MachineRequest {
        name: "synth-1".to_string(),
        labels: Default::default(),
        user_data: String::new(),
        public_key: String::new(),
    };
    let vendor_id = vendor.provision(&request).unwrap().vendor_id;
    let machine = MachineRecord {
        id: "synth-1".to_string(),
        provider_id: id.clone(),
        vendor_id: Some(vendor_id),
        ..Default::default()
    };
    manager.ledger.change(|data| data.machines.push(machine)).unwrap();

    type Change = fn(&mut ProviderInput);
    let region: Change = |next| next.location = "eu-west-1".to_string();
    let account: Change = |next| next.aws.as_mut().unwrap().account_id = "222222222222".to_string();
    let role: Change = |next| next.aws.as_mut().unwrap().role_name = "Reader".to_string();
    let used = Some(ERR_PROVIDER_IN_USE);
    // The change, and the portal of a new sign-in.
    for (name, change, portal, refusal) in [
        ("another region", region, None, used),
        ("another region, signed in", region, Some("acme"), used),
        ("another account", account, None, used),
        ("another role", role, None, used),
        ("a sign-in that does not reach", |_| {}, Some("other"), used),
        ("the limits", |next| next.idle_timeout_minutes = 45, None, None),
        ("a sign-in that reaches", |_| {}, Some("acme"), None),
    ] as [(&str, Change, Option<&str>, Option<&str>); 7]
    {
        let mut next = input(Some(id.clone()), portal.map(sign_in));
        change(&mut next);
        let before = manager.registry.get(&settings, &id).unwrap();
        let saved = save_provider(&manager, &settings, next).await;
        assert_eq!(saved.err().map(|error| error.code), refusal, "{name}");
        let after = manager.registry.get(&settings, &id).unwrap();
        assert!(refusal.is_none() || after == before, "{name}: the record stays");
    }
}

// AWP-FR-QVEK, CPV-FR-AGSD: an ended sign-in shows on the provider, and one
// notice stands for each VM of it, until the author signs in again.
#[test]
fn an_ended_sign_in_is_announced_until_the_next_one() {
    let (base, _) = serve(|_| (400, json!({ "error": "invalid_grant" }).to_string()));
    let registry = Registry::new(Arc::new(MemorySecrets::default()));
    let settings = GlobalSettingsStore::in_memory();
    let sign_in = signed_in(&registry, &base);
    let login = registry.held_sign_in(&sign_in).unwrap();
    let saved = registry.save(&settings, input(None, Some(sign_in))).unwrap();
    let manager = manager_over(registry);
    // The sign-in is what helps, so a delete that failed has no own notice.
    let end = EndRequest { reason: EndReason::Author, tries: 3, failure: None };
    let machine = |id: &str| MachineRecord {
        id: id.to_string(),
        provider_id: saved.id.clone(),
        hourly: 0.25,
        end: Some(end.clone()),
        ..Default::default()
    };
    manager.ledger.change(|data| data.machines.extend([machine("a"), machine("b")])).unwrap();
    assert!(!manager.registry.view(saved.clone()).login_required);

    login.roles("111111111111").unwrap_err();

    // CPV-FR-BILL: the names that the frontend reads.
    let shown = serde_json::to_value(manager.registry.view(saved.clone())).unwrap();
    assert_eq!(shown["loginRequired"], true);
    assert_eq!(shown["billing"], json!({ "poweredOff": "disk_only", "step": "second" }));
    assert_eq!(shown["aws"]["accountId"], "111111111111");
    let told = notices(&manager, &[]);
    assert_eq!((told.len(), told[0].kind), (1, NoticeKind::LoginRequired));
    assert_eq!((told[0].names.join(" "), told[0].hourly), ("a b".to_string(), Some(0.5)));

    let sign_in = signed_in(&manager.registry, &base);
    manager.registry.save(&settings, input(Some(saved.id.clone()), Some(sign_in))).unwrap();
    assert!(!manager.registry.view(saved).login_required);
    assert!(notices(&manager, &[]).iter().all(|told| told.kind == NoticeKind::DestroyFailed));
}
