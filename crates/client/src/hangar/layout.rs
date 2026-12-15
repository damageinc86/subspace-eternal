//! The hangar's layout file (`layout.txt`): the picture's size, the deck
//! outline the ship flies inside, the parking spots and the stations, all
//! in the picture's own pixels. A `hangar` folder next to the program may
//! hold the owner's own `layout.txt` (with a repainted picture).
//!
//! ```text
//! size 1920 1080
//! deck 512,402 1350,402 1350,1018 512,1018     # the flyable floor
//! spot 0 620 560 10 1        # ship, centre x y, facing 0-39, scale
//! station "Engineering" 450 180 250 340 580 540   # area x y w h, sign x y
//! backdrop "backdrop.png" 50   # under the stars, fills the window, brightness %
//! anim "neptune" 250 230 2 45 7.5   # folder, centre x y, scale, opacity %, frames/s
//! pixel 3                    # picture pixels to an art pixel (pixel art)
//! block 495 270 120 114      # something solid on the deck: x y w h
//! frames "animation.png" 640 360   # the picture animated: sheet, frame w h
//! durations 70 80 70         # each frame's time, milliseconds
//! ```
//!
//! `backdrop` and `anim` pictures are read from the `hangar` folder next to
//! the program (an `anim` folder holds its frames as PNGs, in name order);
//! missing ones are simply not drawn.

/// Everything in the layout file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// The picture's size in its own pixels.
    pub size: (i32, i32),
    /// The flyable floor's outline (a polygon, picture pixels).
    pub deck: Vec<(i32, i32)>,
    pub spots: Vec<Spot>,
    pub stations: Vec<Station>,
    pub backdrop: Option<Backdrop>,
    pub anims: Vec<Anim>,
    /// Picture pixels to one art pixel: pixel art is scaled to the window
    /// in whole art pixels (1 = an ordinary picture).
    pub pixel: u32,
    /// Solid things on the deck (x, y, w, h).
    pub blocks: Vec<(i32, i32, i32, i32)>,
    /// The picture animated (a sheet of frames).
    pub frames: Option<Frames>,
}

/// The hangar picture as an animation: a sheet of equal frames, read left
/// to right then top to bottom, each shown for its own time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frames {
    pub file: String,
    pub w: u32,
    pub h: u32,
    /// Milliseconds per frame (as many as there are frames).
    pub durations: Vec<u32>,
}

/// A picture under the starfield, filling the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backdrop {
    pub file: String,
    /// Brightness, 0-100 (always solid: owner, 2026-12-01).
    pub brightness: u32,
}

/// An animation in the scene (behind the hangar picture, over the stars).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anim {
    /// Folder in `hangar/` holding the frames.
    pub folder: String,
    /// Centre, picture pixels.
    pub x: i32,
    pub y: i32,
    pub scale: u32,
    /// 0-100.
    pub opacity: u32,
    /// Frames a second, in thousandths (7500 = 7.5 a second).
    pub fps_milli: u32,
}

/// A parking spot: a ship's centre and facing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    /// Index in `ShipKind::ALL` (0 Warbird ... 8 Nightwasp).
    pub ship: usize,
    pub x: i32,
    pub y: i32,
    /// Facing, 0-39 (0 = up the picture, clockwise).
    pub frame: u32,
    pub scale: u32,
}

/// A station: its name, the area the mouse finds it in, and where its
/// label sits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Station {
    pub name: String,
    pub area: (i32, i32, i32, i32),
    pub sign: (i32, i32),
}

/// Read a layout file; the first bad line is reported.
pub fn parse(text: &str) -> Result<Layout, String> {
    let mut l = Layout {
        size: (1920, 1080),
        pixel: 1,
        ..Default::default()
    };
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let err = |what: &str| format!("layout line {}: {what}: {raw}", n + 1);
        let (name, rest) = match (line.find('"'), line.rfind('"')) {
            (Some(a), Some(b)) if b > a => (
                Some(line[a + 1..b].to_owned()),
                format!("{} {}", &line[..a], &line[b + 1..]),
            ),
            _ => (None, line.to_owned()),
        };
        let words: Vec<&str> = rest.split_whitespace().collect();
        let num = |i: usize| -> Result<i32, String> {
            words
                .get(i)
                .and_then(|w| w.parse().ok())
                .ok_or_else(|| err("expected a number"))
        };
        let point = |w: &str| -> Result<(i32, i32), String> {
            let (x, y) = w.split_once(',').ok_or_else(|| err("expected x,y"))?;
            Ok((
                x.parse().map_err(|_| err("bad x"))?,
                y.parse().map_err(|_| err("bad y"))?,
            ))
        };
        match words.first().copied() {
            Some("size") => l.size = (num(1)?.max(1), num(2)?.max(1)),
            Some("deck") => {
                l.deck = words[1..]
                    .iter()
                    .map(|w| point(w))
                    .collect::<Result<_, _>>()?;
                if l.deck.len() < 3 {
                    return Err(err("the deck needs at least 3 points"));
                }
            }
            Some("spot") => {
                let frame = num(4)?;
                if !(0..40).contains(&frame) {
                    return Err(err("facing must be 0-39"));
                }
                l.spots.push(Spot {
                    ship: num(1)?.clamp(0, 8) as usize,
                    x: num(2)?,
                    y: num(3)?,
                    frame: frame as u32,
                    scale: num(5).unwrap_or(1).clamp(1, 4) as u32,
                })
            }
            Some("station") => l.stations.push(Station {
                name: name.ok_or_else(|| err("station needs a \"name\""))?,
                area: (num(1)?, num(2)?, num(3)?, num(4)?),
                sign: (num(5)?, num(6)?),
            }),
            Some("backdrop") => {
                let brightness = num(1)?;
                if !(0..=100).contains(&brightness) {
                    return Err(err("brightness must be 0-100"));
                }
                l.backdrop = Some(Backdrop {
                    file: name.ok_or_else(|| err("backdrop needs a \"file\""))?,
                    brightness: brightness as u32,
                });
            }
            Some("anim") => {
                let folder = name.ok_or_else(|| err("anim needs a \"folder\""))?;
                let opacity = num(4)?;
                if !(0..=100).contains(&opacity) {
                    return Err(err("opacity must be 0-100"));
                }
                let fps: f64 = words
                    .get(5)
                    .and_then(|w| w.parse().ok())
                    .filter(|f: &f64| f.is_finite())
                    .ok_or_else(|| err("expected frames a second, e.g. 7.5"))?;
                let fps_milli = (fps * 1000.0).round();
                if fps_milli < 1.0 {
                    return Err(err("frames a second must be above 0"));
                }
                l.anims.push(Anim {
                    folder,
                    x: num(1)?,
                    y: num(2)?,
                    scale: num(3)?.clamp(1, 8) as u32,
                    opacity: opacity as u32,
                    fps_milli: fps_milli.min(1_000_000.0) as u32,
                });
            }
            Some("pixel") => {
                let p = num(1)?;
                if !(1..=16).contains(&p) {
                    return Err(err("pixel must be 1-16"));
                }
                l.pixel = p as u32;
            }
            Some("block") => l.blocks.push((num(1)?, num(2)?, num(3)?, num(4)?)),
            Some("frames") => {
                let (w, h) = (num(1)?, num(2)?);
                if w < 1 || h < 1 {
                    return Err(err("frame size must be above 0"));
                }
                l.frames = Some(Frames {
                    file: name.ok_or_else(|| err("frames needs a \"file\""))?,
                    w: w as u32,
                    h: h as u32,
                    durations: Vec::new(),
                });
            }
            Some("durations") => {
                let Some(f) = l.frames.as_mut() else {
                    return Err(err("durations come after frames"));
                };
                f.durations = words[1..]
                    .iter()
                    .map(|w| w.parse::<u32>().map_err(|_| err("bad duration")))
                    .collect::<Result<_, _>>()?;
            }
            _ => return Err(err("unknown item")),
        }
    }
    Ok(l)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
# comment
size 1920 1080
deck 512,402 1350,402 1350,1018 512,1018
spot 0 620 560 10 1
spot 8 930 945 0 1
station "Engineering" 450 180 250 340 580 540
"#;

    #[test]
    fn the_planet_and_nebula_turn_15_percent_slower() {
        // Owner, 2026-12-09: 7.5 and 6.4 frames a second, 15 % slower.
        let l = parse(include_str!("../../../../assets/hangar/layout.txt")).unwrap();
        let fps: Vec<(&str, u32)> = l
            .anims
            .iter()
            .map(|a| (a.folder.as_str(), a.fps_milli))
            .collect();
        assert_eq!(fps, [("neptune", 6375), ("nebula", 5440)]);
    }

    #[test]
    fn parses_backdrop_and_animations() {
        let l = parse("backdrop \"space.png\" 90\nanim \"neptune\" 250 230 2 55 7.5\n").unwrap();
        assert_eq!(
            l.backdrop,
            Some(Backdrop {
                file: "space.png".into(),
                brightness: 90
            })
        );
        assert_eq!(
            l.anims,
            vec![Anim {
                folder: "neptune".into(),
                x: 250,
                y: 230,
                scale: 2,
                opacity: 55,
                fps_milli: 7500
            }]
        );
        assert!(parse("backdrop \"a.png\" 120").is_err(), "brightness 0-100");
        assert!(parse("anim neptune 1 2 3 4 5").is_err(), "folder in quotes");
        assert!(parse("anim \"n\" 1 2 3 40 0").is_err(), "fps above 0");
        assert_eq!(
            parse("anim \"n\" 1 2 3 40 8").unwrap().anims[0].fps_milli,
            8000
        );
        assert!(parse("anim \"n\" 1 2 3 40 fast").is_err());
    }

    #[test]
    fn parses_each_kind() {
        let l = parse(SAMPLE).unwrap();
        assert_eq!(l.size, (1920, 1080));
        assert_eq!(
            l.deck,
            vec![(512, 402), (1350, 402), (1350, 1018), (512, 1018)]
        );
        assert_eq!(
            l.spots[0],
            Spot {
                ship: 0,
                x: 620,
                y: 560,
                frame: 10,
                scale: 1
            }
        );
        assert_eq!(l.spots[1].ship, 8);
        assert_eq!(l.stations[0].name, "Engineering");
        assert_eq!(l.stations[0].area, (450, 180, 250, 340));
        assert_eq!(l.stations[0].sign, (580, 540));
    }

    #[test]
    fn parses_pixel_blocks_and_frames() {
        let l = parse(
            "pixel 3\nblock 10 20 30 40\nframes \"animation.png\" 640 360\ndurations 70 80 70\n",
        )
        .unwrap();
        assert_eq!(l.pixel, 3);
        assert_eq!(l.blocks, vec![(10, 20, 30, 40)]);
        assert_eq!(
            l.frames,
            Some(Frames {
                file: "animation.png".into(),
                w: 640,
                h: 360,
                durations: vec![70, 80, 70],
            })
        );
        assert_eq!(parse("").unwrap().pixel, 1, "one picture pixel by default");
        assert!(parse("pixel 0").is_err());
        assert!(parse("block 1 2 3").is_err());
        assert!(parse("durations 70").is_err(), "durations after frames");
    }

    #[test]
    fn built_in_hangar_is_the_animated_hangar_18() {
        let l = parse(include_str!("../../../../assets/hangar/layout.txt")).unwrap();
        assert_eq!(l.size, (1920, 1080));
        assert_eq!(l.pixel, 3);
        let f = l.frames.as_ref().unwrap();
        assert_eq!((f.w, f.h), (640, 360));
        // 60 frames looping in 5 seconds (the art pack's timing).
        assert_eq!(f.durations.len(), 60);
        assert_eq!(f.durations.iter().sum::<u32>(), 5000);
    }

    #[test]
    fn rejects_unknown_word() {
        assert!(parse("runway 1,2").unwrap_err().contains("line 1"));
        assert!(parse("deck 1,2 3,4").unwrap_err().contains("at least 3"));
        assert!(parse("spot 0 1 2 50 1").unwrap_err().contains("facing"));
    }

    #[test]
    fn built_in_layout_has_every_ship_and_four_stations() {
        let l = parse(include_str!("../../../../assets/hangar/layout.txt")).unwrap();
        let mut ships: Vec<usize> = l.spots.iter().map(|s| s.ship).collect();
        ships.sort();
        assert_eq!(ships, (0..9).collect::<Vec<_>>());
        let names: Vec<&str> = l.stations.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Engineering",
                "Data Terminal",
                "Storage Depot",
                "Deployment"
            ]
        );
        assert!(l.deck.len() >= 3);
    }
}
