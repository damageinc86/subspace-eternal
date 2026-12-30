//! Who a player is, without a name to type: a secret key his game made the
//! first time. He proves he has it when he joins; the key itself never
//! leaves his computer. For home LAN games only (owner, 2026-12-24).

use crate::veil::Lock;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use std::path::Path;

/// The public half: what others know a player by.
pub type Id = [u8; 32];
pub type Proof = [u8; 64];
/// "No key": he plays without a record.
pub const NOBODY: Id = [0; 32];

pub struct Key(std::sync::Arc<Ed25519KeyPair>);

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

fn owner_words(connection: &[u8; 32]) -> Vec<u8> {
    [
        b"subspace-eternal: I control this zone on this connection\0",
        &connection[..],
    ]
    .concat()
}

/// Whether the owner of `key` signed these words ([`Key::sign_words`]).
pub fn signed_words(key: &Id, words: &[u8], proof: &Proof) -> bool {
    UnparsedPublicKey::new(&ED25519, key)
        .verify(words, proof)
        .is_ok()
}

/// Whether the owner's proof is good.
pub fn proven_owner(id: &Id, connection: &[u8; 32], proof: &Proof) -> bool {
    UnparsedPublicKey::new(&ED25519, id)
        .verify(&owner_words(connection), proof)
        .is_ok()
}

const FILE: &str = "player.key";

impl Key {
    /// The key kept in `dir`, made on first use. One that can't be read is
    /// put aside, never thrown away.
    pub fn load_or_make(dir: &Path) -> Result<Key, String> {
        Key::at(&dir.join(FILE))
    }

    /// The key in this file, made on first use.
    pub fn at(path: &Path) -> Result<Key, String> {
        match crate::veil::read(path, Lock::default()) {
            Ok(b) => {
                if let Ok(k) = Ed25519KeyPair::from_pkcs8(&b) {
                    return Ok(Key(k.into()));
                }
                let _ = std::fs::rename(path, path.with_extension("key.damaged"));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // (Changed by somebody: as one that makes no sense.)
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                let _ = std::fs::rename(path, path.with_extension("key.damaged"));
            }
            // There is one: making another would lose his record.
            Err(e) => return Err(format!("{} can't be read ({e})", path.display())),
        }
        let new = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
            .map_err(|_| "no key could be made")?;
        crate::veil::write(path, Lock::default(), new.as_ref())?;
        let k = Ed25519KeyPair::from_pkcs8(new.as_ref()).map_err(|_| "no key could be made")?;
        Ok(Key(k.into()))
    }

    /// The key in this file, if there is a good one.
    pub fn read(path: &Path) -> Option<Key> {
        let b = crate::veil::read(path, Lock::default()).ok()?;
        Ed25519KeyPair::from_pkcs8(&b).ok().map(|k| Key(k.into()))
    }

    /// The key that belongs to these 32 bytes, which must stay a secret.
    pub fn from_seed(seed: &[u8; 32]) -> Key {
        let k = Ed25519KeyPair::from_seed_unchecked(seed).expect("any 32 bytes are a seed");
        Key(k.into())
    }

    /// The same key, for another part of the program.
    pub fn again(&self) -> Key {
        Key(self.0.clone())
    }

    /// Sign words of another part of the game. They begin with what they
    /// are for, so that one signature can't pass for another.
    pub fn sign_words(&self, words: &[u8]) -> Proof {
        let s = self.0.sign(words);
        s.as_ref().try_into().unwrap_or([0; 64])
    }

    pub fn id(&self) -> Id {
        self.0.public_key().as_ref().try_into().unwrap_or(NOBODY)
    }

    /// Proof that the owner is at this connection ([`crate::control`]);
    /// worth nothing as [`Key::prove`]'s, and the other way round.
    pub fn prove_owner(&self, connection: &[u8; 32]) -> Proof {
        let s = self.0.sign(&owner_words(connection));
        s.as_ref().try_into().unwrap_or([0; 64])
    }

    /// Proof for one connection ([`crate::link::Link::connection`]).
    pub fn prove(&self, connection: &[u8; 32]) -> Proof {
        let s = self.0.sign(&words(connection));
        s.as_ref().try_into().unwrap_or([0; 64])
    }
}

/// What a player signs one arena's record with. Made from his own key, so
/// he always has the same one there; but nobody can tell from it who he is
/// anywhere else.
#[derive(Debug)]
pub struct ChainKey {
    key: Key,
    chain: [u8; 32],
}

/// `from`: he agrees with every page since that entry.
fn page_words(chain: &[u8; 32], what: &[u8; 32], from: u32) -> Vec<u8> {
    let head = b"subspace-eternal: my game saw the same\0";
    [head, &chain[..], &what[..], &from.to_le_bytes()].concat()
}

impl Key {
    pub fn for_chain(&self, chain: &[u8; 32]) -> ChainKey {
        // Nobody but this game can make this signature, and it is never
        // shown: a secret that is the same every time.
        let head = b"subspace-eternal: my key for a chain, never told\0";
        let secret = self.0.sign(&[head, &chain[..]].concat());
        let seed = crate::cert::sha256(secret.as_ref());
        let pair = Ed25519KeyPair::from_seed_unchecked(&seed).expect("any 32 bytes are a seed");
        ChainKey {
            key: Key(pair.into()),
            chain: *chain,
        }
    }
}

impl ChainKey {
    pub fn id(&self) -> Id {
        self.key.id()
    }

    /// Proof that the key is his, for one connection.
    pub fn prove(&self, connection: &[u8; 32]) -> Proof {
        self.key.prove(connection)
    }

    pub fn sign(&self, what: &[u8; 32], from: u32) -> Proof {
        let s = self.key.0.sign(&page_words(&self.chain, what, from));
        s.as_ref().try_into().unwrap_or([0; 64])
    }
}

/// A beacon's word that its record goes this far. Players pass it on to each
/// other: nobody can make one up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    /// Which arena of which beacon: a fingerprint.
    pub place: [u8; 16],
    pub chain: [u8; 32],
    /// The key the beacon signs with for this chain.
    pub key: Id,
    pub entries: u32,
    pub head: [u8; 32],
    /// How often a player's copy had been put in the record's place then.
    pub era: u32,
    pub sig: Proof,
}

fn note_words(chain: &[u8; 32], era: u32, entries: u32, head: &[u8; 32]) -> Vec<u8> {
    let first = b"subspace-eternal: this record goes this far\0";
    let (era, entries) = (era.to_le_bytes(), entries.to_le_bytes());
    [first, &chain[..], &era, &entries, &head[..]].concat()
}

impl Key {
    pub fn vouch(&self, chain: &[u8; 32], era: u32, entries: u32, head: &[u8; 32]) -> Proof {
        let s = self.0.sign(&note_words(chain, era, entries, head));
        s.as_ref().try_into().unwrap_or([0; 64])
    }
}

impl Note {
    pub fn is_real(&self) -> bool {
        UnparsedPublicKey::new(&ED25519, &self.key)
            .verify(
                &note_words(&self.chain, self.era, self.entries, &self.head),
                &self.sig,
            )
            .is_ok()
    }
}

/// 32 bytes nobody can guess.
pub fn random() -> Result<[u8; 32], String> {
    use ring::rand::SecureRandom;
    let mut b = [0; 32];
    let r = ring::rand::SystemRandom::new().fill(&mut b);
    r.map(|()| b).map_err(|_| "no random number".into())
}

/// Whether the owner of `key` signed `what` in this chain, and all pages
/// since `from`.
pub fn signed(key: &Id, chain: &[u8; 32], what: &[u8; 32], from: u32, s: &Proof) -> bool {
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&page_words(chain, what, from), s)
        .is_ok()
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
        // One key for each chain, the same every time.
        let c = k.for_chain(&[1; 32]);
        assert_eq!(c.id(), k.for_chain(&[1; 32]).id());
        assert!(c.id() != k.id() && c.id() != k.for_chain(&[2; 32]).id());
        let s = c.sign(&[5; 32], 3);
        assert!(signed(&c.id(), &[1; 32], &[5; 32], 3, &s));
        assert!(!signed(&c.id(), &[1; 32], &[5; 32], 1, &s), "more pages");
        assert!(!signed(&c.id(), &[2; 32], &[5; 32], 3, &s), "another chain");
        assert!(!signed(&c.id(), &[1; 32], &[6; 32], 3, &s), "another page");
        let mut n = Note {
            place: [1; 16],
            chain: [2; 32],
            key: k.id(),
            entries: 7,
            head: [3; 32],
            era: 1,
            sig: k.vouch(&[2; 32], 1, 7, &[3; 32]),
        };
        assert!(n.is_real());
        n.entries = 8;
        assert!(!n.is_real());
        std::fs::write(d.join(FILE), b"junk").unwrap();
        assert_ne!(Key::load_or_make(&d).unwrap().id(), k.id());
        assert!(d.join("player.key.damaged").is_file());
        let _ = std::fs::remove_dir_all(d);
    }
}
