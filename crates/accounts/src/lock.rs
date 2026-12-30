//! What a password does on the pilot's own computer: made slow to guess,
//! it opens the locked master key and proves itself to the database.

use net::player::{random, Id, Key};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use zeroize::{Zeroize, Zeroizing};

/// A key's 32 bytes; wiped when done with.
pub type Seed = Zeroizing<[u8; 32]>;

/// Memory in KiB and rounds of Argon2id: about half a second on an old PC.
const MEMORY: u32 = 128 * 1024;
const ROUNDS: u32 = 3;

pub fn new_seed() -> Result<Seed, String> {
    random().map(Zeroizing::new)
}

/// A password, stretched.
pub struct Stretched {
    /// For [`crate::login`].
    pub login: Seed,
    lock: Seed,
}

/// Letters of a pilot code: none that looks like another.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE: usize = 8;

fn code_of(r: &[u8; 32]) -> String {
    let c = r[..CODE]
        .iter()
        .map(|b| LETTERS[usize::from(b % 32)] as char);
    let c: String = c.collect();
    format!("{}-{}", &c[..4], &c[4..])
}

/// A pilot code: 40 bits by chance. Mixed into the password, it makes even a
/// weak one useless to guess for whoever has a database's files (owner,
/// 2026-12-27). Needed on a new computer only.
pub fn make_code() -> Result<String, String> {
    // (Tests type it.)
    if cfg!(test) {
        return Ok("TEST-C0DE".into());
    }
    random().map(|r| code_of(&r))
}

/// A pilot code as typed. Empty: a pilot from before there were codes.
pub fn read_code(typed: &str) -> Result<String, String> {
    let c = typed.chars().filter(|c| !c.is_whitespace() && *c != '-');
    let c: String = (c.map(|c| match c.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        c => c,
    }))
    .collect();
    if c.is_empty() {
        return Ok(c);
    }
    if c.len() != CODE || !c.bytes().all(|b| LETTERS.contains(&b)) {
        return Err("A pilot code has 8 letters and digits, such as K7QF-29XM.".into());
    }
    Ok(format!("{}-{}", &c[..4], &c[4..]))
}

/// Takes long and much memory, on purpose: not on the drawing thread.
pub fn stretch(book: &Id, name: &str, password: &str) -> Result<Stretched, String> {
    stretch_with(book, name, password, "")
}

/// With the pilot code.
pub fn stretch_with(
    book: &Id,
    name: &str,
    password: &str,
    code: &str,
) -> Result<Stretched, String> {
    use argon2::{Algorithm, Argon2, Params, Version};
    let words = b"subspace-eternal: password of\0";
    let name = name.to_ascii_lowercase();
    let salt = net::cert::sha256(&[words, &book[..], name.as_bytes()].concat());
    let password = Zeroizing::new(if code.is_empty() {
        password.to_owned()
    } else {
        format!("{code}\0{password}")
    });
    let mut out = Zeroizing::new([0u8; 64]);
    let p = Params::new(MEMORY, ROUNDS, 1, Some(64)).map_err(|e| e.to_string())?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
        .hash_password_into(password.as_bytes(), &salt, &mut out[..])
        .map_err(|_| "This computer has too little free memory for that.")?;
    let mut s = Stretched {
        login: Zeroizing::new([0; 32]),
        lock: Zeroizing::new([0; 32]),
    };
    s.login.copy_from_slice(&out[..32]);
    s.lock.copy_from_slice(&out[32..]);
    Ok(s)
}

/// The key a squad's password opens. Lighter than a pilot's: it is known to
/// many anyway, and whoever guesses it is only in the squad until its owner
/// sees him.
pub fn gate(salt: &[u8; 16], password: &str) -> Result<Key, String> {
    use argon2::{Algorithm, Argon2, Params, Version};
    let salt = net::cert::sha256(&[&b"subspace-eternal: password of a squad\0"[..], salt].concat());
    let mut out = Zeroizing::new([0u8; 32]);
    let p = Params::new(MEMORY, ROUNDS, 1, Some(32)).map_err(|e| e.to_string())?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
        .hash_password_into(password.as_bytes(), &salt, &mut out[..])
        .map_err(|_| "This computer has too little free memory for that.")?;
    Ok(Key::from_seed(&out))
}

impl Stretched {
    fn key(&self) -> LessSafeKey {
        let k = UnboundKey::new(&AES_256_GCM, &self.lock[..]).expect("32 bytes are a key");
        LessSafeKey::new(k)
    }

    /// The master key, locked. Anybody may have this.
    pub fn lock_up(&self, pilot: &Id, master: &Seed) -> Result<Vec<u8>, String> {
        let nonce: [u8; 12] = random()?[..12].try_into().expect("12 bytes");
        let mut b = master.to_vec();
        self.key()
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(pilot),
                &mut b,
            )
            .map_err(|_| "The key couldn't be locked.")?;
        Ok([&nonce[..], &b].concat())
    }

    /// `None`: the wrong password.
    pub fn open(&self, pilot: &Id, locked: &[u8]) -> Option<Seed> {
        let (nonce, rest) = locked.split_first_chunk::<12>()?;
        let mut b = rest.to_vec();
        let nonce = Nonce::assume_unique_for_key(*nonce);
        let open = self.key().open_in_place(nonce, Aad::from(pilot), &mut b);
        let seed = open.ok().and_then(|s| <[u8; 32]>::try_from(&*s).ok());
        b.zeroize();
        seed.map(Zeroizing::new)
    }
}

/// An email address, scrambled as slowly as a password.
pub fn mark(pilot: &Id, address: &str) -> Result<[u8; 32], String> {
    stretch(pilot, "email", address).map(|s| *s.login)
}

/// Shortest password.
pub const SHORTEST: usize = 10;
pub const LONGEST: usize = 100;

/// What people take first, and so what is guessed first.
const COMMON: &str = "password passwort passw pass qwerty qwertyuiop qwertz asdfgh asdfghjkl \
    zxcvbn zxcvbnm iloveyou loveyou welcome letmein admin administrator monkey dragon football \
    baseball basketball superman batman princess sunshine master shadow michael jordan hunter \
    killer trustno charlie starwars whatever computer internet secret login access hello freedom \
    summer winter spring autumn mustang jennifer jessica ashley daniel thomas robert soccer \
    hockey cheese pokemon minecraft fortnite google facebook samsung gamer gaming player \
    subspace continuum eternal subspaceeternal spaceship warbird javelin spider leviathan terrier \
    weasel lancaster shark trench trenchwars changeme default test testing qazwsx qazwsxedc abc \
    abcdef abcdefgh abcdefghij blink matrix ninja phoenix diamond silver golden orange purple \
    liverpool arsenal chelsea barcelona america canada mexico angel lovely family forever";

/// Why a password won't do.
pub fn weak(password: &str, name: &str) -> Option<&'static str> {
    let n = password.chars().count();
    if n < SHORTEST {
        return Some("Take at least 10 letters. Several words are easy to remember.");
    }
    if password.len() > LONGEST {
        return Some("That password is too long.");
    }
    let low = password.to_lowercase();
    if name.len() >= 3 && low.contains(&name.to_lowercase()) {
        return Some("Your name must not be part of it.");
    }
    let mut kinds: Vec<char> = low.chars().collect();
    kinds.sort_unstable();
    kinds.dedup();
    if kinds.len() < 5 {
        return Some("That is too easy to guess: it repeats a few letters.");
    }
    // One common word with digits and signs around it, or for letters.
    let letter = |c: char| c.is_alphabetic();
    let core = low.trim_matches(|c: char| !letter(c) && !"@$01345".contains(c));
    let tail = core.trim_end_matches(|c: char| !letter(c));
    for t in [core, tail, core.trim_matches(|c: char| !letter(c))] {
        let t: String = t
            .chars()
            .map(|c| match c {
                '0' => 'o',
                '1' => 'i',
                '3' => 'e',
                '4' | '@' => 'a',
                '5' | '$' => 's',
                c => c,
            })
            .collect();
        if t.chars().filter(|c| letter(*c)).count() < 4 || COMMON.split_whitespace().any(|w| w == t)
        {
            return Some("That is too easy to guess. Several words are better.");
        }
        let half = t.len() / 2;
        if t.is_char_boundary(half) && t[..half] == t[half..] {
            return Some("That is too easy to guess: it says the same twice.");
        }
    }
    None
}

fn list() -> &'static [&'static str; 2048] {
    bip39::Language::English.word_list()
}

/// A password of four words.
pub fn make_password() -> Result<Zeroizing<String>, String> {
    let r = Zeroizing::new(random()?);
    let word = |i: usize| {
        let n = usize::from(u16::from_le_bytes([r[2 * i], r[2 * i + 1]]));
        // (2048 of 65536: every word as often as any other.)
        list()[n % 2048]
    };
    let all: Vec<&str> = (0..4).map(word).collect();
    Ok(Zeroizing::new(all.join("-")))
}

/// Twelve recovery words.
pub fn make_words() -> Result<Zeroizing<String>, String> {
    let r = Zeroizing::new(random()?);
    let m = bip39::Mnemonic::from_entropy(&r[..16]).map_err(|e| e.to_string())?;
    Ok(Zeroizing::new(m.to_string()))
}

/// The key of twelve words, as typed. `Err`: what is wrong with them.
pub fn key_of_words(typed: &str) -> Result<Key, String> {
    let clean: Vec<String> = typed.split_whitespace().map(str::to_lowercase).collect();
    if clean.len() != 12 {
        return Err(format!("These are {} words, not 12.", clean.len()));
    }
    if let Some(w) = clean.iter().find(|w| !list().contains(&w.as_str())) {
        return Err(format!("\"{w}\" isn't one of the possible words. A slip?"));
    }
    let m = bip39::Mnemonic::parse_normalized(&clean.join(" "))
        .map_err(|_| "One of the words is wrong, or their order.")?;
    let head = b"subspace-eternal: key of twelve words\0";
    let bytes = Zeroizing::new([&head[..], &m.to_entropy()].concat());
    let seed = Zeroizing::new(net::cert::sha256(&bytes));
    Ok(Key::from_seed(&seed))
}

/// Bits that must be 0: 10 seconds (a new computer) to 30 (an old one; measured:
/// 15 million tries a second with SHA instructions) for every new pilot, so that nobody takes names by the thousand. All see it, whoever
/// made him.
static EFFORT: AtomicU32 = AtomicU32::new(if cfg!(test) { 12 } else { 27 });

/// For tests of other parts, which make many.
#[doc(hidden)]
pub fn light_work() {
    EFFORT.store(8, Relaxed);
}

fn effort(what: &[u8; 32], n: u64) -> u32 {
    let h = net::cert::sha256(&[&what[..], &n.to_le_bytes()].concat());
    u32::from_be_bytes([h[0], h[1], h[2], h[3]]).leading_zeros()
}

/// The number that shows the work was done for `what`.
pub fn work(what: &[u8; 32]) -> u64 {
    let bits = EFFORT.load(Relaxed);
    TRIED.store(0, Relaxed);
    let found = (0..).find(|n| {
        if n % 0x1_0000 == 0 {
            TRIED.store(*n, Relaxed);
        }
        effort(what, *n) >= bits
    });
    TRIED.store(u64::MAX, Relaxed);
    found.unwrap_or(0)
}

/// Tries of the work going on in this program; the highest number: none.
static TRIED: AtomicU64 = AtomicU64::new(u64::MAX);

/// How far it is, from 0 to 1. (It is luck: this is how probable it was to be
/// done by now, so it always moves and never says more than is true.)
pub fn work_so_far() -> Option<f32> {
    let t = TRIED.load(Relaxed);
    (t != u64::MAX).then(|| part(t))
}

fn part(tries: u64) -> f32 {
    let usual = (1u64 << EFFORT.load(Relaxed)) as f32;
    1.0 - (-(tries as f32) / usual).exp()
}

pub fn worked(what: &[u8; 32], n: u64) -> bool {
    effort(what, n) >= EFFORT.load(Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_opens_its_own_lock() {
        let began = std::time::Instant::now();
        let s = stretch(&[1; 32], "Dave", "correct horse").unwrap();
        println!("one password: {:?}", began.elapsed());
        let m = new_seed().unwrap();
        let locked = s.lock_up(&[2; 32], &m).unwrap();
        assert_eq!(s.open(&[2; 32], &locked), Some(m));
        assert_eq!(s.open(&[3; 32], &locked), None, "another pilot's");
        assert_eq!(s.open(&[2; 32], &locked[..20]), None);
        for (b, n, p) in [
            ([1; 32], "Dave", "correct horsf"),
            ([1; 32], "Ace", "correct horse"),
            ([9; 32], "Dave", "correct horse"),
        ] {
            let o = stretch(&b, n, p).unwrap();
            assert!(o.open(&[2; 32], &locked).is_none() && o.login != s.login);
        }
        let same = stretch(&[1; 32], "DAVE", "correct horse").unwrap();
        assert!(same.login == s.login && same.login != same.lock);
    }

    #[test]
    fn a_pilot_code_is_part_of_the_password() {
        let s = |c| stretch_with(&[1; 32], "Dave", "correct horse", c).unwrap();
        assert!(s("K7QF-29XM").login != s("K7QF-29XN").login);
        assert!(s("K7QF-29XM").login != s("").login);
        assert_eq!(read_code(" k7qf 29xm").unwrap(), "K7QF-29XM");
        assert_eq!(read_code("oil0-0000").unwrap(), "0110-0000");
        assert_eq!(read_code("  ").unwrap(), "");
        for bad in ["K7QF-29X", "K7QF-29XMM", "K7QF-29XU", "K7QF-29X\u{e9}"] {
            assert!(read_code(bad).is_err(), "{bad}");
        }
        for _ in 0..50 {
            let c = code_of(&random().unwrap());
            assert_eq!(read_code(&c).unwrap(), c);
        }
    }

    #[test]
    fn easy_passwords_are_refused() {
        for bad in [
            "short",
            "aaaaaaaaaaaa",
            "1234567890",
            "12345678901234",
            "password123",
            "P@ssw0rd2026!",
            "!!Dragon1999",
            "iloveyou12",
            "davedavedave",
            "i am Destron!",
            "monkeymonkey",
            "qwertyuiop",
        ] {
            assert!(weak(bad, "Destron").is_some(), "{bad}");
        }
        for good in [
            "correct horse battery",
            "7 red tigers",
            "Zd8-kk2pQw",
            "wieseblumekuh",
        ] {
            assert_eq!(weak(good, "Destron"), None, "{good}");
        }
        for _ in 0..50 {
            assert_eq!(weak(&make_password().unwrap(), "Destron"), None);
        }
    }

    #[test]
    fn twelve_words_are_a_key() {
        let w = make_words().unwrap();
        let k = key_of_words(&w).unwrap();
        let sloppy = format!("  {} ", w.to_uppercase().replace(' ', "  "));
        assert_eq!(key_of_words(&sloppy).unwrap().id(), k.id());
        assert_ne!(key_of_words(&make_words().unwrap()).unwrap().id(), k.id());
        assert!(key_of_words("one two").unwrap_err().contains("2 words"));
        let typo = w.replacen(w.split(' ').next().unwrap(), "xyzzy", 1);
        assert!(key_of_words(&typo).unwrap_err().contains("xyzzy"));
    }

    #[test]
    fn the_bar_moves_and_never_says_too_much() {
        let all: Vec<f32> = (0..20).map(|i| part(i << 10)).collect();
        assert!(all[0] == 0.0 && all.windows(2).all(|w| w[0] < w[1]) && all[19] < 1.0);
    }

    #[test]
    fn work_is_for_one_thing_only() {
        let n = work(&[5; 32]);
        assert!(worked(&[5; 32], n) && !worked(&[6; 32], n));
    }
}
