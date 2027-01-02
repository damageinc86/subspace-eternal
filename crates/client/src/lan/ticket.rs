//! A ticket for a zone's door ([`accounts::ticket`]), got while joining.

use super::pilots::{database, open, Which};
use accounts::pilot::Pass;
use net::cert::Fingerprint;
use net::player::Id;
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
fn get(
    dir: &Path,
    directories: &[String],
    who: Which,
    (zone, db): (&Fingerprint, &Id),
) -> Result<Pass, String> {
    let mut a = open(dir, who)?;
    let mut t = database(dir, directories, db)?;
    // (The game has only just started, perhaps.)
    if !a.is_logged_in() {
        a.resume(&mut t)?;
    }
    let ticket = Some(a.ticket(&mut t, zone)?);
    // (His story, as it is now: the ticket says how far it goes.)
    Ok(Pass { ticket, ..a.pass() })
}

/// From the pilot database of the player's directories, for pilot `who`.
/// `db`: whose tickets the zone takes.
pub fn fetch(
    dir: &Path,
    directories: Vec<String>,
    (who, zone): (Which, Fingerprint),
    db: Id,
) -> Fetching {
    let (tell, answer) = channel();
    let dir = dir.to_owned();
    std::thread::spawn(move || {
        let _ = tell.send(get(&dir, &directories, who, (&zone, &db)));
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
        let late = || Err("The PFRS doesn't answer.".to_owned());
        match self.answer.try_recv() {
            Ok(r) => Some((r, took)),
            Err(TryRecvError::Disconnected) => Some((late(), took)),
            Err(TryRecvError::Empty) => (took >= LONGEST).then(|| (late(), took)),
        }
    }
}
