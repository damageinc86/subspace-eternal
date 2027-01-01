//! A ticket for a zone's door ([`accounts::ticket`]), got while joining.

use super::pilots::{open, talk, Which};
use accounts::pilot::Pass;
use net::cert::Fingerprint;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// Nobody waits longer. (Without one the zone says what it thinks of it.)
const LONGEST: Duration = Duration::from_secs(8);

/// It is on its way.
pub struct Fetching {
    began: Instant,
    answer: Receiver<Result<Pass, String>>,
}

/// What a pilot shows at this zone's door, with a ticket in it.
fn get(dir: &Path, directories: &[String], who: Which, zone: &Fingerprint) -> Result<Pass, String> {
    let mut a = open(dir, who)?;
    let mut t = talk(dir, directories, &who.0)?;
    let ticket = Some(a.ticket(&mut t, zone)?);
    // (His story, as it is now: the ticket says how far it goes.)
    Ok(Pass { ticket, ..a.pass() })
}

/// From the pilot database of the player's directories, for pilot `who`.
pub fn fetch(dir: &Path, directories: Vec<String>, who: Which, zone: Fingerprint) -> Fetching {
    let (tell, answer) = channel();
    let dir = dir.to_owned();
    std::thread::spawn(move || {
        let _ = tell.send(get(&dir, &directories, who, &zone));
    });
    Fetching {
        began: Instant::now(),
        answer,
    }
}

impl Fetching {
    /// `None`: not yet.
    pub fn done(&self) -> Option<(Result<Pass, String>, Duration)> {
        let took = self.began.elapsed();
        let late = || Err("The pilot database doesn't answer.".to_owned());
        match self.answer.try_recv() {
            Ok(r) => Some((r, took)),
            Err(TryRecvError::Disconnected) => Some((late(), took)),
            Err(TryRecvError::Empty) => (took >= LONGEST).then(|| (late(), took)),
        }
    }
}
