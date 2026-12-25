//! F1 help: Continuum's own help pages (owner's screenshots, 2026-11-29),
//! cycled with F1 in the box at the top left, then hidden again. Only
//! while in a zone.

use crate::ui::{tube_frame, BitmapFont, TextColour};
use macroquad::prelude::*;

/// The pages. One line each:
/// `# text` a heading, `key|text` a key or command and what it does (a
/// line starting `|` carries on the text above), `!c text` plain text in a
/// colour (b blue, y yellow, g green, r red, w white), and empty lines.
const PAGES: [(&str, &str); 8] = [
    (
        "Help: keyboard (F1 for more)",
        "Esc|Menu display
# Movement
Left|Turn left
Right|Turn right
Up|Forward thrust
Down|Reverse thrust
Shift|Afterburners
# Weapons
Ctrl|Fire guns
Tab|Fire bomb
Shift Tab|Drop mine
F6|Thor's hammer
Shift Delete|Burst
# Toggle equipment
Home|Stealth
Shift Home|Cloak
End|X-radar
Shift End|AntiWarp
Delete|Multi-fire guns",
    ),
    (
        "Help: keyboard (F1 for more)",
        "# Actions
Shift Ctrl|Repel
Insert|Warp
Shift Insert|Set portal
F5|Drop decoy
F3|Fire rocket
F4|Drop brick
F7|Attach/detach
Alt|Show map
# Miscellaneous
F2|Stat box
PgUp|Prev ticked player
PgDown|Next ticked player
F11|Toggle spectator mode
PrintScrn|Take screenshot",
    ),
    (
        "Help: Chat (F1 for more)",
        "!b Public Chat (Blue name> text)
!w Type a message and press enter to send a Public
!w message. To send other message types, put one of
!w these prefixes before your message:

!y Team Chat (Yellow name> text)
// or '|Sends message to your team

!g Private Chat (Green name> text or (name)>text)
/|Sends private message to ticked player
::|Sends private message to person who last
|messaged you
:::|Keep pressing : to cycle through last
|five persons to message you
:name:|Sends a private message to 'name'

!g Frequency Chat (Green name> Blue text)
\"|Sends a message to ticked freq

!g Squad Chat (Green (name)> text)
#|Sends a message to all online squadmates
:#sqd:|Sends a message to all online members of
|the squad called 'sqd'

!r Chat Channels (Brown x:name> text)
;|Sends message to first chat channel
;2;|Sends message to second chat channel
;x;|Sends message to 'x' chat channel (up to 10)

!g System and Moderator messages are green, with
!g no name. These messages are usually important.",
    ),
    (
        "Help: Commands (F1 for more)",
        "# Game Info
?status|Displays your ship's current capabilities
?time|Displays time remaining in current game (if timed)

?flags|Lists who currently carries flags
?score|Displays current score for most powerball games
?crown|Returns the number of kills needed/left for crown

?team|Lists the team members of ticked player
?spec|Lists any persons spectating you
=#|Changes your frequency to # (0-9999)

?best|Shows your best score in timed games
?target=x|Sets your radar's minimum target bounty to 'x'

?buy|Lists items available for purchase
?buy item|Buys the specified item

?scorereset|Clears your win/loss and points (if enabled)",
    ),
    (
        "Help: Commands (F1 for more)",
        "# Chat
?lines=x|Changes number of displayed message lines to 'x'
?namelen=x|Changes number of letters shown in player names

?ignore|Ignores messages from ticked player
?ignore <name>|Ignores messages from <name>
?nopubchat|Toggles displaying Public Chat on/off
?obscene|Toggles ignoring zone defined obscenities (if any)
?away <msg>|Set an away message.  Auto-responds to private
|messages with <msg>.  Type ?away to turn off

?log|Toggles message logging on/off (Default: session.log)
?log <f>|Starts message logging to text file <f>
?logbuffer|Toggles message logging on/off, includes chat buffer
|of messages prior to log start (Default: session.log)
?logbuffer <f>|Starts message logging to text file <f>, includes
|chat buffer

?kill|Toggles displaying kill messages in chat area,
|center, or neither
?enter|Toggles displaying player entrance messages in chat
|area, center, or neither
?leave|Toggles displaying player leaving messages in chat
|area, center, or neither

?message|Reads any messages you have in your Subspace mailbox
?message name:msg|Leaves a message with text 'msg' for player 'name'
|that will be delivered when that player is online
# Chat Channels
?chat=name|Joins chat channel 'name'
?chat=name,fun|Joins chat channels 'name' and 'fun' (you may join
|up to 10 channels)
?chat|Lists who is currently on your chat channels
# Macros
?loadmacro <f>|Loads your macros from file <f>
?savemacro <f>|Saves your macros to file <f>",
    ),
    (
        "Help: Commands (F1 for more)",
        "# Arenas
?arena|Lists open arenas in zone (at top of screen)
?go|Enters a random public arena
?go name|Enters arena called 'name' (arena names starting
|with # are private arenas)
?owner|Displays name of the arena owner
# User Info
?password=pw|Changes your user name's secret password to 'pw'
?usage|Displays your total usage time
?userid|Returns your unique UserID number
?find player|Returns location (zone and/or arena) of player
# Latency
?ping|Lists ping info (current, average, high, and low)
?packetloss|Returns % of game packets lost from s2c (server to
|client) and c2s (client to server)
?lag|Displays your ping and packetloss statistics
# Sound
?music=x|Sets your music volume to 'x' (0 - 10)
?sound=x|Sets your sound volume to 'x' (0 - 10)
?alarm|Toggles message beep on/off
# Misc
?sheep|Displays zone's sheep message and plays sheep sound
?getnews|Downloads this zone's news.txt to game directory",
    ),
    (
        "Help: Commands (F1 for more)",
        "# Assistance
!w Your <msg> is sent to any online zone moderators; Enter
!w relevant player name(s) and description of problem in <msg>

?help <msg>|For general game assistance
?cheater <msg>|Use to report cheater activity
?illegal <msg>|Use to report any players not following
|zone rules

# Squads
?squadjoin=name:pw|Joins squad called 'name' with password 'pw'
?squadcreate=name:pw|Creates squad called 'name' with password 'pw'
?squadleave|Leaves your current squad
?squadowner squadname|Returns name of owner of 'squadname'
?squad playername|Displays squad name of 'playername'
# Squad Owner
?squaddissolve|Deletes current squad
?squadpassword=pw|Changes squad's password to 'pw'
?squadkick=playername|Removes 'playername' from squad
?squadgrant=playername|Transfers ownership of squad to 'playername'
?squadlist|Lists all players on your squad",
    ),
    (
        "Help: Macros",
        "# Message Macros (substituted into messages)
%tickname|Name of ticked player
%selfname|Your name
%squad|Your squad name
%freq|Your frequency
%bounty|Your bounty
%flags|Number of flags you have
%energy|Your current energy
%killer|Person who killed you last
%killed|Person you killed last
%coord|Your coordinates
%area|Your location
%red|Name(bounty:flags) of closest flag carrier
%redname|Name of closest flag carrier
%redbounty|Bounty of closest flag carrier
%redflags|Number of flags held by closest flag carrier",
    ),
];

/// One line of a page.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Heading(String),
    Entry(String, String),
    Text(String, TextColour),
    Blank,
}

/// A help page: its title bar and lines.
pub struct Page {
    pub title: &'static str,
    pub rows: Vec<Row>,
}

/// All the help pages.
pub fn pages() -> Vec<Page> {
    PAGES
        .iter()
        .map(|(title, text)| Page {
            title,
            rows: text.lines().map(parse_row).collect(),
        })
        .collect()
}

fn parse_row(line: &str) -> Row {
    if line.trim().is_empty() {
        Row::Blank
    } else if let Some(h) = line.strip_prefix("# ") {
        Row::Heading(h.to_owned())
    } else if let Some(rest) = line.strip_prefix('!') {
        let (c, text) = rest.split_at(1);
        let colour = match c {
            "b" => TextColour::Blue,
            "y" => TextColour::Yellow,
            "g" => TextColour::Green,
            "r" => TextColour::Red,
            _ => TextColour::White,
        };
        Row::Text(text.trim_start().to_owned(), colour)
    } else if let Some((k, d)) = line.split_once('|') {
        Row::Entry(k.to_owned(), d.to_owned())
    } else {
        Row::Text(line.to_owned(), TextColour::White)
    }
}

/// Which page shows (None: hidden).
#[derive(Default)]
pub struct Help {
    pub page: Option<usize>,
}

impl Help {
    /// F1: the next page, and after the last one, hidden again.
    pub fn next(&mut self, pages: usize) {
        self.page = match self.page {
            None if pages > 0 => Some(0),
            Some(i) if i + 1 < pages => Some(i + 1),
            _ => None,
        };
    }

    /// Draw the page in the top-left box (HUD pixels).
    pub fn draw(&self, font: &BitmapFont) {
        let Some(i) = self.page else { return };
        let all = pages();
        let Some(p) = all.get(i) else { return };
        // Keys and commands in one column, their text after it.
        let key_w = p
            .rows
            .iter()
            .filter_map(|r| match r {
                Row::Entry(k, _) => Some(k.len()),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            + 2;
        let width = p
            .rows
            .iter()
            .map(|r| match r {
                Row::Heading(t) | Row::Text(t, _) => t.len(),
                Row::Entry(_, d) => key_w + d.len(),
                Row::Blank => 0,
            })
            .chain([p.title.len()])
            .max()
            .unwrap_or(10);
        let (fw, fh) = (BitmapFont::W, BitmapFont::H);
        let (x, y) = (4.0, 4.0);
        let w = (width as f32 + 1.5) * fw;
        let h = (p.rows.len() as f32 + 1.0) * fh + 12.0;
        tube_frame(Rect::new(x, y, w, h), Color::new(0.02, 0.06, 0.03, 0.95));
        // Title bar.
        draw_rectangle(
            x + 3.0,
            y + 3.0,
            w - 6.0,
            fh + 2.0,
            Color::new(0.05, 0.22, 0.08, 1.0),
        );
        font.draw(p.title, x + 6.0, y + 4.0, TextColour::Green);
        let left = x + 6.0;
        for (n, row) in p.rows.iter().enumerate() {
            let ly = y + 7.0 + (n as f32 + 1.0) * fh;
            match row {
                Row::Heading(t) => font.draw(t, left, ly, TextColour::Pink),
                Row::Entry(k, d) => {
                    let indent = if k.starts_with('?') || k.starts_with('%') {
                        fw
                    } else {
                        0.0
                    };
                    font.draw(k, left + indent, ly, TextColour::Yellow);
                    font.draw(d, left + key_w as f32 * fw, ly, TextColour::White);
                }
                Row::Text(t, c) => font.draw(t, left, ly, *c),
                Row::Blank => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f1_cycles_the_pages_then_hides() {
        let n = pages().len();
        assert_eq!(n, 8);
        let mut h = Help::default();
        assert_eq!(h.page, None);
        for i in 0..n {
            h.next(n);
            assert_eq!(h.page, Some(i));
        }
        h.next(n);
        assert_eq!(h.page, None);
    }

    #[test]
    fn continuums_pages() {
        let p = pages();
        assert_eq!(p[0].title, "Help: keyboard (F1 for more)");
        assert!(p[0]
            .rows
            .contains(&Row::Entry("Ctrl".into(), "Fire guns".into())));
        assert!(p[0].rows.contains(&Row::Heading("Toggle equipment".into())));
        assert_eq!(p[2].title, "Help: Chat (F1 for more)");
        assert!(p[2]
            .rows
            .iter()
            .any(|r| matches!(r, Row::Entry(k, _) if k == "// or '")));
        assert_eq!(p[7].title, "Help: Macros");
        assert!(p[7].rows.contains(&Row::Entry(
            "%red".into(),
            "Name(bounty:flags) of closest flag carrier".into()
        )));
    }

    #[test]
    fn f1_is_the_help_key() {
        let o = crate::options::Options::default();
        assert_eq!(o.binds(crate::options::Action::Help)[0].display(), "F1");
    }
}
