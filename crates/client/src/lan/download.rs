//! A zone's files on their way from the host: so many pieces asked for at a
//! time, checked when all are here.

use net::msg::{FileInfo, ToServer, PIECE};
use server::SharedFile;
use std::collections::VecDeque;

/// Pieces on the way at once (half a megabyte).
const AT_ONCE: usize = 16;

pub struct Download {
    list: Vec<FileInfo>,
    data: Vec<Vec<u8>>,
    /// Still to ask for, then asked for: file and place in it.
    todo: VecDeque<(u16, u32)>,
    asked: VecDeque<(u16, u32)>,
    got: u64,
    total: u64,
    missing: usize,
}

impl Download {
    /// `have`: those already on this computer.
    pub fn new(list: Vec<FileInfo>, have: Vec<Option<Vec<u8>>>) -> Download {
        let mut todo = VecDeque::new();
        let mut data = Vec::new();
        let (mut total, mut missing) = (0, 0);
        let have = have.into_iter().chain(std::iter::repeat(None));
        for (i, (f, had)) in list.iter().zip(have).enumerate() {
            if had.is_none() {
                todo.extend((0..f.size).step_by(PIECE).map(|at| (i as u16, at)));
                total += u64::from(f.size);
                missing += 1;
            }
            data.push(had.unwrap_or_default());
        }
        Download {
            list,
            data,
            todo,
            asked: VecDeque::new(),
            got: 0,
            total,
            missing,
        }
    }

    /// What to ask for now.
    pub fn asks(&mut self) -> Vec<ToServer> {
        let mut out = Vec::new();
        while self.asked.len() < AT_ONCE {
            let Some((file, at)) = self.todo.pop_front() else {
                break;
            };
            self.asked.push_back((file, at));
            out.push(ToServer::Ask { file, at });
        }
        out
    }

    /// A piece came: they come in the order they were asked for.
    pub fn piece(&mut self, file: u16, at: u32, data: &[u8]) -> Result<(), String> {
        let size = self.list.get(file as usize).map_or(0, |f| f.size);
        let want = size.saturating_sub(at).min(PIECE as u32) as usize;
        if self.asked.pop_front() != Some((file, at)) || data.len() != want {
            return Err("The host sent something else than was asked for.".into());
        }
        self.data[file as usize].extend_from_slice(data);
        self.got += data.len() as u64;
        Ok(())
    }

    /// Files that weren't on this computer.
    pub fn missing(&self) -> usize {
        self.missing
    }

    pub fn finished(&self) -> bool {
        self.todo.is_empty() && self.asked.is_empty()
    }

    /// Bytes that came, and all that are to come.
    pub fn progress(&self) -> (u64, u64) {
        (self.got, self.total)
    }

    /// The files, all of them as the host announced them.
    pub fn files(self) -> Result<Vec<SharedFile>, String> {
        (self.list.into_iter().zip(self.data))
            .map(|(f, data)| {
                let s = SharedFile::new(f.path, data);
                if s.sha == f.sha {
                    Ok(s)
                } else {
                    Err(format!("{} arrived damaged. Join again.", s.path))
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(path: &str, data: &[u8]) -> FileInfo {
        FileInfo {
            path: path.into(),
            size: data.len() as u32,
            sha: net::cert::sha256(data),
        }
    }

    #[test]
    fn asks_for_what_is_missing_and_checks_it() {
        let big: Vec<u8> = (0..PIECE * 40 + 5).map(|i| (i / 7) as u8).collect();
        let all = [&b"crate"[..], &big, b"", b"had"];
        let list: Vec<FileInfo> = (all.iter().enumerate())
            .map(|(i, d)| info(&format!("f{i}"), d))
            .collect();
        let had = vec![None, None, None, Some(b"had".to_vec())];
        let mut d = Download::new(list.clone(), had.clone());
        let mut asked = 0;
        while !d.finished() {
            let asks = d.asks();
            assert!(!asks.is_empty() && asks.len() <= AT_ONCE);
            asked += asks.len();
            for a in asks {
                let ToServer::Ask { file, at } = a else {
                    panic!()
                };
                let rest = &all[file as usize][at as usize..];
                d.piece(file, at, &rest[..rest.len().min(PIECE)]).unwrap();
            }
        }
        assert_eq!(asked, 42);
        let n = big.len() as u64 + 5;
        assert_eq!(d.progress(), (n, n));
        let files = d.files().unwrap();
        assert!(files.iter().zip(all).all(|(f, a)| **f.data == *a));

        // Something else than asked for, too short, or changed.
        let mut d = Download::new(list.clone(), had.clone());
        assert!(d.piece(0, 0, b"crate").is_err(), "nobody asked yet");
        let mut d = Download::new(list.clone(), had.clone());
        d.asks();
        assert!(d.piece(0, 0, b"crat").is_err());
        let mut d = Download::new(list[..1].to_vec(), Vec::new());
        d.asks();
        d.piece(0, 0, b"crab!").unwrap();
        assert!(d.finished() && d.files().is_err());
    }
}
