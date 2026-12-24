//! Player names as a zone uses them.

/// Longest name, in letters (Continuum's limit).
pub const LONGEST: usize = 23;

/// `name` with only what the game's font has, no colons (they mark private
/// messages), single spaces, and at most [`LONGEST`] letters. May be empty.
pub fn clean(name: &str) -> String {
    let kept: String = name
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| (' '..='~').contains(c) && *c != ':')
        .collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let mut out = words.join(" ");
    out.truncate(LONGEST);
    out.trim_end().to_owned()
}

/// A clean name nobody in `taken` has: "Dave", else "Dave (2)", ...
pub fn unique(name: &str, taken: &[&str]) -> String {
    let clean = clean(name);
    let base = if clean.is_empty() { "Player" } else { &clean };
    let free = |n: &str| !taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    if free(base) {
        return base.to_owned();
    }
    let mut n = 2;
    loop {
        let end = format!(" ({n})");
        let mut start = base.to_owned();
        start.truncate(LONGEST - end.len());
        let try_ = format!("{}{end}", start.trim_end());
        if free(&try_) {
            return try_;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean("  Big\t Dave:  the\n3rd "), "Big Dave the 3rd");
        assert_eq!(clean("Žoë"), "o");
        assert_eq!(clean(":::"), "");
        assert_eq!(clean(&"ab ".repeat(30)).len(), LONGEST);
    }

    #[test]
    fn names_are_unique() {
        assert_eq!(unique("Dave", &[]), "Dave");
        assert_eq!(unique("dave", &["Dave"]), "dave (2)");
        assert_eq!(unique("Dave", &["Dave", "Dave (2)"]), "Dave (3)");
        assert_eq!(unique("\u{7}", &["player"]), "Player (2)");
        let long = "x".repeat(40);
        let first = unique(&long, &[]);
        let second = unique(&long, &[&first]);
        assert!(second.len() <= LONGEST && second.ends_with(" (2)"));
    }
}
