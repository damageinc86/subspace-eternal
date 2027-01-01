//! What a mode tells of its state from computer to computer, in bytes.

pub const NOBODY: u16 = u16::MAX;
const MOST_TEXT: usize = 120;

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.0.extend(v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i64) {
        self.0.extend((v as i32).to_le_bytes());
    }
    pub fn id(&mut self, v: Option<u16>) {
        self.u16(v.unwrap_or(NOBODY));
    }
    /// (The first letters only, if it is very long.)
    pub fn text(&mut self, t: &str) {
        let mut n = t.len().min(MOST_TEXT);
        while !t.is_char_boundary(n) {
            n -= 1;
        }
        self.u8(n as u8);
        self.0.extend(&t.as_bytes()[..n]);
    }
    pub fn bits(&mut self, v: &[bool]) {
        for part in v.chunks(8) {
            self.u8(part.iter().rev().fold(0, |a, &b| a << 1 | u8::from(b)));
        }
    }
}

pub struct Reader<'a> {
    pub left: &'a [u8],
    /// The host's ids as they are here.
    pub ids: &'a dyn Fn(u16) -> Option<u16>,
}

impl Reader<'_> {
    pub fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (a, b) = self.left.split_first_chunk::<N>()?;
        self.left = b;
        Some(*a)
    }
    pub fn u8(&mut self) -> Option<u8> {
        Some(self.take::<1>()?[0])
    }
    pub fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    pub fn i32(&mut self) -> Option<i64> {
        self.take().map(|b| i32::from_le_bytes(b).into())
    }
    /// Somebody, or nobody (also one who is gone here already).
    pub fn id(&mut self) -> Option<Option<u16>> {
        let v = self.u16()?;
        Some((v != NOBODY).then(|| (self.ids)(v)).flatten())
    }
    pub fn text(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        let (a, b) = self.left.split_at_checked(n)?;
        self.left = b;
        let t = std::str::from_utf8(a).ok()?;
        Some(t.chars().filter(|c| !c.is_control()).collect())
    }
    pub fn team(&mut self) -> Option<u16> {
        self.u8().filter(|&t| t < 2).map(u16::from)
    }
    pub fn bits(&mut self, n: usize) -> Option<Vec<bool>> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n.div_ceil(8) {
            let b = self.u8()?;
            out.extend((0..8).map(|k| b >> k & 1 == 1));
        }
        out.truncate(n);
        Some(out)
    }
}
