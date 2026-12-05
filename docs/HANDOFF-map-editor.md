# Map Engineering — foundation handoff

The first iteration is a standalone Macroquad example, not a new runtime map format.
It uses the game's existing tile artwork, embedded tileset loader, Squarish Sans
font, dark green panels, teal selection and nearest-neighbour rendering. No new
dependencies or simulation changes.

## Try it

From the repository root:
`cargo run -p client --example map_editor -- path/to/input.lvl path/to/new-output.lvl`

Omit arguments to explore the built-in SVS map and export to edited-map.lvl.
Left paint, right erase, middle sample, arrows pan, wheel zoom, Ctrl+N blank,
Ctrl+Z/Y undo/redo, Ctrl+S export. Export intentionally refuses to overwrite an
existing file (including an input file). Use a fresh output path for each export.
The prototype uses command-line file selection; it is not yet a player-facing
hangar tool.

## Compatibility and review

The editable record model keeps the bitmap/eLVL prefix opaque and preserves raw
records at untouched coordinates. Special objects are represented by their
anchors, not the simulation's expanded collision cells. Editing overlapping
objects or duplicate coordinates can change runtime precedence; these operations
need explicit validation before production use. Object footprints are not yet
rendered. Undo is per cell, not per stroke, and does not promise byte-identical
serialization after reverting an edit. Invalid/truncated files are rejected.
The editor does not yet inspect, update or validate embedded regions or other
metadata when geometry changes. It does not promise support for every eLVL
variant.

The supplied Drake VB6 archive was consulted for tool categories (pencil,
bucket, selection, layers, regions, LVZ, history). No source, binaries, or
artwork from it are included: redistribution rights were not established.
The Rust implementation follows the existing project's map format documentation.

## Next increments (proposed, not approved format decisions)

1. Integrate Engineering > Map editor, native file selection, safe save-as,
   dirty-state prompts and a map overview. Review the UI visually in-game.
2. Group strokes into transactions; add line/rectangle/fill, selections,
   copy/paste, tile stamps, object footprints, validation and tileset import.
3. Design a versioned native project document with geometry, visual layers,
   named sectors, entities and stable IDs; keep legacy LVL import/export
   as a separate adapter with explicit loss warnings.
4. Add object/LVZ placement, sector properties and tactical overlays.
5. Add gameplay-mode metadata through separate adapters (payload paths,
   spawn regions, objectives, stage boundaries), not baked into legacy tiles.
6. Playtest and validate against real maps, then consider release packaging.

## Reviewer checklist

- Run cargo fmt --all --check, cargo clippy --all-targets -- -D warnings,
  cargo test --all and cargo test -p client --example map_editor.
- Run the example with both raw and bitmap-prefixed maps; verify exported files
  in the game and compare untouched records/prefix bytes.
- Verify texture selection, pan/zoom, bounds, history and no-overwrite behavior.
- Confirm visual fit with the existing Engineering station before integration.
- No local Rust toolchain or Git network access was available in the authoring
  environment; compilation, CI results and visual verification are not claimed.
- Leave PR open for independent review; do not merge automatically.

## Roadmap extension (owner approved, 2026-12-05)

The existing prototype now includes line (L), outline rectangle (R), flood fill (F), pencil (P) and multi-cell transactions. Line and rectangle use two clicks. G previews a deterministic mirrored room/corridor layout at the viewport origin, G again changes seed, Enter applies the tinted 64 x 48 replacement area as one undoable transaction, Escape cancels. The generator uses wall tile 1, not autotiling. Connectivity checks concern the internal four-neighbor floor mask only, not actual ship clearance or collision topology. Existing map metadata and special object overlaps remain unvalidated. Freehand strokes still use per-cell history. Do not use on production maps without review.

The owner approved roadmap phases 2–7 as direction; native schema, autotile rules, image conversion, configurable generation and gameplay-aware scoring remain future work. No new dependencies. Tests added for shape/fill history and seeded symmetry/connectivity; not executed locally. Review UI shortcuts and formatting in CI.
