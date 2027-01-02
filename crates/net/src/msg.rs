//! What the two sides say to each other.
//!
//! Written by hand, little-endian, one type byte first. Reading never
//! trusts the sender: anything malformed is `None`.

use crate::player::Note;

/// Raised whenever the messages change, or the rules every player's game
/// must share (20: walls as solid as they look; 21: King of the Hill; 22:
/// Killer Wasp; 23: its numbers, and Team versus; 24: several of its matches
/// at once; 25: tickets of a pilot database; 26: no requests about pilots any more; 27: round
/// blasts, deaths name their shot, positions together; 28: bombs, prizes and
/// energy as Continuum); other versions are refused.
pub const PROTOCOL: u16 = 28;

/// Longest name and chat line accepted, in bytes.
pub const MAX_NAME: usize = 64;
pub const MAX_TEXT: usize = 512;
/// Longest list in one message.
pub const MOST: usize = 2000;

/// Longest path of a zone's file, below the game folder, in bytes.
pub const MAX_PATH: usize = 240;
/// Notes in one message.
pub const MOST_NOTES: usize = 200;
/// Longest list of those present, in bytes.
const MOST_PERSONS: usize = 40 * 1024;
/// Bytes of a file in one message.
pub const PIECE: usize = 32 * 1024;
/// Files listed in one message.
pub const LISTED: usize = 200;

/// Who wants in (the design's "door").
#[derive(Clone, PartialEq, Eq)]
pub enum Who {
    /// LAN: just a name.
    Guest(String),
    /// Online, later: a short-lived pass from a login server.
    Pass(Vec<u8>),
}

/// Passes never reach a log.
impl std::fmt::Debug for Who {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Who::Guest(n) => write!(f, "Guest({n:?})"),
            Who::Pass(_) => write!(f, "Pass(..)"),
        }
    }
}

/// A zone's file, as the joining computer is told of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileInfo {
    /// Below the game folder, with `/`: `conf/pub/pub.conf`.
    pub path: String,
    pub size: u32,
    pub sha: [u8; 32],
}

/// What a player flies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flying {
    /// Index in `ShipKind::ALL`.
    pub ship: u8,
    pub freq: u16,
    pub spectating: bool,
    /// Counts new ships taken, also of the same kind.
    pub entries: u8,
}

/// A ship at a moment, as in SubSpace's position packets: whole pixels,
/// speed in pixels per 10 seconds, one of 40 directions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    /// The server's clock when the ship was there.
    pub time: u32,
    pub x: i16,
    pub y: i16,
    pub vx: i16,
    pub vy: i16,
    pub direction: u8,
    /// Toggles that are on (`sim::ship::flags`).
    pub status: u8,
    /// It just appeared or warped: jump there and flash.
    pub flash: bool,
    pub energy: u16,
    pub bounty: u16,
    /// Repels, bursts, decoys, thors, bricks, rockets, portals: four bits
    /// each, lowest first; then a bit for Super and one for Shields.
    /// [`HIDDEN`]: neither energy nor items are told.
    pub items: u32,
    /// From a player: how many of the server's [`ToClient::Warp`]s to a
    /// tile his ship has obeyed (its last 8 bits).
    pub warps: u8,
}

const KIND_POSITIONS: u8 = 49;

/// In [`Position::items`]: how much energy and what is aboard is not for him
/// who gets this.
pub const HIDDEN: u32 = 1 << 31;

/// So many positions go in one message, which fits in one packet.
pub const TOGETHER: usize = 40;

impl Position {
    /// For those who may not see his energy and items.
    pub fn hidden(self) -> Position {
        Position {
            energy: 0,
            items: HIDDEN,
            ..self
        }
    }
}

/// What was fired (`sim::weapon::WeaponKind`, taken apart).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weapon {
    pub kind: u8,
    pub level: u8,
    /// Multifire, mine, EMP, bouncing shrapnel.
    pub flags: u8,
    pub shrapnel: u8,
    pub shrapnel_level: u8,
    pub bounces: u8,
    pub seed: i32,
}

/// A shot as it left the ship.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shot {
    /// The server's clock when it was fired.
    pub time: u32,
    pub x: i16,
    pub y: i16,
    pub vx: i16,
    pub vy: i16,
    pub direction: u8,
    pub harmless: bool,
    pub weapon: Weapon,
}

/// An attack without a shot (`sim::duty::StrikeKind`), as it began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strike {
    /// The server's clock then.
    pub time: u32,
    pub kind: u8,
    pub x: i16,
    pub y: i16,
    pub direction: u8,
    /// Ticks until his next one.
    pub ready_in: u16,
}

/// Longest state of a game mode ([`ToClient::ModeState`]).
pub const MODE_STATE: usize = 16 * 1024;

/// Where and when a ship died, and who killed it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Death {
    pub time: u32,
    pub killer: u16,
    pub x: i16,
    pub y: i16,
    pub vx: i16,
    pub vy: i16,
    pub bounty: u16,
    /// The shot that did it, if one did.
    pub blow: Option<Blow>,
}

/// A shot as it went off on whoever died of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Blow {
    pub owner: u16,
    /// `sim::weapon::Class`, in its order.
    pub weapon: u8,
    /// The server's clock when it was fired.
    pub time: u32,
    pub x: i16,
    pub y: i16,
}

/// A prize on the map; `x`, `y` in 1/1000 pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Green {
    pub x: i32,
    pub y: i32,
    pub prize: i8,
    /// The server's clock when it goes.
    pub until: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    OnMap { x: u16, y: u16, owner: Option<u16> },
    Carried(u16),
}

/// A player's score (`sim::player::Score`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub points: i64,
    pub kill_points: i64,
    pub wins: u32,
    pub losses: u32,
}

/// What happened in the flag game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagNews {
    Appeared { count: u16 },
    Taken { player: u16, flag: u16 },
    Claimed { player: u16, flag: u16, team: u16 },
    Dropped { player: u16, count: u16 },
    Transferred { from: u16, to: u16, count: u16 },
    Won { team: u16, points: i64 },
    Reset,
    Reward { team: u16, points: i64 },
}

/// A turf round as the screen shows it (`modes::turf::View`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Round {
    pub playing: bool,
    pub holder: Option<u16>,
    pub left: u32,
    pub claim: Option<u16>,
    pub between: u32,
    pub countdown: Option<u16>,
    pub winner: Option<u16>,
}

/// A Base Duel match as the screen shows it (`modes::duel::Show`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Match {
    pub phase: u8,
    pub score: [u32; 2],
    pub base: Option<u16>,
    pub ticks: u32,
}

/// King of the Hill as one player's screen shows it (`modes::king::Show`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Crowns {
    pub playing: bool,
    /// Who has one.
    pub crowns: Vec<u16>,
    /// His own: ticks left, deaths with it, crowned pilots killed.
    pub time: u32,
    pub deaths: u32,
    pub kills: u32,
}

/// Hits of one player's weapon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hurt {
    pub by: u16,
    /// Index in `sim::weapon::Class::ALL`.
    pub weapon: u8,
    pub hits: u16,
    /// Energy points.
    pub amount: u32,
}

/// A player's Base Duel numbers (`modes::stats::Line`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatLine {
    pub id: u16,
    pub name: String,
    pub team: u16,
    /// ST, K, D, TK, KS, KS#, KSE, Att, AtBy, Rep, Brst, and ticks played.
    pub counts: [u32; 12],
    pub given: u64,
    pub taken: u64,
    pub bounty: u16,
    pub left_fight: bool,
    pub left_arena: bool,
}

/// A round's or a match's numbers (`modes::stats::Table`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub ticks: u32,
    pub winner: Option<u16>,
    pub lines: Vec<StatLine>,
}

/// Most lines of stats told.
pub const MOST_LINES: usize = 300;

/// One of the beacon's bots (`bots::lineup::LineupBot`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bot {
    pub name: String,
    pub ship: u8,
    /// `None`: the beacon chooses.
    pub freq: Option<u16>,
    pub skill: String,
    pub behaviour: String,
    /// Called back by the host.
    pub held: bool,
    /// In play: its player id and team.
    pub plays: Option<(u16, u16)>,
}

/// The beacon's bots and how they come in (`bots::lineup::Lineup`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bots {
    pub teams: String,
    /// Pilots to keep in the arena; 0: off.
    pub keep: u8,
    /// Seconds between two bots; 0: all at once.
    pub every: u8,
    pub deploy: bool,
    pub bots: Vec<Bot>,
}

/// What a player may do with an arena's bots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum BotRights {
    #[default]
    None,
    /// Bring in the bot sets named here, up to `most` bots in the arena,
    /// and take bots out.
    Some { sets: Vec<String>, most: u16 },
    /// Everything: he is an owner of the zone.
    All,
}

/// A change of the bots by somebody who has [`BotRights::Some`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotAsk {
    AddSet(String),
    /// By name.
    Remove(String),
    RemoveAll,
}

/// What a game mode says to everybody.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Message {
        text: String,
        sound: Option<u16>,
    },
    Countdown(u32),
    RoundWon {
        team: u16,
    },
    RoundStarted,
    /// Base Duel. `slot`: which of its pictures goes with it.
    DuelCountdown {
        slot: u8,
        seconds: u32,
    },
    Announce {
        slot: u8,
        text: String,
    },
    Tag {
        player: u16,
    },
    MatchWon {
        team: u16,
    },
    MatchDrawn,
    /// King of the Hill. `cause`: index in `modes::king::Cause::ALL`.
    CrownsGiven {
        pilots: Vec<u16>,
    },
    Crown {
        player: u16,
        on: bool,
        cause: u8,
    },
    KingWon {
        winners: Vec<u16>,
        points: i64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatKind {
    Public,
    Team,
    Private,
    /// From the server itself.
    Arena,
}

/// See [`ToServer::Used`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Item {
    Rocket,
    Portal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToServer {
    /// Before saying hello: what zone is this, and which files has it?
    Look {
        protocol: u16,
        version: String,
    },
    /// Send file number `file` from byte `at` on ([`PIECE`] bytes).
    Ask {
        file: u16,
        at: u32,
    },
    /// Let me in. Said again inside: into another arena.
    Hello {
        protocol: u16,
        version: String,
        /// Which of the zone's arenas.
        arena: u16,
        who: Who,
        /// The ship flown out of the hangar.
        ship: u8,
        /// Proves this is the host's own player (0: it isn't).
        host_secret: u128,
        /// Who he is ([`crate::player`]), and the proof for this connection.
        key: crate::player::Id,
        proof: crate::player::Proof,
    },
    /// In place of a hello: I am the zone's owner, at his controls
    /// ([`crate::control`]), not a player.
    Control {
        protocol: u16,
        key: crate::player::Id,
        proof: crate::player::Proof,
    },
    Position(Position),
    Flying(Flying),
    Chat {
        kind: ChatKind,
        /// Private: the player's id.
        to: u16,
        text: String,
    },
    /// Clock question: the asker's own clock.
    SyncAsk(u32),
    Shot(Shot),
    Died(Death),
    /// Took the green at (`x`, `y`).
    Picked {
        x: i32,
        y: i32,
    },
    /// Used a brick at this pixel, facing this way.
    Brick {
        x: i16,
        y: i16,
        direction: u8,
    },
    /// `?resetkoth` of the zone's owner: a new King of the Hill round.
    ResetKing,
    /// Used an item only his own computer knows of (for the records).
    Used(Item),
    /// Rides on this player now (or on nobody).
    Ride(Option<u16>),
    /// This player no longer rides on me.
    DropRider(u16),
    /// `?scorereset`.
    ScoreReset,
    /// Damage our ship took since the last time.
    Hurt(Vec<Hurt>),
    /// Show me the zone's records: all of them, or match number `n`.
    Records(Option<u32>),
    /// `?stats` about player `of` (`None`: me), for a period
    /// (`server::records::Period`).
    Stats {
        of: Option<u16>,
        period: u8,
    },
    /// From the host: how he wants the bots. `order` counts these.
    Bots {
        order: u32,
        bots: Bots,
    },
    /// Where others than the owner may change bots, too ([`BotRights`]).
    AskBots(BotAsk),
    /// What I sign this arena's record with, and the proof that it's mine.
    Signer {
        key: crate::player::Id,
        proof: crate::player::Proof,
    },
    /// My game saw what every page of the record says from entry `from` to
    /// entry `page`.
    Signed {
        page: u32,
        from: u32,
        sig: crate::player::Proof,
    },
    /// My game didn't, and why (for the host's session log).
    Differs {
        page: u32,
        why: String,
    },
    /// I know the record up to this entry: show me that it goes on from it.
    Remembers(u32),
    /// The whole record of this arena, to check it.
    Whole,
    /// What I know of other beacons' records, for the others here.
    Notes(Vec<Note>),
    /// How much of the map his screen shows, in pixels: what is on it he
    /// hears of every time.
    Screen {
        w: u16,
        h: u16,
    },
    /// My ship attacks.
    Strike(Strike),
    /// My shield stopped `by`'s attack, and takes `left` more.
    Shield {
        by: u16,
        left: u8,
    },
    /// A key for the game mode, which has my ship in hand: fire (0), left, right.
    Press(u8),
    /// I'm about to go: write down what I did, for me to sign.
    Leaving,
    /// I have a copy of this arena's record that has more in it.
    Offer(Offer),
    /// Part of that copy, once asked for.
    Gift {
        last: bool,
        data: Vec<u8>,
    },
}

/// A copy of a record a player has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub entries: u32,
    /// Matches in it that the host's doesn't have.
    pub matches: u32,
    /// When the last thing in it happened (seconds since 1970).
    pub time: u64,
    /// Who hosted then.
    pub host: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToClient {
    /// The running game mode, in its own words (up to [`MODE_STATE`]).
    ModeState(Vec<u8>),
    /// Your ship may have no more repels, bursts, decoys, thors, bricks,
    /// rockets and portals than these.
    Limit([u8; 7]),
    /// He goes to this arena of the zone: his match is there.
    Go(u16),
    /// A table of such a mode's numbers, in its own bytes; `which` as in
    /// [`ToClient::Stats`]. Empty: there is none.
    Table {
        which: u8,
        data: Vec<u8>,
    },
    Strike {
        id: u16,
        strike: Strike,
    },
    /// `id`'s shield stopped `by`'s attack.
    Shield {
        id: u16,
        by: u16,
        left: u8,
    },
    /// Your ship blows up: the game mode's doing.
    Doom,
    /// The answer to a look; `files` of them are listed next.
    Zone {
        /// A built-in zone's key, or the crate's file name.
        zone: String,
        zone_name: String,
        host: String,
        arenas: Vec<String>,
        files: u16,
        /// On the internet for everybody, not a home's LAN beacon.
        public: bool,
        /// The book it knows pilots by (`accounts`), and whether players
        /// without an account may come in.
        pilots: Option<crate::player::Id>,
        guests: bool,
        /// Pilots need a ticket of the pilot database with this key.
        tickets: Option<crate::player::Id>,
    },
    /// Some of the files, in order. The first of all is the crate.
    Files(Vec<FileInfo>),
    Piece {
        file: u16,
        at: u32,
        data: Vec<u8>,
    },
    /// A part of the records asked for (`of`: match number), as text
    /// (`server::records`); `last`: the end of it.
    Records {
        of: Option<u32>,
        last: bool,
        data: Vec<u8>,
    },
    /// How many are in each arena.
    Arenas(Vec<u16>),
    /// A match that is over ([`accounts::results`]): is that what your game saw?
    Result(Vec<u8>),
    /// The squads of players here; empty: he is in none now.
    Squads(Vec<(u16, String)>),
    /// You're in: your id, your name here, the zone and your team.
    Welcome {
        id: u16,
        name: String,
        zone: String,
        zone_name: String,
        arena: u16,
        flying: Flying,
        /// This is the host's own player.
        host: bool,
        /// The zone took him for the pilot he says he is.
        pilot: bool,
    },
    Entered {
        id: u16,
        name: String,
        flying: Flying,
        /// He was already here when you came in.
        already: bool,
        /// Nobody's computer flies him. A bot told of again has a new name.
        bot: bool,
    },
    Left {
        id: u16,
    },
    Position {
        id: u16,
        at: Position,
    },
    Flying {
        id: u16,
        flying: Flying,
    },
    Chat {
        kind: ChatKind,
        from: u16,
        text: String,
    },
    SyncAnswer {
        asked: u32,
        server: u32,
    },
    Shot {
        id: u16,
        shot: Shot,
    },
    Killed {
        id: u16,
        death: Death,
    },
    /// Where several ships are (none has just appeared), for less than a
    /// message each.
    Positions(Vec<(u16, Position)>),
    /// Greens that appeared.
    Greens(Vec<Green>),
    /// Somebody took the green there.
    GreenGone {
        x: i32,
        y: i32,
    },
    /// `id` took a green with this prize: his teammates may get it too.
    GreenTaken {
        id: u16,
        prize: i8,
    },
    /// Which doors are closed now.
    Doors(u8),
    Bricks {
        id: u16,
        freq: u16,
        /// The server's clock when they go.
        until: u32,
        tiles: Vec<(u16, u16)>,
    },
    Ride {
        id: u16,
        carrier: Option<u16>,
    },
    /// Every flag, as it is now.
    Flags(Vec<Flag>),
    FlagNews(FlagNews),
    Score {
        id: u16,
        score: Score,
    },
    /// You are moved to this tile, or to a start position; `reset`: your
    /// ship starts over.
    Warp {
        to: Option<(u16, u16)>,
        reset: bool,
    },
    Round(Round),
    Match(Match),
    /// The crowns; `None`: there are none in this arena.
    King(Option<Crowns>),
    /// Base Duel's stats of the last match (0), this match (1) or the last
    /// round (2).
    Stats {
        which: u8,
        stats: Option<Stats>,
    },
    Says(Said),
    /// To the host: the bots as they are, after his order number `order`.
    Bots {
        order: u32,
        bots: Bots,
        /// Why his wish can't be met right now.
        note: String,
    },
    /// Whether you may change the bots here.
    Rights(BotRights),
    /// This arena's record (`server::chain`): its id, how many entries it
    /// has, the fingerprint of the last, and the lines of those present.
    Book {
        id: [u8; 32],
        entries: u32,
        head: [u8; 32],
        /// What the beacon signs its [`Note`]s with.
        key: crate::player::Id,
        /// How often a player's copy was put in its place.
        era: u32,
        persons: String,
    },
    /// The beacon's word that the record goes at least this far.
    Vouched {
        entries: u32,
        sig: crate::player::Proof,
    },
    /// What somebody here knows of other beacons' records.
    Notes(Vec<Note>),
    /// The host wants the copy you offered.
    Give,
    /// All you did is written down and signed: go in peace.
    Goodbye,
    /// Part of a new entry of the record; `last`: the end of it.
    Entry {
        last: bool,
        data: Vec<u8>,
    },
    /// Part of what shows that the record goes on from the entry remembered.
    Since {
        last: bool,
        data: Vec<u8>,
    },
    /// Part of the arena's records and its whole chain.
    Whole {
        last: bool,
        data: Vec<u8>,
    },
}

/// Puts a message together.
pub struct W(pub Vec<u8>);

impl W {
    pub fn new(kind: u8) -> Self {
        W(vec![kind])
    }
    pub fn u8(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }
    pub fn raw(mut self, v: &[u8]) -> Self {
        self.0.extend(v);
        self
    }
    pub fn u16(mut self, v: u16) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn i16(self, v: i16) -> Self {
        self.u16(v as u16)
    }
    pub fn u32(mut self, v: u32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn u64(mut self, v: u64) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn u128(mut self, v: u128) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn bytes(mut self, b: &[u8]) -> Self {
        let n = b.len().min(u16::MAX as usize);
        self = self.u16(n as u16);
        self.0.extend(&b[..n]);
        self
    }
    pub(crate) fn notes(self, all: &[Note]) -> Self {
        self.list(&all[..all.len().min(MOST_NOTES)], |w, n| {
            let w = w.raw(&n.place).raw(&n.chain).raw(&n.key);
            w.u32(n.era).u32(n.entries).raw(&n.head).raw(&n.sig)
        })
    }
    pub fn text(self, s: &str) -> Self {
        self.bytes(s.as_bytes())
    }
    pub(crate) fn flying(self, f: &Flying) -> Self {
        self.u8(f.ship)
            .u16(f.freq)
            .u8(u8::from(f.spectating))
            .u8(f.entries)
    }
    pub(crate) fn position(self, p: &Position) -> Self {
        self.u32(p.time)
            .i16(p.x)
            .i16(p.y)
            .i16(p.vx)
            .i16(p.vy)
            .u8(p.direction)
            .u8(p.status)
            .u8(u8::from(p.flash))
            .u16(p.energy)
            .u16(p.bounty)
            .u32(p.items)
            .u8(p.warps)
    }
    pub(crate) fn i32(self, v: i32) -> Self {
        self.u32(v as u32)
    }
    pub(crate) fn i64(mut self, v: i64) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub(crate) fn maybe(self, v: Option<u16>) -> Self {
        match v {
            Some(v) => self.u8(1).u16(v),
            None => self.u8(0),
        }
    }
    /// How many, then each.
    pub fn list<T>(mut self, all: &[T], each: impl Fn(W, &T) -> W) -> Self {
        let n = all.len().min(MOST);
        self = self.u16(n as u16);
        all[..n].iter().fold(self, each)
    }
    pub(crate) fn strike(self, s: &Strike) -> Self {
        self.u32(s.time)
            .u8(s.kind)
            .i16(s.x)
            .i16(s.y)
            .u8(s.direction)
            .u16(s.ready_in)
    }
    pub(crate) fn shot(self, s: &Shot) -> Self {
        let w = &s.weapon;
        self.u32(s.time)
            .i16(s.x)
            .i16(s.y)
            .i16(s.vx)
            .i16(s.vy)
            .u8(s.direction)
            .u8(u8::from(s.harmless))
            .u8(w.kind)
            .u8(w.level)
            .u8(w.flags)
            .u8(w.shrapnel)
            .u8(w.shrapnel_level)
            .u8(w.bounces)
            .i32(w.seed)
    }
    pub(crate) fn death(self, d: &Death) -> Self {
        let w = self
            .u32(d.time)
            .u16(d.killer)
            .i16(d.x)
            .i16(d.y)
            .i16(d.vx)
            .i16(d.vy)
            .u16(d.bounty)
            .u8(u8::from(d.blow.is_some()));
        match &d.blow {
            Some(b) => w.u16(b.owner).u8(b.weapon).u32(b.time).i16(b.x).i16(b.y),
            None => w,
        }
    }
    pub(crate) fn flag(self, f: &Flag) -> Self {
        match *f {
            Flag::OnMap { x, y, owner } => self.u8(0).u16(x).u16(y).maybe(owner),
            Flag::Carried(id) => self.u8(1).u16(id),
        }
    }
    pub(crate) fn news(self, n: &FlagNews) -> Self {
        match *n {
            FlagNews::Appeared { count } => self.u8(0).u16(count),
            FlagNews::Taken { player, flag } => self.u8(1).u16(player).u16(flag),
            FlagNews::Claimed { player, flag, team } => self.u8(2).u16(player).u16(flag).u16(team),
            FlagNews::Dropped { player, count } => self.u8(3).u16(player).u16(count),
            FlagNews::Transferred { from, to, count } => self.u8(4).u16(from).u16(to).u16(count),
            FlagNews::Won { team, points } => self.u8(5).u16(team).i64(points),
            FlagNews::Reset => self.u8(6),
            FlagNews::Reward { team, points } => self.u8(7).u16(team).i64(points),
        }
    }
    pub(crate) fn round(self, r: &Round) -> Self {
        self.u8(u8::from(r.playing))
            .maybe(r.holder)
            .u32(r.left)
            .maybe(r.claim)
            .u32(r.between)
            .maybe(r.countdown)
            .maybe(r.winner)
    }
    pub(crate) fn stats(self, s: &Stats) -> Self {
        let w = self.u32(s.ticks).maybe(s.winner);
        w.list(&s.lines[..s.lines.len().min(MOST_LINES)], |w, l| {
            let w = w.u16(l.id).text(cut(&l.name, MAX_NAME)).u16(l.team);
            let w = l.counts.iter().fold(w, |w, n| w.u32(*n));
            w.i64(l.given as i64)
                .i64(l.taken as i64)
                .u16(l.bounty)
                .u8(u8::from(l.left_fight))
                .u8(u8::from(l.left_arena))
        })
    }
    pub(crate) fn bots(self, b: &Bots) -> Self {
        let w = self.text(cut(&b.teams, MAX_NAME)).u8(b.keep).u8(b.every);
        w.u8(u8::from(b.deploy)).list(&b.bots, |w, b| {
            let w = w.text(cut(&b.name, MAX_NAME)).u8(b.ship).maybe(b.freq);
            let w = w.text(cut(&b.skill, MAX_NAME));
            let w = w.text(cut(&b.behaviour, MAX_NAME)).u8(u8::from(b.held));
            w.maybe(b.plays.map(|p| p.0))
                .u16(b.plays.map_or(0, |p| p.1))
        })
    }
    pub(crate) fn said(self, s: &Said) -> Self {
        match s {
            Said::Message { text, sound } => self.u8(0).text(cut(text, MAX_TEXT)).maybe(*sound),
            Said::Countdown(n) => self.u8(1).u32(*n),
            Said::RoundWon { team } => self.u8(2).u16(*team),
            Said::RoundStarted => self.u8(3),
            Said::DuelCountdown { slot, seconds } => self.u8(4).u8(*slot).u32(*seconds),
            Said::Announce { slot, text } => self.u8(5).u8(*slot).text(cut(text, MAX_TEXT)),
            Said::Tag { player } => self.u8(6).u16(*player),
            Said::MatchWon { team } => self.u8(7).u16(*team),
            Said::MatchDrawn => self.u8(11),
            Said::CrownsGiven { pilots } => self.u8(8).list(pilots, |w, p| w.u16(*p)),
            Said::Crown { player, on, cause } => {
                self.u8(9).u16(*player).u8(u8::from(*on)).u8(*cause)
            }
            Said::KingWon { winners, points } => {
                self.u8(10).list(winners, |w, p| w.u16(*p)).i64(*points)
            }
        }
    }
}

/// Takes one apart.
pub struct R<'a>(pub &'a [u8]);

impl R<'_> {
    pub fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (a, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*a)
    }
    pub fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    pub fn flag(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
    pub fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }
    pub fn i16(&mut self) -> Option<i16> {
        self.take().map(i16::from_le_bytes)
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    pub fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }
    pub fn u128(&mut self) -> Option<u128> {
        self.take().map(u128::from_le_bytes)
    }
    pub fn bytes(&mut self, most: usize) -> Option<Vec<u8>> {
        let n = self.u16()? as usize;
        if n > most || n > self.0.len() {
            return None;
        }
        let (a, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(a.to_vec())
    }
    pub(crate) fn notes(&mut self) -> Option<Vec<Note>> {
        let all = self.list(|r| {
            Some(Note {
                place: r.take()?,
                chain: r.take()?,
                key: r.take()?,
                era: r.u32()?,
                entries: r.u32()?,
                head: r.take()?,
                sig: r.take()?,
            })
        })?;
        (all.len() <= MOST_NOTES).then_some(all)
    }
    pub fn text(&mut self, most: usize) -> Option<String> {
        String::from_utf8(self.bytes(most)?).ok()
    }
    pub(crate) fn flying(&mut self) -> Option<Flying> {
        Some(Flying {
            ship: self.u8()?,
            freq: self.u16()?,
            spectating: self.flag()?,
            entries: self.u8()?,
        })
    }
    pub(crate) fn position(&mut self) -> Option<Position> {
        Some(Position {
            time: self.u32()?,
            x: self.i16()?,
            y: self.i16()?,
            vx: self.i16()?,
            vy: self.i16()?,
            direction: self.u8().filter(|d| *d < 40)?,
            status: self.u8()?,
            flash: self.flag()?,
            energy: self.u16()?,
            bounty: self.u16()?,
            items: self.u32()?,
            warps: self.u8()?,
        })
    }
    pub(crate) fn i8(&mut self) -> Option<i8> {
        self.u8().map(|v| v as i8)
    }
    pub(crate) fn i32(&mut self) -> Option<i32> {
        self.take().map(i32::from_le_bytes)
    }
    pub(crate) fn i64(&mut self) -> Option<i64> {
        self.take().map(i64::from_le_bytes)
    }
    pub(crate) fn maybe(&mut self) -> Option<Option<u16>> {
        Some(if self.flag()? {
            Some(self.u16()?)
        } else {
            None
        })
    }
    pub fn list<T>(&mut self, mut each: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let n = self.u16()? as usize;
        if n > MOST {
            return None;
        }
        (0..n).map(|_| each(self)).collect()
    }
    pub(crate) fn strike(&mut self) -> Option<Strike> {
        Some(Strike {
            time: self.u32()?,
            kind: self.u8().filter(|k| *k < 4)?,
            x: self.i16()?,
            y: self.i16()?,
            direction: self.u8().filter(|d| *d < 40)?,
            ready_in: self.u16()?,
        })
    }
    pub(crate) fn shot(&mut self) -> Option<Shot> {
        Some(Shot {
            time: self.u32()?,
            x: self.i16()?,
            y: self.i16()?,
            vx: self.i16()?,
            vy: self.i16()?,
            direction: self.u8().filter(|d| *d < 40)?,
            harmless: self.flag()?,
            weapon: Weapon {
                kind: self.u8()?,
                level: self.u8()?,
                flags: self.u8()?,
                shrapnel: self.u8()?,
                shrapnel_level: self.u8()?,
                bounces: self.u8()?,
                seed: self.i32()?,
            },
        })
    }
    pub(crate) fn death(&mut self) -> Option<Death> {
        Some(Death {
            time: self.u32()?,
            killer: self.u16()?,
            x: self.i16()?,
            y: self.i16()?,
            vx: self.i16()?,
            vy: self.i16()?,
            bounty: self.u16()?,
            blow: if self.flag()? {
                Some(Blow {
                    owner: self.u16()?,
                    weapon: self.u8()?,
                    time: self.u32()?,
                    x: self.i16()?,
                    y: self.i16()?,
                })
            } else {
                None
            },
        })
    }
    pub(crate) fn a_flag(&mut self) -> Option<Flag> {
        Some(if self.flag()? {
            Flag::Carried(self.u16()?)
        } else {
            Flag::OnMap {
                x: self.u16().filter(|v| *v < 1024)?,
                y: self.u16().filter(|v| *v < 1024)?,
                owner: self.maybe()?,
            }
        })
    }
    pub(crate) fn news(&mut self) -> Option<FlagNews> {
        Some(match self.u8()? {
            0 => FlagNews::Appeared { count: self.u16()? },
            1 => FlagNews::Taken {
                player: self.u16()?,
                flag: self.u16()?,
            },
            2 => FlagNews::Claimed {
                player: self.u16()?,
                flag: self.u16()?,
                team: self.u16()?,
            },
            3 => FlagNews::Dropped {
                player: self.u16()?,
                count: self.u16()?,
            },
            4 => FlagNews::Transferred {
                from: self.u16()?,
                to: self.u16()?,
                count: self.u16()?,
            },
            5 => FlagNews::Won {
                team: self.u16()?,
                points: self.i64()?,
            },
            6 => FlagNews::Reset,
            7 => FlagNews::Reward {
                team: self.u16()?,
                points: self.i64()?,
            },
            _ => return None,
        })
    }
    pub(crate) fn round(&mut self) -> Option<Round> {
        Some(Round {
            playing: self.flag()?,
            holder: self.maybe()?,
            left: self.u32()?,
            claim: self.maybe()?,
            between: self.u32()?,
            countdown: self.maybe()?,
            winner: self.maybe()?,
        })
    }
    pub(crate) fn stats(&mut self) -> Option<Stats> {
        Some(Stats {
            ticks: self.u32()?,
            winner: self.maybe()?,
            lines: self.list(|r| {
                let mut l = StatLine {
                    id: r.u16()?,
                    name: r.text(MAX_NAME)?,
                    team: r.u16()?,
                    ..Default::default()
                };
                for n in &mut l.counts {
                    *n = r.u32()?;
                }
                l.given = r.i64()? as u64;
                l.taken = r.i64()? as u64;
                l.bounty = r.u16()?;
                l.left_fight = r.flag()?;
                l.left_arena = r.flag()?;
                Some(l)
            })?,
        })
    }
    pub(crate) fn bots(&mut self) -> Option<Bots> {
        Some(Bots {
            teams: self.text(MAX_NAME)?,
            keep: self.u8()?,
            every: self.u8()?,
            deploy: self.flag()?,
            bots: self.list(|r| {
                let mut b = Bot {
                    name: r.text(MAX_NAME)?,
                    ship: r.u8()?,
                    freq: r.maybe()?,
                    skill: r.text(MAX_NAME)?,
                    behaviour: r.text(MAX_NAME)?,
                    held: r.flag()?,
                    plays: None,
                };
                let (id, freq) = (r.maybe()?, r.u16()?);
                b.plays = id.map(|id| (id, freq));
                Some(b)
            })?,
        })
    }
    pub(crate) fn said(&mut self) -> Option<Said> {
        Some(match self.u8()? {
            0 => Said::Message {
                text: self.text(MAX_TEXT)?,
                sound: self.maybe()?,
            },
            1 => Said::Countdown(self.u32()?),
            2 => Said::RoundWon { team: self.u16()? },
            3 => Said::RoundStarted,
            4 => Said::DuelCountdown {
                slot: self.u8()?,
                seconds: self.u32()?,
            },
            5 => Said::Announce {
                slot: self.u8()?,
                text: self.text(MAX_TEXT)?,
            },
            6 => Said::Tag {
                player: self.u16()?,
            },
            7 => Said::MatchWon { team: self.u16()? },
            11 => Said::MatchDrawn,
            8 => Said::CrownsGiven {
                pilots: self.list(R::u16)?,
            },
            9 => Said::Crown {
                player: self.u16()?,
                on: self.flag()?,
                cause: self.u8()?,
            },
            10 => Said::KingWon {
                winners: self.list(R::u16)?,
                points: self.i64()?,
            },
            _ => return None,
        })
    }
    pub(crate) fn chat_kind(&mut self) -> Option<ChatKind> {
        Some(match self.u8()? {
            0 => ChatKind::Public,
            1 => ChatKind::Team,
            2 => ChatKind::Private,
            3 => ChatKind::Arena,
            _ => return None,
        })
    }
}

impl ToServer {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            // The protocol number stays first for ever, so any version can
            // read it and refuse politely.
            ToServer::Look { protocol, version } => W::new(1).u16(*protocol).u8(0).text(version),
            ToServer::Ask { file, at } => W::new(15).u16(*file).u32(*at),
            ToServer::Hello {
                protocol,
                version,
                arena,
                who,
                ship,
                host_secret,
                key,
                proof,
            } => {
                let w = W::new(1).u16(*protocol).u8(1).text(version).u16(*arena);
                let w = match who {
                    Who::Guest(n) => w.u8(0).text(n),
                    Who::Pass(b) => w.u8(1).bytes(b),
                };
                let mut w = w.u8(*ship).u128(*host_secret);
                w.0.extend(key);
                w.0.extend(proof);
                w
            }
            ToServer::Control {
                protocol,
                key,
                proof,
            } => W::new(1).u16(*protocol).u8(2).raw(key).raw(proof),
            ToServer::AskBots(a) => {
                let w = W::new(27);
                match a {
                    BotAsk::AddSet(n) => w.u8(0).text(cut(n, MAX_TEXT)),
                    BotAsk::Remove(n) => w.u8(1).text(cut(n, MAX_TEXT)),
                    BotAsk::RemoveAll => w.u8(2),
                }
            }
            ToServer::Position(p) => W::new(2).position(p),
            ToServer::Flying(f) => W::new(3).flying(f),
            ToServer::Chat { kind, to, text } => W::new(4).u8(*kind as u8).u16(*to).text(text),
            ToServer::SyncAsk(t) => W::new(5).u32(*t),
            ToServer::Shot(s) => W::new(6).shot(s),
            ToServer::Died(d) => W::new(7).death(d),
            ToServer::Picked { x, y } => W::new(8).i32(*x).i32(*y),
            ToServer::Brick { x, y, direction } => W::new(9).i16(*x).i16(*y).u8(*direction),
            ToServer::Ride(c) => W::new(10).maybe(*c),
            ToServer::DropRider(id) => W::new(11).u16(*id),
            ToServer::ScoreReset => W::new(12),
            ToServer::ResetKing => W::new(30),
            ToServer::Used(item) => W::new(31).u8(*item as u8),
            ToServer::Bots { order, bots } => W::new(13).u32(*order).bots(bots),
            ToServer::Hurt(h) => {
                W::new(14).list(h, |w, h| w.u16(h.by).u8(h.weapon).u16(h.hits).u32(h.amount))
            }
            ToServer::Signer { key, proof } => W::new(18).raw(key).raw(proof),
            ToServer::Signed { page, from, sig } => W::new(19).u32(*page).u32(*from).raw(sig),
            ToServer::Differs { page, why } => W::new(20).u32(*page).text(cut(why, MAX_TEXT)),
            ToServer::Remembers(n) => W::new(21).u32(*n),
            ToServer::Whole => W::new(22),
            ToServer::Leaving => W::new(26),
            ToServer::Strike(s) => W::new(32).strike(s),
            ToServer::Shield { by, left } => W::new(33).u16(*by).u8(*left),
            ToServer::Press(k) => W::new(34).u8(*k),
            ToServer::Screen { w, h } => W::new(29).u16(*w).u16(*h),
            ToServer::Notes(all) => W::new(23).notes(all),
            ToServer::Offer(o) => W::new(24)
                .u32(o.entries)
                .u32(o.matches)
                .i64(o.time as i64)
                .text(cut(&o.host, MAX_NAME)),
            ToServer::Gift { last, data } => W::new(25).u8(u8::from(*last)).bytes(data),
            ToServer::Stats { of, period } => W::new(17).maybe(*of).u8(*period),
            ToServer::Records(n) => {
                let w = W::new(16).u8(u8::from(n.is_some()));
                n.iter().fold(w, |w, n| w.u32(*n))
            }
        }
        .0
    }

    pub fn decode(data: &[u8]) -> Option<Self> {
        let mut r = R(data);
        let m = match r.u8()? {
            1 => {
                let protocol = r.u16()?;
                match r.u8()? {
                    1 => ToServer::Hello {
                        protocol,
                        version: r.text(MAX_NAME)?,
                        arena: r.u16()?,
                        who: match r.u8()? {
                            0 => Who::Guest(r.text(MAX_NAME)?),
                            1 => Who::Pass(r.bytes(16 * 1024)?),
                            _ => return None,
                        },
                        ship: r.u8()?,
                        host_secret: r.u128()?,
                        key: r.take()?,
                        proof: r.take()?,
                    },
                    2 => ToServer::Control {
                        protocol,
                        key: r.take()?,
                        proof: r.take()?,
                    },
                    0 => ToServer::Look {
                        protocol,
                        version: r.text(MAX_NAME)?,
                    },
                    _ => return None,
                }
            }
            15 => ToServer::Ask {
                file: r.u16()?,
                at: r.u32()?,
            },
            27 => ToServer::AskBots(match r.u8()? {
                0 => BotAsk::AddSet(r.text(MAX_TEXT)?),
                1 => BotAsk::Remove(r.text(MAX_TEXT)?),
                2 => BotAsk::RemoveAll,
                _ => return None,
            }),
            2 => ToServer::Position(r.position()?),
            3 => ToServer::Flying(r.flying()?),
            4 => ToServer::Chat {
                kind: r.chat_kind()?,
                to: r.u16()?,
                text: r.text(MAX_TEXT)?,
            },
            5 => ToServer::SyncAsk(r.u32()?),
            6 => ToServer::Shot(r.shot()?),
            7 => ToServer::Died(r.death()?),
            8 => ToServer::Picked {
                x: r.i32()?,
                y: r.i32()?,
            },
            9 => ToServer::Brick {
                x: r.i16()?,
                y: r.i16()?,
                direction: r.u8().filter(|d| *d < 40)?,
            },
            10 => ToServer::Ride(r.maybe()?),
            11 => ToServer::DropRider(r.u16()?),
            12 => ToServer::ScoreReset,
            30 => ToServer::ResetKing,
            31 => ToServer::Used(match r.u8()? {
                0 => Item::Rocket,
                1 => Item::Portal,
                _ => return None,
            }),
            13 => ToServer::Bots {
                order: r.u32()?,
                bots: r.bots()?,
            },
            14 => ToServer::Hurt(r.list(|r| {
                Some(Hurt {
                    by: r.u16()?,
                    weapon: r.u8()?,
                    hits: r.u16()?,
                    amount: r.u32()?,
                })
            })?),
            16 => ToServer::Records(if r.flag()? { Some(r.u32()?) } else { None }),
            18 => ToServer::Signer {
                key: r.take()?,
                proof: r.take()?,
            },
            19 => ToServer::Signed {
                page: r.u32()?,
                from: r.u32()?,
                sig: r.take()?,
            },
            20 => ToServer::Differs {
                page: r.u32()?,
                why: r.text(MAX_TEXT)?,
            },
            21 => ToServer::Remembers(r.u32()?),
            22 => ToServer::Whole,
            26 => ToServer::Leaving,
            32 => ToServer::Strike(r.strike()?),
            33 => ToServer::Shield {
                by: r.u16()?,
                left: r.u8()?,
            },
            34 => ToServer::Press(r.u8().filter(|k| *k < 3)?),
            29 => ToServer::Screen {
                w: r.u16()?,
                h: r.u16()?,
            },
            23 => ToServer::Notes(r.notes()?),
            24 => ToServer::Offer(Offer {
                entries: r.u32()?,
                matches: r.u32()?,
                time: r.i64()? as u64,
                host: r.text(MAX_NAME)?,
            }),
            25 => ToServer::Gift {
                last: r.flag()?,
                data: r.bytes(PIECE)?,
            },
            17 => ToServer::Stats {
                of: r.maybe()?,
                period: r.u8()?,
            },
            _ => return None,
        };
        r.0.is_empty().then_some(m)
    }

    /// The protocol number of the first message from any version of the
    /// game.
    pub fn hello_protocol(data: &[u8]) -> Option<u16> {
        let mut r = R(data);
        (r.u8()? == 1).then(|| r.u16())?
    }
}

impl ToClient {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            ToClient::Zone {
                zone,
                zone_name,
                host,
                arenas,
                files,
                public,
                pilots,
                guests,
                tickets,
            } => W::new(24)
                .text(cut(zone, MAX_NAME))
                .text(cut(zone_name, MAX_NAME))
                .text(cut(host, MAX_NAME))
                .list(arenas, |w, a| w.text(cut(a, MAX_NAME)))
                .u16(*files)
                .u8(u8::from(*public))
                .u8(u8::from(pilots.is_some()))
                .raw(&pilots.unwrap_or_default())
                .u8(u8::from(*guests))
                .u8(u8::from(tickets.is_some()))
                .raw(&tickets.unwrap_or_default()),
            ToClient::Files(f) => W::new(25).list(f, |w, f| {
                let mut w = w.text(cut(&f.path, MAX_PATH)).u32(f.size);
                w.0.extend(f.sha);
                w
            }),
            ToClient::Piece { file, at, data } => W::new(26).u16(*file).u32(*at).bytes(data),
            ToClient::Book {
                id,
                entries,
                head,
                key,
                era,
                persons,
            } => W::new(29)
                .raw(id)
                .u32(*entries)
                .raw(head)
                .raw(key)
                .u32(*era)
                .text(persons),
            ToClient::Vouched { entries, sig } => W::new(33).u32(*entries).raw(sig),
            ToClient::Notes(all) => W::new(34).notes(all),
            ToClient::Give => W::new(35),
            ToClient::Goodbye => W::new(36),
            ToClient::ModeState(b) => W::new(42).bytes(b),
            ToClient::Strike { id, strike } => W::new(43).u16(*id).strike(strike),
            ToClient::Shield { id, by, left } => W::new(44).u16(*id).u16(*by).u8(*left),
            ToClient::Doom => W::new(45),
            ToClient::Limit(n) => n.iter().fold(W::new(47), |w, n| w.u8(*n)),
            ToClient::Go(arena) => W::new(48).u16(*arena),
            ToClient::Table { which, data } => W::new(46).u8(*which).bytes(data),
            ToClient::Entry { last, data } => W::new(30).u8(u8::from(*last)).bytes(data),
            ToClient::Since { last, data } => W::new(31).u8(u8::from(*last)).bytes(data),
            ToClient::Whole { last, data } => W::new(32).u8(u8::from(*last)).bytes(data),
            ToClient::Records { of, last, data } => {
                let w = W::new(28).u8(u8::from(of.is_some()));
                let w = of.iter().fold(w, |w, n| w.u32(*n));
                w.u8(u8::from(*last)).bytes(data)
            }
            ToClient::Arenas(n) => W::new(27).list(n, |w, n| w.u16(*n)),
            ToClient::Result(b) => W::new(40).bytes(b),
            ToClient::Squads(all) => W::new(39).list(all, |w, (i, s)| w.u16(*i).text(s)),
            ToClient::Welcome {
                id,
                name,
                zone,
                zone_name,
                arena,
                flying,
                host,
                pilot,
            } => W::new(1)
                .u16(*id)
                .text(name)
                .text(cut(zone, MAX_NAME))
                .text(cut(zone_name, MAX_NAME))
                .u16(*arena)
                .flying(flying)
                .u8(u8::from(*host))
                .u8(u8::from(*pilot)),
            ToClient::Entered {
                id,
                name,
                flying,
                already,
                bot,
            } => W::new(2)
                .u16(*id)
                .text(name)
                .flying(flying)
                .u8(u8::from(*already))
                .u8(u8::from(*bot)),
            ToClient::Left { id } => W::new(3).u16(*id),
            ToClient::Position { id, at } => W::new(4).u16(*id).position(at),
            ToClient::Flying { id, flying } => W::new(5).u16(*id).flying(flying),
            ToClient::Chat { kind, from, text } => W::new(6).u8(*kind as u8).u16(*from).text(text),
            ToClient::SyncAnswer { asked, server } => W::new(7).u32(*asked).u32(*server),
            ToClient::Shot { id, shot } => W::new(8).u16(*id).shot(shot),
            ToClient::Killed { id, death } => W::new(9).u16(*id).death(death),
            ToClient::Positions(all) => {
                // Times count back from the newest.
                let newest = (all.iter().map(|(_, p)| p.time))
                    .reduce(|a, b| if b.wrapping_sub(a) as i32 > 0 { b } else { a })
                    .unwrap_or(0);
                let w = W::new(KIND_POSITIONS).u32(newest).u8(all.len() as u8);
                all.iter().fold(w, |w, (id, p)| {
                    let hidden = p.items & HIDDEN != 0;
                    let w = w
                        .u16(*id)
                        .u8(newest.wrapping_sub(p.time).min(255) as u8)
                        .i16(p.x)
                        .i16(p.y)
                        .i16(p.vx)
                        .i16(p.vy)
                        .u8(p.direction | if hidden { 128 } else { 0 })
                        .u8(p.status)
                        .u16(p.bounty);
                    if hidden {
                        w
                    } else {
                        w.u16(p.energy).u32(p.items)
                    }
                })
            }
            ToClient::Greens(g) => {
                W::new(10).list(g, |w, g| w.i32(g.x).i32(g.y).u8(g.prize as u8).u32(g.until))
            }
            ToClient::GreenGone { x, y } => W::new(11).i32(*x).i32(*y),
            ToClient::GreenTaken { id, prize } => W::new(50).u16(*id).u8(*prize as u8),
            ToClient::Doors(d) => W::new(12).u8(*d),
            ToClient::Bricks {
                id,
                freq,
                until,
                tiles,
            } => W::new(13)
                .u16(*id)
                .u16(*freq)
                .u32(*until)
                .list(tiles, |w, t| w.u16(t.0).u16(t.1)),
            ToClient::Ride { id, carrier } => W::new(14).u16(*id).maybe(*carrier),
            ToClient::Flags(f) => W::new(15).list(f, W::flag),
            ToClient::FlagNews(n) => W::new(16).news(n),
            ToClient::Score { id, score: s } => W::new(17)
                .u16(*id)
                .i64(s.points)
                .i64(s.kill_points)
                .u32(s.wins)
                .u32(s.losses),
            ToClient::Warp { to, reset } => {
                let w = W::new(18).u8(u8::from(*reset));
                match to {
                    Some((x, y)) => w.u8(1).u16(*x).u16(*y),
                    None => w.u8(0),
                }
            }
            ToClient::Round(r) => W::new(19).round(r),
            ToClient::Says(s) => W::new(20).said(s),
            ToClient::Bots { order, bots, note } => {
                W::new(21).u32(*order).bots(bots).text(cut(note, MAX_TEXT))
            }
            ToClient::Rights(b) => {
                let w = W::new(37);
                match b {
                    BotRights::None => w.u8(0),
                    BotRights::Some { sets, most } => {
                        let w = w.u8(1).u16(*most);
                        w.list(sets, |w, s| w.text(cut(s, MAX_TEXT)))
                    }
                    BotRights::All => w.u8(2),
                }
            }
            ToClient::Match(m) => W::new(22)
                .u8(m.phase)
                .u32(m.score[0])
                .u32(m.score[1])
                .maybe(m.base)
                .u32(m.ticks),
            ToClient::King(k) => {
                let w = W::new(41).u8(u8::from(k.is_some()));
                k.iter().fold(w, |w, k| {
                    w.u8(u8::from(k.playing))
                        .list(&k.crowns, |w, p| w.u16(*p))
                        .u32(k.time)
                        .u32(k.deaths)
                        .u32(k.kills)
                })
            }
            ToClient::Stats { which, stats } => {
                let w = W::new(23).u8(*which).u8(u8::from(stats.is_some()));
                stats.iter().fold(w, W::stats)
            }
        }
        .0
    }

    pub fn decode(data: &[u8]) -> Option<Self> {
        let mut r = R(data);
        let m = match r.u8()? {
            1 => ToClient::Welcome {
                id: r.u16()?,
                name: r.text(MAX_NAME)?,
                zone: r.text(MAX_NAME)?,
                zone_name: r.text(MAX_NAME)?,
                arena: r.u16()?,
                flying: r.flying()?,
                host: r.flag()?,
                pilot: r.flag()?,
            },
            24 => ToClient::Zone {
                zone: r.text(MAX_NAME)?,
                zone_name: r.text(MAX_NAME)?,
                host: r.text(MAX_NAME)?,
                arenas: r.list(|r| r.text(MAX_NAME))?,
                files: r.u16()?,
                public: r.flag()?,
                pilots: {
                    let has = r.flag()?;
                    let id = r.take()?;
                    has.then_some(id)
                },
                guests: r.flag()?,
                tickets: {
                    let has = r.flag()?;
                    let id = r.take()?;
                    has.then_some(id)
                },
            },
            25 => ToClient::Files(r.list(|r| {
                Some(FileInfo {
                    path: r.text(MAX_PATH)?,
                    size: r.u32()?,
                    sha: r.take()?,
                })
            })?),
            26 => ToClient::Piece {
                file: r.u16()?,
                at: r.u32()?,
                data: r.bytes(PIECE)?,
            },
            29 => ToClient::Book {
                id: r.take()?,
                entries: r.u32()?,
                head: r.take()?,
                key: r.take()?,
                era: r.u32()?,
                persons: r.text(MOST_PERSONS)?,
            },
            33 => ToClient::Vouched {
                entries: r.u32()?,
                sig: r.take()?,
            },
            34 => ToClient::Notes(r.notes()?),
            35 => ToClient::Give,
            36 => ToClient::Goodbye,
            42 => ToClient::ModeState(r.bytes(MODE_STATE)?),
            43 => ToClient::Strike {
                id: r.u16()?,
                strike: r.strike()?,
            },
            44 => ToClient::Shield {
                id: r.u16()?,
                by: r.u16()?,
                left: r.u8()?,
            },
            45 => ToClient::Doom,
            47 => ToClient::Limit(r.take()?),
            48 => ToClient::Go(r.u16()?),
            46 => ToClient::Table {
                which: r.u8()?,
                data: r.bytes(usize::from(u16::MAX))?,
            },
            30 => ToClient::Entry {
                last: r.flag()?,
                data: r.bytes(PIECE)?,
            },
            31 => ToClient::Since {
                last: r.flag()?,
                data: r.bytes(PIECE)?,
            },
            32 => ToClient::Whole {
                last: r.flag()?,
                data: r.bytes(PIECE)?,
            },
            28 => ToClient::Records {
                of: if r.flag()? { Some(r.u32()?) } else { None },
                last: r.flag()?,
                data: r.bytes(PIECE)?,
            },
            27 => ToClient::Arenas(r.list(R::u16)?),
            40 => ToClient::Result(r.bytes(usize::from(u16::MAX))?),
            39 => ToClient::Squads(r.list(|r| Some((r.u16()?, r.text(MAX_NAME)?)))?),
            2 => ToClient::Entered {
                id: r.u16()?,
                name: r.text(MAX_NAME)?,
                flying: r.flying()?,
                already: r.flag()?,
                bot: r.flag()?,
            },
            3 => ToClient::Left { id: r.u16()? },
            4 => ToClient::Position {
                id: r.u16()?,
                at: r.position()?,
            },
            5 => ToClient::Flying {
                id: r.u16()?,
                flying: r.flying()?,
            },
            6 => ToClient::Chat {
                kind: r.chat_kind()?,
                from: r.u16()?,
                text: r.text(MAX_TEXT)?,
            },
            7 => ToClient::SyncAnswer {
                asked: r.u32()?,
                server: r.u32()?,
            },
            8 => ToClient::Shot {
                id: r.u16()?,
                shot: r.shot()?,
            },
            9 => ToClient::Killed {
                id: r.u16()?,
                death: r.death()?,
            },
            KIND_POSITIONS => {
                let newest = r.u32()?;
                let n = Some(usize::from(r.u8()?)).filter(|n| *n <= TOGETHER)?;
                let mut all = Vec::with_capacity(n);
                while all.len() < n {
                    let id = r.u16()?;
                    let time = newest.wrapping_sub(r.u8()?.into());
                    let (x, y, vx, vy) = (r.i16()?, r.i16()?, r.i16()?, r.i16()?);
                    let direction = r.u8()?;
                    let (status, bounty) = (r.u8()?, r.u16()?);
                    let (energy, items) = if direction & 128 != 0 {
                        (0, HIDDEN)
                    } else {
                        (r.u16()?, r.u32()? & !HIDDEN)
                    };
                    let at = Position {
                        time,
                        x,
                        y,
                        vx,
                        vy,
                        direction: Some(direction & 127).filter(|d| *d < 40)?,
                        status,
                        flash: false,
                        energy,
                        bounty,
                        items,
                        warps: 0,
                    };
                    all.push((id, at));
                }
                ToClient::Positions(all)
            }
            10 => ToClient::Greens(r.list(|r| {
                Some(Green {
                    x: r.i32()?,
                    y: r.i32()?,
                    prize: r.i8()?,
                    until: r.u32()?,
                })
            })?),
            11 => ToClient::GreenGone {
                x: r.i32()?,
                y: r.i32()?,
            },
            12 => ToClient::Doors(r.u8()?),
            50 => ToClient::GreenTaken {
                id: r.u16()?,
                prize: r.i8()?,
            },
            13 => ToClient::Bricks {
                id: r.u16()?,
                freq: r.u16()?,
                until: r.u32()?,
                tiles: r.list(|r| {
                    let x = r.u16().filter(|v| *v < 1024)?;
                    Some((x, r.u16().filter(|v| *v < 1024)?))
                })?,
            },
            14 => ToClient::Ride {
                id: r.u16()?,
                carrier: r.maybe()?,
            },
            15 => ToClient::Flags(r.list(R::a_flag)?),
            16 => ToClient::FlagNews(r.news()?),
            17 => ToClient::Score {
                id: r.u16()?,
                score: Score {
                    points: r.i64()?,
                    kill_points: r.i64()?,
                    wins: r.u32()?,
                    losses: r.u32()?,
                },
            },
            18 => ToClient::Warp {
                reset: r.flag()?,
                to: if r.flag()? {
                    let x = r.u16().filter(|v| *v < 1024)?;
                    Some((x, r.u16().filter(|v| *v < 1024)?))
                } else {
                    None
                },
            },
            19 => ToClient::Round(r.round()?),
            20 => ToClient::Says(r.said()?),
            41 => ToClient::King(match r.flag()? {
                false => None,
                true => Some(Crowns {
                    playing: r.flag()?,
                    crowns: r.list(R::u16)?,
                    time: r.u32()?,
                    deaths: r.u32()?,
                    kills: r.u32()?,
                }),
            }),
            21 => ToClient::Bots {
                order: r.u32()?,
                bots: r.bots()?,
                note: r.text(MAX_TEXT)?,
            },
            37 => ToClient::Rights(match r.u8()? {
                0 => BotRights::None,
                1 => BotRights::Some {
                    most: r.u16()?,
                    sets: r.list(|r| r.text(MAX_TEXT))?,
                },
                2 => BotRights::All,
                _ => return None,
            }),
            22 => ToClient::Match(Match {
                phase: r.u8().filter(|p| *p < 5)?,
                score: [r.u32()?, r.u32()?],
                base: r.maybe()?,
                ticks: r.u32()?,
            }),
            23 => ToClient::Stats {
                which: r.u8().filter(|w| *w < 3)?,
                stats: if r.flag()? { Some(r.stats()?) } else { None },
            },
            _ => return None,
        };
        r.0.is_empty().then_some(m)
    }
}

/// `text` cut to at most `most` bytes, never inside a letter.
pub fn cut(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_note() -> Note {
        Note {
            place: [1; 16],
            chain: [2; 32],
            key: [3; 32],
            entries: 4,
            era: 1,
            head: [5; 32],
            sig: [6; 64],
        }
    }
    use crate::memory::Rng;

    fn position() -> Position {
        Position {
            time: 0xFFFF_FFF0,
            x: 8200,
            y: -3,
            vx: -2500,
            vy: 2500,
            direction: 39,
            status: 9,
            flash: true,
            energy: 1700,
            bounty: 65535,
            items: 0x0765_4321,
            warps: 200,
        }
    }

    fn strike() -> Strike {
        Strike {
            time: 9,
            kind: 2,
            x: 70,
            y: -5,
            direction: 39,
            ready_in: 400,
        }
    }

    fn shot() -> Shot {
        Shot {
            time: 5,
            x: 1,
            y: 2,
            vx: -3,
            vy: 4,
            direction: 11,
            harmless: true,
            weapon: Weapon {
                kind: 3,
                level: 2,
                flags: 7,
                shrapnel: 30,
                shrapnel_level: 1,
                bounces: 2,
                seed: -99,
            },
        }
    }

    fn bots() -> Bots {
        let bot = Bot {
            name: "Anvil".into(),
            ship: 2,
            freq: Some(1),
            skill: "Hard".into(),
            behaviour: "Base Spider".into(),
            held: true,
            plays: Some((5, 1)),
        };
        Bots {
            teams: "even".into(),
            keep: 8,
            every: 3,
            deploy: true,
            bots: vec![
                Bot {
                    freq: None,
                    plays: None,
                    ..bot.clone()
                },
                bot,
            ],
        }
    }

    fn death() -> Death {
        Death {
            time: 9,
            killer: 130,
            x: 1,
            y: 2,
            vx: 3,
            vy: -4,
            bounty: 55,
            blow: Some(Blow {
                owner: 130,
                weapon: 2,
                time: 7,
                x: 5,
                y: -6,
            }),
        }
    }

    fn flying() -> Flying {
        Flying {
            ship: 7,
            freq: 8025,
            spectating: true,
            entries: 3,
        }
    }

    fn to_server() -> Vec<ToServer> {
        vec![
            ToServer::Hello {
                protocol: PROTOCOL,
                version: "0.0.1".into(),
                arena: 2,
                who: Who::Guest("Dave".into()),
                ship: 3,
                host_secret: u128::MAX - 5,
                key: [7; 32],
                proof: [8; 64],
            },
            ToServer::Hello {
                protocol: 9,
                version: String::new(),
                arena: 0,
                who: Who::Pass(vec![0, 255, 7]),
                ship: 0,
                host_secret: 0,
                key: [0; 32],
                proof: [0; 64],
            },
            ToServer::Look {
                protocol: PROTOCOL,
                version: "0.0.1".into(),
            },
            ToServer::Control {
                protocol: PROTOCOL,
                key: [5; 32],
                proof: [6; 64],
            },
            ToServer::AskBots(BotAsk::AddSet("SVS pub (8)".into())),
            ToServer::AskBots(BotAsk::Remove("Ace".into())),
            ToServer::AskBots(BotAsk::RemoveAll),
            ToServer::Ask {
                file: 3,
                at: 65_536,
            },
            ToServer::Hurt(vec![Hurt {
                by: 9,
                weapon: 2,
                hits: 3,
                amount: 700,
            }]),
            ToServer::Records(None),
            ToServer::Signer {
                key: [3; 32],
                proof: [4; 64],
            },
            ToServer::Signed {
                page: 7,
                from: 2,
                sig: [5; 64],
            },
            ToServer::Differs {
                page: 7,
                why: "kills of Ann".into(),
            },
            ToServer::Remembers(70_000),
            ToServer::Whole,
            ToServer::Leaving,
            ToServer::Strike(strike()),
            ToServer::Shield { by: 3, left: 2 },
            ToServer::Press(1),
            ToServer::Screen { w: 1024, h: 768 },
            ToServer::Notes(vec![a_note()]),
            ToServer::Offer(Offer {
                entries: 7,
                matches: 3,
                time: 1_798_162_915,
                host: "Dave".into(),
            }),
            ToServer::Gift {
                last: true,
                data: vec![9],
            },
            ToServer::Stats {
                of: Some(3),
                period: 2,
            },
            ToServer::Stats {
                of: None,
                period: 1,
            },
            ToServer::Records(Some(12)),
            ToServer::Position(position()),
            ToServer::Flying(flying()),
            ToServer::Chat {
                kind: ChatKind::Private,
                to: 4,
                text: "héllo".into(),
            },
            ToServer::SyncAsk(77),
            ToServer::Shot(shot()),
            ToServer::Died(death()),
            ToServer::Picked {
                x: 16_000_000,
                y: -1,
            },
            ToServer::Brick {
                x: 5,
                y: 6,
                direction: 39,
            },
            ToServer::Ride(Some(7)),
            ToServer::Ride(None),
            ToServer::DropRider(3),
            ToServer::ScoreReset,
            ToServer::ResetKing,
            ToServer::Used(Item::Rocket),
            ToServer::Used(Item::Portal),
            ToServer::Bots {
                order: 8,
                bots: bots(),
            },
        ]
    }

    fn to_client() -> Vec<ToClient> {
        vec![
            ToClient::Rights(BotRights::None),
            ToClient::Rights(BotRights::All),
            ToClient::Rights(BotRights::Some {
                sets: vec!["SVS pub (8)".into(), "Aces".into()],
                most: 35,
            }),
            ToClient::Welcome {
                id: 2,
                name: "Dave (2)".into(),
                zone: "svs".into(),
                zone_name: "SVS".into(),
                arena: 1,
                flying: flying(),
                host: true,
                pilot: false,
            },
            ToClient::Entered {
                id: 300,
                name: "Ann".into(),
                flying: flying(),
                already: false,
                bot: true,
            },
            ToClient::Zone {
                zone: "warzone night".into(),
                zone_name: "Warzone Night".into(),
                host: "Dave".into(),
                arenas: vec!["redstar".into(), "svs".into()],
                files: 2,
                public: true,
                pilots: Some([6; 32]),
                guests: true,
                tickets: Some([7; 32]),
            },
            ToClient::Files(vec![FileInfo {
                path: "maps/red/redstar.lvl".into(),
                size: 77,
                sha: [9; 32],
            }]),
            ToClient::Piece {
                file: 1,
                at: 32_768,
                data: vec![1, 2, 3],
            },
            ToClient::Arenas(vec![4, 0]),
            ToClient::Result(vec![5; 900]),
            ToClient::Squads(vec![(3, "The Aces".into()), (4, String::new())]),
            ToClient::Book {
                id: [1; 32],
                entries: 9,
                head: [2; 32],
                key: [3; 32],
                era: 2,
                persons: "person\t0".into(),
            },
            ToClient::Vouched {
                entries: 5,
                sig: [6; 64],
            },
            ToClient::Notes(vec![a_note(), a_note()]),
            ToClient::Give,
            ToClient::Goodbye,
            ToClient::ModeState(vec![1, 2, 3]),
            ToClient::Limit([1, 2, 3, 4, 5, 6, 7]),
            ToClient::Go(3),
            ToClient::Table {
                which: 2,
                data: vec![4, 5],
            },
            ToClient::Strike {
                id: 4,
                strike: strike(),
            },
            ToClient::Shield {
                id: 4,
                by: 3,
                left: 0,
            },
            ToClient::Doom,
            ToClient::Entry {
                last: true,
                data: vec![1, 2],
            },
            ToClient::Since {
                last: false,
                data: vec![7, 8],
            },
            ToClient::Whole {
                last: true,
                data: vec![3],
            },
            ToClient::Records {
                of: Some(3),
                last: true,
                data: vec![1, 2],
            },
            ToClient::Records {
                of: None,
                last: false,
                data: Vec::new(),
            },
            ToClient::Match(Match {
                phase: 3,
                score: [2, 1],
                base: Some(6),
                ticks: 500,
            }),
            ToClient::Stats {
                which: 1,
                stats: None,
            },
            ToClient::Stats {
                which: 2,
                stats: Some(Stats {
                    ticks: 9,
                    winner: Some(1),
                    lines: vec![StatLine {
                        id: 3,
                        name: "Ann".into(),
                        team: 1,
                        counts: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
                        given: 1 << 40,
                        taken: 5,
                        bounty: 20,
                        left_fight: true,
                        left_arena: false,
                    }],
                }),
            },
            ToClient::Left { id: 9 },
            ToClient::Position {
                id: 1,
                at: position(),
            },
            ToClient::Flying {
                id: 1,
                flying: flying(),
            },
            ToClient::Chat {
                kind: ChatKind::Arena,
                from: 0,
                text: "x".into(),
            },
            ToClient::SyncAnswer {
                asked: 1,
                server: 2,
            },
            ToClient::Shot {
                id: 2,
                shot: shot(),
            },
            ToClient::Killed {
                id: 2,
                death: death(),
            },
            ToClient::Positions(vec![
                (
                    1,
                    Position {
                        warps: 0,
                        flash: false,
                        ..position()
                    },
                ),
                (
                    900,
                    Position {
                        time: 3,
                        warps: 0,
                        flash: false,
                        ..position()
                    }
                    .hidden(),
                ),
            ]),
            ToClient::Greens(vec![
                Green {
                    x: 1,
                    y: 2,
                    prize: -28,
                    until: 100,
                };
                3
            ]),
            ToClient::GreenGone { x: 1, y: 2 },
            ToClient::GreenTaken { id: 3, prize: -21 },
            ToClient::Doors(255),
            ToClient::Bricks {
                id: 1,
                freq: 2,
                until: 3,
                tiles: vec![(4, 5), (1023, 0)],
            },
            ToClient::Ride {
                id: 1,
                carrier: Some(2),
            },
            ToClient::Flags(vec![
                Flag::Carried(4),
                Flag::OnMap {
                    x: 510,
                    y: 269,
                    owner: Some(1),
                },
            ]),
            ToClient::FlagNews(FlagNews::Appeared { count: 1 }),
            ToClient::FlagNews(FlagNews::Taken { player: 1, flag: 2 }),
            ToClient::FlagNews(FlagNews::Claimed {
                player: 1,
                flag: 2,
                team: 3,
            }),
            ToClient::FlagNews(FlagNews::Dropped {
                player: 1,
                count: 2,
            }),
            ToClient::FlagNews(FlagNews::Transferred {
                from: 1,
                to: 2,
                count: 3,
            }),
            ToClient::FlagNews(FlagNews::Won {
                team: 1,
                points: -2,
            }),
            ToClient::FlagNews(FlagNews::Reset),
            ToClient::FlagNews(FlagNews::Reward { team: 1, points: 2 }),
            ToClient::Score {
                id: 1,
                score: Score {
                    points: 100,
                    kill_points: 60,
                    wins: 7,
                    losses: 8,
                },
            },
            ToClient::Warp {
                to: Some((1, 2)),
                reset: true,
            },
            ToClient::Warp {
                to: None,
                reset: false,
            },
            ToClient::Round(Round {
                playing: true,
                holder: Some(1),
                left: 90,
                claim: None,
                between: 7,
                countdown: Some(3),
                winner: None,
            }),
            ToClient::Says(Said::Message {
                text: "Go".into(),
                sound: Some(104),
            }),
            ToClient::Says(Said::Countdown(10)),
            ToClient::Says(Said::RoundWon { team: 1 }),
            ToClient::Says(Said::RoundStarted),
            ToClient::Says(Said::DuelCountdown {
                slot: 1,
                seconds: 10,
            }),
            ToClient::Says(Said::Announce {
                slot: 7,
                text: "Won".into(),
            }),
            ToClient::Says(Said::Tag { player: 3 }),
            ToClient::Says(Said::MatchWon { team: 1 }),
            ToClient::Says(Said::MatchDrawn),
            ToClient::Says(Said::CrownsGiven {
                pilots: vec![0, 7, 300],
            }),
            ToClient::Says(Said::Crown {
                player: 7,
                on: false,
                cause: 3,
            }),
            ToClient::Says(Said::KingWon {
                winners: vec![7],
                points: 81,
            }),
            ToClient::King(None),
            ToClient::King(Some(Crowns {
                playing: true,
                crowns: vec![0, 300],
                time: 29_000,
                deaths: 1,
                kills: 2,
            })),
            ToClient::Bots {
                order: 9,
                bots: bots(),
                note: "Only 3 bots.".into(),
            },
        ]
    }

    #[test]
    fn messages_survive_the_trip() {
        for m in to_server() {
            assert_eq!(ToServer::decode(&m.encode()), Some(m));
        }
        for m in to_client() {
            assert_eq!(ToClient::decode(&m.encode()), Some(m));
        }
    }

    #[test]
    fn cut_or_padded_messages_are_refused() {
        for b in to_server().iter().map(ToServer::encode) {
            for n in 0..b.len() {
                assert_eq!(ToServer::decode(&b[..n]), None);
            }
            assert_eq!(ToServer::decode(&[&b[..], &[0]].concat()), None);
        }
        for b in to_client().iter().map(ToClient::encode) {
            for n in 0..b.len() {
                assert_eq!(ToClient::decode(&b[..n]), None);
            }
        }
    }

    /// The fullest messages still fit in one.
    #[test]
    fn long_lists_fit() {
        let file = FileInfo {
            path: "x".repeat(MAX_PATH),
            ..Default::default()
        };
        let line = StatLine {
            name: "x".repeat(MAX_NAME),
            ..Default::default()
        };
        let stats = Stats {
            lines: vec![line; 500],
            ..Default::default()
        };
        for m in [
            ToClient::Files(vec![file; LISTED]),
            ToClient::Piece {
                file: 0,
                at: 0,
                data: vec![0; PIECE],
            },
            ToClient::Stats {
                which: 0,
                stats: Some(stats),
            },
        ] {
            let b = m.encode();
            assert!(b.len() <= crate::link::MAX_MESSAGE, "{}", b.len());
            assert!(ToClient::decode(&b).is_some());
        }
    }

    #[test]
    fn garbage_never_panics() {
        let mut r = Rng(5);
        for _ in 0..20_000 {
            let n = r.below(60) as usize;
            let mut b: Vec<u8> = (0..n).map(|_| r.below(256) as u8).collect();
            if let Some(k) = b.first_mut() {
                *k %= 29;
            }
            let _ = ToServer::decode(&b);
            let _ = ToClient::decode(&b);
            let _ = ToServer::hello_protocol(&b);
        }
    }

    #[test]
    fn any_versions_hello_shows_its_protocol() {
        assert_eq!(ToServer::hello_protocol(&[1, 7, 0, 99, 99]), Some(7));
        assert_eq!(ToServer::hello_protocol(&[2, 7, 0]), None);
    }

    #[test]
    fn a_pass_is_never_printed() {
        assert_eq!(format!("{:?}", Who::Pass(b"secret".to_vec())), "Pass(..)");
    }

    #[test]
    fn cutting_keeps_letters_whole() {
        assert_eq!(cut("aé", 2), "a");
        assert_eq!(cut("aé", 3), "aé");
    }
}
