//! AWS Signature Version 4 for a `POST` to `/` with no query, which is each
//! call that the adapter makes.

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use super::login::RoleCredentials;

/// What a signature covers.
pub struct Call<'a> {
    pub region: &'a str,
    pub service: &'a str,
    /// The host, with the port where it is not the default one.
    pub host: &'a str,
    /// The headers other than `host` and the ones that the signature adds, by
    /// their lower-case names.
    pub headers: Vec<(&'a str, String)>,
    pub body: &'a [u8],
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn mac(key: &[u8], text: &str) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC takes a key of each length");
    mac.update(text.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

/// `YYYYMMDDTHHMMSSZ` in UTC.
pub fn timestamp(now_ms: u64) -> String {
    let seconds = now_ms / 1000;
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // The civil date of a day count, with the year starting in March.
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The headers that make `call` a signed one. The first is `authorization`.
pub fn signed_headers(
    call: &Call<'_>,
    credentials: &RoleCredentials,
    at: &str,
) -> Vec<(&'static str, String)> {
    let token = credentials.session_token.expose();
    let mut headers = call.headers.clone();
    headers.push(("host", call.host.to_string()));
    headers.push(("x-amz-date", at.to_string()));
    if !token.is_empty() {
        headers.push(("x-amz-security-token", token.to_string()));
    }
    headers.sort_by(|a, b| a.0.cmp(b.0));
    let names: Vec<&str> = headers.iter().map(|(name, _)| *name).collect();
    let names = names.join(";");
    let lines: String =
        headers.iter().map(|(name, value)| format!("{name}:{}\n", value.trim())).collect();
    let payload = hex(&Sha256::digest(call.body));
    let canonical = format!("POST\n/\n\n{lines}\n{names}\n{payload}");
    let day = &at[..8];
    let scope = format!("{day}/{}/{}/aws4_request", call.region, call.service);
    let digest = hex(&Sha256::digest(canonical.as_bytes()));
    let key = [day, call.region, call.service, "aws4_request"]
        .iter()
        .fold(format!("AWS4{}", credentials.secret_key.expose()).into_bytes(), |key, part| {
            mac(&key, part)
        });
    let signature = hex(&mac(&key, &format!("AWS4-HMAC-SHA256\n{at}\n{scope}\n{digest}")));
    let mut signed = vec![
        (
            "authorization",
            format!(
                "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={names}, Signature={signature}",
                credentials.access_key
            ),
        ),
        ("x-amz-date", at.to_string()),
    ];
    if !token.is_empty() {
        signed.push(("x-amz-security-token", token.to_string()));
    }
    signed
}
