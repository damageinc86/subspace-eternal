//! Tests of the window with Zone Host's pages in it.

#[cfg(test)]
mod tests {
    use crate::app::{App, Hit, Page};
    use look::panel::{count, frame_of, page, question, rows, under, Input};
    use look::widgets::List;
    use zones::lan::testzone;

    /// Everything on every page fits, beside each other, and can be pressed
    /// where it is seen, in small windows and large ones.
    #[test]
    fn what_is_seen_can_be_pressed() {
        let base = testzone::folder("screens");
        testzone::build(&base);
        let bytes = zones::beacon::export(&base, "warzone night", &[]).unwrap();
        let file = base.join("x.beacon");
        std::fs::write(&file, bytes).unwrap();
        let mut a = App::new(base.join("data"), Vec::new());
        a.load(&file);
        for size in [(800.0, 600.0), (1024.0, 768.0), (1920.0, 1080.0)] {
            for p in [Page::Start, Page::Zone, Page::Bots] {
                a.page = p;
                let mut list = List::default();
                let mut seen = Vec::new();
                for _ in 0..20 {
                    let f = frame_of(&a, size);
                    let all = page(&a, &mut list, size);
                    for (i, d) in all.iter().enumerate() {
                        let r = d.rect;
                        assert!(
                            r.x >= f.x && r.x + r.w <= f.x + f.w && r.y + r.h <= f.y + f.h,
                            "{p:?} {size:?} {d:?}"
                        );
                        for e in &all[i + 1..] {
                            let e_end = e.rect.x + e.rect.w;
                            let over = r.x + 0.5 < e_end && e.rect.x + 0.5 < r.x + r.w;
                            let same_line = (r.y - e.rect.y).abs() < 1.0;
                            assert!(!(over && same_line), "{p:?} {size:?} {d:?} {e:?}");
                        }
                        if d.hit.is_some() {
                            let c = r.center();
                            assert_eq!(under(&a, &mut list, size, (c.x, c.y)), d.hit);
                            seen.push(d.hit);
                        }
                    }
                    list.wheel(3, count(&a, size), rows(&a, size));
                }
                let last = a.lines().iter().rev().find_map(|l| l.right.last()?.hit);
                assert!(last.is_none() || seen.contains(&last), "{p:?}: {last:?}");
            }
        }
        // A question is in front of the page.
        a.press(Hit::Stop);
        let size = (1024.0, 768.0);
        let (_, all) = question(&a, size).unwrap();
        let yes = all.iter().find(|d| d.hit == Some(Hit::Yes)).unwrap().rect;
        let mut list = List::default();
        let c = yes.center();
        assert_eq!(under(&a, &mut list, size, (c.x, c.y)), Some(Hit::Yes));
        a.update(Input {
            esc: true,
            ..Default::default()
        });
        assert!(question(&a, size).is_none());
    }
}
