# Map Engineering — current review handoff

PR #2, branch feature/map-editor-workspace, targets main. Keep draft and unmerged until independent review and owner authorization.

## Run the standalone editor

From repository root:
`cargo run -p client --example map_editor -- path/to/input.lvl path/to/new-output.elvl`

No arguments opens a blank 1024 arena. Native .elvl and older .elv input are supported. PNG input opens blueprint preview. An optional third argument selects a BMP or ETZ palette. The File menu currently uses typed paths rather than an OS file picker.

## Owner-approved file contract

- Imported legacy LVL: Save writes its original path in legacy format, refusing incompatible native features. Save As .elvl requests a new name; Update .lvl to .elvl uses the source stem or explicit output path. Both native commands perform the same automatic full-palette collision upgrade and preserve the original LVL.
- Conversion derives masks from the effective legacy artwork for ordinary walls, including unused tiles. Existing overrides, blank/invisible walls, full walls and special legacy semantics are retained. The silhouette heuristic is editable, not a guarantee of designer intent.
- Standard BMP remains supported. ETZ holds extended tile art/properties/masks; EGFX is independent extended graphics. ELVL is the arena, not a separate EAR file.
- Native Save writes immutable new sidecars before replacing the current arena. Save As refuses existing output. Prior sidecars are retained; crashes may leave orphan sidecars. Cross-directory object dependency packaging is not implemented.

## Current implementation

512/1024 canvases, four tile layers, shape and brush tools, symmetry, masked selections, clipboard transforms, EPF prefabs, palette-bound multilayer EOB stamps and structural object browser, tile properties and pixel art, materials/autotiling, animation, EGFX PNG/LVZ browser, procedural generation, blueprint import, clearance analysis, entities, named sectors, native rendering and simulation collision. Explicit spawn markers prefer eligible exact-frequency markers, then neutral markers, then existing spawn logic. Sector overlap chooses smallest area then lowest stable ID.

See DESIGN and PROGRESS for format versions and individual decisions. Historical design entries may describe earlier restrictions that have since been removed.

## Verification checkpoint

CI run 47597351785 stopped at rustfmt; compilation, clippy and tests did not execute. Exact remaining formatting corrections from its Linux log are committed through 7a3b54f2. New head remains unverified. The documented prior green Linux object-workspace baseline was run 47594828591. No graphical testing is claimed for the current head.

## Next ordered work

1. Establish green Windows/Linux CI: cargo fmt --all --check, cargo clippy --all-targets -- -D warnings, cargo test --all, and explicit editor example tests if not already covered.
2. End-to-end fixtures: raw and BMP-prefixed legacy maps, blanket conversion preserving geometry and source, ETZ mask persistence after reopen, native save rollback and in-game angled-wall clearance. Test unchanged legacy collision as a control.
3. Verify native 512/1024 maps, graphics ordering, spawns, sectors and bots in actual play. The bot routing model remains conservative; slope-normal rebound is not implemented.
4. Address editor input/layout, dirty-state and file selection, then integrate into Engineering/Hangar with owner visual review.
5. Keep game-mode objectives, reserved tile behaviors, sector environment effects and unresolved LVZ activation separate until their semantics are agreed. Stamped EOB tiles are playable geometry; linked EOB dependencies remain gated.

No release, main-branch changes or automatic merge. Do not weaken verification or runtime feature gates to make tests pass.
