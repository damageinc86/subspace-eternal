//! Proving a password without telling it (OPAQUE, RFC 9807). Neither side
//! learns anything from the other's messages that helps to guess it; only
//! what the database keeps could be guessed at, slowly ([`crate::lock`]).

use opaque_ke::{
    CipherSuite, ClientLogin, ClientLoginFinishParameters, ClientRegistration,
    ClientRegistrationFinishParameters, CredentialFinalization, CredentialRequest,
    CredentialResponse, RegistrationRequest, RegistrationResponse, RegistrationUpload, ServerLogin,
    ServerLoginParameters, ServerRegistration, ServerSetup,
};

use rand_core::OsRng;

struct Suite;

impl CipherSuite for Suite {
    type OprfCs = opaque_ke::Ristretto255;
    type KeyExchange = opaque_ke::TripleDh<opaque_ke::Ristretto255, sha2::Sha512>;
    /// (What goes in is stretched already.)
    type Ksf = opaque_ke::ksf::Identity;
}

/// The game sets a password.
pub struct Setting(ClientRegistration<Suite>);

impl Setting {
    /// And what to send.
    pub fn begin(secret: &[u8; 32]) -> Option<(Setting, Vec<u8>)> {
        let r = ClientRegistration::<Suite>::start(&mut OsRng, secret).ok()?;
        Some((Setting(r.state), r.message.serialize().to_vec()))
    }

    /// With the database's answer: what it is to keep.
    pub fn end(self, secret: &[u8; 32], answer: &[u8]) -> Option<Vec<u8>> {
        let a = RegistrationResponse::deserialize(answer).ok()?;
        let p = ClientRegistrationFinishParameters::default();
        let r = self.0.finish(&mut OsRng, secret, a, p).ok()?;
        Some(r.message.serialize().to_vec())
    }
}

/// The game proves one.
pub struct Proving(ClientLogin<Suite>);

impl Proving {
    pub fn begin(secret: &[u8; 32]) -> Option<(Proving, Vec<u8>)> {
        let r = ClientLogin::<Suite>::start(&mut OsRng, secret).ok()?;
        Some((Proving(r.state), r.message.serialize().to_vec()))
    }

    /// `None`: the password is wrong.
    pub fn end(self, secret: &[u8; 32], answer: &[u8]) -> Option<Vec<u8>> {
        let a = CredentialResponse::deserialize(answer).ok()?;
        let p = ClientLoginFinishParameters::default();
        let r = self.0.finish(&mut OsRng, secret, a, p).ok()?;
        Some(r.message.serialize().to_vec())
    }
}

/// The database's side. Without its secret nobody can use what is kept.
pub struct Lodge(ServerSetup<Suite>);

/// Waits for the game's last word.
pub struct Asked(ServerLogin<Suite>);

impl Default for Lodge {
    fn default() -> Self {
        Lodge(ServerSetup::new(&mut OsRng))
    }
}

impl Lodge {
    pub fn bytes(&self) -> Vec<u8> {
        self.0.serialize().to_vec()
    }

    pub fn from_bytes(b: &[u8]) -> Option<Lodge> {
        ServerSetup::deserialize(b).ok().map(Lodge)
    }

    /// Somebody sets a password for this name.
    pub fn set(&self, name: &str, request: &[u8]) -> Option<Vec<u8>> {
        let r = RegistrationRequest::deserialize(request).ok()?;
        let id = name.to_ascii_lowercase();
        let r = ServerRegistration::<Suite>::start(&self.0, r, id.as_bytes()).ok()?;
        Some(r.message.serialize().to_vec())
    }

    /// Somebody wants to prove it. `kept`: what [`keep`] gave; none if there
    /// is no such pilot, which he isn't told by this answer.
    pub fn ask(&self, name: &str, kept: Option<&[u8]>, request: &[u8]) -> Option<(Asked, Vec<u8>)> {
        let r = CredentialRequest::deserialize(request).ok()?;
        let kept = match kept {
            Some(k) => Some(ServerRegistration::<Suite>::deserialize(k).ok()?),
            None => None,
        };
        let id = name.to_ascii_lowercase();
        let p = ServerLoginParameters::default();
        let r = ServerLogin::start(&mut OsRng, &self.0, kept, r, id.as_bytes(), p).ok()?;
        Some((Asked(r.state), r.message.serialize().to_vec()))
    }
}

impl Asked {
    pub fn is_right(self, last: &[u8]) -> bool {
        CredentialFinalization::deserialize(last)
            .is_ok_and(|f| self.0.finish(f, ServerLoginParameters::default()).is_ok())
    }
}

/// What the database keeps of the game's last message.
pub fn keep(upload: &[u8]) -> Option<Vec<u8>> {
    let u = RegistrationUpload::<Suite>::deserialize(upload).ok()?;
    Some(ServerRegistration::finish(u).serialize().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enter(l: &Lodge, name: &str, kept: Option<&[u8]>, secret: &[u8; 32]) -> bool {
        let (p, m) = Proving::begin(secret).unwrap();
        let (asked, answer) = l.ask(name, kept, &m).unwrap();
        p.end(secret, &answer).is_some_and(|m| asked.is_right(&m))
    }

    #[test]
    fn only_the_right_password_gets_in() {
        let l = Lodge::default();
        let (s, m) = Setting::begin(&[7; 32]).unwrap();
        let kept = keep(&s.end(&[7; 32], &l.set("Dave", &m).unwrap()).unwrap()).unwrap();
        let l = Lodge::from_bytes(&l.bytes()).unwrap();
        assert!(enter(&l, "dave", Some(&kept), &[7; 32]));
        assert!(!enter(&l, "Dave", Some(&kept), &[8; 32]));
        assert!(!enter(&l, "Ace", Some(&kept), &[7; 32]), "another's");
        assert!(!enter(&l, "Dave", None, &[7; 32]));
        assert!(!enter(&Lodge::default(), "Dave", Some(&kept), &[7; 32]));
        assert!(l.ask("Dave", None, b"junk").is_none() && keep(b"junk").is_none());
    }
}
