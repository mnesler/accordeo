//! Exporting a set to a drive: finding removable drives, copying the audio and writing the
//! playlist files.
//!
//! The export fills `Accordeo/<set>/` with the audio files, numbered in play order, plus
//! `<set>.m3u8` (an extended M3U that DJ software and players read, listing those files) and
//! `tracklist.csv`. Tracks with no audio file (the demo library) are listed but not copied.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::data::{Library, Track};

pub struct Drive {
    pub root: PathBuf,
    /// The volume's name, or "USB drive" when it has none.
    pub label: String,
    pub free: u64,
    pub total: u64,
}

#[derive(Debug)]
pub struct Written {
    pub dir: PathBuf,
    pub tracks: usize,
    /// Audio files now on the drive, and how many bytes of them.
    pub files: usize,
    pub bytes: u64,
}

/// The removable drives plugged in now (USB sticks and card readers). Drives that report
/// themselves as fixed, as many USB SSDs do, are not listed: the dialog's folder picker covers
/// those.
pub fn removable_drives() -> Vec<Drive> {
    platform::removable_drives()
}

/// A playlist name as a folder and file name: characters Windows and FAT/exFAT refuse become
/// `_`, and trailing dots and spaces go.
pub fn safe_name(name: &str) -> String {
    let s: String = name.chars().map(|ch| if r#"<>:"/\|?*"#.contains(ch) || ch.is_control() { '_' } else { ch }).collect();
    let s = s.trim().trim_end_matches('.').trim();
    if s.is_empty() { "Playlist".into() } else { s.into() }
}

/// The name a set's `i`th track gets on the drive: its place in the set, then artist and title.
pub fn exported_name(i: usize, t: &Track) -> String {
    format!("{:02} {}", i + 1, t.file_name())
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelled")
}

/// Copies `from` to `to` a megabyte at a time, so progress moves and a cancel is quick even on
/// a slow stick. A cancelled or failed copy leaves no partial file behind.
fn copy(from: &Path, to: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> io::Result<()> {
    let run = |progress: &mut dyn FnMut(u64)| -> io::Result<()> {
        let mut src = fs::File::open(from)?;
        let mut dst = fs::File::create(to)?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(cancelled());
            }
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n])?;
            progress(n as u64);
        }
        dst.sync_all()
    };
    let result = run(progress);
    if result.is_err() {
        fs::remove_file(to).ok();
    }
    result
}

/// Writes the set under `root` and returns its folder. Runs off the UI thread: copying to a USB
/// stick takes a while. `progress` hears the tracks finished and bytes copied so far; setting
/// `cancel` stops it with an `Interrupted` error. A file already on the drive at the right size
/// is kept, so exporting the same set again only copies what changed.
pub fn write_playlist(root: &Path, name: &str, lib: &Library, ids: &[u32], cancel: &AtomicBool, progress: &mut dyn FnMut(usize, u64)) -> io::Result<Written> {
    let name = safe_name(name);
    let dir = root.join("Accordeo").join(&name);
    fs::create_dir_all(&dir)?;
    let tracks: Vec<&Track> = ids.iter().map(|&id| lib.track(id)).collect();

    let (mut files, mut bytes) = (0usize, 0u64);
    for (i, t) in tracks.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        if let Some(from) = &t.path {
            let to = dir.join(exported_name(i, t));
            let size = fs::metadata(from)?.len();
            if fs::metadata(&to).is_ok_and(|m| m.len() == size) {
                bytes += size;
            } else {
                let before = bytes;
                copy(from, &to, cancel, &mut |n| {
                    bytes += n;
                    progress(i, bytes);
                })
                .map_err(|e| if e.kind() == io::ErrorKind::Interrupted { e } else { io::Error::new(e.kind(), format!("{}: {e}", t.file_name())) })?;
                bytes = before + size;
            }
            files += 1;
        }
        progress(i + 1, bytes);
    }

    let mut m3u = io::BufWriter::new(fs::File::create(dir.join(format!("{name}.m3u8")))?);
    writeln!(m3u, "#EXTM3U")?;
    writeln!(m3u, "#PLAYLIST:{name}")?;
    for (i, t) in tracks.iter().enumerate() {
        writeln!(m3u, "#EXTINF:{},{} - {}", t.secs, t.artist, t.title)?;
        writeln!(m3u, "{}", exported_name(i, t))?;
    }
    m3u.flush()?;

    let mut csv = io::BufWriter::new(fs::File::create(dir.join("tracklist.csv"))?);
    writeln!(csv, "#,Title,Artist,Album,Genre,BPM,Key,Time,File")?;
    for (i, t) in tracks.iter().enumerate() {
        let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        writeln!(csv, "{},{},{},{},{},{},{},{},{}", i + 1, q(&t.title), q(&t.artist), q(&t.album), q(&lib.genre(t).name), t.bpm, t.key_text, t.time_text, q(&exported_name(i, t)))?;
    }
    csv.flush()?;
    Ok(Written { dir, tracks: tracks.len(), files, bytes })
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use super::Drive;
    use std::path::PathBuf;

    const DRIVE_REMOVABLE: u32 = 2;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetDiskFreeSpaceExW(dir: *const u16, free_to_caller: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
        fn GetVolumeInformationW(
            root: *const u16,
            name: *mut u16,
            name_len: u32,
            serial: *mut u32,
            max_component: *mut u32,
            flags: *mut u32,
            fs_name: *mut u16,
            fs_name_len: u32,
        ) -> i32;
    }

    pub fn removable_drives() -> Vec<Drive> {
        let mut out = Vec::new();
        // SAFETY: no arguments; returns a bitmask of drive letters.
        let mask = unsafe { GetLogicalDrives() };
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain(Some(0)).collect();
            // SAFETY: `root` is a NUL-terminated UTF-16 string that outlives each call, and every
            // out pointer is a live local of the size the API documents.
            unsafe {
                if GetDriveTypeW(root.as_ptr()) != DRIVE_REMOVABLE {
                    continue;
                }
                let (mut free, mut total) = (0u64, 0u64);
                // A reader with no card in it fails here: skip it.
                if GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) == 0 {
                    continue;
                }
                let mut name = [0u16; 64];
                let ok = GetVolumeInformationW(
                    root.as_ptr(),
                    name.as_mut_ptr(),
                    name.len() as u32,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                );
                let len = name.iter().position(|&ch| ch == 0).unwrap_or(0);
                let label = if ok != 0 && len > 0 { String::from_utf16_lossy(&name[..len]) } else { "USB drive".into() };
                out.push(Drive { root: PathBuf::from(format!("{letter}:\\")), label, free, total });
            }
        }
        out
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Drive;

    /// Other systems mount removable drives in places that differ per desktop; the folder picker
    /// is the way in until this lists them.
    pub fn removable_drives() -> Vec<Drive> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Library;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("accordeo-{name}-{}", std::process::id()))
    }

    #[test]
    fn a_playlist_exports_as_m3u_and_csv_in_playlist_order() {
        let lib = Library::demo();
        let root = temp("export-test");
        let written = write_playlist(&root, "Friday: Warehouse?", &lib, &[5, 9, 2], &AtomicBool::new(false), &mut |_, _| {}).unwrap();
        assert_eq!((written.tracks, written.files), (3, 0));
        assert!(written.dir.ends_with("Accordeo/Friday_ Warehouse_"));

        let m3u = fs::read_to_string(written.dir.join("Friday_ Warehouse_.m3u8")).unwrap();
        let lines: Vec<&str> = m3u.lines().collect();
        assert_eq!(lines[0], "#EXTM3U");
        assert_eq!(lines.len(), 2 + 3 * 2);
        assert!(lines[2].starts_with(&format!("#EXTINF:{},", lib.track(5).secs)));
        assert!(lines[3].starts_with("01 ") && lines[7].starts_with("03 "));

        let csv = fs::read_to_string(written.dir.join("tracklist.csv")).unwrap();
        assert_eq!(csv.lines().count(), 4);
        assert!(csv.lines().nth(2).unwrap().contains(&lib.track(9).title));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn audio_files_are_copied_in_order_and_a_cancel_leaves_nothing_half_written() {
        let src = temp("export-src");
        fs::create_dir_all(&src).unwrap();
        let mut lib = Library::demo();
        for (id, size) in [(5usize, 3_000_000usize), (9, 10)] {
            let path = src.join(format!("{id}.mp3"));
            fs::write(&path, vec![id as u8; size]).unwrap();
            lib.tracks[id].path = Some(path);
        }
        let root = temp("export-copy");
        let mut steps = Vec::new();
        let written = write_playlist(&root, "Copy", &lib, &[9, 5], &AtomicBool::new(false), &mut |done, bytes| steps.push((done, bytes))).unwrap();
        assert_eq!((written.files, written.bytes), (2, 3_000_010));
        assert_eq!(steps.last(), Some(&(2, 3_000_010)));
        assert!(steps.windows(2).all(|w| w[0].1 <= w[1].1));
        let first = written.dir.join(exported_name(0, lib.track(9)));
        assert_eq!(fs::read(&first).unwrap(), vec![9u8; 10]);
        assert_eq!(fs::metadata(written.dir.join(exported_name(1, lib.track(5)))).unwrap().len(), 3_000_000);
        let m3u = fs::read_to_string(written.dir.join("Copy.m3u8")).unwrap();
        assert!(m3u.lines().any(|l| l == exported_name(0, lib.track(9))));

        // Cancelling part-way through the big file removes the partial copy.
        let root2 = temp("export-cancel");
        let cancel = AtomicBool::new(false);
        let err = write_playlist(&root2, "Copy", &lib, &[5], &cancel, &mut |_, bytes| cancel.store(bytes > 0, Ordering::Relaxed)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        assert!(!root2.join("Accordeo").join("Copy").join(exported_name(0, lib.track(5))).exists());
        for dir in [&src, &root, &root2] {
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn names_that_drives_refuse_are_made_safe() {
        assert_eq!(safe_name("  Peak / Hour.. "), "Peak _ Hour");
        assert_eq!(safe_name("???"), "___");
        assert_eq!(safe_name(" . "), "Playlist");
    }
}
