# Internet play step 1 (Zone Host) Implementation Plan

> Built task by task by the session's own agent, tests first; one fresh reviewer on the
> most capable model at the end (the owner's approved way of working). Steps use checkbox
> (`- [ ]`) syntax for tracking.

**Goal:** a program with the game's look, Zone Host, serves a public beacon file exported
from the game; anybody joins it by address, and its owner (or everybody, if he allows it)
changes its bots live.

**Architecture:** what runs a zone moves out of `client` into `zones` (no screen), and the
plain drawing into `look`. Zone Host starts the zone in its own process but controls it only
through the owner's link, an ordinary connection to the zone's port. Step 3's headless server
then needs no new screens.

**Tech stack:** Rust 2021, quinn 0.11, macroquad 0.4 (`look`, `client`, `zonehost` only).

**Spec:** `docs/superpowers/specs/2026-12-25-internet-play-design.md`. From it, step 1:
"From crate to online zone" 1-3, "Bots, live", "Enter an address", the download question,
"The beacon file", "Bots without a host". Not here: directory, accounts, headless, staff.

## Global constraints

- Playing alone and LAN play stay exactly as they are. Moving code is a commit of its own.
- `sim` gets no dependencies. `zones`, `server`, `net` never depend on macroquad.
- Windows and Linux. No settings file to edit, no technical words on screen.
- Every list moves with the wheel (`ui` helpers); everything clickable lights up
  (`hover_fill`).
- Limits as in LAN downloads: 64 MiB a file, 256 MiB and 2,000 files a zone.
- Nothing of LAN records (`scores\`, `seen\`, `copies\`, `player.key`) is read, written or
  sent by a public zone or while in one.
- `?set` stays off. Never log keys, secrets or proofs.
- `PROTOCOL` becomes 12, once, in task 5.
- Before each push: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --
  -D warnings`, `cargo test --all`. No `[skip ci]` in any commit.

## Review focus

1. Port 7650 is taken (a LAN beacon runs): the next free port is used and shown (task 8).
2. The same zone is opened in two Zone Hosts at once: the second refuses, in plain words, and
   the records stay whole (task 8).
3. A beacon file cut off while copying, or no beacon at all: a reason on screen, nothing
   changed (task 3).
4. With "Everyone", players add and remove bots as fast as they can: the limit and the wait
   hold, and the arena's ticks stay under 10 ms (task 7).
5. Game and Zone Host of different versions: the player is told which version the zone runs
   (task 5).

## Files

| Crate | New or changed |
|---|---|
| `zones` (new) | from `client`: `game`, `library`, `zonecrate`, `bot_files`, `lvz`, `arena_builder::{pack,zip,maps,manage}` with `Start` and `start_from_*`, `ship_editor::{sets,conf_doc,info,info_table,arena_map}`, `mode_editor::{files,compat}`, the data half of `extended`, `lan::{host,zone,recorder,files,wire,orders,testzone}`, `freeze_log` as `log`. New: `beacon`, `rights`, `hosted` |
| `look` (new) | from `client`: `view`, `art`, and from `ui` the font, `hover_fill`, `text_rect`, `fit_text`, `wrap_text`, `tube_frame`, scrolling lists, text fields |
| `net` | `msg` (12), `quic` (IPv6) |
| `server` | `control` (new), `door`, `room`, `lib` |
| `client` | re-exports of the moved modules, `lan::export` (new), `lan::mod`, `zone_admin` |
| `zonehost` (new) | `main`, `app` (state, no drawing), `screens`; binary `subspace-eternal-zone-host` |

---

### Task 1: the `zones` crate

**Produces:** `zones::{game::Game, library::Library, zonecrate, bot_files, log, lan::{host::Host,
zone::Zone, files, orders, wire, recorder}}`; `client` keeps its old paths by `pub use`.

- [ ] Before moving, record what must not change: in `client`, test
  `the_same_game_as_before` plays `trench` and `svs` with bots for 6,000 ticks from a fixed
  seed and compares a SHA-256 over all players' positions, energy and points with a constant
  taken from `main`. Commit.
- [ ] Move the modules. Untangle, changing no behaviour: `freeze_log` gets the program's
  folder and file prefix by `log::start(dir: &Path, name: &str)` instead of
  `options::file_path`; `extended` splits into data (`graphics_of`, `pictures_used`,
  `fill_from_disk`) and drawing; `arena_builder::mod` leaves its test arena and panel in
  `client`; `wire` no longer looks into `lan::session`.
- [ ] `cargo tree -p zones | grep -c macroquad` gives 0; CI checks it too.
- [ ] All tests pass, `the_same_game_as_before` with the same constant, and
  `SEEDS=20 cargo test --release -p client an_honest_host`. Commit "Move what runs a zone
  into a crate without a screen".

### Task 2: the `look` crate

**Produces:** `look::{art, view, text::{BitmapFont, TextColour, fit_text, wrap_text},
widgets::{hover_fill, hovered, text_rect, tube_frame, List, TextField}}`.
`List { fn new(rows: usize, shown: usize); fn wheel(&mut self, rows: i32); fn visible(&self)
-> Range<usize> }`. `TextField { text: String, most: usize; fn typed(&mut self, keys:
&Keyboard) }`.

- [ ] Tests: `a_list_stays_inside` (wheel far past both ends), `a_field_keeps_its_limit`.
- [ ] Move; `client::ui` re-exports. Screenshots of hangar, Zones menu and Settings before and
  after are the same, pixel by pixel (`SSR_SCREENSHOT`, frame count fixed).
- [ ] Commit.

### Task 3: the beacon file and Export beacon

**Produces:** in `zones::beacon`:

```rust
pub struct BeaconFile { pub name: String, pub number: String, pub made_with: String,
    pub files: Vec<SharedFile>, pub sets: Vec<BotSet>, pub arenas: Vec<ArenaBots> }
pub struct ArenaBots { pub arena: String, pub start: Option<String>, pub rule: Rule }
pub fn export(base: &Path, key: &str, sets: &[String]) -> Result<Vec<u8>, String>;
pub fn read(bytes: &[u8]) -> Result<BeaconFile, String>;
pub fn write(b: &BeaconFile) -> Vec<u8>;
```

and in `zones::rights`: `pub enum Who { Staff, Everyone }`, `pub struct Rule { pub who: Who,
pub sets: Vec<String>, pub most: u16 }`, default `Staff`, no sets, 20. (`Mods` and `Pilots`
come with steps 6 and 2; an unknown word in a file is read as `Staff`.)

The file is a zip: `beacon.txt` (`format = 1`, `name`, `number`, `made with`, then per arena
`arena`, `bots`, `who`, `allowed`, `most`), `files/<path as in a LAN download>`,
`bots/<set>.txt`.

- [ ] Tests: `export_and_read_gives_the_same_files` (a crate with two arenas, own map,
  settings, mode and pictures, from `lan::testzone`); `it_equals_a_lan_download`
  (`read(..).files` == `files::collect(..)`); `no_paths_of_this_computer_inside`;
  `cut_off_or_foreign_files_are_refused` (every length from 0 to all in 97 steps, a PNG, an
  arena pack: `Err`, never a panic); `hostile_names_and_sizes_are_refused`;
  `a_newer_format_says_so` ("This beacon was made with a newer version of the game.").
- [ ] Implement with `arena_builder::zip` and `files::{collect, check_list, check_contents}`.
- [ ] `client`: Deployment, "Export beacon" opens a window: list of crates and built-in zones;
  then your own bot sets with ticks (those the crate names are ticked); [Export]. It writes
  `public beacons/<zone name>.beacon` beside the game, asks before overwriting, and shows the
  place with [Open folder]. Test `export_beacon_opens_by_key_and_mouse`,
  `it_asks_before_overwriting`.
- [ ] Screenshot; commit.

### Task 4: long distances and IPv6

- [ ] Tests on `net::memory`, for one-way delays of 5, 10 and 20 ticks with 5 % loss and
  reordering: `far_ships_agree` (30 ticks after the last change of course a ship is within 3
  pixels of where its owner has it); `far_ships_do_not_jump` (no step of a shown ship over 4
  tiles without a warp); `far_kills_count_once`; `far_flags_have_one_holder`;
  `far_shots_start_where_fired`.
- [ ] Run; write the numbers into `docs/PROGRESS.md`. What fails is a bug in LAN play too: fix
  it by the numbers in the LAN design ("Numbers from the reference sources"). If a fix would
  leave the original's behaviour, ask the owner instead, in the wording of `CLAUDE.md`.
- [ ] `net::quic::Server` listens on `[::]` for both kinds of address, on `0.0.0.0` if the
  computer has no IPv6. `read_address` takes `2001:db8::1` and `[2001:db8::1]:7650`. Tests
  `both_kinds_of_address_connect`, `ipv6_addresses_are_read`.
- [ ] Commit.

### Task 5: public zones

**Produces:** `server::About.public: bool`, told in the answer to `Look`; `Config.public`.
`net::player::Key::load_or_make_named(dir: &Path, file: &str)`.

- [ ] Tests: `the_lan_key_never_leaves_the_lan`: the client uses `player.key` only for a beacon
  found by broadcast, or at a private address (10/8, 172.16/12, 192.168/16, 169.254/16,
  127/8, fc00::/7, fe80::/10, ::1) that doesn't say it is public; in every other case, also if
  the zone claims to be a LAN beacon, `online.key`. `online_records_live_apart`: after an hour's
  play in a public zone the LAN folders are untouched; everything is below `online/` in the
  data folder. `different_versions_are_told` for both directions.
- [ ] Implement; `witness`, `copies` and `notes` take their folder from the same choice.
- [ ] Before a first download from a public zone: "Warzone Night wants to send you 14 files
  (8 MB). [Download] [Cancel]". Not asked when nothing is to come. Test
  `it_asks_before_the_first_download`.
- [ ] Texts by kind of zone: shutting down says "This zone was shut down." for a public one.
- [ ] `PROTOCOL` 12, with the messages of tasks 6 and 7 reserved. Commit.

### Task 6: the owner's link

**Produces:** in `server::control`:

```rust
pub enum Order { Bots { arena: u16, bots: Bots }, Rule { arena: u16, rule: Vec<u8> },
    KeepBots { arena: u16 }, StartingBots { arena: u16 }, Owner { player: u16, arena: u16, is: bool },
    Say(String), ShutDown }
pub struct State { pub name: String, pub port: u16, pub arenas: Vec<ArenaState>,
    pub log: Vec<String> }
pub struct ArenaState { pub name: String, pub people: Vec<Person>, pub bots: Bots,
    pub rule: Vec<u8>, pub tick_us: u32 }
```

The first message on such a connection is `ToServer::Control { protocol, key, proof }`; the
door hands the link to `control::Desk`. `State` goes out when something changed, twice a second
at most. `client`'s and Zone Host's side: `control::Remote::{connect, order, state}`.

- [ ] Tests: `only_the_owners_key_gets_in` (another key, a proof from another connection, the
  owner's key at another zone); `orders_do_what_they_say` for each; `two_desks_agree` (an order
  from one shows on the other); `a_player_cannot_send_orders`; random bytes never panic.
- [ ] Implement; log every order. Commit.

### Task 7: who may change bots

**Produces:** `ToClient::Rights { bots: BotRights }` with `BotRights::{None, Some { sets:
Vec<String>, most: u16 }, All}`; `ToServer::AskBots(BotAsk)` with `BotAsk::{AddSet(String),
Remove(u16), RemoveSet(String)}`. Owners (by key) have `All` and use `ToServer::Bots` as a LAN
host does.

- [ ] Tests: `staff_rule_refuses_players`; `everyone_may_add_an_allowed_set`; refused: a set not
  allowed, more bots than `most`, a second change within 3 s, a spectator, somebody in another
  arena, a whole line-up; `the_owner_can_always`; `a_change_of_rule_counts_at_once`;
  `a_crowd_of_askers` (60 players asking every tick for a minute: limit holds, ticks under 10
  ms in a release build); `restart_falls_back_to_kept_then_beacon`.
- [ ] Server side in `lan::host`. The arena's chat says `Dave added the bot set "Warzone".` or
  `Dave removed the bot Spider.`
- [ ] Client: Zone Admin's bot pages open for `All` as for a LAN host; for `Some` only a page
  "Bots" with the allowed sets ([Add], [Remove]) and what is playing; `?bot add <set>` and
  `?bot remove <name>` do the same. Without rights, `?bot` says "The owner of this zone sets
  its bots."
- [ ] LAN beacons keep today's rule: only the host. Commit.

### Task 8: Zone Host without its windows

**Produces:** `zones::hosted`:

```rust
pub struct Settings { pub name: String, pub description: String, pub port: u16,
    pub most_players: u16, pub owners: Vec<Id>, pub arenas: Vec<ArenaBots> }
pub struct Hosted { .. }  // the running zone and its folder's lock
pub fn open(data: &Path, beacon: &BeaconFile) -> Result<(PathBuf, Settings), String>;
pub fn start(dir: &Path, beacon: &BeaconFile, s: &Settings, control: Id) -> Result<Hosted, String>;
```

Folder `hosted/<zone number>/` in the user's data folder: the zone's own certificate, a copy of
the beacon, `zone.txt`, kept bots, `scores/`, `lock`. A newer beacon of the same number keeps
all but the beacon. `control.key` lies in the data folder, not with the zone. Default 60 players
(at most 128), port 7650.

- [ ] Tests: `a_zone_keeps_its_identity_and_scores` over a restart and a newer beacon;
  `two_beacons_two_identities`; `a_second_host_is_refused` ("This zone is already running on
  this computer."), and not after a crash; `the_next_port_when_taken`; `most_players_holds`;
  `the_game_joins_it` (real connection over 127.0.0.1: download, enter, fight a bot, leave,
  come back with the score).
- [ ] Implement, with the session log in `logs/zone-host-<date>.log`. Commit.

### Task 9: Zone Host's windows

Screens, in the game's font and frames on the starfield: **Start** ([Load beacon...], zones
hosted before), **Zone** (the spec's sketch without Directory, [Create headless server
version...] and [Connect to my server...]), **Players** (with [Owner] beside a name), **Bots**
(per arena: line-up, sets, "Who may change bots", allowed sets, most, [Keep as starting bots],
[Back to starting bots], [Save into beacon file]), **Log**. "Load beacon..." is a list of
`.beacon` files in the game's `public beacons`, Downloads, Desktop and any folder typed or
dropped onto the window.

`app::App::{update(&mut self, Input) , view(&self) -> View}` holds all state; `screens` only
draws a `View`. All it knows of a running zone comes from `control::Remote`.

- [ ] Tests on `App`: `load_start_and_stop`; `a_bad_beacon_says_why`; `closing_asks_first`
  ("This also shuts down your zone (3 players inside). Quit? [Yes] [No]"); `lists_scroll`;
  `settings_come_back`; `live_bots_reach_the_arena`; `a_wrong_port_is_told`.
- [ ] The Zone screen tells the addresses to give away: this home's (`192.168...`), and "From
  outside: your internet address, once port 7650 (UDP) is open on your router. [How?]".
- [ ] Developer options as in the game: `SSR_SCREENSHOT`, `SSR_HOST_BEACON=<file>`,
  `SSR_HOST_SCREEN=bots`. Screenshots of every screen at 1024x768 and 1920x1080. Commit.

### Task 10: finish

- [ ] CI and release zips hold `subspace-eternal-zone-host`; the not-yet-working server program
  is left out of the zip until step 3, the directory's until step 2.
- [ ] Two programs for real under `xvfb`: Zone Host with a beacon of a crate with two arenas,
  one of them "Everyone"; two copies of the game join by address; one adds bots; the zone
  restarts; scores are there.
- [ ] `docs/ZONE-HOST-TEST-GUIDE.md`: click by click, two PCs, and opening a router's port.
  `docs/DESIGN.md`, `docs/PROGRESS.md`, leftovers (L4, L11, L19) brought up to date.
- [ ] One fresh reviewer over the whole branch; Critical and Important findings fixed, minor ones
  listed for the owner and in the leftovers.
- [ ] Push; give the owner the run's link and the guide.
