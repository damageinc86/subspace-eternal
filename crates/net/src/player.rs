//! Who a player is, without a name to type: a secret key his game made the
//! first time. He proves he has it when he joins; the key itself never
//! leaves his computer. For home LAN games only (owner, 2026-12-24).

use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use std::path::Path;

/// The public half: what others know a player by.
pub type Id = [u8; 32];
pub type Proof = [u8; 64];
/// "No key": he plays without a record.
pub const NOBODY: Id = [0; 32];

pub struct Key(Ed25519KeyPair);

/// Never printed, not by accident either.
impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Key(..)")
    }
}

/// What is signed: this very connection, so that nobody who saw a proof can
/// use it on another one.
fn words(connection: &[u8; 32]) -> Vec<u8> {
    [
        b"subspace-eternal: I join on this connection\0",
        &connection[..],
    ]
    .concat()
}

const FILE: &str = "player.key";

impl Key {
    /// The key kept in `dir`, made on first use. One that can't be read is
    /// put aside, never thrown away.
    pub fn load_or_make(dir: &Path) -> Result<Key, String> {
        let path = dir.join(FILE);
        match std::fs::read(&path) {
            Ok(b) => {
                if let Ok(k) = Ed25519KeyPair::from_pkcs8(&b) {
                    return Ok(Key(k));
                }
                let _ = std::fs::rename(&path, dir.join("player.key.damaged"));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // There is one: making another would lose his record.
            Err(e) => return Err(format!("{FILE} can't be read ({e})")),
        }
        let new = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
            .map_err(|_| "no key could be made")?;
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&path, new.as_ref()))
            .map_err(|e| format!("{FILE} can't be saved ({e})"))?;
        let k = Ed25519KeyPair::from_pkcs8(new.as_ref()).map_err(|_| "no key could be made")?;
        Ok(Key(k))
    }

    pub fn id(&self) -> Id {
        self.0.public_key().as_ref().try_into().unwrap_or(NOBODY)
    }

    /// Proof for one connection ([`crate::link::Link::connection`]).
    pub fn prove(&self, connection: &[u8; 32]) -> Proof {
        let s = self.0.sign(&words(connection));
        s.as_ref().try_into().unwrap_or([0; 64])
    }
}

pub fn proven(id: &Id, connection: &[u8; 32], proof: &Proof) -> bool {
    UnparsedPublicKey::new(&ED25519, id)
        .verify(&words(connection), proof)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_kept_and_proves_one_connection() {
        let d = std::env::temp_dir().join(format!("sse-player-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let k = Key::load_or_make(&d).unwrap();
        assert_eq!(Key::load_or_make(&d).unwrap().id(), k.id());
        let proof = k.prove(&[7; 32]);
        assert!(proven(&k.id(), &[7; 32], &proof));
        assert!(!proven(&k.id(), &[8; 32], &proof), "another connection");
        assert!(!proven(&NOBODY, &[7; 32], &proof));
        assert_eq!(format!("{k:?}"), "Key(..)");
        std::fs::write(d.join(FILE), b"junk").unwrap();
        assert_ne!(Key::load_or_make(&d).unwrap().id(), k.id());
        assert!(d.join("player.key.damaged").is_file());
        let _ = std::fs::remove_dir_all(d);
    }
}
