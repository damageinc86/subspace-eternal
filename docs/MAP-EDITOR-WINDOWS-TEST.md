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
root of your existing local private artwork checkout (or prepared fonts folder):

```powershell
$env:SUBSPACE_EDITOR_FONT_DIR = 'C:\Path\To\subspace-eternal-artwork-assets'
.\map_editor.exe
```

The original six Raptor PNG filenames and original Subspace PNG filenames
are accepted directly. Verify Help > Font status. Without local sheets the
test executable uses fallback lettering. Do not publish your private assets.

## Build locally

Prerequisites: Git, authenticated access to the private artwork repository,
stable Rust and the Windows MSVC build tools. In PowerShell, from a clean
existing source checkout:

```powershell
git fetch origin
git switch feature/map-editor-workspace
git pull --ff-only origin feature/map-editor-workspace
# Only if art does not already exist:
if (-not (Test-Path art)) {
    git clone https://github.com/damageinc86/subspace-eternal-artwork-assets.git art
}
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
| Artwork | Open Extended Graphics, import a PNG and select its thumbnail | Selected artwork appears in the dock preview at normal window height |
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
