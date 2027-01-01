//! What a pilot can do, in his own hand. What he does with his password (the
//! master key) counts at once, and so does a new password by a code from his
//! email, which the pilot database signs along. Nothing waits (owner,
//! 2026-12-31). What follows from it all: [`crate::story`].

use net::cert::sha256;
use net::msg::{R, W};
use net::player::{Id, Proof};

pub type Hash = [u8; 32];
/// After this many seconds an end of a story isn't given up for another one.
pub const WAIT: u64 = 7 * 24 * 3600;
/// Computers of one pilot.
pub const MOST_DEVICES: usize = 16;
/// Continuum's longest.
pub const LONGEST_NAME: usize = 23;
/// Longest entry, in bytes.
pub const MAX_ENTRY: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    /// A new pilot. His id is the key of the computer he was made on.
    Register { name: String, master: Id },
    /// One more computer.
    Device(Id),
    /// A new password, or computers removed: another master key. `keep`:
    /// the computers that stay.
    Renew { master: Id, keep: Vec<Id> },
    /// The password is forgotten: a new one, by a code from his email. Signed by
    /// this computer, the new password, and who is in [`Deed::Vouch`]. `keep`:
    /// the other computers that stay.
    Reset {
        master: Id,
        device: Id,
        keep: Vec<Id>,
    },
    /// Another name: somebody else had his where groups of directories
    /// joined. `work`: as for a new pilot.
    Rename { name: String, work: u64 },
    /// This pilot database may say that his code by email was right. Nobody: it
    /// was never linked; once it is, that one has to sign a change too.
    Vouch(Vec<Id>),
    /// Two ends of his story, made where directories couldn't reach each
    /// other: this one counts, not the one that ended so.
    Unite(Hash),
    /// About squads: the computer's hand is enough.
    Squad(crate::squads::SquadDeed),
}

/// What a pilot did, in his own hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    pub pilot: Id,
    /// His entry before this one, so that nothing counts twice.
    pub after: Hash,
    pub deed: Deed,
    pub sigs: Vec<Proof>,
}

impl Deed {
    fn write(&self, w: W) -> W {
        match self {
            Deed::Register { name, master } => w.u8(1).text(name).raw(master),
            Deed::Device(d) => w.u8(2).raw(d),
            Deed::Renew { master, keep } => w.u8(3).raw(master).list(keep, |w, k| w.raw(k)),
            Deed::Reset {
                master,
                device,
                keep,
            } => (w.u8(16).raw(master).raw(device)).list(keep, |w, k| w.raw(k)),
            Deed::Rename { name, work } => w.u8(12).text(name).u64(*work),
            Deed::Vouch(all) => w.u8(13).list(all, |w, k| w.raw(k)),
            Deed::Unite(h) => w.u8(14).raw(h),
            Deed::Squad(d) => d.write(w.u8(15)),
        }
    }

    fn read(r: &mut R) -> Option<Deed> {
        Some(match r.u8()? {
            1 => Deed::Register {
                name: r.text(LONGEST_NAME)?,
                master: r.take()?,
            },
            2 => Deed::Device(r.take()?),
            3 => Deed::Renew {
                master: r.take()?,
                keep: (r.list(|r| r.take())).filter(|k| k.len() <= MOST_DEVICES)?,
            },
            12 => Deed::Rename {
                name: r.text(LONGEST_NAME)?,
                work: r.u64()?,
            },
            13 => Deed::Vouch((r.list(|r| r.take())).filter(|k| k.len() <= 1)?),
            14 => Deed::Unite(r.take()?),
            16 => Deed::Reset {
                master: r.take()?,
                device: r.take()?,
                keep: (r.list(|r| r.take())).filter(|k| k.len() <= MOST_DEVICES)?,
            },
            15 => Deed::Squad(crate::squads::SquadDeed::read(r)?),
            _ => return None,
        })
    }
}

impl Signed {
    /// What is signed: for this book, pilot and moment only.
    pub(crate) fn words(book: &Id, pilot: &Id, after: &Hash, deed: &Deed) -> Vec<u8> {
        let head = b"subspace-eternal: my pilot in the book\0";
        let w = W(head.to_vec()).raw(book).raw(pilot).raw(after);
        deed.write(w).0
    }

    #[cfg(test)]
    pub fn new(
        book: &Id,
        pilot: Id,
        after: Hash,
        deed: Deed,
        keys: &[&net::player::Key],
    ) -> Signed {
        let words = Signed::words(book, &pilot, &after, &deed);
        Signed {
            pilot,
            after,
            sigs: keys.iter().map(|k| k.sign_words(&words)).collect(),
            deed,
        }
    }

    /// What the next thing he signs follows on. (Not the entry's hash: put into the book again in another
    /// place, it must still fit.)
    pub fn link(&self) -> Hash {
        sha256(&self.write(W(Vec::new())).0)
    }

    pub fn write(&self, w: W) -> W {
        let w = self.deed.write(w.raw(&self.pilot).raw(&self.after));
        w.list(&self.sigs, |w, s| w.raw(s))
    }

    pub fn read(r: &mut R) -> Option<Signed> {
        Some(Signed {
            pilot: r.take()?,
            after: r.take()?,
            deed: Deed::read(r)?,
            sigs: (r.list(|r| r.take())).filter(|s| s.len() <= 4)?,
        })
    }
}

/// A name as it may be registered.
pub fn good_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("A pilot needs a name.");
    }
    if name.len() > LONGEST_NAME {
        return Err("That name is too long.");
    }
    if !name.bytes().all(|b| (b' '..=b'~').contains(&b)) {
        return Err("A name has only letters, digits and signs of an English keyboard.");
    }
    if name.contains(':') || name.starts_with('^') {
        return Err("A name can't have a colon in it, or ^ in front.");
    }
    if name.trim() != name || name.contains("  ") {
        return Err("A name can't have spaces around it, or two in a row.");
    }
    Ok(())
}

pub const NAME_TAKEN: &str = "Somebody else has that name already.";
