//! What a pilot can do, in his own hand. With the password (the master key)
//! it counts at once. Without it a request waits [`WAIT`], and the password
//! stops it. Twelve words, if the pilot has them, stand above the password.
//! What follows from it all: [`crate::story`].

use net::cert::sha256;
use net::msg::{R, W};
use net::player::{Id, Proof};

pub type Hash = [u8; 32];
/// A request made without the password counts after this many seconds.
pub const WAIT: u64 = 7 * 24 * 3600;
/// Computers of one pilot.
pub const MOST_DEVICES: usize = 16;
/// Open requests by email for one pilot.
pub const MOST_MAILS: usize = 4;
/// Continuum's longest.
pub const LONGEST_NAME: usize = 23;
/// Longest entry, in bytes.
pub const MAX_ENTRY: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// One of the pilot's computers.
    Device,
    /// The database, after a code sent by email.
    Email,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    /// A new pilot. His id is the key of the computer he was made on.
    Register {
        name: String,
        master: Id,
        /// The database may ask for a new password by email.
        recovery: bool,
    },
    /// One more computer.
    Device(Id),
    /// A new password, or computers removed: another master key. `keep`:
    /// the computers that stay.
    Renew {
        master: Id,
        keep: Vec<Id>,
    },
    Recovery(bool),
    /// Without the password: a new one. `device`: the computer it is asked
    /// from, the only one that stays.
    Ask {
        by: By,
        master: Id,
        device: Id,
    },
    /// Twelve words from now on, or others than before.
    Words(Id),
    /// That request isn't his.
    Stop(Hash),
    /// A new password with the words.
    ByWords {
        master: Id,
        device: Id,
    },
    /// By who keeps the book: where he is, and who goes on without him.
    Keep {
        address: String,
        spares: Vec<Spare>,
    },
    /// Another keeper from here on. (`pilot`: his key. He signs it.)
    Take {
        address: String,
        /// He was no spare: everybody was gone.
        revived: bool,
    },
    // From here on only in a pilot's story ([`crate::story`]).
    /// This request of his has waited long enough, and counts.
    Count(Hash),
    /// Another name: somebody else had his where groups of directories
    /// joined. `work`: as for a new pilot.
    Rename {
        name: String,
        work: u64,
    },
    /// These directories may say that he asked by email. None: nobody may.
    Vouch(Vec<Id>),
    /// Two ends of his story, made where directories couldn't reach each
    /// other: this one counts, not the one that ended so.
    Unite(Hash),
    /// About squads: the computer's hand is enough.
    Squad(crate::squads::SquadDeed),
}

/// Somebody who goes on with the book if its keeper is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spare {
    pub key: Id,
    pub address: String,
}

/// Spares of one book.
pub const MOST_SPARES: usize = 8;
pub const LONGEST_ADDRESS: usize = 120;

/// What a pilot did, in his own hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    pub pilot: Id,
    /// His entry before this one, so that nothing counts twice. (Of `Stop`
    /// the request itself says that.)
    pub after: Hash,
    pub deed: Deed,
    pub sigs: Vec<Proof>,
}

impl Deed {
    fn write(&self, w: W) -> W {
        match self {
            Deed::Register {
                name,
                master,
                recovery,
            } => w.u8(1).text(name).raw(master).u8(u8::from(*recovery)),
            Deed::Device(d) => w.u8(2).raw(d),
            Deed::Renew { master, keep } => w.u8(3).raw(master).list(keep, |w, k| w.raw(k)),
            Deed::Recovery(on) => w.u8(4).u8(u8::from(*on)),
            Deed::Ask { by, master, device } => w
                .u8(5)
                .u8(u8::from(*by == By::Email))
                .raw(master)
                .raw(device),
            Deed::Words(k) => w.u8(6).raw(k),
            Deed::Stop(h) => w.u8(7).raw(h),
            Deed::ByWords { master, device } => w.u8(8).raw(master).raw(device),
            Deed::Keep { address, spares } => {
                (w.u8(9).text(address)).list(spares, |w, s| w.raw(&s.key).text(&s.address))
            }
            Deed::Take { address, revived } => w.u8(10).text(address).u8(u8::from(*revived)),
            Deed::Count(h) => w.u8(11).raw(h),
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
                recovery: r.flag()?,
            },
            2 => Deed::Device(r.take()?),
            3 => Deed::Renew {
                master: r.take()?,
                keep: (r.list(|r| r.take())).filter(|k| k.len() <= MOST_DEVICES)?,
            },
            4 => Deed::Recovery(r.flag()?),
            5 => Deed::Ask {
                by: if r.flag()? { By::Email } else { By::Device },
                master: r.take()?,
                device: r.take()?,
            },
            6 => Deed::Words(r.take()?),
            7 => Deed::Stop(r.take()?),
            8 => Deed::ByWords {
                master: r.take()?,
                device: r.take()?,
            },
            9 => Deed::Keep {
                address: address(r)?,
                spares: (r.list(|r| {
                    Some(Spare {
                        key: r.take()?,
                        address: address(r)?,
                    })
                }))
                .filter(|s| s.len() <= MOST_SPARES)?,
            },
            10 => Deed::Take {
                address: address(r)?,
                revived: r.flag()?,
            },
            11 => Deed::Count(r.take()?),
            12 => Deed::Rename {
                name: r.text(LONGEST_NAME)?,
                work: r.u64()?,
            },
            13 => Deed::Vouch((r.list(|r| r.take())).filter(|k| k.len() <= 2)?),
            14 => Deed::Unite(r.take()?),
            15 => Deed::Squad(crate::squads::SquadDeed::read(r)?),
            _ => return None,
        })
    }
}

/// (It is shown to people.)
fn address(r: &mut R) -> Option<String> {
    let t = r.text(LONGEST_ADDRESS)?;
    t.bytes().all(|b| (b'!'..=b'~').contains(&b)).then_some(t)
}

impl Deed {
    /// It is about who keeps the book, not about a pilot.
    pub fn is_of_keepers(&self) -> bool {
        matches!(self, Deed::Keep { .. } | Deed::Take { .. })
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

    /// What the next thing he signs follows on, and what a [`Deed::Stop`]
    /// names. (Not the entry's hash: put into the book again in another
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
