//! Checks the walls ([`sim::walls`]) of the maps named on the command line,
//! by the very test ships are flown with: from every place Continuum lets a
//! ship be, how far can it get now? Prints, per map: name, radius, time,
//! tiles following their artwork, tiles kept square, and any place more than
//! 48 pixels beyond (there should be none).
//!
//! `cargo run --release -p sim --example wall_survey -- *.lvl`

use sim::map::TileMap;

const N: usize = 1024 * 16;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let quick = args.first().is_some_and(|a| a == "--quick");
    if quick {
        args.remove(0);
    }
    for path in args {
        let Ok(mut map) = TileMap::from_lvl(&std::fs::read(&path).unwrap()) else {
            println!("{path}\tunreadable");
            continue;
        };
        let start = std::time::Instant::now();
        map.fit_walls(14);
        let ms = start.elapsed().as_millis();
        let w = map.walls().unwrap();
        let bad = if quick { Vec::new() } else { beyond(&map) };
        println!(
            "{path}\t{ms} ms\tcut {}\tkept {}\tbeyond {}\t{:?}",
            w.cut,
            w.kept,
            bad.len(),
            bad.first()
        );
    }
}

/// Tiles a ship can reach that are more than three tiles from any tile it
/// could be in before, or that Continuum's walls keep apart from where it
/// came from. Walks in steps of 2 pixels.
fn beyond(map: &TileMap) -> Vec<(usize, usize)> {
    const S: usize = N / 2;
    let old = |x: usize, y: usize| {
        let (x, y) = (x as i64 * 2, y as i64 * 2);
        ((y - 14).div_euclid(16)..=(y + 14).div_euclid(16)).all(|ty| {
            ((x - 14).div_euclid(16)..=(x + 14).div_euclid(16)).all(|tx| !map.is_solid(tx, ty))
        })
    };
    let mut area = vec![0u32; S * S];
    let mut names = 0;
    let mut todo = std::collections::VecDeque::new();
    let near = |i: usize| {
        let (x, y) = (i % S, i / S);
        [
            (x + 1, y),
            (x.wrapping_sub(1), y),
            (x, y + 1),
            (x, y.wrapping_sub(1)),
        ]
        .into_iter()
        .filter(|p| p.0 < S && p.1 < S)
    };
    let free: Vec<bool> = (0..S * S).map(|i| old(i % S, i / S)).collect();
    for i in 0..S * S {
        if !free[i] || area[i] != 0 {
            continue;
        }
        names += 1;
        area[i] = names;
        todo.push_back(i);
        while let Some(i) = todo.pop_front() {
            for (x, y) in near(i) {
                let k = y * S + x;
                if free[k] && area[k] == 0 {
                    area[k] = names;
                    todo.push_back(k);
                }
            }
        }
    }
    let mut depth = vec![0u8; S * S];
    todo.extend((0..S * S).filter(|i| free[*i] && near(*i).any(|(x, y)| !free[y * S + x])));
    let mut bad = std::collections::BTreeSet::new();
    while let Some(i) = todo.pop_front() {
        if depth[i] >= 24 {
            bad.insert((i % S / 8, i / S / 8));
            continue;
        }
        for (x, y) in near(i) {
            let k = y * S + x;
            if area[k] != 0 {
                if area[k] != area[i] {
                    bad.insert((x / 8, y / 8));
                }
                continue;
            }
            let at = |v: usize| v as i64 * 2000;
            if map.touched(at(x), at(y), 14_000, 0).is_none() {
                area[k] = area[i];
                depth[k] = depth[i] + 1;
                todo.push_back(k);
            }
        }
    }
    bad.into_iter().collect()
}
