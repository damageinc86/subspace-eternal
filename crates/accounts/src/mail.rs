//! Recovery codes by email, sent from an account the database's owner made
//! for that.

use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// The account it sends from.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Sender {
    /// "smtp.gmail.com"
    pub server: String,
    pub port: u16,
    pub address: String,
    pub password: String,
}

/// (Its password is never printed.)
impl std::fmt::Debug for Sender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sender({}:{})", self.server, self.port)
    }
}

/// Nothing is wrong with the account.
pub const REFUSED: &str = "The mail server doesn't take a message for that address.";

pub const GMAIL: (&str, u16) = ("smtp.gmail.com", 465);

/// An address as it is compared: `None` if it can't be one.
pub fn clean_address(t: &str) -> Option<String> {
    let t = t.trim().to_ascii_lowercase();
    let (name, home) = t.split_once('@')?;
    let good = !name.is_empty()
        && home.contains('.')
        && !home.contains('@')
        && t.len() <= crate::say::MAX_EMAIL
        && t.bytes().all(|b| b.is_ascii_graphic())
        && t.parse::<lettre::Address>().is_ok();
    good.then_some(t)
}

impl Sender {
    pub fn is_set(&self) -> bool {
        !self.server.is_empty() && !self.address.is_empty() && !self.password.is_empty()
    }

    /// Send it now; waits until it is out. `Err`: what the mail server says.
    pub fn send(&self, to: &str, subject: &str, text: &str) -> Result<(), String> {
        if let Some(all) = KEPT.get() {
            let mut all = all.lock().unwrap_or_else(|e| e.into_inner());
            all.push((to.to_owned(), text.to_owned()));
            return Ok(());
        }
        let bad = "That isn't an email address.";
        let from: Mailbox = format!("Subspace Eternal <{}>", self.address)
            .parse()
            .map_err(|_| bad)?;
        let to: Mailbox = to.parse().map_err(|_| bad)?;
        let m = Message::builder()
            .from(from)
            .to(to)
            .subject(subject)
            .body(text.to_owned())
            .map_err(|e| e.to_string())?;
        // Always over TLS: from the start, or agreed on before anything else.
        let t = if self.port == 465 {
            SmtpTransport::relay(&self.server)
        } else {
            SmtpTransport::starttls_relay(&self.server)
        };
        let password = self.password.replace(' ', "");
        let t = t
            .map_err(|e| e.to_string())?
            .port(self.port)
            .timeout(Some(Duration::from_secs(20)))
            .credentials(Credentials::new(self.address.clone(), password))
            .build();
        t.send(&m).map(|_| ()).map_err(|e| {
            if e.is_permanent() && e.to_string().contains("535") {
                "The mail server doesn't take that address and password.".into()
            } else if e.is_permanent() {
                // (So one wrong address isn't taken for trouble.)
                REFUSED.into()
            } else {
                // (Some servers repeat the address: nobody is to read it.)
                let t = e.to_string();
                let words = t.split_whitespace();
                let t: Vec<&str> = words
                    .map(|w| if w.contains('@') { "..." } else { w })
                    .collect();
                format!("The mail server can't be used: {}", t.join(" "))
            }
        })
    }
}

static KEPT: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();

/// For tests of other parts: from now on nothing is sent by this program; what would
/// be is here.
#[doc(hidden)]
pub fn keep_letters() -> &'static Mutex<Vec<(String, String)>> {
    KEPT.get_or_init(Mutex::default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_read_the_same_every_time() {
        assert_eq!(clean_address(" Dave@Mail.COM ").unwrap(), "dave@mail.com");
        for bad in ["", "dave", "@mail.com", "a@b", "a b@mail.com", "a@b@c.de"] {
            assert_eq!(clean_address(bad), None, "{bad}");
        }
        let s = Sender {
            password: "hush".into(),
            ..Default::default()
        };
        assert!(!format!("{s:?}").contains("hush"));
    }
}
