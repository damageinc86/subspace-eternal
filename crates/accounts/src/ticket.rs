//! A ticket: the pilot database's signed word that this pilot, at this
//! computer, may come into this zone now (owner, 2026-12-31: tickets as OAuth
//! has them, the login stays ours). A JWT (RFC 7519), always signed with
//! Ed25519: what its header says chooses nothing.
//!
//! It is worth nothing to anybody else: the zone wants the proof of the
//! computer's own key besides ([`net::player::Key::prove`]).

use crate::book::Hash;
use jsonwebtoken::crypto::{CryptoProvider, JwtSigner, JwtVerifier, KeyUtils};
use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use net::cert::Fingerprint;
use net::player::Id;
use ring::signature::{Ed25519KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use signature::{Error, Signer, Verifier};
use std::sync::Once;

/// Seconds it is good for.
pub const LASTS: u64 = 300;
/// What the clocks of a database and a zone may differ by.
const GRACE: u64 = 60;
/// Its bytes at most.
pub const LONGEST: usize = 1024;

#[derive(Clone, PartialEq, Eq)]
pub struct Ticket {
    /// Whose word it is.
    pub database: Id,
    pub pilot: Id,
    pub zone: Fingerprint,
    /// The computer's key.
    pub device: Id,
    /// By the database's clock.
    pub from: u64,
    pub until: u64,
    /// No two tickets have the same.
    pub number: [u8; 16],
    pub name: String,
    pub squad: String,
    /// The last step of the pilot's story.
    pub last: Hash,
}

/// (What is inside is never printed.)
impl std::fmt::Debug for Ticket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ticket(..)")
    }
}

/// What is wrong with one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    Junk,
    NotSigned,
    OtherZone,
    OtherComputer,
    Over,
}

/// The same as written: names as RFC 7519 and 7800 have them, numbers as
/// letters.
#[derive(Serialize, Deserialize)]
struct Claims {
    iss: String,
    sub: String,
    aud: String,
    cnf: String,
    iat: u64,
    exp: u64,
    jti: String,
    name: String,
    squad: String,
    head: String,
}

struct Signs(Ed25519KeyPair);

impl Signer<Vec<u8>> for Signs {
    fn try_sign(&self, m: &[u8]) -> Result<Vec<u8>, Error> {
        Ok(self.0.sign(m).as_ref().to_vec())
    }
}

impl JwtSigner for Signs {
    fn algorithm(&self) -> Algorithm {
        Algorithm::EdDSA
    }
}

struct Checks(Vec<u8>);

impl Verifier<Vec<u8>> for Checks {
    fn verify(&self, m: &[u8], s: &Vec<u8>) -> Result<(), Error> {
        let key = UnparsedPublicKey::new(&ED25519, &self.0);
        key.verify(m, s).map_err(|_| Error::new())
    }
}

impl JwtVerifier for Checks {
    fn algorithm(&self) -> Algorithm {
        Algorithm::EdDSA
    }
}

/// `jsonwebtoken` with the cryptography the rest of the game has.
static OURS: CryptoProvider = CryptoProvider {
    signer_factory: |a, k| {
        if *a != Algorithm::EdDSA {
            return Err(ErrorKind::InvalidAlgorithm.into());
        }
        let k = Ed25519KeyPair::from_seed_unchecked(k.as_bytes());
        let k = k.map_err(|_| ErrorKind::InvalidKeyFormat)?;
        Ok(Box::new(Signs(k)))
    },
    verifier_factory: |a, k| {
        if *a != Algorithm::EdDSA {
            return Err(ErrorKind::InvalidAlgorithm.into());
        }
        Ok(Box::new(Checks(k.try_get_as_bytes()?.to_vec())))
    },
    key_utils: KeyUtils::new_unimplemented(),
};

fn ready() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = OURS.install_default();
    });
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(t: &str) -> Option<[u8; N]> {
    if t.len() != 2 * N || !t.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let mut out = [0; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// The key that checks what this seed signs.
pub fn public_of(seed: &[u8; 32]) -> Id {
    net::player::Key::from_seed(seed).id()
}

impl Ticket {
    pub fn sign(&self, seed: &[u8; 32]) -> Result<Vec<u8>, String> {
        ready();
        let c = Claims {
            iss: hex(&self.database),
            sub: hex(&self.pilot),
            aud: hex(&self.zone),
            cnf: hex(&self.device),
            iat: self.from,
            exp: self.until,
            jti: hex(&self.number),
            name: self.name.clone(),
            squad: self.squad.clone(),
            head: hex(&self.last),
        };
        let key = EncodingKey::from_ed_der(seed);
        let t = encode(&Header::new(Algorithm::EdDSA), &c, &key);
        t.map(String::into_bytes)
            .map_err(|_| "no ticket could be made".into())
    }

    /// `key`: of the database's tickets. `now`: by the database's clock.
    /// Whether it was used before the zone has to know.
    pub fn check(
        b: &[u8],
        key: &Id,
        zone: &Fingerprint,
        device: &Id,
        now: u64,
    ) -> Result<Ticket, Bad> {
        ready();
        if b.len() > LONGEST {
            return Err(Bad::Junk);
        }
        // (Time, zone and computer we look at ourselves: the crate would go
        // by this PC's clock.)
        let mut v = Validation::new(Algorithm::EdDSA);
        (v.validate_exp, v.validate_aud) = (false, false);
        v.required_spec_claims.clear();
        let c = decode::<Claims>(b, &DecodingKey::from_ed_der(key), &v);
        let c = match c {
            Ok(c) => c.claims,
            Err(e) => {
                return Err(match e.kind() {
                    ErrorKind::InvalidSignature
                    | ErrorKind::InvalidAlgorithm
                    | ErrorKind::InvalidAlgorithmName => Bad::NotSigned,
                    _ => Bad::Junk,
                })
            }
        };
        let read = || {
            Some(Ticket {
                database: unhex(&c.iss)?,
                pilot: unhex(&c.sub)?,
                zone: unhex(&c.aud)?,
                device: unhex(&c.cnf)?,
                from: c.iat,
                until: c.exp,
                number: unhex(&c.jti)?,
                name: c.name.clone(),
                squad: c.squad.clone(),
                last: unhex(&c.head)?,
            })
        };
        let t = read().ok_or(Bad::Junk)?;
        if t.zone != *zone {
            return Err(Bad::OtherZone);
        }
        if t.device != *device {
            return Err(Bad::OtherComputer);
        }
        let begun = t.from <= now.saturating_add(GRACE);
        let short = t.until.checked_sub(t.from).is_some_and(|n| n <= LASTS);
        if !begun || !short || now >= t.until {
            return Err(Bad::Over);
        }
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u8; 32] = [7; 32];

    fn sample() -> Ticket {
        Ticket {
            database: [1; 32],
            pilot: [2; 32],
            zone: [3; 32],
            device: [4; 32],
            from: 1000,
            until: 1000 + LASTS,
            number: [5; 16],
            name: "Dave".into(),
            squad: "The Aces".into(),
            last: [6; 32],
        }
    }

    fn check(b: &[u8], now: u64) -> Result<Ticket, Bad> {
        Ticket::check(b, &public_of(&SEED), &[3; 32], &[4; 32], now)
    }

    #[test]
    fn a_ticket_is_read_as_it_was_written() {
        let b = sample().sign(&SEED).unwrap();
        assert_eq!(check(&b, 1100), Ok(sample()));
    }

    #[test]
    fn only_for_that_zone_and_computer() {
        let b = sample().sign(&SEED).unwrap();
        let key = public_of(&SEED);
        let other = Ticket::check(&b, &key, &[9; 32], &[4; 32], 1100);
        assert_eq!(other, Err(Bad::OtherZone));
        let other = Ticket::check(&b, &key, &[3; 32], &[9; 32], 1100);
        assert_eq!(other, Err(Bad::OtherComputer));
    }

    #[test]
    fn it_ends() {
        let b = sample().sign(&SEED).unwrap();
        assert!(check(&b, 1299).is_ok());
        assert_eq!(check(&b, 1300), Err(Bad::Over));
        assert!(check(&b, 1000 - GRACE).is_ok());
        assert_eq!(check(&b, 999 - GRACE), Err(Bad::Over));
        // One that wants to be good for longer than any may.
        let long = Ticket {
            until: 1001 + LASTS,
            ..sample()
        };
        assert_eq!(check(&long.sign(&SEED).unwrap(), 1100), Err(Bad::Over));
    }

    #[test]
    fn nobody_else_can_sign() {
        let b = sample().sign(&[8; 32]).unwrap();
        assert_eq!(check(&b, 1100), Err(Bad::NotSigned));
        let mut b = sample().sign(&SEED).unwrap();
        let middle = b.iter().position(|c| *c == b'.').unwrap() + 20;
        b[middle] = if b[middle] == b'A' { b'B' } else { b'A' };
        assert_eq!(check(&b, 1100), Err(Bad::NotSigned));
    }

    #[test]
    fn the_header_chooses_nothing() {
        // base64url of {"alg":"none"} and of {"typ":"JWT","alg":"HS256"}.
        let none = "eyJhbGciOiJub25lIn0";
        let shared = "eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9";
        let b = String::from_utf8(sample().sign(&SEED).unwrap()).unwrap();
        let claims = b.split('.').nth(1).unwrap();
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &public_of(&SEED));
        let mac = ring::hmac::sign(&key, format!("{shared}.{claims}").as_bytes());
        for forged in [
            format!("{none}.{claims}."),
            format!("{shared}.{claims}.{}", base64url(mac.as_ref())),
            format!("{none}.{claims}.{}", b.split('.').nth(2).unwrap()),
        ] {
            let r = check(forged.as_bytes(), 1100);
            assert!(matches!(r, Err(Bad::NotSigned | Bad::Junk)), "{r:?}");
        }
    }

    fn base64url(b: &[u8]) -> String {
        const ALL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut out = String::new();
        for c in b.chunks(3) {
            let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
            for i in 0..=c.len() {
                out.push(ALL[(n >> (18 - 6 * i)) as usize & 63] as char);
            }
        }
        out
    }

    #[test]
    fn it_stays_short() {
        let t = Ticket {
            name: "W".repeat(24),
            squad: "W".repeat(23),
            until: u64::from(u32::MAX),
            from: u64::from(u32::MAX) - LASTS,
            ..sample()
        };
        let n = t.sign(&SEED).unwrap().len();
        assert!(n <= LONGEST, "{n}");
        assert_eq!(check(&vec![b'a'; LONGEST + 1], 1100), Err(Bad::Junk));
        for junk in [&b""[..], b".", b"..", b"a.b.c", b"\xff\xfe.\0."] {
            assert!(check(junk, 1100).is_err());
        }
    }
}
