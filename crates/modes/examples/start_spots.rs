//! Where Team versus would start on maps: `start_spots OUT map.lvl ...`
//! prints them, and draws each map with its spots as a `.ppm` in OUT.
use modes::versus_spots::{biggest, find};
use sim::cfg::Cfg;
use sim::settings::{ArenaSettings, ShipSettings};

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().expect("OUT");
    let cfg = Cfg::parse(include_str!("../../../assets/ships/versus.conf"));
    let arena = ArenaSettings::from_cfg(&cfg);
    let ship = biggest(&ShipSettings::all_from_cfg(&cfg));
    for path in args {
        let name = path.rsplit('/').next().unwrap().to_owned();
        let Ok(map) = sim::map::TileMap::from_lvl(&std::fs::read(&path).unwrap()) else {
            println!("{name}: not a map");
            continue;
        };
        let began = std::time::Instant::now();
        let found = find(&map, &arena, ship, false);
        let ms = began.elapsed().as_millis();
        let mut px = vec![0u8; 1024 * 1024 * 3];
        for y in 0..1024 {
            for x in 0..1024 {
                let c = match map.get(x, y) {
                    _ if map.is_solid(x, y) => [150; 3],
                    171 => [0, 90, 0],
                    0 => [0; 3],
                    _ => [40; 3],
                };
                let i = (y * 1024 + x) as usize * 3;
                px[i..i + 3].copy_from_slice(&c);
            }
        }
        match found {
            Err(e) => println!("{name}: {e} ({ms} ms)"),
            Ok(s) => {
                println!("{name}: {:?}, astray {} ({ms} ms)", s.from, s.astray);
                for (n, p) in s.pairs.iter().enumerate() {
                    println!("   {}: {:?}", p.name, p.spots);
                    let c = [[255, 60, 60], [80, 160, 255], [255, 220, 0], [255, 0, 255]][n % 4];
                    for (x, y) in p.ground.concat() {
                        let i = (y * 1024 + x) as usize * 3;
                        px[i..i + 3].copy_from_slice(&c);
                    }
                }
            }
        }
        let mut file = b"P6 1024 1024 255\n".to_vec();
        file.extend(px);
        std::fs::write(format!("{out}/{name}.ppm"), file).unwrap();
    }
}
