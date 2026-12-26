//! A server's identity: a certificate it made itself, kept between runs.
//! Its fingerprint is what discovery (and later the directory and a login
//! pass) names it by.

use sha2::{Digest, Sha256};
use std::path::Path;

pub type Fingerprint = [u8; 32];

#[derive(Clone)]
pub struct Identity {
    pub(crate) cert: Vec<u8>,
    pub(crate) key: Vec<u8>,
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
        if let (Ok(cert), Ok(key)) = (std::fs::read(&cert), std::fs::read(&key)) {
            let id = Identity { cert, key };
            if crate::quic::usable(&id) {
                return Ok(id);
            }
        }
        let id = Identity::make()?;
        let _ = std::fs::create_dir_all(dir);
        if crate::files::write_private(&key, &id.key).is_ok() {
            let _ = std::fs::write(&cert, &id.cert);
        }
        Ok(id)
    }

    pub fn fingerprint(&self) -> Fingerprint {
        fingerprint_of(&self.cert)
    }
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
}
