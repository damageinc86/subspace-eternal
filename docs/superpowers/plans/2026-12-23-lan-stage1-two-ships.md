# LAN play stage 1 (two ships) Implementation Plan

> **For agentic workers:** built by the session's own agent, task by task,
> tests first; one fresh reviewer checks the whole branch at the end (the
> owner's approved way of working). Steps use checkboxes.

**Goal:** On two Windows computers, one deploys a LAN beacon of a built-in
zone, both enter it through Local VS., see each other fly, and chat.

**Architecture:** `net` carries messages over a `Link` (quinn, or in memory
for tests). `server` runs a `Beacon` on its own thread around a plain `Room`
that can be ticked by hand. In the client a `Session` moves other players'
ships inside the ordinary `Game`, whose `World` learns that some players are
flown elsewhere.

**Tech Stack:** Rust 2021, quinn 0.11 (rustls with ring), tokio (one thread
per endpoint), rcgen, sha2, socket2, if-addrs.

**Spec:** `docs/superpowers/specs/2026-12-23-lan-play-design.md`

## Global Constraints

- Playing alone gives exactly the same results as before.
- `sim`, `modes`, `bots`: no new dependencies, no sockets.
- Discovery on UDP 7649; beacons on the first free UDP port from 7650.
- Ask every 2 s; a beacon is gone after 6 s without an answer.
- Position every `Misc:SendPositionDelay` ticks, at least 5; 100 spectating.
- Ahead by the delay tick by tick; slide 200 ms; jump at 4 tiles or a flash.
- No data for 30 s ends a connection: "Connection to server lost".
- Session log events for all of it; no secrets in it.
- New lists scroll with the wheel; everything clickable lights up.
- "Do you really want to shut down this LAN beacon? [Yes] [No]" word for word.

**Not in this stage:** hits and shots between computers, greens, doors, flags,
bots, modes, own crates (listed but not deployable yet), downloads, `?go`.

## Review Focus

1. Two computers whose clocks have nothing to do with each other: ships still
   appear where they are. (Task 3)
2. Somebody's game is killed instead of closed: his ship goes and his name is
   free again. (Tasks 2, 4)
3. The same name twice, an empty name, a name with odd characters. (Task 3)
4. Garbage on either port: nothing crashes or grows. (Tasks 1, 2)
5. The host shuts down or quits while others are flying: they are told and are
   back in the hangar. (Tasks 3, 5)

### Task 1: Messages, links in memory, clock (`crates/net`)

**Files:** `net/src/{lib,msg,link,memory,clock}.rs`

**Produces:**
- `msg::{PROTOCOL: u16, Who, Flying, Position, ToServer, ToClient}`;
  `encode(&self) -> Vec<u8>`, `decode(&[u8]) -> Option<Self>` (whole input
  used, or `None`)
- `link::{Link, LinkEvent}`: `send(&mut self, reliable: bool, Vec<u8>)`,
  `poll(&mut self) -> Option<LinkEvent>`, `close(&mut self, &str)`;
  `Acceptor::accept(&mut self) -> Option<Box<dyn Link>>`
- `memory::Net::new(seed, delay, loss_percent, jitter)`, `net.pair()`,
  `net.advance()` (one tick), `net.acceptor()`, `net.connect()`
- `clock::Clock`: `answer(sent, server, now)`, `server_tick(now) -> Option<u32>`,
  `ping_ms()`, low, high

- [ ] Tests: every message round-trips; 20,000 random byte strings and every
  truncation of a valid message never panic; reliable messages arrive once and
  in order at 20 % loss; unreliable ones are lost and reordered; a clock with a
  random start is right within 2 ticks at 150 ms delay with jitter.
- [ ] Implement, `cargo test -p net`, commit.

### Task 2: quinn and discovery (`crates/net`)

**Files:** `net/src/{quic,cert,discovery}.rs`

**Produces:**
- `cert::Identity { cert, key }`, `load_or_make(dir)`, `fingerprint() -> [u8; 32]`
- `quic::Server::start(&Identity, first_port) -> io::Result<Server>` (an
  `Acceptor`; `port()`), `quic::connect(addr, Option<[u8; 32]>) -> QuicLink`
- `discovery::{Notice, Responder, Finder}`: `Responder::start(Arc<Mutex<Vec<Notice>>>)`,
  `Finder::new()`, `finder.tick()`, `finder.found() -> &[Found]`

- [ ] Tests over 127.0.0.1: messages both ways, a 60 kB reliable message, the
  close reason arrives, a wrong fingerprint is refused, a second server takes
  the next port, garbage datagrams on both ports do no harm, an answer is
  found and expires.
- [ ] Implement, test, commit.

### Task 3: The room and the beacon (`crates/server`)

**Files:** `server/src/{lib,room,name}.rs`; `main.rs` stays the placeholder

**Produces:**
- `Config { zone, zone_name, host_name, version, host_secret, teams }`
- `Room::new(Config, Box<dyn Acceptor>)`, `tick(&mut self, now: u32)`,
  `players()`, `take_log() -> Vec<String>`, `shut_down(&str)`
- `Beacon::start(Config, &Identity) -> Result<Beacon, String>`: `port()`,
  `players()`, `take_log()`; dropping it shuts it down

- [ ] Tests with in-memory links: welcome and roster both ways; other version
  refused with the text shown to the player; pass refused; names cleaned and
  made unique ("Dave", "Dave (2)"); teams balanced; positions relayed to the
  others only, stale ones dropped, impossible ones ignored; public, team and
  private chat reach the right people; leaving and dying links are announced;
  floods are cut off; shutting down tells everybody.
- [ ] Implement, test, commit.

### Task 4: Players flown elsewhere (`crates/sim`)

**Files:** `sim/src/{remote,player,world}.rs`

**Produces:** `Player::remote: Option<Slide>`;
`World::add_remote(kind, freq) -> u16`,
`World::move_remote(id, &RemoteState, ahead: u32)`

- [ ] Tests: a remote ship keeps moving and bounces; isn't hit, controlled,
  prized, repelled, warped or counted for greens; a small correction slides in
  20 ticks and lands exactly; 4 tiles jump; and a long bot match in `World`
  gives the same result as before the change (hash recorded on `main` first).
- [ ] Implement, `cargo test -p sim`, commit.

### Task 5: Joining, in the client

**Files:** `client/src/lan/{mod,session,profile}.rs`; `game.rs`, `join.rs`,
`main.rs`, `chat.rs`, `commands.rs`

**Produces:** `lan::Lan` (beacons, finder, joining, session, dialog),
`lan::session::Session`: `poll(&mut Game, &mut Chat) -> Option<String>` (why it
ended), `after_ticks(&mut Game)`; `Game::lan(zone, kind, freq, name)`

- [ ] Test: server and two clients over the in-memory net at 0 and 150 ms with
  5 % loss: after two seconds of flying and one of coasting each sees the
  other within 2 pixels; ship and team changes and spectating are seen;
  leaving removes the ship.
- [ ] In a LAN game: test and admin commands answer "... isn't available in
  LAN games yet."; `?lag` shows real numbers; Zone Admin is hidden.
- [ ] Implement, test, commit.

### Task 6: The windows

**Files:** `client/src/hangar/{panels,mod}.rs`, `client/src/lan/dialog.rs`, `main.rs`

**Produces:** Deployment entries, `Panel::List { kind, line }` for Local VS.,
Deploy and Beacons, the shutdown question, dialogs for name, address,
firewall help and quitting.

- [ ] Tests: entries and texts; choosing rows by key, click and wheel; long
  lists scroll; Local VS. stays a stop on the bar; No keeps a beacon.
- [ ] Screenshots of every window; two copies of the game on one machine.
- [ ] Commit.

### Task 7: Checks and delivery

- [ ] fmt, clippy, all tests; one fresh reviewer; fix what matters.
- [ ] `docs/PROGRESS.md`, `docs/HANDOFF.md`, click-by-click test guide.
- [ ] Push, wait for CI, send the download and the guide.
