//! Bakes licensed art into the game when it is present at build time.
//!
//! Bought art whose licence forbids public repositories (owner, 2026-12-01)
//! lives in the private repository `damageinc86/subspace-eternal-artwork-assets`.
//! The release builder checks it out into `art/` at the workspace root (or
//! `SSR_ART_DIR` points elsewhere); its `hangar/` files are embedded. With
//! no art there the game is built without them and simply doesn't draw them.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=SSR_ART_DIR");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let art = std::env::var_os("SSR_ART_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("art"));
    // `hangar/` at the top of the art repository, or one folder down (the
    // owner's first upload landed in `art-upload/hangar/`).
    let hangar = find_hangar(&art).unwrap_or_else(|| art.join("hangar"));
    println!("cargo:rerun-if-changed={}", hangar.display());
    let mut files = Vec::new();
    collect(&hangar, &hangar, &mut files);
    files.sort();
    let mut out = String::from("pub const FILES: &[(&str, &[u8])] = &[\n");
    for (name, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let _ = writeln!(
            out,
            "    ({name:?}, include_bytes!({:?})),",
            path.display().to_string()
        );
    }
    out.push_str("];\n");
    let dest = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("licensed_art.rs");
    std::fs::write(dest, out).unwrap();

    // Accept prepared sheets in fonts/ or the owner's original PNGs at
    // the root of the private artwork repository. Never copy them into
    // the public source tree.
    let fonts = art.join("fonts");
    println!("cargo:rerun-if-changed={}", fonts.display());
    let mut out = String::from("pub const FILES: &[(&str, &[u8])] = &[\n");
    for (name, original) in [
        ("shrtfont.png", "shrtfont.png"),
        ("hugefont.png", "hugefont.png"),
        ("raptor_hangar_silver.png", "Raptor_Hangar_Silver_Large.png"),
        (
            "raptor_hangar_green.png",
            "Raptor_Hangar_Neon_Green_Large.png",
        ),
        (
            "raptor_hangar_gold.png",
            "Raptor_Hangar_Gold_Large_Sheet.png",
        ),
        ("raptor_hangar_violet.png", "Raptor_Hangar_Violet_Large.png"),
        (
            "raptor_hangar_orange.png",
            "Raptor_Hangar_Original_Orange_Large.png",
        ),
        ("raptor_hangar_red.png", "Raptor_Hangar_Red_Large.png"),
    ] {
        let prepared = fonts.join(name);
        let source = art.join(original);
        println!("cargo:rerun-if-changed={}", prepared.display());
        println!("cargo:rerun-if-changed={}", source.display());
        let Some(path) = [prepared, source]
            .into_iter()
            .find(|path| path.is_file())
            .and_then(|path| path.canonicalize().ok())
        else {
            continue;
        };
        let _ = writeln!(
            out,
            "    ({name:?}, include_bytes!({:?})),",
            path.display().to_string()
        );
    }
    out.push_str("];\n");
    let dest = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("editor_fonts.rs");
    std::fs::write(dest, out).unwrap();
}

fn find_hangar(art: &Path) -> Option<PathBuf> {
    let top = art.join("hangar");
    if top.is_dir() {
        return Some(top);
    }
    let mut subs: Vec<PathBuf> = std::fs::read_dir(art)
        .ok()?
        .flatten()
        .map(|e| e.path().join("hangar"))
        .filter(|p| p.is_dir())
        .collect();
    subs.sort();
    subs.into_iter().next()
}

/// Every file under `dir`, named by its path from `base` with `/`.
fn collect(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            println!("cargo:rerun-if-changed={}", p.display());
            collect(base, &p, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            let name = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            out.push((name, p.canonicalize().unwrap_or(p)));
        }
    }
}
