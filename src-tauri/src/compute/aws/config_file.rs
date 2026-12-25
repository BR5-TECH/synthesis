//! The sign-ins that the AWS configuration file of the author names
//! (AWP-FR-MSRG). Only the `sso` lines and the region are read. They fill a form,
//! and no operation uses a profile (AWP-FR-ZFIO).

use std::collections::BTreeMap;

use serde::Serialize;

const MOST_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInEntry {
    pub name: String,
    pub start_url: String,
    pub sso_region: String,
    pub account_id: String,
    pub role_name: String,
    pub region: String,
}

type Section = BTreeMap<String, String>;

fn sections(text: &str) -> Vec<(String, Section)> {
    let mut found: Vec<(String, Section)> = Vec::new();
    for line in text.lines() {
        // An indented line belongs to the setting before it.
        if line.starts_with([' ', '\t', '#', ';']) {
            continue;
        }
        if let Some(name) = line.trim().strip_prefix('[').and_then(|rest| rest.split(']').next()) {
            let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
            found.push((name, Section::new()));
        } else if let (Some((key, value)), Some((_, section))) =
            (line.split_once('='), found.last_mut())
        {
            let value = value.split(" #").next().unwrap_or_default().trim();
            section.insert(key.trim().to_lowercase(), value.to_string());
        }
    }
    found
}

/// The sign-ins of a configuration text, in its order.
pub fn sign_ins(text: &str) -> Vec<SignInEntry> {
    let all = sections(text);
    let mut found: Vec<SignInEntry> = Vec::new();
    for (name, own) in &all {
        let Some(name) = name.strip_prefix("profile ").or((name == "default").then_some("default"))
        else {
            continue;
        };
        let session = own.get("sso_session").and_then(|wanted| {
            let wanted = format!("sso-session {wanted}");
            all.iter().find(|(name, _)| *name == wanted).map(|(_, session)| session)
        });
        let of = |key: &str| {
            let value = own.get(key).or_else(|| session?.get(key));
            value.cloned().unwrap_or_default()
        };
        let entry = SignInEntry {
            name: name.to_string(),
            start_url: of("sso_start_url"),
            sso_region: of("sso_region"),
            account_id: of("sso_account_id"),
            role_name: of("sso_role_name"),
            region: own.get("region").cloned().unwrap_or_default(),
        };
        let same = |known: &SignInEntry| {
            SignInEntry { name: known.name.clone(), ..entry.clone() } == *known
        };
        if entry.start_url.starts_with("https://") && !found.iter().any(same) {
            found.push(entry);
        }
    }
    found
}

/// AWP-FR-MSRG. A file that is not there holds no sign-in.
#[tauri::command]
pub async fn list_aws_sign_ins() -> Vec<SignInEntry> {
    let own = std::env::var("AWS_CONFIG_FILE").ok().filter(|path| !path.is_empty());
    let path = own.unwrap_or_else(|| "~/.aws/config".to_string());
    crate::fs::read_user_text(&path, MOST_BYTES).map(|text| sign_ins(&text)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    // AWP-FR-MSRG.
    #[test]
    fn a_profile_gives_its_sign_in() {
        let text = "
[default]
region = eu-central-1
[profile dev]
sso_session = acme
sso_account_id = 111111111111
sso_role_name = Dev
region=eu-west-1
s3 =
  region = us-west-2
[profile same]
sso_session = acme
sso_account_id = 111111111111
sso_role_name = Dev
region = eu-west-1
[sso-session acme]
sso_start_url = https://acme.awsapps.com/start
sso_region = eu-west-3
[profile  old]
sso_start_url = https://old.awsapps.com/start # the earlier one
sso_region = us-east-1
aws_secret_access_key = never
[profile broken]
sso_session = gone
";
        let entry = |name: &str, url: &str, sso: &str, account: &str, role: &str, region: &str| {
            SignInEntry {
                name: name.into(),
                start_url: url.into(),
                sso_region: sso.into(),
                account_id: account.into(),
                role_name: role.into(),
                region: region.into(),
            }
        };
        assert_eq!(
            sign_ins(text),
            [
                entry(
                    "dev",
                    "https://acme.awsapps.com/start",
                    "eu-west-3",
                    "111111111111",
                    "Dev",
                    "eu-west-1"
                ),
                entry("old", "https://old.awsapps.com/start", "us-east-1", "", "", ""),
            ]
        );
        assert_eq!(sign_ins("no section\nregion = x"), []);
    }
}
