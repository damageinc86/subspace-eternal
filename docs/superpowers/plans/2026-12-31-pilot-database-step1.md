# Pilot Database, Step 1: Its Own Program, and Tickets at the Door

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One program keeps the pilots, and a zone lets a pilot in on a short signed ticket from it.

**Architecture:** The database is today's `accounts::desk::Desk`, run by the `directory` crate with its zone list switched off, in a window of
its own. Directories point to it with the existing `Pilots::At(address)`, so games and zones find it as they already do (`Tell::Elsewhere`).
A game asks it for a ticket for one zone; the zone checks the ticket with a pinned key beside the device proof it checks today.

**Tech Stack:** Rust; `jsonwebtoken` 12 with our own provider on `ring` 0.17; quinn; macroquad for the window.

**Spec:** `2026-12-31-pilot-database-and-tickets-design.md` (beside this file; copied to `docs/superpowers/specs/` in Task 1).

---

# For the owner

**What you get at the end of step 1:** a Windows program **Pilot Database**, the same for a Linux server, new builds of the game, Zone Host and Directory Database Host, and a
test guide of about 20 minutes.

**What you will notice**
- The pilot database has a window of its own. In Directory Database Host you type its address, and that directory then only lists zones.
- Entering a zone looks as before. Behind it, the game fetches a ticket and the zone checks it.
- With the database off, you still get into zones you entered in the last 30 days on the same computer.

**What doesn't change yet** (later steps): pilot codes and the 7 days are still there until step 2. The old network of directories still works until step 4.
Chats, statistics and bans are as they are now.

**Everybody needs the new build**, as with every change of the messages. Pilots are made anew in the new database.

---

## Global Constraints

- Branch `oath-networking` (the owner's name for it, 2026-12-31), from `main` after PR #34. Never commit to `main`. He squash-merges himself.
- Read `CLAUDE.md` and `docs/DESIGN.md` first. Everything a player reads is in plain English, in the tone of the existing texts.
- A ticket is good for **5 minutes**, one pilot, one computer, one zone, and is used **once**.
- Signature **EdDSA only**; the `alg` in a ticket's header never chooses anything.
- Database away: a pilot who entered this zone on this computer in the last **30 days** gets in without a ticket.
- Never log: tickets, keys, passwords, codes, email or IP addresses.
- No new encryption library: `jsonwebtoken` with `default-features = false`. Tried on 2026-12-31: signing, a wrong audience and a wrong key all behave, and
  `cargo tree` shows only `ring`.
- `accounts::say::SPEAKS` 11 -> **12**, `net::msg::PROTOCOL` 24 -> **25**, once each, in the task that changes the messages.
- LAN and single play don't change. Builds: Windows and Linux server only, no Mac.
- New lists scroll with the mouse wheel; anything over a few seconds shows `look::widgets::progress_bar`.

## Review Focus

1. **Going to another arena after hours.** `Hello` is sent again on the same connection (`room.rs`, `go_to_arena`), when the ticket is long used and over. Expected: he goes
   there, no new ticket, also with the database off. (Task 4)
2. **A zone whose clock is wrong** by hours or a month. Expected: tickets work, as the database's time counts. (Task 4)
3. **Downloading a zone's files takes longer than 5 minutes** before the hello. Expected: the ticket is fetched after the files, not before. (Task 5)
4. **The database is put up anew** with another key. Expected: the zone refuses pilots with a clear text, and its owner can accept the new one; never silently. (Task 4)
5. **Somebody pretends there are no tickets**: a directory that says "none needed" to a zone that had a database before. Expected: the zone goes on asking for
   tickets. (Task 4)

## Files

| File | Job |
|---|---|
| Create `crates/accounts/src/ticket.rs` | the ticket: make, check; the `ring` provider |
| Create `crates/accounts/src/desk/tickets.rs` | the database's side: its ticket key, limits, answering |
| Create `crates/server/src/gate.rs` | the zone's side: pinned database, used tickets, who entered when, who is in on which connection |
| Create `crates/client/src/lan/ticket.rs` | the game's side: fetch one on a thread while joining |
| Create `crates/pilothost/` | the window "Pilot Database" |
| Modify `accounts/src/{say,pilot,desk,lib}.rs`, `directory/src/{lib,list}.rs`, `server/src/{pilots,room,lib}.rs`, `net/src/{msg,control}.rs`, `client/src/lan/mod.rs`, `zonehost/src/app.rs`, `directoryhost/src/app.rs`, `headless/src/{main,run}.rs`, `zones/src/away.rs`, `.github/workflows/{ci,release}.yml` | as named in the tasks |

---

### Task 1: The ticket

**Files:** Create `crates/accounts/src/ticket.rs`; modify `crates/accounts/{Cargo.toml,src/lib.rs}`; add both documents to `docs/superpowers/{specs,plans}/`.

**Interfaces — Produces:**
```rust
pub const LASTS: u64 = 300;           // seconds
pub const LONGEST: usize = 1024;      // bytes of a ticket
pub struct Ticket { pub database: Id, pub pilot: Id, pub zone: Fingerprint, pub device: Id,
                    pub from: u64, pub until: u64, pub number: [u8; 16],
                    pub name: String, pub squad: String, pub last: Hash }
impl Ticket {
    pub fn sign(&self, seed: &[u8; 32]) -> Result<Vec<u8>, String>;
    /// `now`: the database's time. Everything but "used before" is checked here.
    pub fn check(b: &[u8], key: &Id, zone: &Fingerprint, device: &Id, now: u64) -> Result<Ticket, Bad>;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad { Junk, NotSigned, OtherZone, OtherComputer, Over }
pub fn public_of(seed: &[u8; 32]) -> Id;
```
Claims in the JWT: `iss sub aud cnf iat exp jti name squad head`; ids as lower-case hex.

- [ ] **Step 1: Failing tests** in `ticket.rs`, with one helper `sample()` (`from` 1000, `until` 1300):
  - `a_ticket_is_read_as_it_was_written`: `check(.., 1100) == Ok(sample())`.
  - `only_for_that_zone_and_computer`: other zone `Err(OtherZone)`, other device `Err(OtherComputer)`.
  - `it_ends`: at 1299 ok; at 1300 `Err(Over)`; at 939 `Err(Over)` and at 940 ok (60 s of grace before `from`); one that claims `until` 1301 with `from` 1000 is `Err(Over)`.
  - `nobody_else_can_sign`: other seed `Err(NotSigned)`; one changed byte in the middle part `Err(NotSigned)`.
  - `the_header_chooses_nothing`: the same claims with header `{"alg":"none"}` and empty signature, and with `HS256` keyed with the public key: both `Err(NotSigned)` or `Err(Junk)`, never `Ok`.
  - `it_stays_short`: 24-letter name and 23-letter squad: `len() <= LONGEST`; a 1025-byte input is `Err(Junk)`.
- [ ] **Step 2:** `cargo test -p accounts ticket` fails to compile.
- [ ] **Step 3: Implement.** Dependencies: `jsonwebtoken = { version = "12", default-features = false }`, `signature = "3"`, `serde = { version = "1", features = ["derive"] }`.
  The provider, as tried (install it once with `std::sync::Once`; `install_default` may only succeed once):
```rust
struct Signs(Ed25519KeyPair);
impl signature::Signer<Vec<u8>> for Signs {
    fn try_sign(&self, m: &[u8]) -> Result<Vec<u8>, signature::Error> { Ok(self.0.sign(m).as_ref().to_vec()) }
}
impl JwtSigner for Signs { fn algorithm(&self) -> Algorithm { Algorithm::EdDSA } }
// Checks(Vec<u8>) likewise with UnparsedPublicKey::new(&ED25519, ..) and JwtVerifier.
static OURS: CryptoProvider = CryptoProvider {
    signer_factory: |a, k| /* EdDSA: Ed25519KeyPair::from_seed_unchecked(k.as_bytes()); else InvalidAlgorithm */,
    verifier_factory: |a, k| /* EdDSA: k.try_get_as_bytes(); else InvalidAlgorithm */,
    key_utils: KeyUtils::new_unimplemented(),
};
```
  `EncodingKey::from_ed_der(seed)`, `DecodingKey::from_ed_der(public)`. `Validation::new(EdDSA)` with `validate_exp = false` and `validate_aud = false`: times, zone and device are compared by our own code, as the crate would use the PC's clock.
- [ ] **Step 4:** tests pass; `cargo tree -p accounts -e normal | grep -E "aws-lc|rsa |p256"` prints nothing.
- [ ] **Step 5: Commit** `accounts: tickets`.

### Task 2: The database hands out tickets

**Files:** Create `crates/accounts/src/desk/tickets.rs`; modify `accounts/src/{say,pilot,desk}.rs`; tests in `desk/tests.rs`.

**Interfaces**
- Consumes: Task 1; `Desk::his_own`, `Tally`, `Face::last`, `board` for the squad's name.
- Produces:
```rust
// say.rs (SPEAKS = 12)
Say::Ticket { device: Id, proof: Proof, zone: Fingerprint }      // proof: prove_computer
Tell::Ticket(Vec<u8>)
Tell::Here { .., now: u64, tickets: Id, tickets_sig: Proof }     // NOBODY and zeros: gives none
pub fn ticket_words(tickets: &Id) -> Vec<u8>;                    // head "subspace-eternal: my tickets are signed with this\0"
// desk.rs
impl Desk { pub fn give_tickets(&mut self) -> Result<(), String> }   // off until called
// pilot.rs
pub struct Talk { .., pub tickets: Option<Id>, pub now: u64 }        // None unless the signature is right
impl Account { pub fn ticket(&mut self, t: &mut Talk, zone: &Fingerprint) -> Result<Vec<u8>, String> }
```
The ticket key is a random seed in `<dir>/tickets.key`, written with `net::veil` like the other keys; `tickets_sig` is the database key's signature over `ticket_words`.

- [ ] **Step 1: Failing tests** in `desk/tests.rs`, `World` with `give_tickets()` called:
  - `a_pilot_gets_a_ticket_for_one_zone`: Dave asks for zone `[3; 32]`; `Ticket::check` with `talk.tickets` and `talk.now` is ok; `pilot == dave.id`, `device == dave.key.id()`, `name == "Dave"`, `last` is his story's `face().last`, `until - from == 300`.
  - `no_ticket_for_a_removed_computer`: after Dave removed it: `Err("This computer isn't on that pilot's list.")`.
  - `no_ticket_with_another_ones_proof`: the proof made for another connection: the same error.
  - `tickets_outlive_a_restart`: `halt`, `start`: `talk.tickets` is the same key.
  - `not_too_many`: the 31st within a minute for one pilot: `Err(SLOWLY)`; after `pass(60)` ok.
  - `a_directory_gives_none`: without `give_tickets()`: `talk.tickets == None`, and asking is `Err("This directory gives no tickets.")`.
- [ ] **Step 2:** they fail.
- [ ] **Step 3: Implement.** `Account::ticket` calls `refresh` first, so that the story at the door is as new as the ticket. `Say`/`Tell` keep their rule that `Debug` never shows contents.
- [ ] **Step 4:** `cargo test -p accounts` passes (all old tests, too).
- [ ] **Step 5: Commit** `accounts: the database gives tickets`.

### Task 3: A service that is only the database

**Files:** Modify `crates/directory/src/{lib,list}.rs`; test in `crates/directory/src/list.rs` and `lib.rs`.

**Interfaces — Produces:**
```rust
pub const DATABASE_PORT: u16 = 7701;       // directories keep 7700
pub struct Settings { .., pub zones: bool }  // true as now; file line "zones = no"
impl Settings { pub fn database() -> Settings }  // name "Pilot database", port 7701, Pilots::Here, zones false, begin true
pub const NO_ZONES: &str = "This is a pilot database. It has no list of zones: type the address of a directory.";
```
An address typed for `Pilots::At` without a port means 7701. `start` calls `give_tickets()` exactly when `zones` is false.

- [ ] **Step 1: Failing tests:** `settings_of_a_database_are_kept` (text and parse give the same; an old file without the line has `zones == true`);
  `a_database_lists_no_zones` (a zone that announces itself and a game that asks for the list are both closed with `NO_ZONES`; `Say::Which` is answered with tickets);
  `a_directory_sends_pilots_there` (directory with `At(database)`: `Talk::begin` gives `Found::Elsewhere`, and following it a pilot can be made);
  `a_database_alone_gives_names_after_a_restart` (stop, start, make a second pilot at once, without waiting: ok).
- [ ] **Step 2:** they fail. **Step 3:** implement; if the last test shows that a leader alone waits after a restart, a service with `zones == false` skips that wait. **Step 4:** `cargo test -p directory` passes.
- [ ] **Step 5: Commit** `directory: a service with pilots only`.

### Task 4: The zone checks tickets

**Files:** Create `crates/server/src/gate.rs`; modify `server/src/{lib,pilots,room}.rs`, `accounts/src/pilot.rs` (`Pass`), `net/src/{msg,control}.rs`, `zonehost/src/app.rs`.

**Interfaces**
- Consumes: `Ticket::check`, `Tell::Here`'s new fields, `ticket_words`.
- Produces:
```rust
// pilot.rs: version byte 4
pub struct Pass { pub name: String, pub told: Option<Told>, pub ticket: Option<Vec<u8>> }
// gate.rs
pub const REMEMBERS: u64 = 30 * 24 * 3600;
pub struct Gate { .. }                       // file `gate.bin` in the zone's pilots folder (net::veil)
pub enum Opens { Yes, No(&'static str) }
impl Gate {
    pub fn open(dir: &Path, zone: Fingerprint) -> Gate;
    /// What a database says of itself. Err: it isn't the one we know.
    pub fn met(&mut self, key: &Id, tickets: Option<&Id>, its_now: u64, now: u64) -> Result<(), String>;
    pub fn take_new_one(&mut self);          // the owner's word: forget the pinned one
    pub fn asks(&self) -> bool;              // tickets are needed here
    pub fn lets_in(&mut self, pilot: &Id, device: &Id, last: &Hash, ticket: Option<&[u8]>,
                   connection: &[u8; 32], there: bool, now: u64) -> Opens;
}
// pilots.rs
Roll::take(&self, key: &Id, name: &str, pass: Option<&Pass>, connection: &[u8; 32]) -> Result<Taken, String>
// control.rs
Wish::NewDatabase;  PilotsNow { .., other: bool }
```
`PROTOCOL` = 25. `there`: the zone's line to the database stands (`Clerk::welcome`).

Rules of `lets_in`, in this order:
1. `!asks()`: `Yes` (directories without tickets, as today).
2. This connection was let in with this pilot and device before: `Yes`.
3. A ticket: `check` with the pinned key at the database's time (`now` + the difference learnt in `met`, kept in the file); its `pilot`; its `last` equals `last`; its number not used. Then remember connection, number (until it is over) and (pilot, device, now): `Yes`.
4. No ticket, `!there`, and (pilot, device) entered within `REMEMBERS`: `Yes`.
5. Otherwise `No`, with one of these texts:
   - over, used, or `last` differs: "Your ticket for this zone is no longer good. Join again."
   - any other bad ticket: "Your game's ticket isn't for this zone. Join again."
   - no ticket, `there`: "Your game got no ticket from the pilot database. Try again in a moment."
   - no ticket, not `there`: "The pilot database can't be reached, and you haven't been in this zone on this computer in the last 30 days. Try again later."

Guests and LAN beacons never reach `lets_in`. Connections kept: the newest 2000; entries: the newest 20,000, saved at most once a minute and at the end.

- [ ] **Step 1: Failing tests** in `gate.rs`, one per rule, plus:
  - `a_ticket_opens_once`: second use on another connection: `No`.
  - `to_another_arena_hours_later`: let in, `now + 5 h`, same connection, no ticket, `there` false: `Yes`. *(Review Focus 1)*
  - `a_wrong_clock_does_no_harm`: `its_now` = `now` + 31 days, also after `Gate::open` anew: a fresh ticket is `Yes`. *(2)*
  - `another_database_is_not_taken_by_itself`: `met` with another key: `Err("This is another pilot database than before. ...")`, old tickets still checked with the old key; after `take_new_one` the new one is taken. *(4)*
  - `it_can_not_be_talked_out_of_tickets`: after one `met` with tickets, `met(.., None, ..)` is `Err` and `asks()` stays true. *(5)*
  - `thirty_days`: day 29 `Yes`, day 31 `No`, another computer `No`.
- [ ] **Step 2:** they fail. **Step 3:** implement `gate.rs`; `Roll` holds it in its mutex; in `take` call it where a pilot with the right device is found (`Some((id, true))`), before `Taken::Pilot`; `Clerk` calls `met` on `Tell::Here` and hangs up on `Err`. Who entered with an old `Pass` is turned away by `PROTOCOL` already.
- [ ] **Step 4:** tests in `server/src/room.rs` or `lib.rs`, over `net::memory`: a pilot with a ticket enters and then goes to a second arena; without a ticket he reads the third text; a guest enters as before. Run `cargo test -p server -p net -p accounts`.
- [ ] **Step 5: Zone Host:** when `PilotsNow::other`, page Directories shows in red "This is another pilot database than before. If you don't know why, ask its owner." and **[Take the new one]**, which sends `Wish::NewDatabase`. Test beside the existing ones in `zonehost/src/app.rs`.
- [ ] **Step 6: Commit** `server: tickets at the door`.

### Task 5: The game fetches its ticket

**Files:** Create `crates/client/src/lan/ticket.rs`; modify `crates/client/src/lan/mod.rs`; tests in both.

**Interfaces**
- Consumes: `Account::ticket`, `lan::pilots::talk`, `Link::server()` (the zone's fingerprint, also for a typed address), `Pass::ticket`.
- Produces:
```rust
pub struct Fetching(JoinHandle<Result<Option<Vec<u8>>, String>>);
pub fn fetch(folder: &Path, directories: &[String], account: &Account, zone: Fingerprint) -> Fetching;
impl Fetching { pub fn done(self) -> Result<Result<Option<Vec<u8>>, String>, Fetching> }  // Err: not yet
```
`Ok(None)`: this database gives none. It takes 8 seconds at most.

New `Stage::Ticket(Fetching)`, entered at the two places of `go_on` that say hello to a zone that isn't ours (after `Placing`, and for a zone without files), only for a pilot in an online zone.
It ends in the hello with the ticket, or **without one if none could be got**: the zone decides (30-day rule), and its text is what the player reads. While it waits the join window says "Getting your ticket...". `go_to_arena` fetches nothing.

- [ ] **Step 1: Failing tests** with a database, a directory that points to it and a zone, all in one process as in the existing tests near `lan/mod.rs:2995`:
  - `a_pilot_enters_with_a_ticket`; `and_goes_to_another_arena_with_the_database_off`.
  - `the_ticket_comes_after_the_files`: the clock of the database moves 10 minutes while files are placed: he gets in. *(Review Focus 3)*
  - `the_database_is_off`: who was there enters; who wasn't reads the fourth text of Task 4; nothing hangs longer than 8 s.
  - `a_zone_at_a_typed_address` gets its ticket, too.
  - `a_LAN_beacon_asks_nobody`: no call to any directory.
- [ ] **Step 2:** they fail. **Step 3:** implement; the session log gets "lan: ticket in N ms" or the reason, never the ticket. **Step 4:** `cargo test -p client lan`.
- [ ] **Step 5: Commit** `client: fetches a ticket while joining`.

### Task 6: The window "Pilot Database"

**Files:** Create `crates/pilothost/{Cargo.toml,src/main.rs,src/app.rs}` (binary `subspace-eternal-pilot-database`); modify root `Cargo.toml`, `crates/directoryhost/src/app.rs`.

**Interfaces — Consumes:** `directory::{start, Settings::database, Running, mail_account}`, `look::panel` (as `directoryhost` uses it). Its data is in the folder `pilot database`, its log is named `pilot-database`.

Pages: **Start** (name, port, [Start]/[Stop]), **Overview** (the address to give to directories with [Copy]; number of pilots, online now, trouble), **Emails** (as in `directoryhost`; take its page over, don't rewrite it), **Log**. No page lists, searches or changes pilots. [spec section 5]
```
PILOT DATABASE                                     running
  Address for directories:   203.0.113.5:7701      [Copy]
  Pilots:   42      online now:  7
  Recovery emails:  on
  If nobody from outside gets through: port 7701 (UDP)   [Help with my router]
```
Directory Database Host, page Pilots: the existing "at another address" choice gets the text "In a pilot database, at this address:" and is the first choice for a new directory.

- [ ] **Step 1: Failing tests** in `app.rs`, in the style of `directoryhost`'s: `it_runs_and_says_its_address`, `it_shows_no_names` (make pilot "Dave"; no page's text contains "Dave"), `everything_fits_and_can_be_pressed`, `settings_stay`.
- [ ] **Step 2:** they fail. **Step 3:** implement. Shared pieces (emails page, router help) go to a module both programs use, in `crates/directory/src/` if without drawing, else `look`. **Step 4:** `cargo test -p pilothost -p directoryhost`; take a screenshot with `SSR_SCREENSHOT` and look at it.
- [ ] **Step 5: Commit** `pilothost: the window of the pilot database`.

### Task 7: The same on a Linux server

**Files:** Modify `crates/zones/src/away.rs` (`Kind::Database`), `crates/headless/src/{main,run}.rs`; create `docs/LINUX-DATABASE-START.txt`; the start script beside the directory's.

**Interfaces — Produces:** `subspace-eternal-server --new-database NAME`; `run::new_database(root: &Path, name: &str) -> Result<String, String>`; `status.txt` with pilots, online now, address and trouble. Recovery emails: a file `mail.txt` typed as in the text, read once, then kept hidden, as `directories.txt` is.

- [ ] **Step 1: Failing tests** in `headless/src/tests.rs`: `a_database_is_made_and_runs` (made, started, a pilot made over a real connection, stopped, started, the pilot is there); `its_status_names_nobody`; `a_mail_file_is_taken_and_gone`.
- [ ] **Step 2:** they fail. **Step 3:** implement. **Step 4:** `cargo test -p headless`; `cargo tree -p headless -e normal | grep -i macroquad` prints nothing.
- [ ] **Step 5: Commit** `headless: a pilot database on a server`.

### Task 8: Real programs, builds, guide

**Files:** Modify `.github/workflows/{ci,release}.yml`; create `docs/PILOT-DATABASE-TEST-GUIDE.md`; update `docs/{DESIGN,PROGRESS,leftovers-to-be-considered,HANDOFF}.md`, `THIRD_PARTY_NOTICES.md`.

- [ ] **Step 1:** a test with the real programs on one machine (as `real_1_make` / `real_2_reach` in `headless`): database, directory, zone; two pilots enter; database stopped; one goes to another arena, one joins again, a third pilot who was never there is refused; database started, he gets in.
- [ ] **Step 2:** `cargo test --release --workspace`, `cargo clippy --workspace --all-targets`, `cargo fmt --check`: all clean.
- [ ] **Step 3:** both workflows build, and package `subspace-eternal-pilot-database` wherever `subspace-eternal-directory-database` stands; the Linux package for the database. No Mac.
- [ ] **Step 4:** measure and write down in PROGRESS: time from click to hello with and without a ticket; 500 tickets asked for at once.
- [ ] **Step 5:** search all logs of Step 1 for a ticket, key, password or address: nothing.
- [ ] **Step 6:** the guide, click by click, about 20 minutes: start the database, point the directory to it, make a pilot, enter, change arena, database off and on, a friend from outside, port 7701.
- [ ] **Step 7:** DESIGN gets the new decisions with date; leftovers: names of unused pilots (put off 2026-12-31), website for statistics, what the later steps remove. Commit, push the branch, hand the owner the builds and the guide.

---

## Order and size

1 -> 2 -> 3 -> 4 -> 5 one after the other; 6 and 7 after 3; 8 last. The risky ones are 4 and 5, where a fault keeps people out of zones.

## Checked against the design

Sections 2 and 3: Tasks 1 to 7. Section 5 (the window shows no pilots): Task 6. Section 10 item 1: all. Left for later steps on purpose: sections 4, 6, 7, 8, 9; the zone's copy of *all* pilots
(it goes with the old network in step 4); the database's address inside the game (before the real start).
