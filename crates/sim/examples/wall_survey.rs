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
    if std::env::args().nth(1).as_deref() == Some("--picture") {
        return picture();
    }
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let quick = args.first().is_some_and(|a| a == "--quick");
    if quick {
        args.remove(0);
    }
    let radius: i64 = std::env::var("RADIUS").map_or(14, |r| r.parse().unwrap());
    for path in args {
        let Ok(mut map) = TileMap::from_lvl(&std::fs::read(&path).unwrap()) else {
            println!("{path}\tunreadable");
            continue;
        };
        let start = std::time::Instant::now();
        map.fit_walls(radius);
        let ms = start.elapsed().as_millis();
        let Some(w) = map.walls() else {
            println!("{path}\t{ms} ms\tgiven up: whole squares");
            continue;
        };
        let bad = if quick { Vec::new() } else { beyond(&map) };
        println!(
            "{path}\t{ms} ms\tcut {}\tkept {}\twork {}\tbeyond {}\t{:?}",
            w.cut,
            w.kept,
            w.work,
            bad.len(),
            bad.first()
        );
    }
}

/// `--picture map.lvl x y tiles out.pgm`: black open, grey wall, white kept
/// square, light grey a square nobody can tell from its picture.
fn picture() {
    let a: Vec<String> = std::env::args().skip(2).collect();
    let n = |i: usize| a[i].parse::<i64>().unwrap();
    let mut map = TileMap::from_lvl(&std::fs::read(&a[0]).unwrap()).unwrap();
    map.fit_walls(14);
    let size = n(3) * 16;
    let mut out = format!("P5 {size} {size} 255\n").into_bytes();
    for y in 0..size {
        for x in 0..size {
            let (x, y) = (n(1) * 16 + x, n(2) * 16 + y);
            let kept = matches!(
                map.walls().unwrap().shape(x / 16, y / 16),
                sim::walls::Shape::Kept
            );
            out.push(match map.is_wall_pixel(x, y, 0) {
                true if kept => 255,
                true => 120,
                false => 0,
            });
        }
    }
    std::fs::write(&a[4], out).unwrap();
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
        let (x, y) = ((i % S) as i64, (i / S) as i64);
        (0..9)
            .map(move |k| (x + k % 3 - 1, y + k / 3 - 1))
            .filter(move |p| {
                *p != (x, y) && (0..S as i64).contains(&p.0) && (0..S as i64).contains(&p.1)
            })
            .map(|p| (p.0 as usize, p.1 as usize))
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
