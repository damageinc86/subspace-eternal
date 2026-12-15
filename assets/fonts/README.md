# Fonts

- `CP437_8x16.FON`: the classic IBM PC (code page 437) 8x16 text font, as a
  Windows bitmap font (made with Fony 1.4). Supplied by the owner
  (2026-11-28). Bitmap glyph shapes of this kind are generally not
  protected by copyright in the US; widely shared for decades.
- `SquarishSansCT-Regular.ttf`, `SquarishSansCT-RegularSC.ttf` (small caps):
  *Squarish Sans CT* by Tim Larson (2010), an open Bank Gothic-style
  typeface, from https://github.com/opensourcedesign/fonts/tree/master/squarishSans.
  Licensed under the SIL Open Font License 1.1 (`SquarishSansCT-OFL.txt`,
  author's notes in `SquarishSansCT-README.txt`); the fonts stay under the
  OFL when bundled with the game. Used for menu labels (owner approved it
  over the commercial Bitstream Bank Gothic, which must not be added here).
- `JuliusSansOne-Regular.ttf`: *Julius Sans One* by Luciano Vergara, a
  thin sans-serif, from Google Fonts (https://github.com/google/fonts,
  `ofl/juliussansone`). SIL Open Font License 1.1
  (`JuliusSansOne-OFL.txt`). Used for the faint sector names on the big
  radar (owner, 2026-11-29: "a very thin font").
- `raptor_hangar_gold_large_sheet.png`: the *Raptor Hangar* gold character
  sheet, the project's own (made for this game by an AI agent for the owner
  from a picture of one word, owner 2026-12-10: "ship in-game"; copied from
  the reference folder's `Raptor_Hangar_Gold_Large_Sheet.png`). Base Duel's
  winner announcements are drawn from it at twice its size (owner,
  2026-12-15: the sheet, not the `.ttf`, and larger than the sheet). Row 1
  holds `!` to `O`, row 2 `P` to `~`; the letter positions are in
  `crates/client/src/raptor_sheet.rs`.
