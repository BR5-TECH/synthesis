//! The private key of an App and the JWT it signs (GAC-FR-QPWD, GAC-FR-ZREH).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{RsaKeyPair, RSA_PKCS1_SHA256};
use rustls::pki_types::{pem::PemObject, PrivateKeyDer};

use super::ERR_APP_KEY_INVALID;
use crate::agentic::SecretString;

/// GAC-FR-ZREH: `iat` lies this far back, for a clock that is a little fast.
const ISSUED_BEFORE_SECS: i64 = 60;
/// GAC-FR-ZREH: `exp` lies this far ahead. GitHub's limit is 600.
const EXPIRES_AFTER_SECS: i64 = 540;

/// A parsed RSA key. It has no `Debug`, so nothing can print it.
pub(super) struct AppKey(RsaKeyPair);

impl AppKey {
    pub(super) fn parse(pem: &SecretString) -> Result<Self, String> {
        let invalid = || ERR_APP_KEY_INVALID.to_string();
        let der =
            PrivateKeyDer::from_pem_slice(pem.expose().trim().as_bytes()).map_err(|_| invalid())?;
        let pair = match &der {
            PrivateKeyDer::Pkcs1(key) => RsaKeyPair::from_der(key.secret_pkcs1_der()),
            PrivateKeyDer::Pkcs8(key) => RsaKeyPair::from_pkcs8(key.secret_pkcs8_der()),
            _ => return Err(invalid()),
        };
        pair.map(AppKey).map_err(|_| invalid())
    }

    /// The JWT that authenticates a request as the App.
    pub(super) fn request_token(&self, app_id: u64, now: i64) -> Result<SecretString, String> {
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
        let claims = serde_json::json!({
            "iat": now - ISSUED_BEFORE_SECS,
            "exp": now + EXPIRES_AFTER_SECS,
            "iss": app_id.to_string(),
        });
        let signed = format!("{header}.{}", URL_SAFE_NO_PAD.encode(claims.to_string()));
        let mut signature = vec![0; self.0.public().modulus_len()];
        self.0
            .sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), signed.as_bytes(), &mut signature)
            .map_err(|_| ERR_APP_KEY_INVALID.to_string())?;
        Ok(SecretString::new(format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature))))
    }

    #[cfg(test)]
    pub(super) fn public_key(&self) -> &[u8] {
        use ring::signature::KeyPair;
        self.0.public_key().as_ref()
    }
}
