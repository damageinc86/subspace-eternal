//! A server's identity: a certificate it made itself, kept between runs.
//! Its fingerprint is what discovery (and later the directory and a login
//! pass) names it by.

use crate::veil::{self, Lock};
use sha2::{Digest, Sha256};
use std::path::Path;

pub type Fingerprint = [u8; 32];

#[derive(Clone)]
pub struct Identity {
    pub(crate) cert: Vec<u8>,
    pub(crate) key: Vec<u8>,
}

/// (Never its key.)
impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Identity(..)")
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

pub fn fingerprint_of(cert: &[u8]) -> Fingerprint {
    sha256(cert)
}

/// The first bytes of a fingerprint, for the session log.
pub fn short(f: &Fingerprint) -> String {
    f[..4].iter().map(|b| format!("{b:02x}")).collect()
}

impl Identity {
    /// A new identity, unlike any other.
    pub fn make() -> Result<Identity, String> {
        let made = rcgen::generate_simple_self_signed(vec!["subspace-eternal".to_owned()])
            .map_err(|e| format!("couldn't make a certificate: {e}"))?;
        Ok(Identity {
            cert: made.cert.der().to_vec(),
            key: made.key_pair.serialize_der(),
        })
    }

    /// The identity kept in `dir`, made on first use. If it can't be saved
    /// it still works for this run.
    pub fn load_or_make(dir: &Path) -> Result<Identity, String> {
        let (cert, key) = (dir.join("server.cert"), dir.join("server.key"));
        if let (Ok(cert), Ok(key)) = (std::fs::read(&cert), veil::read(&key, Lock::default())) {
            let id = Identity { cert, key };
            if crate::quic::usable(&id) {
                return Ok(id);
            }
        }
        let id = Identity::make()?;
        let _ = std::fs::create_dir_all(dir);
        if veil::write(&key, Lock::default(), &id.key).is_ok() {
            let _ = std::fs::write(&cert, &id.cert);
        }
        Ok(id)
    }

    pub fn fingerprint(&self) -> Fingerprint {
        fingerprint_of(&self.cert)
    }

    pub fn cert(&self) -> &[u8] {
        &self.cert
    }

    /// These words, in this zone's own hand ([`signed_by`]).
    pub fn sign(&self, words: &[u8]) -> Result<Vec<u8>, String> {
        use ring::signature::{EcdsaKeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
        let rng = ring::rand::SystemRandom::new();
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &self.key, &rng)
            .map_err(|e| e.to_string())
            .and_then(|k| k.sign(&rng, words).map_err(|e| e.to_string()))
            .map(|s| s.as_ref().to_vec())
            .map_err(|e| format!("the zone's key can't sign ({e})"))
    }
}

/// Whether the owner of this certificate signed these words.
pub fn signed_by(cert: &[u8], words: &[u8], sig: &[u8]) -> bool {
    let der = rustls::pki_types::CertificateDer::from(cert);
    webpki::EndEntityCert::try_from(&der).is_ok_and(|c| {
        c.verify_signature(webpki::ring::ECDSA_P256_SHA256, words, sig)
            .is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_between_runs_and_replaced_when_broken() {
        let d = std::env::temp_dir().join(format!("sse-cert-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let a = Identity::load_or_make(&d).unwrap().fingerprint();
        assert_eq!(Identity::load_or_make(&d).unwrap().fingerprint(), a);
        std::fs::write(d.join("server.key"), b"junk").unwrap();
        let b = Identity::load_or_make(&d).unwrap().fingerprint();
        assert_ne!(a, b);
        assert_eq!(Identity::load_or_make(&d).unwrap().fingerprint(), b);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_zone_signs_as_itself() {
        let (a, b) = (Identity::make().unwrap(), Identity::make().unwrap());
        let s = a.sign(b"words").unwrap();
        assert!(signed_by(a.cert(), b"words", &s));
        assert!(!signed_by(b.cert(), b"words", &s) && !signed_by(a.cert(), b"word", &s));
        assert!(!signed_by(b"junk", b"words", &s));
    }
}
