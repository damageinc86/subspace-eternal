//! Sound effects: the Continuum sound set (`.wa2` = plain WAV), built in.
//!
//! A `sound` or `sounds` folder next to the program (any capitalisation,
//! `.wa2` or `.wav`) overrides single sounds, like ship packs do for
//! pictures.
//!
//! Safety: the audio library stops the whole game if it is handed a file
//! it cannot read, so every file is first checked and converted here to the
//! simplest form (16-bit, stereo, 44 100 Hz, which is what the library plays
//! internally anyway). A file that is not a plain PCM WAV is ignored and the
//! built-in sound is used instead. With no sound device the game simply
//! runs silently (the library opens the device on its own thread).

use macroquad::audio::{
    load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound,
};
use rodio::{buffer::SamplesBuffer, OutputStream, OutputStreamHandle, Sink, Source};
use std::path::PathBuf;

/// Every original sound, by file name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sfx {
    Alarm,
    Antiwarp,
    ArenaEnter,
    BallBounce,
    Bomb1,
    Bomb2,
    Bomb3,
    Bomb4,
    Bong1,
    Bong10,
    Bong11,
    Bong12,
    Bong13,
    Bong14,
    Bong15,
    Bong16,
    Bong17,
    Bong18,
    Bong19,
    Bong2,
    Bong20,
    Bong21,
    Bong22,
    Bong23,
    Bong24,
    Bong25,
    Bong26,
    Bong3,
    Bong4,
    Bong5,
    Bong6,
    Bong7,
    Bong8,
    Bong9,
    Bounce,
    Burst,
    Catch,
    Cloak,
    Decoy,
    Ebomb1,
    Ebomb2,
    Ebomb3,
    Ebomb4,
    EbombEx,
    Explode0,
    Explode1,
    Explode2,
    Flag,
    Goal,
    Gun1,
    Gun2,
    Gun3,
    Gun4,
    Hum,
    Mine1,
    Mine2,
    Mine3,
    Mine4,
    MultiOff,
    MultiOn,
    Off,
    Prize,
    Repel,
    Reverse,
    Rocket1,
    Rocket2,
    Stealth,
    Thor,
    Throw,
    Thrust,
    Victory,
    VictoryLong,
    Wall,
    Warp,
    WarpPoint,
    XRadar,
}

macro_rules! sounds {
    ($($sfx:ident => $file:literal),* $(,)?) => {
        impl Sfx {
            pub const ALL: &'static [Sfx] = &[$(Sfx::$sfx),*];

            /// Original file name, e.g. `thrust.wa2`.
            pub fn file_name(self) -> &'static str {
                match self { $(Sfx::$sfx => $file),* }
            }

            /// File name without its extension, e.g. `thrust` (used by
            /// `?sound NAME` and to find replacements).
            pub fn stem(self) -> &'static str {
                let f = self.file_name();
                &f[..f.rfind('.').unwrap_or(f.len())]
            }

            fn built_in(self) -> &'static [u8] {
                match self {
                    $(Sfx::$sfx => include_bytes!(concat!("../../../assets/sounds/", $file))),*
                }
            }
        }
    };
}

sounds! {
    Alarm => "alarm.wa2",
    Antiwarp => "antiwarp.wa2",
    ArenaEnter => "arena-enter.wav",
    BallBounce => "ballbnc.wa2",
    Bomb1 => "bomb1.wa2",
    Bomb2 => "bomb2.wa2",
    Bomb3 => "bomb3.wa2",
    Bomb4 => "bomb4.wa2",
    Bong1 => "bong1.wa2",
    Bong10 => "bong10.wa2",
    Bong11 => "bong11.wa2",
    Bong12 => "bong12.wa2",
    Bong13 => "bong13.wa2",
    Bong14 => "bong14.wa2",
    Bong15 => "bong15.wa2",
    Bong16 => "bong16.wa2",
    Bong17 => "bong17.wa2",
    Bong18 => "bong18.wa2",
    Bong19 => "bong19.wa2",
    Bong2 => "bong2.wa2",
    Bong20 => "bong20.wa2",
    Bong21 => "bong21.wa2",
    Bong22 => "bong22.wa2",
    Bong23 => "bong23.wa2",
    Bong24 => "bong24.wa2",
    Bong25 => "bong25.wa2",
    Bong26 => "bong26.wa2",
    Bong3 => "bong3.wa2",
    Bong4 => "bong4.wa2",
    Bong5 => "bong5.wa2",
    Bong6 => "bong6.wa2",
    Bong7 => "bong7.wa2",
    Bong8 => "bong8.wa2",
    Bong9 => "bong9.wa2",
    Bounce => "bounce.wa2",
    Burst => "burst.wa2",
    Catch => "catch.wa2",
    Cloak => "cloak.wa2",
    Decoy => "decoy.wa2",
    Ebomb1 => "ebomb1.wa2",
    Ebomb2 => "ebomb2.wa2",
    Ebomb3 => "ebomb3.wa2",
    Ebomb4 => "ebomb4.wa2",
    EbombEx => "ebombex.wa2",
    Explode0 => "explode0.wa2",
    Explode1 => "explode1.wa2",
    Explode2 => "explode2.wa2",
    Flag => "flag.wa2",
    Goal => "goal.wa2",
    Gun1 => "gun1.wa2",
    Gun2 => "gun2.wa2",
    Gun3 => "gun3.wa2",
    Gun4 => "gun4.wa2",
    Hum => "hum.wa2",
    Mine1 => "mine1.wa2",
    Mine2 => "mine2.wa2",
    Mine3 => "mine3.wa2",
    Mine4 => "mine4.wa2",
    MultiOff => "multioff.wa2",
    MultiOn => "multion.wa2",
    Off => "off.wa2",
    Prize => "prize.wa2",
    Repel => "repel.wa2",
    Reverse => "rev.wa2",
    Rocket1 => "rocket1.wa2",
    Rocket2 => "rocket2.wa2",
    Stealth => "stealth.wa2",
    Thor => "thor.wa2",
    Throw => "throw.wa2",
    Thrust => "thrust.wa2",
    Victory => "victory.wa2",
    VictoryLong => "victoryl.wa2",
    Wall => "wall.wa2",
    Warp => "warp.wa2",
    WarpPoint => "warppnt.wa2",
    XRadar => "xradar.wa2",
}

/// Decoded sound samples.
#[derive(Debug, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    /// Interleaved 16-bit samples.
    pub samples: Vec<i16>,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// Read a plain PCM WAV (8-bit unsigned or 16-bit signed, mono or stereo,
/// any rate). Returns `None` for anything else or a damaged file. A data
/// chunk that claims more bytes than the file holds is cut to what is
/// there (old tools often wrote wrong lengths).
pub fn decode_wav(b: &[u8]) -> Option<Pcm> {
    if b.get(0..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut i = 12;
    let mut format: Option<(u16, u16, u32, u16)> = None;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32_at(b, i + 4)? as usize;
        let body = i + 8;
        if id == b"fmt " {
            format = Some((
                u16_at(b, body)?,
                u16_at(b, body + 2)?,
                u32_at(b, body + 4)?,
                u16_at(b, body + 14)?,
            ));
        } else if id == b"data" {
            let (tag, channels, rate, bits) = format?;
            if tag != 1 || !(1..=2).contains(&channels) || !(4000..=96_000).contains(&rate) {
                return None;
            }
            let data = &b[body..(body + len).min(b.len())];
            let samples: Vec<i16> = match bits {
                8 => data.iter().map(|&s| (s as i16 - 128) << 8).collect(),
                16 => data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| i16::from_le_bytes(*c))
                    .collect(),
                _ => return None,
            };
            if samples.len() < channels as usize {
                return None;
            }
            return Some(Pcm {
                rate,
                channels,
                samples,
            });
        }
        // Chunks are padded to an even length.
        i = body.checked_add(len)?.checked_add(len & 1)?;
    }
    None
}

/// Output rate of the audio library.
const OUT_RATE: u32 = 44_100;

/// Re-encode as a 16-bit stereo 44 100 Hz WAV using linear interpolation.
/// Preserve duration and channel separation while reducing sample-and-hold
/// artifacts in the original low-rate effects. The final sample is held
/// rather than interpolating into silence.
pub fn encode_wav(pcm: &Pcm) -> Vec<u8> {
    let ch = pcm.channels as usize;
    let frames_in = pcm.samples.len() / ch;
    let frames_out = (frames_in as u64 * OUT_RATE as u64 / pcm.rate as u64) as usize;
    let mut out = Vec::with_capacity(44 + frames_out * 4);
    let data_len = (frames_out * 4) as u32;
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    out.extend_from_slice(&OUT_RATE.to_le_bytes());
    out.extend_from_slice(&(OUT_RATE * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for f in 0..frames_out {
        let position = f as u64 * pcm.rate as u64;
        let src = (position / OUT_RATE as u64) as usize;
        let next = (src + 1).min(frames_in - 1);
        let fraction = (position % OUT_RATE as u64) as i64;
        let interpolate = |channel: usize| {
            let a = i64::from(pcm.samples[src * ch + channel]);
            let b = i64::from(pcm.samples[next * ch + channel]);
            ((a * (i64::from(OUT_RATE) - fraction) + b * fraction) / i64::from(OUT_RATE)) as i16
        };
        let left = interpolate(0);
        let right = interpolate(ch - 1);
        out.extend_from_slice(&left.to_le_bytes());
        out.extend_from_slice(&right.to_le_bytes());
    }
    out
}

/// Folders searched for replacement sounds.
fn sound_folders() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            bases.push(dir.to_path_buf());
        }
    }
    bases.push(PathBuf::from("."));
    bases
        .iter()
        .flat_map(|b| [b.join("sound"), b.join("sounds")])
        .collect()
}

/// A replacement file for `sfx`, if one exists and can be read.
fn replacement(folders: &[PathBuf], sfx: Sfx) -> Option<Pcm> {
    let stem = sfx.stem().to_lowercase();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name == format!("{stem}.wa2") || name == format!("{stem}.wav") {
                if let Some(pcm) = std::fs::read(entry.path())
                    .ok()
                    .and_then(|b| decode_wav(&b))
                {
                    return Some(pcm);
                }
            }
        }
    }
    None
}

/// Independent playback backend. Keep the stream alive for the game session.
struct NativeAudio {
    handle: OutputStreamHandle,
    loops: Vec<(Sfx, Sink)>,
    pcm: Vec<(Sfx, Pcm)>,
    _stream: OutputStream,
}

impl NativeAudio {
    fn open() -> Result<Self, rodio::StreamError> {
        let (stream, handle) = OutputStream::try_default()?;
        Ok(Self {
            handle,
            loops: Vec::new(),
            pcm: Vec::new(),
            _stream: stream,
        })
    }

    fn sink(&self, sfx: Sfx, volume: f32, looped: bool) -> Option<Sink> {
        let (_, pcm) = self.pcm.iter().find(|(id, _)| *id == sfx)?;
        let sink = Sink::try_new(&self.handle).ok()?;
        let source = SamplesBuffer::new(pcm.channels, pcm.rate, pcm.samples.clone());
        sink.set_volume(volume);
        if looped {
            sink.append(source.repeat_infinite());
        } else {
            sink.append(source);
        }
        Some(sink)
    }

    fn hold(&mut self, sfx: Sfx, on: bool, volume: f32) {
        let existing = self.loops.iter().position(|(id, _)| *id == sfx);
        match (on, existing) {
            (true, None) => {
                if let Some(sink) = self.sink(sfx, volume, true) {
                    self.loops.push((sfx, sink));
                }
            }
            (false, Some(i)) => self.loops.swap_remove(i).1.stop(),
            _ => {}
        }
    }
}

/// The loaded sounds.
pub struct Sounds {
    native: Option<NativeAudio>,
    loaded: Vec<(Sfx, Sound)>,
    /// Sounds currently playing in a loop.
    looping: Vec<Sfx>,
    trace_audio: bool,
    /// 0.0 to 1.0.
    pub volume: f32,
}

impl Sounds {
    /// Load every sound; with `mute` (Settings > Audio) none at all.
    pub async fn load(mute: bool) -> Self {
        // Developer option SSR_NO_SOUND: load nothing.
        let enabled = !mute && std::env::var("SSR_NO_SOUND").is_err();
        let mut loaded = Vec::new();
        let mut native = None;
        if enabled {
            if std::env::var_os("SSR_AUDIO_LEGACY").is_none() {
                match NativeAudio::open() {
                    Ok(audio) => native = Some(audio),
                    Err(err) => eprintln!("Native audio unavailable; using legacy audio: {err}"),
                }
            }
            let folders = sound_folders();
            for &sfx in Sfx::ALL {
                let pcm = replacement(&folders, sfx).or_else(|| decode_wav(sfx.built_in()));
                let Some(mut pcm) = pcm else { continue };
                let channels = usize::from(pcm.channels);
                pcm.samples
                    .truncate(pcm.samples.len() / channels * channels);
                if let Some(audio) = &mut native {
                    audio.pcm.push((sfx, pcm));
                    continue;
                }
                if let Ok(sound) = load_sound_from_bytes(&encode_wav(&pcm)).await {
                    loaded.push((sfx, sound));
                }
            }
        }
        Self {
            native,
            loaded,
            looping: Vec::new(),
            trace_audio: std::env::var_os("SSR_PERF_AUDIO").is_some(),
            volume: 1.0,
        }
    }

    /// Settings > Audio > Volume (0.0-1.0), also for loops already playing.
    pub fn set_volume(&mut self, volume: f32) {
        if (volume - self.volume).abs() < f32::EPSILON {
            return;
        }
        self.volume = volume;
        if let Some(audio) = &self.native {
            for (_, sink) in &audio.loops {
                sink.set_volume(volume);
            }
            return;
        }
        for sfx in &self.looping {
            if let Some(sound) = self.get(*sfx) {
                set_sound_volume(sound, volume);
            }
        }
    }

    fn get(&self, sfx: Sfx) -> Option<&Sound> {
        self.loaded.iter().find(|(s, _)| *s == sfx).map(|(_, s)| s)
    }

    /// Keep `sfx` playing in a loop while `on` is true; it stops as soon
    /// as `on` is false. Call every frame.
    pub fn hold(&mut self, sfx: Sfx, on: bool) {
        if let Some(audio) = &mut self.native {
            audio.hold(sfx, on, self.volume);
            return;
        }
        let playing = self.looping.contains(&sfx);
        if on == playing {
            return;
        }
        let Some(sound) = self.get(sfx) else { return };
        if self.trace_audio {
            eprintln!("perf audio loop_begin sfx={sfx:?} on={on}");
        }
        if on {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: true,
                    volume: self.volume,
                },
            );
            self.looping.push(sfx);
        } else {
            stop_sound(sound);
            self.looping.retain(|s| *s != sfx);
        }
        if self.trace_audio {
            eprintln!("perf audio loop_done sfx={sfx:?} on={on}");
        }
    }

    /// Play once.
    pub fn play(&self, sfx: Sfx) {
        self.play_at(sfx, 1.0);
    }

    /// Play once at `volume` (0.0-1.0, e.g. quieter for far away).
    pub fn play_at(&self, sfx: Sfx, volume: f32) {
        if volume <= 0.0 || self.volume <= 0.0 {
            return;
        }
        if let Some(audio) = &self.native {
            if self.trace_audio {
                eprintln!("perf native audio play_begin sfx={sfx:?}");
            }
            if let Some(sink) = audio.sink(sfx, self.volume * volume.min(1.0), false) {
                sink.detach();
            }
            if self.trace_audio {
                eprintln!("perf native audio play_done sfx={sfx:?}");
            }
            return;
        }
        if let Some(sound) = self.get(sfx) {
            if self.trace_audio {
                eprintln!("perf audio play_begin sfx={sfx:?}");
            }
            play_sound(
                sound,
                PlaySoundParams {
                    looped: false,
                    volume: self.volume * volume.min(1.0),
                },
            );
            if self.trace_audio {
                eprintln!("perf audio play_done sfx={sfx:?}");
            }
        }
    }
}

/// Which engine loop should be playing (owner, 2026-11-28, from playing
/// Continuum): while thrusting in either direction the engine sound `rev`
/// loops; while the afterburner key is held, `thrust` loops instead (even
/// when there is too little energy for it to run, so the loop never
/// restarts while the keys stay down: owner, 2026-11-28). Both stop the
/// moment the key is let go, and nothing plays with the engines shut down
/// or the ship dead.
pub fn engine_loop(
    alive: bool,
    thrusting: bool,
    afterburner_key: bool,
    engines_off: bool,
) -> Option<Sfx> {
    if !alive || !thrusting || engines_off {
        None
    } else if afterburner_key {
        Some(Sfx::Thrust)
    } else {
        Some(Sfx::Reverse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_original_sound_decodes() {
        assert_eq!(Sfx::ALL.len(), 76);
        for &sfx in Sfx::ALL {
            let pcm = decode_wav(sfx.built_in()).unwrap_or_else(|| panic!("{sfx:?}"));
            // All 22 050 Hz mono, except a few chat "bongs" at 11 025 Hz.
            let rate = match sfx {
                Sfx::Bong3
                | Sfx::Bong4
                | Sfx::Bong5
                | Sfx::Bong6
                | Sfx::Bong7
                | Sfx::Bong8
                | Sfx::Bong24 => 11_025,
                _ => 22_050,
            };
            assert_eq!((pcm.rate, pcm.channels), (rate, 1), "{sfx:?}");
            assert!(!pcm.samples.is_empty());
            // And re-encodes into something that decodes again: stereo and
            // 44 100 Hz, so the same length in time.
            let again = decode_wav(&encode_wav(&pcm)).unwrap();
            assert_eq!((again.rate, again.channels), (44_100, 2));
            let frames = pcm.samples.len() * 44_100 / rate as usize;
            assert_eq!(again.samples.len(), frames * 2);
        }
        assert_eq!(Sfx::Reverse.stem(), "rev");
        assert_eq!(Sfx::ArenaEnter.file_name(), "arena-enter.wav");
    }

    #[test]
    fn engine_loop_choice() {
        assert_eq!(engine_loop(true, true, false, false), Some(Sfx::Reverse));
        assert_eq!(engine_loop(true, true, true, false), Some(Sfx::Thrust));
        assert_eq!(engine_loop(true, false, false, false), None);
        assert_eq!(engine_loop(true, true, true, true), None);
        assert_eq!(engine_loop(false, true, false, false), None);
    }

    #[test]
    fn eight_bit_samples_are_centred() {
        let mut wav = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        wav.extend_from_slice(&16u32.to_le_bytes());
        for v in [1u16, 1] {
            wav.extend_from_slice(&v.to_le_bytes());
        }
        wav.extend_from_slice(&22_050u32.to_le_bytes());
        wav.extend_from_slice(&22_050u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&8u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&100u32.to_le_bytes()); // claims more than there is
        wav.extend_from_slice(&[128, 255, 0]);
        let pcm = decode_wav(&wav).unwrap();
        assert_eq!(pcm.samples, vec![0, 127 << 8, -128 << 8]);
        // The intermediate output frames interpolate adjacent input samples.
        let out = decode_wav(&encode_wav(&pcm)).unwrap();
        assert_eq!(
            out.samples,
            vec![0, 0, 16256, 16256, 32512, 32512, -128, -128, -32768, -32768, -32768, -32768,]
        );
    }

    #[test]
    fn native_rate_stereo_is_unchanged() {
        let pcm = Pcm {
            rate: OUT_RATE,
            channels: 2,
            samples: vec![100, -200, 32767, -32768],
        };
        assert_eq!(decode_wav(&encode_wav(&pcm)).unwrap(), pcm);
    }

    #[test]
    fn damaged_files_are_refused_not_crashed_on() {
        let good = Sfx::Thrust.built_in();
        for cut in [0, 3, 11, 20, 36, 43] {
            assert!(decode_wav(&good[..cut]).is_none(), "cut {cut}");
        }
        assert!(decode_wav(b"not a sound file at all").is_none());
        let mut weird = good.to_vec();
        weird[20] = 3; // floating-point format: not supported
        assert!(decode_wav(&weird).is_none());
        let mut huge_chunk = good.to_vec();
        huge_chunk[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_wav(&huge_chunk).is_none());
    }
}
