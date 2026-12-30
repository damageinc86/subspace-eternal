# Internet play, step 2a: the list of zones

> **For agentic workers:** built inline (superpowers:executing-plans), one fresh review at the end.

**Goal:** Zones point to a directory's address and appear in every game that knows that address.

**Spec:** `docs/superpowers/specs/2026-12-25-internet-play-design.md` ("Directory", "Joining").
Step 2 is built in two parts: **2a the list** (this plan), **2b accounts** (its own design first:
the rules for keys and recovery with the attacks written down). 2b's switch "pilot database" in
Directory Host comes with 2b.

## Decisions

- **Nobody can invent a zone.** A zone connects to the directory and says: port, fingerprint,
  address for players (or none), card (name, description, players, most, version). The directory
  answers with a random token, connects to the zone's address, expecting that fingerprint, and asks
  whether it holds the token. The zone answers `sha256(words, token, fingerprint of the directory it
  got the token from)`, so that a dishonest directory can't pass a token on. From then on the card
  that comes over that connection is the zone's own word.
- The zone's connection to the directory stays open; it is gone from the list when that ends, or
  after 3 minutes without a card. A card every 60 s, and after a change (at most every 5 s).
- Checked again every 10 minutes. A failed check is tried again after 20 s; listed zones get one
  miss.
- **Directory messages have a number of their own** (`net::directory::SPEAKS`), apart from the
  game's `PROTOCOL`: a game can list zones of other versions, greyed. The zone's answer to the token
  is outside `ToServer` for the same reason.
- **Address:** given by the zone's owner, else where the connection comes from. A home address
  (private, loopback) is told only to games at home; others get "where you reached the directory".
  Private addresses are never told outside. A given address must not lead into the directory's own
  home, unless the zone is there itself.
- **Limits:** 1000 zones, 20 from one address, 30 checks at once, messages counted.
- Port **7700** (zones use 7650 to 7699).
- Fingerprint of a directory is remembered by the game; when it changes the player is asked.
- Window code shared by both programs: `look::panel`.

## Tasks

1. `look::panel`: Zone Host's window made general; its tests still pass.
2. `net::directory` (messages), `Target::read`, connecting only outside, `Link::from`.
3. `server::listing`: a zone announces itself and answers for its token; control orders for it.
4. `directory`: the list (no screen). Tests: forged zones, closed port, same house, relay, two
   copies, flood, hidden, silent.
5. Zone Host: directories, address for players, their state.
6. `directoryhost`: the program.
7. The game: Zones, Online Zones.
8. Real programs together; guide; docs; CI; review.

## Review focus

Forged or stolen listings; real address leaking when another is given; the directory used to hit
others or its own home; text from strangers in lists; a directory that is gone, slow or replaced.
