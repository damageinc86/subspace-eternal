use sim::map::TileMap;
use sim::settings::{ShipKind, SpawnArea};
use sim::world::World;
use sim::UNITS_PER_TILE;

pub const WALL: u8 = 1;

/// The map: middle box 500..=524 (open inside 502..=522), the L base.
pub fn map() -> TileMap {
    let mut m = TileMap::empty();
    for x in 100..=160 {
        for y in 100..=160 {
            let across = (110..=113).contains(&y) && (105..=150).contains(&x);
            let down = (147..=150).contains(&x) && (110..=150).contains(&y);
            if !(across || down) {
                m.set(x, y, WALL);
            }
        }
    }
    for x in 498..=526 {
        for y in 498..=526 {
            if !((502..=522).contains(&x) && (502..=522).contains(&y)) {
                m.set(x, y, WALL);
            }
        }
    }
    m
}

/// A world on [`map`] with players `(ship, freq, tile)`, in the game.
pub fn world(players: &[(ShipKind, u16, (i64, i64))]) -> World {
    let mut w = World::new(map());
    w.arena.spawns = [SpawnArea {
        x: 512,
        y: 512,
        radius: 5,
    }; 4];
    for &(ship, freq, _) in players {
        w.add_player(ship, freq);
    }
    w.step(&vec![sim::ship::Input::NONE; players.len()]);
    for (i, &(_, _, t)) in players.iter().enumerate() {
        place(&mut w, i, t);
    }
    w
}

/// Put player `i` on tile `t`, still.
pub fn place(w: &mut World, i: usize, (x, y): (i64, i64)) {
    let s = &mut w.players[i].ship;
    s.x = x * UNITS_PER_TILE + UNITS_PER_TILE / 2;
    s.y = y * UNITS_PER_TILE + UNITS_PER_TILE / 2;
    s.vx = 0;
    s.vy = 0;
}
