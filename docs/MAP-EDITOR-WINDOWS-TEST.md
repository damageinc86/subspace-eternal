# Map Engineering — Windows interactive verification

PR #2 / feature/map-editor-workspace. Do not merge into main until owner review.
Use copies of existing arenas and a disposable output directory. Do not publish
executables containing privately licensed artwork.

## Private Windows review ZIP

Extract the whole ZIP and launch `map_editor.exe`. The eight original bitmap
sheets are in the adjacent `art/fonts` directory and are discovered
automatically, even when the executable is started from another directory.
Open Help > Font status to confirm Short, Huge and Raptor 6/6. Keep the ZIP
and its artwork private.

## Public CI Windows test package

After the branch CI checks pass, the separate editor-windows-test-package
job builds a standalone Windows executable with an explicitly empty licensed
art directory. Download the map-engineering-windows-test-no-private-art
artifact from that commit's Actions run and extract it to a local directory.
The package contains the executable, licenses and this checklist, not the
private art files. To use your original font sheets, point the editor to the
folder that contains the font sheets:

```powershell
$env:SUBSPACE_EDITOR_FONT_DIR = 'C:\EditorFonts'
.\map_editor.exe
```

The original six Raptor PNG filenames and original Subspace PNG filenames
are accepted directly. Verify Help > Font status. Without local sheets the
test executable uses fallback lettering. Do not publish your private assets.

## Build locally

Prerequisites: Git, stable Rust and the Windows MSVC build tools. In PowerShell, from a clean
existing source checkout:

```powershell
git fetch origin
git switch feature/map-editor-workspace
git pull --ff-only origin feature/map-editor-workspace
cargo build --release -p client --example map_editor
cargo run --release -p client --example map_editor
```

If the branch is not yet checked out locally, use
`git switch --track origin/feature/map-editor-workspace` instead.
If artwork is stored elsewhere, set `$env:SSR_ART_DIR` to its absolute
directory before building. If art is already present, verify that it contains
the eight original font PNGs (or the prepared fonts directory). Never overwrite
local edits or copy licensed artwork into the public source repository.

Open a disposable legacy map directly with:

```powershell
cargo run --release -p client --example map_editor -- "C:\TestMaps\copy.lvl" "C:\TestMaps\test.elvl"
```

## Acceptance checks

| Area | Test | Expected |
|---|---|---|
| Typography | Help > Font status | Short and Huge loaded, Raptor 6/6 |
| Typography | Inspect menus, headings and coordinate readouts at normal and narrow window sizes | Original functional bitmap lettering; silver panel headings; green active workspace heading; no clipped text |
| Workspace layout | Inspect at 1440 × 960 and 980 × 720 | Compact tool rail, accessible toolbar actions, selected tile preview and a Navigator that fits the available space |
| Editor panels | Open Import in the tileset header, select a BMP or ETZ, and resize the window | The tileset loads, tool names appear beside their icons, and the Extended Graphics preview grows to the right panel's bottom above its properties |
| Delete selection | Select tiles with Marquee, Lasso, or Magic wand, then press Delete and Ctrl+Z | Delete clears only the selection on the active layer. One undo restores it |
| Selection tools | Drag with Marquee and Lasso, click a tile with Magic wand, and copy/paste each selection | Marquee selects a rectangle, Lasso selects inside the freehand outline, and Magic wand selects four-way connected matching tiles on the active layer |
| Multiple LVZ imports | Import two LVZ archives successively, cycle both previews, and remove one unplaced graphic | Both imports coexist in the current map pack. After removing a unique graphic, its editable image and retained LVZ image entry are gone from a saved EGFX |
| One-shot imprint | Import PNG or LVZ art with opaque black and place it, then drag the canvas | Black is transparent, placement switches to Marquee, and dragging creates a selection |
| Selection move | Select tiles with Marquee, Lasso, or Magic Wand, switch to Move, then drag from inside the selection | Tiles move together and retain their grab offset, empty source cells preserve destination tiles, and one undo reverses the move |
| Clear graphics | Clear all from Extended Graphics and confirm | The current arena's preview list and placements are empty. Original import files remain available |
| Snap to grid | Place and move a graphic with Canvas grid snapping on, then toggle it off | With snapping on, graphics align to tile boundaries. With snapping off, graphics can be positioned by pixel |
| Fit and Move | Zoom out fully, then select Move and click, drag and delete a placed graphic | The entire arena fits with the centered guide. A placed graphic highlights when clicked, retains its grab offset when dragged, and supports Delete and Undo |
| Canvas | Open Canvas and toggle 512x512 grid assist on a 1024 x 1024 arena | A bold square marks the centered 512 x 512 area. The toggle does not change or save arena geometry |
| Artwork | Click Import in Extended Graphics and select an LVZ with several embedded images, including GIF or JPEG | Windows opens its file picker above the editor. The first image appears in the dock. The left and right arrows cycle images and wrap around |
| Artwork | Import PNG and EGFX using the file filter. Use Window to place the selected graphic, edit placements, or save an EGFX package | Existing graphics workflows remain accessible. At shorter window heights the compact preview is available under Window |
| Tile properties | Select a legacy wall, fly-over tile, and a tile with an ETZ override | The read-only Properties label reports the tile type and applicable overrides |
| Graphics imprint | Choose Fly under and SET, then Solid and SET. Drag the preview to the map and release | A single imprint appears at the drop location with the applied flight order and collision settings |
| Placed graphic properties | Select a graphic with Move, right-click it, and choose Fly over, Fly under, or Solid. Undo once | The selected graphic updates and saves with the map. One undo restores the previous properties |
| Sectors | Use the Sector tool to place a rectangle, then change Type to Spawn area or Base | The Sectors eye switches on after placement. Turn it off to hide the outline and label. Save and reopen to verify the type persists |
| History | Paint a tile and press Ctrl+Z / Ctrl+Y. Repeat after dropping an imprint | Each shortcut undoes or redoes the edit. Ctrl+R rotates the clipboard |
| Coordinates | Move the cursor across the map before and after panning and zooming | X and Y track the tile under the cursor and show dashes off the map |
| Canvas | Middle-button drag, wheel zoom, Ctrl+middle tile pick | Pan, zoom and tile pick work without painting |
| Panels | Float, overlap, drag, resize, dock and reopen Navigator, Tileset and Layers | No unintended canvas edits; correct topmost panel interaction |
| Workspace | Restart editor after adjusting layout | Preferences restore correctly |
| Tabs | Open multiple maps with long names; edit, reorder, switch, close, save, undo | Correct active tab and dirty indicator; no cross-document assets or state |
| Legacy | Save a copy of a legacy map, then Update .lvl to .elvl | Legacy save retains legacy format; conversion creates native files without overwriting source |
| Native | Save As .elvl, edit tiles and graphics, save, reopen | ELVL and required BMP/ETZ/EGFX sidecars restore correctly |
| Collision | Use angled tiles, show collision masks and test gameplay where supported | Mask visuals match occupied pixels; underlying collision behavior unchanged |
| Sparse canvas | Pan and zoom on sparse/dense maps; toggle grid, selection and collision visibility | No missing tiles or overlays |
| Graphics | Pan between regions containing more than 32 distinct artwork images in total | Previously visited textures can be replaced; new visible artwork loads |
| Graphics | Rotate, scale, move, animate and undo/redo graphics | Correct bounds, draw order and saved placement |
| Stability | Repeatedly switch tabs, edit, save, reopen and quit | No crash or lost changes |

The texture cache remains limited to 32 distinct textures per frame; scenes
with more than that number visible simultaneously remain a known limitation.
No GPU benchmark has been performed in CI.

## CPU diagnostic

```powershell
cargo test --release -p client --example map_editor benchmark_editor_cpu_paths -- --ignored --nocapture
```

Record commit SHA, CPU, GPU, RAM, window dimensions and diagnostic output.
The diagnostic compares CPU occupancy iteration and unchanged map serialization
against revision checks. It does not measure graphics frame rate. For interactive
performance, record representative frame rates or frame times for idle, pan, zoom,
painting, dense maps and heavily decorated maps on the same machine.

Report pass/fail per row, screenshots of visual defects and steps to reproduce.
The editor is not yet approved for Hangar integration until interactive review
and remaining CI results are confirmed.
