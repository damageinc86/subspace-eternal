//! Historical offline Sniper mechanics, opt-in through [Sniper] Enabled=1.
//! The seed and interleaving with other original RNG calls are not recovered.
#[derive(Clone, Copy, Debug)]
pub struct SniperRng(pub u32);
impl SniperRng {
    pub fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(214013).wrapping_add(2531011);
        (self.0 >> 16) & 0x7fff
    }
    /// Weapon levels are zero-based in Eternal.
    pub fn bullet_damage(&mut self, level: u8, modulus: i32) -> i64 {
        let modulus = modulus.max(1) as u64;
        ((self.next() as u64 * 1000) % modulus) as i64 * (i64::from(level) + 1)
    }
}
/// Integer radial damage using a caller-selected radius and peak.
pub fn bomb_damage(peak: i64, radius: i64, dx: i64, dy: i64) -> i64 {
    if radius <= 0 || peak <= 0 { return 0; }
    let dx = i128::from(dx);
    let dy = i128::from(dy);
    let distance = crate::isqrt((dx * dx + dy * dy) as u128) as i64 / crate::UNITS_PER_PIXEL;
    peak * (radius - distance).max(0) / radius
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_rng() {
        let mut r = SniperRng(1);
        assert_eq!([r.next(), r.next(), r.next()], [41, 18467, 6334]);
        assert_eq!(SniperRng(1).bullet_damage(0, 220000), 41000);
        assert_eq!(SniperRng(1).bullet_damage(2, 220000), 123000);
    }
    #[test]
    fn radial_damage() {
        assert_eq!(bomb_damage(1000000, 80, 0, 0), 1000000);
        assert_eq!(bomb_damage(1000000, 80, 40000, 0), 500000);
        assert_eq!(bomb_damage(1000000, 80, 80000, 0), 0);
        assert_eq!(bomb_damage(1000000, 80, 60000, 80000), 0);
    }
}
