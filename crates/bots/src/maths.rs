//! Whole-number maths for turning and aiming.
//!
//! Facings are in the ship's own units (`sim::ship::Ship::rotation`):
//! `0..40_000` per turn, 0 = up, growing clockwise.

/// One full turn in rotation units.
pub const FULL_TURN: i64 = 40_000;

/// Square root, rounded down.
pub fn isqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    // Newton's method from a guess above the root.
    let mut x = 1u128 << (128 - n.leading_zeros()).div_ceil(2);
    loop {
        let y = (x + n / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

/// `atan(2^-i)` in millionths of a rotation unit (CORDIC table).
const ATAN: [i128; 34] = [
    5000000000, 2951672353, 1559582608, 791668483, 397370486, 198878956, 99463746, 49734908,
    24867833, 12433964, 6216988, 3108495, 1554247, 777124, 388562, 194281, 97140, 48570, 24285,
    12143, 6071, 3036, 1518, 759, 379, 190, 95, 47, 24, 12, 6, 3, 1, 1,
];

/// The facing that points along `(dx, dy)` (screen coordinates: y grows
/// downward), rounded to the nearest rotation unit. `(0, 0)` gives 0.
pub fn direction_to(dx: i64, dy: i64) -> i64 {
    if dx == 0 && dy == 0 {
        return 0;
    }
    // Measured from "up" toward "right": x' = -dy, y' = dx.
    let (mut x, mut y) = (-(dy as i128) << 40, (dx as i128) << 40);
    // Bring the vector into the right half-plane first.
    let mut angle: i128 = 0;
    if x < 0 {
        // Rotate by 180 degrees.
        x = -x;
        y = -y;
        angle = (FULL_TURN as i128 / 2) * 1_000_000;
    }
    for (i, a) in ATAN.iter().enumerate() {
        let (nx, ny);
        if y > 0 {
            nx = x + (y >> i);
            ny = y - (x >> i);
            angle += a;
        } else {
            nx = x - (y >> i);
            ny = y + (x >> i);
            angle -= a;
        }
        x = nx;
        y = ny;
    }
    let units = (angle + 500_000).div_euclid(1_000_000) as i64;
    units.rem_euclid(FULL_TURN)
}

/// The shortest turn from facing `from` to facing `to`, in rotation
/// units: positive = clockwise. Always in `-20_000..=20_000`.
pub fn turn_steps(from: i64, to: i64) -> i64 {
    let d = (to - from).rem_euclid(FULL_TURN);
    if d > FULL_TURN / 2 {
        d - FULL_TURN
    } else {
        d
    }
}

/// Ticks until a shot fired now meets a target, or `None` if it never
/// can. `rel` is the target's position minus the shooter's, `rel_vel` the
/// target's velocity minus the shot's inherited velocity (both in position
/// units, per tick), `shot_speed` the shot's own speed in position units
/// per tick. Solves `|rel + rel_vel * t| = shot_speed * t` for the
/// smallest positive `t` (the same "lead" idea as MERVBot's and ASSS's
/// turrets, written in our own words).
pub fn lead_time(rel: (i64, i64), rel_vel: (i64, i64), shot_speed: i64) -> Option<i64> {
    if shot_speed <= 0 {
        return None;
    }
    let (rx, ry) = (rel.0 as i128, rel.1 as i128);
    let (vx, vy) = (rel_vel.0 as i128, rel_vel.1 as i128);
    let s = shot_speed as i128;
    // a t^2 + b t + c = 0
    let a = vx * vx + vy * vy - s * s;
    let b = 2 * (rx * vx + ry * vy);
    let c = rx * rx + ry * ry;
    if c == 0 {
        return Some(0);
    }
    if a == 0 {
        // Linear: b t + c = 0.
        if b >= 0 {
            return None;
        }
        return Some(((-c) / b) as i64);
    }
    let disc = b * b - 4 * a * c;
    if disc < 0 {
        return None;
    }
    let root = isqrt(disc as u128) as i128;
    let t1 = (-b - root) / (2 * a);
    let t2 = (-b + root) / (2 * a);
    let best = [t1, t2].into_iter().filter(|t| *t > 0).min()?;
    i64::try_from(best).ok()
}

/// The true distance, as blasts reach.
pub fn round(dx: i64, dy: i64) -> i64 {
    ((dx * dx + dy * dy) as f64).sqrt() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_distances() {
        assert_eq!(round(-3000, 4000), 5000);
        assert_eq!(round(0, 7), 7);
        assert_eq!(round(1000, 1000), 1414);
    }
    use sim::trig::scaled;

    #[test]
    fn isqrt_floors() {
        assert_eq!(isqrt(0), 0);
        assert_eq!(isqrt(1), 1);
        assert_eq!(isqrt(99), 9);
        assert_eq!(isqrt(100), 10);
        let big = u64::MAX as u128 * 4;
        let r = isqrt(big);
        assert!(r * r <= big && (r + 1) * (r + 1) > big);
    }

    #[test]
    fn direction_to_compass_points() {
        assert_eq!(direction_to(0, -5), 0);
        assert_eq!(direction_to(5, 0), 10_000);
        assert_eq!(direction_to(0, 5), 20_000);
        assert_eq!(direction_to(-5, 0), 30_000);
        assert_eq!(direction_to(5, -5), 5_000);
        assert_eq!(direction_to(-5, -5), 35_000);
    }

    #[test]
    fn direction_to_matches_ship_headings() {
        for d in 0..40u32 {
            let (x, y) = scaled(d, 10_000);
            let r = direction_to(x, y);
            assert!((r - d as i64 * 1000).abs() <= 1, "d {d}: {r}");
        }
    }

    #[test]
    fn turn_steps_shortest_way() {
        assert_eq!(turn_steps(39_000, 1_000), 2_000);
        assert_eq!(turn_steps(1_000, 39_000), -2_000);
        assert_eq!(turn_steps(0, 20_000).abs(), 20_000);
        assert_eq!(turn_steps(5_000, 5_000), 0);
    }

    #[test]
    fn lead_time_cases() {
        assert_eq!(lead_time((1000, 0), (0, 0), 10), Some(100));
        // Target running away faster than the shot: never meets.
        assert_eq!(lead_time((1000, 0), (20, 0), 10), None);
        assert_eq!(lead_time((1000, 0), (0, 0), 0), None);
        assert_eq!(lead_time((1000, 0), (0, 0), -10), None);
        // Crossing target: meets later than a still one would.
        let t = lead_time((1000, 0), (0, 5), 10).unwrap();
        assert!(t > 100 && t < 120, "{t}");
        // Same speed as the shot, coming closer: the linear case.
        assert_eq!(lead_time((1000, 0), (-10, 0), 10), Some(50));
    }
}
