//! The keys of a direct connection (RNC-FR-TLSM).
//!
//! Each side has one key pair with a certificate that it signed itself. No
//! authority is asked: a side knows the other one by the fingerprint of its
//! certificate.

use std::sync::Arc;

use base64::Engine as _;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{ring, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    ClientConfig, DigitallySignedStruct, DistinguishedName, Error, ServerConfig, SignatureScheme,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The name in each certificate. Nothing reads it.
const NAME: &str = "synthesis";

/// The id that a certificate gives: 128 bits of its digest.
pub fn fingerprint(certificate: &[u8]) -> String {
    Sha256::digest(certificate).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

/// Random letters and digits for an id or a secret of `bytes` bytes.
pub fn random_text(bytes: usize) -> String {
    let mut random = vec![0u8; bytes];
    // With no random source nothing here is safe.
    getrandom::fill(&mut random).expect("a random source");
    random.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A key pair and its certificate. It has no `Debug`, so no log can hold it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Identity {
    certificate: String,
    key: String,
}

fn decode(text: &str) -> Result<Vec<u8>, String> {
    let engine = base64::engine::general_purpose::STANDARD;
    engine.decode(text).map_err(|_| "the identity key cannot be read".to_string())
}

impl Identity {
    pub fn generate() -> Result<Self, String> {
        let made = rcgen::generate_simple_self_signed(vec![NAME.to_string()])
            .map_err(|_| "the identity key could not be made".to_string())?;
        let engine = base64::engine::general_purpose::STANDARD;
        Ok(Self {
            certificate: engine.encode(made.cert.der()),
            key: engine.encode(made.key_pair.serialize_der()),
        })
    }

    pub fn from_text(text: &str) -> Result<Self, String> {
        let read: Self = serde_json::from_str(text)
            .map_err(|_| "the identity key cannot be read".to_string())?;
        read.parts().map(|_| read)
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// RNV-FR-IDEN: the environment id, or the id of a laptop.
    pub fn id(&self) -> String {
        decode(&self.certificate).map(|der| fingerprint(&der)).unwrap_or_default()
    }

    fn parts(&self) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>), String> {
        let certificate = CertificateDer::from(decode(&self.certificate)?);
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(decode(&self.key)?));
        Ok((certificate, key))
    }
}

/// RNC-FR-PROV: shows that a service holds the key of its environment id. SSH
/// proves the computer and not the service, so the id alone is only a claim.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    certificate: String,
    signature: String,
}

/// What the service signs. The laptop chose the nonce for this connection.
fn claim(nonce: &str, laptop: &str) -> Vec<u8> {
    format!("synthesis environment proof 1\n{nonce}\n{laptop}").into_bytes()
}

impl Identity {
    pub fn prove(&self, nonce: &str, laptop: &str) -> Result<Proof, String> {
        let (_, key) = self.parts()?;
        let key = provider().key_provider.load_private_key(key).map_err(refused)?;
        let signer = key
            .choose_scheme(&[SignatureScheme::ECDSA_NISTP256_SHA256])
            .ok_or("the identity key cannot be used")?;
        let signature = signer.sign(&claim(nonce, laptop)).map_err(refused)?;
        let engine = base64::engine::general_purpose::STANDARD;
        Ok(Proof { certificate: self.certificate.clone(), signature: engine.encode(signature) })
    }
}

impl Proof {
    /// The environment that made this proof for the nonce and the laptop.
    pub fn environment(&self, nonce: &str, laptop: &str) -> Option<String> {
        let certificate = CertificateDer::from(decode(&self.certificate).ok()?);
        let signature = decode(&self.signature).ok()?;
        webpki::EndEntityCert::try_from(&certificate)
            .ok()?
            .verify_signature(webpki::ring::ECDSA_P256_SHA256, &claim(nonce, laptop), &signature)
            .ok()?;
        Some(fingerprint(&certificate))
    }
}

fn provider() -> Arc<CryptoProvider> {
    Arc::new(ring::default_provider())
}

fn refused(_: Error) -> String {
    "the identity key cannot be used".to_string()
}

/// Accepts the service with one fingerprint.
#[derive(Debug)]
struct OneService {
    environment: String,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for OneService {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if fingerprint(end_entity) == self.environment {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(Error::InvalidCertificate(rustls::CertificateError::ApplicationVerificationFailure))
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("only TLS 1.3".to_string()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// Takes a laptop with any key that it can prove to hold. The service then reads
/// the fingerprint, and an unknown laptop can only pair (RNC-FR-PAIR).
#[derive(Debug)]
struct AnyLaptop(Arc<CryptoProvider>);

impl ClientCertVerifier for AnyLaptop {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("only TLS 1.3".to_string()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// The TLS setup of a laptop that connects to `environment`.
pub fn laptop_config(laptop: &Identity, environment: &str) -> Result<Arc<ClientConfig>, String> {
    let (certificate, key) = laptop.parts()?;
    let one = OneService { environment: environment.to_string(), provider: provider() };
    let config = ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(refused)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(one))
        .with_client_auth_cert(vec![certificate], key)
        .map_err(refused)?;
    Ok(Arc::new(config))
}

pub fn service_config(service: &Identity) -> Result<Arc<ServerConfig>, String> {
    let (certificate, key) = service.parts()?;
    let config = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(refused)?
        .with_client_cert_verifier(Arc::new(AnyLaptop(provider())))
        .with_single_cert(vec![certificate], key)
        .map_err(refused)?;
    Ok(Arc::new(config))
}

/// The name that the TLS handshake asks for. The fingerprint decides.
pub fn server_name() -> ServerName<'static> {
    ServerName::try_from(NAME).expect("a valid name")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio_rustls::{TlsAcceptor, TlsConnector};

    async fn handshake(service: &Identity, laptop: &Identity, expected: &str) -> Option<String> {
        let (near, far) = tokio::io::duplex(16 * 1024);
        let acceptor = TlsAcceptor::from(service_config(service).unwrap());
        let connector = TlsConnector::from(laptop_config(laptop, expected).unwrap());
        let (accepted, connected) =
            tokio::join!(acceptor.accept(far), connector.connect(server_name(), near));
        connected.ok()?;
        let stream = accepted.ok()?;
        let (_, connection) = stream.get_ref();
        Some(fingerprint(connection.peer_certificates()?.first()?))
    }

    // RNC-FR-TLSM, RNV-FR-IDEN: the laptop accepts the one service that it
    // expects, the service learns which laptop it is, and an identity stands
    // after it was stored.
    #[tokio::test]
    async fn each_side_knows_the_other_by_its_key() {
        let service = Identity::generate().unwrap();
        let laptop = Identity::generate().unwrap();
        let stored = Identity::from_text(&service.to_text()).unwrap();
        assert_eq!(stored.id(), service.id());
        assert_ne!(service.id(), laptop.id());

        assert_eq!(handshake(&stored, &laptop, &service.id()).await, Some(laptop.id()));
        assert_eq!(handshake(&laptop, &laptop, &service.id()).await, None, "another service");
        assert!(Identity::from_text("{}").is_err());
    }

    // RNC-FR-PROV: a proof names the service that made it, for one connection of
    // one laptop, and a service cannot use the certificate of another one.
    #[test]
    fn a_proof_names_the_service_that_holds_the_key() {
        let service = Identity::generate().unwrap();
        let other = Identity::generate().unwrap();
        let (this, next) = (random_text(8), random_text(8));
        let proof = service.prove(&this, "laptop").unwrap();
        assert_eq!(proof.environment(&this, "laptop"), Some(service.id()));
        assert_eq!(proof.environment(&next, "laptop"), None, "another connection");
        assert_eq!(proof.environment(&this, "other"), None, "another laptop");
        let stolen =
            Proof { certificate: proof.certificate, ..other.prove(&this, "laptop").unwrap() };
        assert_eq!(stolen.environment(&this, "laptop"), None);
        assert_eq!(Proof::default().environment(&this, "laptop"), None);
    }
}
