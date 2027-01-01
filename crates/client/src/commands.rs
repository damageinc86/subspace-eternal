//! Continuum's `?` commands (owner, 2026-12-02: all of them, so nothing has
//! to be added later). The list follows minegoboom.com's server command
//! page (player and Continuum client commands):
//! - **Offline**: work in a local game.
//! - **NeedsOnline**: passwords, billing, files, other zones: they
//!   answer that they need online play.
//! - **Admin**: arena owner commands; need Zone Admin rights.
//! - **Versus**: a Team versus arena's commands.
//! - **Test**: this game's own test commands (`?bot`, `?prize`, ...).

use crate::chat::{Chat, Kind as ChatKind};
use crate::game::Game;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Offline,
    NeedsOnline,
    /// In online zones; answered elsewhere there.
    Online,
    Admin,
    Test,
    /// A Team versus arena's commands: its match answers them
    /// (`modes::versus`).
    Versus,
}

use Kind::*;

/// Every command: word, kind, one line of help.
pub const ALL: &[(&str, Kind, &str)] = &[
    ("?help", Offline, "lists the commands"),
    ("?lines", Offline, "?lines=x: chat lines shown"),
    ("?namelen", Offline, "?namelen=x: letters of names in chat"),
    (
        "?ignore",
        Offline,
        "?ignore NAME: hide (or show again) a player's messages",
    ),
    ("?kill", Offline, "kill messages: middle, chat or nowhere"),
    ("?status", Offline, "your ship's status"),
    (
        "?flags",
        Offline,
        "who carries flags (?flags now: skip the wait)",
    ),
    ("?spec", Offline, "who is watching you"),
    ("?target", Offline, "?target=x: your target bounty"),
    (
        "?away",
        Offline,
        "?away [message]: set or clear an away message",
    ),
    (
        "?log",
        Offline,
        "?log [file]: log messages to a file; again to stop",
    ),
    (
        "?logbuffer",
        Offline,
        "?logbuffer [file]: log, starting with earlier messages",
    ),
    (
        "?sound",
        Offline,
        "?sound=x: sound volume (0-10); ?sound NAME plays one",
    ),
    ("?music", Offline, "?music=x: music volume (0-10)"),
    (
        "?enter",
        Offline,
        "arrival messages: middle, chat or nowhere",
    ),
    (
        "?leave",
        Offline,
        "departure messages: middle, chat or nowhere",
    ),
    ("?nopubchat", Offline, "public messages on/off"),
    ("?obscene", Offline, "obscene messages on/off"),
    ("?time", Offline, "time left in a timed game"),
    ("?best", Offline, "your best in timed games"),
    ("?crown", Offline, "kills left for a crown"),
    ("?score", Offline, "the score of a soccer game"),
    ("?team", Offline, "the teammates of the ticked player"),
    ("?scorereset", Offline, "resets your score"),
    (
        "?records",
        Offline,
        "in a LAN beacon: everybody's records in this zone",
    ),
    (
        "?stats",
        Offline,
        "in a LAN beacon: your stats, or a player's by private message; forever, game or reset; all: in all online zones",
    ),
    ("?arena", Offline, "lists the Local Zones"),
    (
        "?go",
        Offline,
        "?go NAME: enter an arena of this zone or a Local Zone; ?go alone: the main arena",
    ),
    (
        "?savemap",
        Offline,
        "?savemap [name.bmp]: saves a picture of the map",
    ),
    ("?sheep", Offline, "baa"),
    (
        "?buy",
        Offline,
        "items for sale (when the arena has a shop)",
    ),
    ("?userid", Offline, "your user id"),
    ("?owner", Offline, "the arena's owner"),
    ("?ping", Offline, "your ping"),
    ("?lag", Offline, "ping and packet loss"),
    ("?packetloss", Offline, "packet loss"),
    ("?loadmacro", Offline, "loads your macros"),
    ("?savemacro", Offline, "saves your macros"),
    ("?squadjoin", Online, "joins a squad"),
    ("?squadcreate", Online, "creates a squad"),
    ("?squadleave", Online, "leaves your squad"),
    ("?squaddissolve", Online, "deletes your squad"),
    ("?squadpassword", Online, "changes the squad password"),
    ("?squadkick", Online, "removes a squad member"),
    ("?squad", Online, "a player's squad"),
    ("?squadowner", Online, "a squad's owner"),
    ("?squadgrant", Online, "gives squad ownership"),
    ("?squadlist", Online, "lists squad members"),
    (
        "?password",
        Offline,
        "your pilot: password, computers, email",
    ),
    (
        "?find",
        Online,
        "?find NAME: which zone a player is in, or when he was last on",
    ),
    (
        "?zone",
        Online,
        "?zone NAME: goes to another online zone; alone: lists them",
    ),
    (
        "?chat",
        Online,
        "?chat=NAME,NAME: your channels; alone: who is in them. Talk with ;text or ;2;text",
    ),
    (
        "?kick",
        Online,
        "/?kick -m MINUTES REASON: puts the ticked player out (zone owners)",
    ),
    (
        "?listkick",
        Online,
        "who is kept out of the zone (zone owners)",
    ),
    (
        "?delkick",
        Online,
        "?delkick NUMBER: lets him in again (zone owners)",
    ),
    ("?liftkick", Online, "the same as ?delkick"),
    ("?cheater", Online, "?cheater TEXT: tells the zone's owners"),
    (
        "?usage",
        Online,
        "your time in all zones; ?usage NAME or /?usage: somebody else's",
    ),
    ("?getnews", Online, "the zone's news"),
    ("?getfile", NeedsOnline, "downloads a file"),
    ("?putfile", NeedsOnline, "uploads a file"),
    (
        "?message",
        Online,
        "?message NAME:text: a message that waits if he is away",
    ),
    ("?messages", Online, "opens your chats"),
    ("?login", Offline, "your pilot on this computer"),
    ("?adduser", NeedsOnline, "adds a user to billing"),
    ("?changepassword", Offline, "the same as ?password"),
    (
        "?next",
        Versus,
        "waits for a match; ?next -a: again after each match",
    ),
    (
        "?rating",
        Versus,
        "your Team versus rating; ?rating NAME: another pilot's",
    ),
    (
        "?group",
        Versus,
        "?group invite NAME: play as one team; also accept, leave, kick",
    ),
    ("?cancelnext", Versus, "no longer waits for a match"),
    ("?cnext", Versus, "the same as ?cancelnext"),
    ("?return", Versus, "takes back the seat you left"),
    (
        "?sub",
        Versus,
        "takes a free seat or a bot's; ?sub NUMBER: on that team",
    ),
    ("?cancelsub", Versus, "no longer waits for a seat"),
    ("?csub", Versus, "the same as ?cancelsub"),
    ("?requestsub", Versus, "asks for somebody to take your seat"),
    ("?rsub", Versus, "the same as ?requestsub"),
    ("?sc", Versus, "?sc NUMBER: the ship of your next life"),
    ("?items", Versus, "your team's repels and rockets"),
    ("?matchinfo", Versus, "the match so far"),
    ("?freqinfo", Versus, "the same as ?items"),
    ("?get", Admin, "?get Section:Key: reads an arena setting"),
    (
        "?set",
        Admin,
        "?set Section:Key:Value: changes an arena setting",
    ),
    ("?setlevel", Admin, "changes the map (Zone Admin)"),
    ("?getsettings", Admin, "arena settings (Zone Admin)"),
    ("?recycle", Admin, "restarts the arena"),
    ("?resetkoth", Admin, "starts a new King of the Hill round"),
    ("?bot", Test, "bots (Zone Admin)"),
    ("?explode", Test, "test: blows up your ship"),
    ("?shutdown", Test, "test: engines shut down"),
    ("?prize", Test, "test: ?prize or ?prize all"),
    ("?players", Test, "test: greens as if N players were here"),
];

/// The command word of a line, lower-cased ("?lines=5" -> "?lines").
/// `?stats all`: of all zones, from the directories.
pub fn is_stats_all(line: &str) -> bool {
    word(line) == "?stats" && arg(line).is_some_and(|a| a.trim().eq_ignore_ascii_case("all"))
}

pub const NO_WORLD: &str = "?stats all tells of pilots with an account, in online zones.";

pub fn word(line: &str) -> String {
    let first = line.split_whitespace().next().unwrap_or("");
    first.split('=').next().unwrap_or("").to_ascii_lowercase()
}

/// What follows the word: after `=` or a space.
pub fn arg(line: &str) -> Option<&str> {
    let line = line.trim();
    let first = line.split_whitespace().next()?;
    let rest = match first.split_once('=') {
        Some((_, v)) => v,
        None => line[first.len()..].trim(),
    };
    (!rest.is_empty()).then_some(rest)
}

/// `=123`: the frequency asked for (Continuum's frequency change).
pub fn freq_wanted(line: &str) -> Option<u32> {
    let digits = line.trim().strip_prefix('=')?.trim();
    (!digits.is_empty() && digits.len() <= 9 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// Change our frequency as Continuum and the server would (owner,
/// 2026-12-03: frequencies far past 9). Continuum: not to the one we're
/// on, and only with full energy (`Continuum40.exe` messages). ASSS
/// `freqman.c`: 0 up to `Team:MaxFrequency` - 1 (default 10000, so
/// 0-9999), and a public team (below `Team:PrivFreqStart`, default 100)
/// no fuller than `Team:MaxPerTeam`. Returns the message to show; `Err`: why not
/// (over the game, as Continuum's other refusals).
pub fn change_freq(game: &mut Game, freq: u32) -> Result<String, String> {
    let cfg = &game.cfg;
    let max = cfg
        .number("Team", "MaxFrequency")
        .filter(|m| (1..=10000).contains(m))
        .unwrap_or(10000) as u32;
    let private_start = cfg
        .number("Team", "PrivFreqStart")
        .filter(|f| (0..=9999).contains(f))
        .unwrap_or(100) as u32;
    if !game.may_change_team() {
        return Err("You can't change frequencies while a match is on.".into());
    }
    let p = game.player();
    if freq >= max {
        return Err("That frequency is not used in this arena.".into());
    }
    let freq16 = freq as u16;
    if p.frequency == freq16 {
        return Err("You are already on that frequency.".into());
    }
    let playing = p.in_game && !p.spectating;
    if playing && p.ship.energy < p.ship.max_energy {
        return Err("Not enough energy to change frequencies.".into());
    }
    let per_team = game.world.arena.flags.max_per_team;
    if freq < private_start && per_team > 0 {
        let on = game
            .world
            .players
            .iter()
            .filter(|o| !o.left && !o.spectating && o.frequency == freq16)
            .filter(|o| !game.world.yielding.contains(&o.id))
            .count();
        if on >= per_team as usize {
            return Err(format!("Frequency {freq} is full."));
        }
    }
    let me = game.me;
    game.world.change_frequency(me, freq16);
    Ok(format!("You are now on frequency {freq}."))
}

/// The kind of a command line, if it is one of ours.
pub fn kind(line: &str) -> Option<Kind> {
    if freq_wanted(line).is_some() {
        return Some(Offline);
    }
    let w = word(line);
    ALL.iter().find(|(c, _, _)| *c == w).map(|(_, k, _)| *k)
}

/// Where arrival / departure messages go (`?enter`, `?leave`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Chat,
    Middle,
    Nowhere,
}

impl Place {
    fn next(self) -> Place {
        match self {
            Place::Chat => Place::Middle,
            Place::Middle => Place::Nowhere,
            Place::Nowhere => Place::Chat,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Place::Chat => "in the chat",
            Place::Middle => "in the middle of the screen",
            Place::Nowhere => "nowhere",
        }
    }
}

/// Choices made with commands this session.
#[derive(Clone, Debug)]
pub struct Session {
    pub kills: Place,
    pub away: Option<String>,
    pub no_pub_chat: bool,
    pub obscene: bool,
    /// Enemies with this bounty or more stand out on the radar.
    pub target: u32,
    pub log: Option<String>,
}

impl Default for Session {
    fn default() -> Self {
        Session {
            kills: Place::Middle,
            away: None,
            no_pub_chat: false,
            obscene: false,
            // As nullspace.
            target: 20,
            log: None,
        }
    }
}

/// What the caller must do after a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    /// Settings changes the caller stores in the options.
    ChatLines(u8),
    NameLen(u8),
    SoundVolume(u8),
    MusicVolume(u8),
    /// One of this game's test commands, or `?sound NAME` / `?flags`.
    Test,
    SaveMap(String),
    /// Start (`Some`) or stop logging; `true` = include earlier messages.
    Log(Option<String>, bool),
    /// Open the records window.
    Records,
    ListZones,
    GoZone(String),
    SaveMacros,
    LoadMacros,
}

/// The answer to `?stats` in a local game.
pub const NO_STATS: &str = "Stats are kept in LAN beacons (Local VS.).";

fn say(chat: &mut Chat, text: &str) {
    chat.add(ChatKind::Arena, "", text);
}

fn number(line: &str) -> Option<u32> {
    arg(line).and_then(|a| a.trim().parse().ok())
}

/// In a LAN game, the answer to a command that works differently there:
/// `?lag` tells real numbers, and what would change the arena on this
/// computer only is off; the beacon's host has `?bot`. None: as in a
/// local game.
pub fn in_lan(line: &str, lag: &str, host: bool) -> Option<String> {
    let w = word(line);
    match (w.as_str(), kind(line)) {
        ("?ping" | "?lag" | "?packetloss", _) => Some(lag.to_owned()),
        ("?bot", _) if host => None,
        ("?bot", _) => Some("Only the host of this beacon can use ?bot.".into()),
        ("?resetkoth", _) if host => None,
        ("?resetkoth", _) => Some("Only the host of this zone can use ?resetkoth.".into()),
        (_, Some(Admin | Test)) => Some(format!("{w} isn't available in LAN games yet.")),
        _ => None,
    }
}

/// Carry out command `line`. `admin`: the player may use Zone Admin
/// commands (the zone's launcher always may).
pub fn run(line: &str, game: &mut Game, chat: &mut Chat, s: &mut Session, admin: bool) -> Effect {
    let w = word(line);
    match kind(line) {
        None => return Effect::None,
        Some(NeedsOnline) => {
            say(
                chat,
                &format!("{w} needs online play (coming with servers)."),
            );
            return Effect::None;
        }
        Some(Online) => {
            say(chat, &format!("{w} works in online zones."));
            return Effect::None;
        }
        Some(Admin) if !admin => {
            say(chat, &format!("{w} is for zone admins."));
            return Effect::None;
        }
        Some(Test) => return Effect::Test,
        Some(Versus) => {
            say(
                chat,
                &format!("{w} works in arenas whose game mode is Team versus."),
            );
            return Effect::None;
        }
        _ => {}
    }
    if let Some(f) = freq_wanted(line) {
        match change_freq(game, f) {
            Ok(text) => say(chat, &text),
            Err(why) => chat.place(Place::Middle, why, crate::ui::TextColour::Yellow),
        }
        return Effect::None;
    }
    match w.as_str() {
        "?help" => {
            for (title, k) in [
                ("Commands", Offline),
                ("In online zones", Online),
                ("In Team versus arenas", Versus),
                ("Zone admin", Admin),
                ("Tests", Test),
                ("Need online play", NeedsOnline),
            ] {
                let words: Vec<&str> = ALL
                    .iter()
                    .filter(|(_, kk, _)| *kk == k)
                    .map(|(c, _, _)| *c)
                    .collect();
                say(chat, &format!("{title}: {}", words.join(" ")));
            }
        }
        "?lines" => match number(line) {
            Some(n) => {
                let n = n.clamp(1, 50) as u8;
                say(chat, &format!("Chat lines: {n}"));
                return Effect::ChatLines(n);
            }
            None => say(chat, "Type ?lines=x (1-50)."),
        },
        "?namelen" => match number(line) {
            Some(n) => {
                let n = n.clamp(4, 24) as u8;
                say(chat, &format!("Name length: {n}"));
                return Effect::NameLen(n);
            }
            None => say(chat, "Type ?namelen=x (4-24)."),
        },
        "?ignore" => match arg(line) {
            Some(name) => {
                let name = name.trim().to_owned();
                if let Some(at) = chat
                    .ignored
                    .iter()
                    .position(|n| n.eq_ignore_ascii_case(&name))
                {
                    chat.ignored.remove(at);
                    say(chat, &format!("No longer ignoring {name}."));
                } else {
                    say(chat, &format!("Ignoring {name}."));
                    chat.ignored.push(name);
                }
            }
            None if chat.ignored.is_empty() => say(chat, "Ignoring nobody."),
            None => {
                let list = chat.ignored.join(", ");
                say(chat, &format!("Ignoring: {list}"));
            }
        },
        "?kill" => {
            s.kills = s.kills.next();
            say(chat, &format!("Kill messages {}.", s.kills.name()));
        }
        "?status" => {
            let p = game.player();
            let sh = &p.ship;
            let line = format!(
                "{:?}: energy {}/{}, bounty {}, flags {}, team {}",
                p.kind,
                sh.energy / 1000,
                sh.max_energy / 1000,
                sh.bounty,
                sh.flags,
                p.frequency
            );
            say(chat, &line);
        }
        "?flags" => return Effect::Test,
        "?spec" => {
            let n = game.world.players.iter().filter(|p| p.spectating).count();
            let me = usize::from(game.spectating());
            if n > me {
                say(chat, &format!("{} watching.", n - me));
            } else {
                say(chat, "Nobody is watching you.");
            }
        }
        "?target" => {
            if let Some(n) = number(line) {
                s.target = n;
            }
            say(chat, &format!("Target bounty: {}", s.target));
        }
        "?away" => {
            s.away = arg(line).map(str::to_owned);
            match &s.away {
                Some(m) => say(chat, &format!("Away: {m}")),
                None => say(chat, "Away message cleared."),
            }
        }
        "?log" | "?logbuffer" => {
            let earlier = w == "?logbuffer";
            if s.log.is_some() && !earlier {
                s.log = None;
                say(chat, "Log stopped.");
                return Effect::Log(None, false);
            }
            let file = arg(line).unwrap_or("session.log").to_owned();
            say(chat, &format!("Logging to {file}."));
            s.log = Some(file.clone());
            return Effect::Log(Some(file), earlier);
        }
        "?sound" => {
            if line.contains('=') {
                let n = number(line).unwrap_or(10).min(10) as u8;
                say(chat, &format!("Sound volume: {n}"));
                return Effect::SoundVolume(n);
            }
            return Effect::Test;
        }
        "?music" => {
            let n = number(line).unwrap_or(10).min(10) as u8;
            say(chat, &format!("Music volume: {n}"));
            return Effect::MusicVolume(n);
        }
        "?enter" => {
            chat.enter = chat.enter.next();
            say(chat, &format!("Arrival messages {}.", chat.enter.name()));
        }
        "?leave" => {
            chat.leave = chat.leave.next();
            say(chat, &format!("Departure messages {}.", chat.leave.name()));
        }
        "?nopubchat" => {
            s.no_pub_chat = !s.no_pub_chat;
            chat.no_pub_chat = s.no_pub_chat;
            let on = if s.no_pub_chat { "hidden" } else { "shown" };
            say(chat, &format!("Public messages {on}."));
        }
        "?obscene" => {
            s.obscene = !s.obscene;
            let on = if s.obscene { "shown" } else { "hidden" };
            say(chat, &format!("Obscene messages {on}."));
        }
        "?time" => say(chat, &game.time_text()),
        "?best" => say(chat, "No timed game in this arena."),
        "?crown" => say(chat, &game.crown_line(game.me)),
        "?score" => say(chat, "No soccer game in this arena."),
        "?team" => say(chat, "Tick a player in the roster (F2) to see their team."),
        "?scorereset" => {
            let p = game.player_mut();
            p.set_score(Default::default());
            say(chat, "Your score is reset.");
        }
        "?stats" => say(chat, NO_STATS),
        "?records" if game.lan => return Effect::Records,
        "?records" => say(chat, "Records are kept in LAN beacons (Local VS.)."),
        "?arena" => return Effect::ListZones,
        // `?go` alone goes back to the main arena (owner, 2026-12-09).
        "?go" => return Effect::GoZone(arg(line).unwrap_or("").to_owned()),
        "?savemap" => {
            let file = arg(line).unwrap_or("map.bmp").to_owned();
            return Effect::SaveMap(file);
        }
        "?sheep" => say(chat, "Sheep successfully cloned -- hello Dolly"),
        "?buy" => say(chat, "This arena has no shop."),
        "?userid" => say(chat, "User id: local player."),
        "?owner" => say(chat, "Arena owner: you (local zone)."),
        "?ping" | "?lag" | "?packetloss" => say(chat, "Ping 0 ms, packet loss 0% (local game)."),
        "?loadmacro" => return Effect::LoadMacros,
        "?savemacro" => return Effect::SaveMacros,
        "?get" => match arg(line).and_then(|a| a.split_once(':')) {
            Some((sec, key)) => {
                let v = game.cfg.get(sec, key).unwrap_or("(not set)").to_owned();
                say(chat, &format!("{sec}:{key}={v}"));
            }
            None => say(chat, "Type ?get Section:Key"),
        },
        "?set" => {
            let parts: Vec<&str> = arg(line).unwrap_or("").splitn(3, ':').collect();
            if let [sec, key, value] = parts[..] {
                game.set_setting(sec, key, value);
                say(chat, &format!("{sec}:{key}={value}"));
            } else {
                say(chat, "Type ?set Section:Key:Value");
            }
        }
        "?setlevel" | "?getsettings" => say(chat, "Use Zone Admin (Esc, Options, Zone Admin)."),
        "?recycle" => {
            game.recycle();
            say(chat, "Arena restarted.");
        }
        "?resetkoth" if !game.restart_king() => say(chat, "No crowns in this arena."),
        _ => {}
    }
    Effect::None
}

/// The map as a 24-bit BMP, 1 pixel per tile, in the radar's colours
/// (`?savemap`).
pub fn map_bmp(map: &sim::map::TileMap) -> Vec<u8> {
    const N: usize = 1024;
    let row = N * 3; // already a multiple of 4
    let size = 54 + row * N;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(N as i32).to_le_bytes());
    out.extend_from_slice(&(N as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&((row * N) as u32).to_le_bytes());
    out.extend_from_slice(&[0; 16]);
    // Rows bottom-up, pixels blue-green-red.
    for y in (0..N as i64).rev() {
        for x in 0..N as i64 {
            let [r, g, b, _] = crate::radar::tile_colour(map.get(x, y)).unwrap_or([0, 0, 0, 255]);
            out.extend_from_slice(&[b, g, r]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;

    fn setup() -> (Game, Chat, Session) {
        (
            Game::new(TileMap::empty()),
            Chat::default(),
            Session::default(),
        )
    }

    fn last(chat: &Chat) -> &str {
        &chat.messages.last().unwrap().text
    }

    #[test]
    fn equals_changes_frequency_up_to_9999() {
        let (mut g, mut c, mut s) = setup();
        assert_eq!(freq_wanted("=1234"), Some(1234));
        assert_eq!(freq_wanted("= 7"), Some(7));
        assert_eq!(freq_wanted("=x"), None);
        assert_eq!(freq_wanted("hello = 3"), None);
        assert!(crate::chat::is_local_command("=8025"));
        let full = g.ship().max_energy;
        g.player_mut().ship.energy = full;
        run("=1234", &mut g, &mut c, &mut s, false);
        assert_eq!(g.player().frequency, 1234);
        assert_eq!(last(&c), "You are now on frequency 1234.");
        g.run_tick(sim::ship::Input::NONE);
        g.player_mut().ship.energy = g.ship().max_energy;
        run("=1234", &mut g, &mut c, &mut s, false);
        assert_eq!(
            c.middle.last().unwrap().0,
            "You are already on that frequency."
        );
        run("=10000", &mut g, &mut c, &mut s, false);
        assert_eq!(
            c.middle.last().unwrap().0,
            "That frequency is not used in this arena."
        );
        // svs.conf: MaxFrequency=9999, so 0-9998.
        run("=9999", &mut g, &mut c, &mut s, false);
        assert_eq!(
            c.middle.last().unwrap().0,
            "That frequency is not used in this arena."
        );
        g.player_mut().ship.energy = 1;
        run("=9998", &mut g, &mut c, &mut s, false);
        assert_eq!(
            c.middle.last().unwrap().0,
            "Not enough energy to change frequencies."
        );
        // Team:MaxFrequency from the arena's settings.
        g.player_mut().ship.energy = g.ship().max_energy;
        g.cfg.set("Team", "MaxFrequency", "50");
        run("=60", &mut g, &mut c, &mut s, false);
        assert_eq!(
            c.middle.last().unwrap().0,
            "That frequency is not used in this arena."
        );
        run("=49", &mut g, &mut c, &mut s, false);
        assert_eq!(g.player().frequency, 49);
    }

    /// "In chat area, center, or neither" (Continuum's help).
    #[test]
    fn who_comes_goes_and_dies_is_told_where_one_likes() {
        let (mut g, mut c, _) = setup();
        let mut s = Session::default();
        assert_eq!(
            (s.kills, c.enter, c.leave),
            (Place::Middle, Place::Chat, Place::Chat)
        );
        run("?kill", &mut g, &mut c, &mut s, false);
        assert_eq!(last(&c), "Kill messages nowhere.");
        run("?kill", &mut g, &mut c, &mut s, false);
        assert_eq!(last(&c), "Kill messages in the chat.");
        run("?enter", &mut g, &mut c, &mut s, false);
        assert_eq!((c.enter, c.leave), (Place::Middle, Place::Chat));
    }

    #[test]
    fn every_spec_command_is_known() {
        for c in [
            "?lines",
            "?namelen",
            "?ignore",
            "?kill",
            "?status",
            "?flags",
            "?spec",
            "?target",
            "?away",
            "?log",
            "?logbuffer",
            "?sound",
            "?enter",
            "?leave",
            "?nopubchat",
            "?obscene",
            "?time",
            "?best",
            "?crown",
            "?score",
            "?team",
            "?scorereset",
            "?arena",
            "?go",
            "?savemap",
            "?music",
            "?sheep",
            "?buy",
            "?userid",
            "?owner",
            "?ping",
            "?lag",
            "?packetloss",
            "?loadmacro",
            "?savemacro",
            "?help",
            "?password=x",
            "?login x",
            "?changepassword a:b",
        ] {
            assert_eq!(kind(c), Some(Offline), "{c}");
        }
        for c in ["?getfile x", "?putfile x", "?adduser a:b"] {
            assert_eq!(kind(c), Some(NeedsOnline), "{c}");
        }
        for c in [
            "?find bob",
            "?zone",
            "?chat=x",
            "?cheater x",
            "?usage",
            "?getnews",
            "?kick -m 5 x",
            "?delkick 1",
            "?message a:b",
            "?messages",
            "?squadjoin=a:b",
            "?squad",
        ] {
            assert_eq!(kind(c), Some(Online), "{c}");
        }
        for c in [
            "?get a:b",
            "?set a:b:c",
            "?setlevel",
            "?getsettings",
            "?recycle",
            "?resetkoth",
        ] {
            assert_eq!(kind(c), Some(Admin), "{c}");
        }
        assert_eq!(kind("?BOT list"), Some(Test));
        assert_eq!(kind("hello"), None);
    }

    #[test]
    fn online_only_commands_answer_politely() {
        let (mut g, mut c, mut s) = setup();
        run("?getfile x", &mut g, &mut c, &mut s, true);
        assert_eq!(
            last(&c),
            "?getfile needs online play (coming with servers)."
        );
    }

    #[test]
    fn lines_and_namelen_change_chat() {
        let (mut g, mut c, mut s) = setup();
        assert_eq!(
            run("?lines=12", &mut g, &mut c, &mut s, false),
            Effect::ChatLines(12)
        );
        assert_eq!(
            run("?lines=500", &mut g, &mut c, &mut s, false),
            Effect::ChatLines(50)
        );
        assert_eq!(
            run("?namelen=16", &mut g, &mut c, &mut s, false),
            Effect::NameLen(16)
        );
    }

    #[test]
    fn ignore_hides_a_player() {
        let (mut g, mut c, mut s) = setup();
        run("?ignore Viper", &mut g, &mut c, &mut s, false);
        c.add(ChatKind::Public, "viper", "hi");
        c.add(ChatKind::Public, "Moth", "hello");
        assert_eq!(last(&c), "hello", "Viper's line was not added");
        run("?ignore viper", &mut g, &mut c, &mut s, false);
        c.add(ChatKind::Public, "Viper", "back");
        assert_eq!(last(&c), "back");
    }

    #[test]
    fn get_and_set_need_admin_and_change_arena_value() {
        let (mut g, mut c, mut s) = setup();
        run("?set Misc:BounceFactor:20", &mut g, &mut c, &mut s, false);
        assert_eq!(last(&c), "?set is for zone admins.");
        assert_ne!(g.world.arena.bounce_factor, 20);
        run("?set Misc:BounceFactor:20", &mut g, &mut c, &mut s, true);
        assert_eq!(g.world.arena.bounce_factor, 20);
        run("?get misc:bouncefactor", &mut g, &mut c, &mut s, true);
        assert_eq!(last(&c), "misc:bouncefactor=20");
    }

    /// Every command the match knows reaches it, and only those.
    #[test]
    fn team_versus_commands_reach_the_match() {
        let is = modes::versus::Versus::is_command;
        for (w, k, _) in ALL {
            assert_eq!(is(w), *k == Versus, "{w}");
        }
        for w in modes::versus::COMMANDS {
            assert_eq!(kind(w), Some(Versus), "{w}");
        }
        assert!(crate::chat::is_local_command("?next -a"));
        let (mut g, mut c, mut s) = setup();
        run("?next", &mut g, &mut c, &mut s, false);
        assert!(last(&c).contains("Team versus"));
    }

    #[test]
    fn help_lists_commands() {
        let (mut g, mut c, mut s) = setup();
        run("?help", &mut g, &mut c, &mut s, false);
        let all: String = c.messages.iter().map(|m| m.text.clone()).collect();
        for (w, _, _) in ALL {
            assert!(all.contains(w), "{w} missing from ?help");
        }
    }

    #[test]
    fn savemap_makes_a_bmp() {
        let mut map = TileMap::empty();
        map.set(0, 1023, 1);
        let b = map_bmp(&map);
        assert_eq!(&b[..2], b"BM");
        assert_eq!(b.len(), 54 + 1024 * 1024 * 3);
        // Tile (0, 1023) is the first pixel of the bottom-up rows.
        assert_ne!(&b[54..57], &[0, 0, 0]);
    }

    #[test]
    fn test_commands_go_to_the_game() {
        let (mut g, mut c, mut s) = setup();
        assert_eq!(
            run("?prize all", &mut g, &mut c, &mut s, false),
            Effect::Test
        );
        assert_eq!(
            run("?sound gun1", &mut g, &mut c, &mut s, false),
            Effect::Test
        );
        assert_eq!(
            run("?sound=4", &mut g, &mut c, &mut s, false),
            Effect::SoundVolume(4)
        );
    }

    #[test]
    fn lan_games_show_real_lag_and_keep_the_arena() {
        assert_eq!(in_lan("?lag", "PING 3", false).as_deref(), Some("PING 3"));
        assert_eq!(in_lan("?bot add", "", true), None);
        let no = in_lan("?bot add", "", false).unwrap();
        assert!(no.contains("Only the host"));
        for c in ["?set Bomb:BombSpeed:9", "?prize 5"] {
            let a = in_lan(c, "", true).unwrap();
            assert!(a.contains("isn't available in LAN games yet."), "{a}");
        }
        assert_eq!(in_lan("?lines=5", "", false), None);
    }
}
