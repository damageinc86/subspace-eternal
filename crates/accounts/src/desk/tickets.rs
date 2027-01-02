//! Tickets for the doors of zones ([`crate::ticket`]). Only a pilot database
//! gives them, not a directory with pilots of its own.

use super::{Desk, MINUTE, SLOWLY};
use crate::say::{ticket_words, Tell};
use crate::ticket::{public_of, Ticket, LASTS};
use net::cert::Fingerprint;
use net::player::{random, Id, Proof, NOBODY};
use net::veil::{self, Lock};

const FILE: &str = "tickets.key";
/// To one pilot in a minute.
const MOST: u32 = 30;
const NONE: &str = "This directory gives no tickets.";

/// What they are signed with. (Not the database's own key: this one can be
/// made anew.)
#[derive(Default)]
pub(super) struct Tickets(Option<[u8; 32]>);

impl Tickets {
    pub(super) fn given(&self) -> bool {
        self.0.is_some()
    }
}

impl Desk {
    /// From now on, as in every start before.
    pub fn give_tickets(&mut self) -> Result<(), String> {
        let at = self.dir.join(FILE);
        let seed = match veil::read(&at, Lock::default()) {
            Ok(b) => b
                .try_into()
                .map_err(|_| format!("The file {FILE} in {} is damaged.", self.dir.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let new = random()?;
                veil::write(&at, Lock::default(), &new)?;
                new
            }
            Err(e) => return Err(format!("{}: {e}", at.display())),
        };
        self.tickets = Tickets(Some(seed));
        self.people.firm = true;
        Ok(())
    }

    /// The key that checks them, in our hand.
    pub(super) fn tickets_key(&self) -> (Id, Proof) {
        let Some(seed) = &self.tickets.0 else {
            return (NOBODY, [0; 64]);
        };
        let id = public_of(seed);
        (id, self.key.sign_words(&ticket_words(&id)))
    }

    /// For this pilot, who proved that he sits at `device`.
    pub(super) fn ticket(
        &mut self,
        pilot: Id,
        device: Id,
        zone: Fingerprint,
        now: u64,
    ) -> Result<Tell, String> {
        let seed = self.tickets.0.ok_or(NONE)?;
        let who = format!("ticket|{}", super::hex(&pilot));
        if self.tally.over(who, MINUTE, MOST, now) {
            return Err(SLOWLY.into());
        }
        let last = self.people.story(&pilot).ok_or(super::JUNK)?.face().last;
        let r = random()?;
        let t = Ticket {
            database: self.key.id(),
            pilot,
            zone,
            device,
            from: now,
            until: now + LASTS,
            number: std::array::from_fn(|i| r[i]),
            name: self.people.shown(&pilot).unwrap_or_default(),
            squad: self.people.squad_name(&pilot).unwrap_or_default(),
            last,
        };
        t.sign(&seed).map(Tell::Ticket)
    }
}
