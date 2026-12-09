//! A settings file kept as its exact text, so saving changes only the values
//! the user edited: comments, order, spacing, unknown sections and line
//! endings stay as they were.

/// A settings file (`.conf`, `.cfg`).
///
/// Read the way `sim::cfg::Cfg` reads it: `[Section]` lines, `Key=Value`
/// lines, `;` or `#` comments, names matched without regard to case, the
/// first of a repeated key wins. Lines before any `[Section]` belong to the
/// section `""`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfDoc {
    /// Every line with its own ending (`"\r\n"`, `"\n"` or none for a last
    /// line without one).
    lines: Vec<String>,
}

/// What a line is, its ending left out.
enum Line<'a> {
    Section(&'a str),
    Key(&'a str, &'a str),
    Other,
}

fn body(line: &str) -> &str {
    line.trim_end_matches(['\r', '\n'])
}

fn ending(line: &str) -> &str {
    &line[body(line).len()..]
}

fn classify(line: &str) -> Line<'_> {
    let t = body(line).trim();
    if t.is_empty() || t.starts_with(';') || t.starts_with('#') {
        Line::Other
    } else if let Some(rest) = t.strip_prefix('[') {
        Line::Section(rest.trim_end_matches(']').trim())
    } else if let Some((k, v)) = t.split_once('=') {
        Line::Key(k.trim(), v.trim())
    } else {
        Line::Other
    }
}

impl ConfDoc {
    pub fn parse(text: &str) -> ConfDoc {
        ConfDoc {
            lines: text.split_inclusive('\n').map(str::to_owned).collect(),
        }
    }

    /// The file's text: exactly what was read, apart from values set since.
    pub fn text(&self) -> String {
        self.lines.concat()
    }

    /// Each line with the section it belongs to.
    fn scan(&self) -> impl Iterator<Item = (usize, &str, Line<'_>)> {
        let mut section = "";
        self.lines.iter().enumerate().map(move |(i, l)| {
            let c = classify(l);
            if let Line::Section(name) = c {
                section = name;
            }
            (i, section, c)
        })
    }

    /// Section names as first written, in file order (`""` first when keys
    /// come before any section).
    pub fn sections(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (_, section, line) in self.scan() {
            let named = match line {
                Line::Section(name) => Some(name),
                Line::Key(..) if section.is_empty() => Some(""),
                _ => None,
            };
            if let Some(name) = named {
                if !out.iter().any(|s| s.eq_ignore_ascii_case(name)) {
                    out.push(name.to_owned());
                }
            }
        }
        out
    }

    /// The keys of `section` as written, with their values, in file order
    /// (a repeated key only the first time).
    pub fn keys(&self, section: &str) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for (_, s, line) in self.scan() {
            if let Line::Key(k, v) = line {
                if s.eq_ignore_ascii_case(section)
                    && !out.iter().any(|(o, _)| o.eq_ignore_ascii_case(k))
                {
                    out.push((k.to_owned(), v.to_owned()));
                }
            }
        }
        out
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.find(section, key)
            .map(|i| match classify(&self.lines[i]) {
                Line::Key(_, v) => v,
                _ => unreachable!("find returns key lines"),
            })
    }

    /// The line of the first `key` in `section`.
    fn find(&self, section: &str, key: &str) -> Option<usize> {
        self.scan().find_map(|(i, s, line)| match line {
            Line::Key(k, _) if s.eq_ignore_ascii_case(section) && k.eq_ignore_ascii_case(key) => {
                Some(i)
            }
            _ => None,
        })
    }

    /// The file's line ending (from its first line that has one).
    fn eol(&self) -> String {
        self.lines
            .iter()
            .map(|l| ending(l))
            .find(|e| !e.is_empty())
            .unwrap_or("\n")
            .to_owned()
    }

    /// Give line `i` an ending if it is a last line without one.
    fn end_line(&mut self, i: usize, eol: &str) {
        if ending(&self.lines[i]).is_empty() {
            self.lines[i].push_str(eol);
        }
    }

    /// Set `key` of `section` to `value`. Only the value of the first such
    /// line changes (spacing and line ending kept); a missing key goes after
    /// the section's last key, a missing section at the end of the file.
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let eol = self.eol();
        if let Some(i) = self.find(section, key) {
            let line = &self.lines[i];
            let (b, end) = (body(line), ending(line));
            let (k, rest) = b.split_once('=').expect("key lines hold '='");
            let lead = &rest[..rest.len() - rest.trim_start().len()];
            let trail = &rest[rest.trim_end().len()..];
            self.lines[i] = format!("{k}={lead}{value}{trail}{end}");
            return;
        }
        // After the section's last key, or its header.
        let anchor = self.scan().filter_map(|(i, s, line)| match line {
            Line::Key(..) if s.eq_ignore_ascii_case(section) => Some(i),
            Line::Section(name) if name.eq_ignore_ascii_case(section) => Some(i),
            _ => None,
        });
        let anchor = anchor.last().or_else(|| {
            // Keys before any section: the file's very start.
            section.is_empty().then_some(usize::MAX)
        });
        let new = format!("{key}={value}");
        match anchor {
            Some(usize::MAX) => self.lines.insert(0, format!("{new}{eol}")),
            Some(i) => {
                let last = i + 1 == self.lines.len() && ending(&self.lines[i]).is_empty();
                self.end_line(i, &eol);
                let end = if last { "" } else { eol.as_str() };
                self.lines.insert(i + 1, format!("{new}{end}"));
            }
            None => {
                if let Some(i) = self.lines.len().checked_sub(1) {
                    self.end_line(i, &eol);
                    self.lines.push(eol.clone());
                }
                self.lines.push(format!("[{section}]{eol}"));
                self.lines.push(format!("{new}{eol}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVS: &str = include_str!("../../../../assets/ships/svs.conf");

    #[test]
    fn untouched_text_round_trips() {
        let t = "; top\r\n[Warbird]\r\nMaximumSpeed = 3250\r\n\r\n# c\r\n[Bomb]\r\nBombDamageLevel=7500\r\n";
        assert_eq!(ConfDoc::parse(t).text(), t);
        assert_eq!(ConfDoc::parse(SVS).text(), SVS);
    }

    #[test]
    fn set_changes_only_that_value() {
        let t = "; top\r\n[Warbird]\r\nMaximumSpeed = 3250\r\n\r\n# c\r\n[Bomb]\r\nBombDamageLevel=7500\r\n";
        let mut d = ConfDoc::parse(t);
        d.set("warbird", "maximumspeed", "4000");
        assert_eq!(d.text(), t.replace("3250", "4000"));
        assert_eq!(d.get("WARBIRD", "MaximumSpeed"), Some("4000"));
    }

    #[test]
    fn first_duplicate_wins() {
        let mut d = ConfDoc::parse("[A]\nK=1\nK=2\n");
        assert_eq!(d.get("a", "k"), Some("1"));
        d.set("a", "k", "7");
        assert_eq!(d.text(), "[A]\nK=7\nK=2\n");
        assert_eq!(d.keys("a"), vec![("K".to_string(), "7".to_string())]);
    }

    #[test]
    fn missing_key_and_section_are_added() {
        let mut d = ConfDoc::parse("[A]\nX=1\n[B]\nY=2\n");
        d.set("a", "Z", "5");
        assert_eq!(d.text(), "[A]\nX=1\nZ=5\n[B]\nY=2\n");
        d.set("C", "W", "9");
        assert!(d.text().ends_with("[C]\nW=9\n"), "{:?}", d.text());
        assert_eq!(d.get("c", "w"), Some("9"));
        // CRLF files get CRLF lines, and a last line without an ending too.
        let mut d = ConfDoc::parse("[A]\r\nX=1");
        d.set("A", "Y", "2");
        assert_eq!(d.text(), "[A]\r\nX=1\r\nY=2");
    }

    #[test]
    fn lines_before_any_section_are_kept() {
        let t = "Odd=1\n[A]\nK=2\n";
        let d = ConfDoc::parse(t);
        assert_eq!(d.text(), t);
        assert_eq!(d.sections(), vec!["".to_string(), "A".to_string()]);
        assert_eq!(d.get("", "odd"), Some("1"));
    }

    #[test]
    fn sections_and_keys_in_file_order() {
        let d = ConfDoc::parse(SVS);
        let s = d.sections();
        assert_eq!(s[0], "PrizeWeight");
        assert_eq!(s.len(), 40);
        let k = d.keys("Warbird");
        assert_eq!(k.len(), 84);
        assert_eq!(k[0].0, "SuperTime");
        // Comments and blank lines are not keys.
        let d = ConfDoc::parse("[A]\n; X=1\n#Y=2\n\nZ = 3 \n");
        assert_eq!(d.keys("A"), vec![("Z".to_string(), "3".to_string())]);
    }
}
