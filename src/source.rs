//! Reads the real library: the `tracks` table of `library.db` in the data folder, the audio
//! files it points at, and the cover thumbnails cached beside it. Read-only: nothing here
//! writes to the data folder.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use crate::data::{Key, Library, Track, format_time};

/// The data folder: `ACCORDEO_LIBRARY` when set, else `mp2-ext` in the user's home folder.
pub fn default_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("ACCORDEO_LIBRARY") {
        return Some(PathBuf::from(dir));
    }
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|home| PathBuf::from(home).join("mp2-ext"))
}

/// Every track that is ready to play: analysed (`status = 'ok'`) and with its file still on disk.
pub fn open(root: &Path) -> Result<Library, String> {
    let db = root.join("library.db");
    let con = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| format!("{}: {e}", db.display()))?;
    let mut rows = con
        .prepare(
            "SELECT id, path, source_url, title, artist, album, bpm, camelot, genre, duration, note, liked_at \
             FROM tracks WHERE status = 'ok' AND path IS NOT NULL AND bpm IS NOT NULL",
        )
        .map_err(|e| e.to_string())?;
    let text = |row: &rusqlite::Row, i: usize| -> String { row.get::<_, Option<String>>(i).ok().flatten().unwrap_or_default().trim().to_string() };

    let art_dir = root.join("cache").join("art");
    let mut names: Vec<String> = Vec::new();
    let mut index: HashMap<String, u16> = HashMap::new();
    let mut liked: Vec<Option<i64>> = Vec::new();
    let mut tracks: Vec<Track> = Vec::new();
    let mut found = rows.query([]).map_err(|e| e.to_string())?;
    while let Some(row) = found.next().map_err(|e| e.to_string())? {
        let db_id: i64 = row.get(0).map_err(|e| e.to_string())?;
        let path = PathBuf::from(text(row, 1));
        // A file can go missing without its row noticing: leave those tracks out.
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        let Some(key) = Key::parse(&text(row, 7)) else { continue };
        let source_url = text(row, 2);
        let (title, artist, album) = (text(row, 3), text(row, 4), text(row, 5));
        let bpm = row.get::<_, f64>(6).unwrap_or(0.0).round().clamp(0.0, 999.0) as u16;
        let genre_name = match text(row, 8) {
            g if g.is_empty() => "Unknown".to_string(),
            g => g,
        };
        let genre = *index.entry(genre_name.clone()).or_insert_with(|| {
            names.push(genre_name.clone());
            names.len() as u16 - 1
        });
        let secs = row.get::<_, f64>(9).unwrap_or(0.0).round().max(0.0) as u32;
        // Thumbnails are cached under the SHA-1 of the row's key: its URL, else its path.
        let row_key = if source_url.is_empty() { path.to_string_lossy().into_owned() } else { source_url };
        let art = art_dir.join(format!("{}.img", sha1_smol::Sha1::from(row_key.as_bytes()).digest()));
        liked.push(days_of(&text(row, 11)));
        tracks.push(Track {
            id: 0,
            db_id,
            haystack: format!("{title} {artist} {album} {genre_name}").to_lowercase(),
            bpm_text: bpm.to_string(),
            key_text: key.label(),
            time_text: format_time(secs),
            title: if title.is_empty() { "Untitled".into() } else { title },
            artist: if artist.is_empty() { "Unknown artist".into() } else { artist },
            album,
            genre,
            bpm,
            key,
            secs,
            bytes: meta.len(),
            added_days: 0,
            preview: text(row, 10).contains("preview only"),
            art: art.is_file().then_some(art),
            path: Some(path),
            seed: (db_id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(21) as u32,
        });
    }
    if tracks.is_empty() {
        return Err(format!("{} lists no playable tracks", db.display()));
    }
    let newest = liked.iter().flatten().copied().max().unwrap_or(0);
    for (t, day) in tracks.iter_mut().zip(&liked) {
        // Tracks with no like date sort after everything that has one.
        t.added_days = day.map_or(u32::MAX / 2, |d| (newest - d).max(0) as u32);
    }
    Ok(Library::build(tracks, names, false))
}

/// Days since 1970-01-01 for a timestamp that starts `YYYY-MM-DD`.
fn days_of(stamp: &str) -> Option<i64> {
    let mut parts = stamp.get(..10)?.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Howard Hinnant's days-from-civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_become_day_counts() {
        assert_eq!(days_of("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(days_of("2026-08-26T19:57:46Z"), Some(20_691));
        assert_eq!(days_of("2026-08-26").unwrap() - days_of("2015-09-28").unwrap(), 3_985);
        assert_eq!(days_of(""), None);
        assert_eq!(days_of("2026-13-01"), None);
    }

    #[test]
    fn a_library_file_is_read_and_missing_audio_is_left_out() {
        let root = std::env::temp_dir().join(format!("accordeo-source-test-{}", std::process::id()));
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        let here = root.join("downloads").join("A - One.mp3");
        std::fs::write(&here, vec![0u8; 1234]).unwrap();
        let gone = root.join("downloads").join("B - Two.mp3");
        {
            let con = Connection::open(root.join("library.db")).unwrap();
            con.execute_batch(
                "CREATE TABLE tracks (id INTEGER PRIMARY KEY, path TEXT, source_url TEXT, title TEXT, artist TEXT, album TEXT, bpm REAL, camelot TEXT, \
                 genre TEXT, duration REAL, status TEXT, note TEXT, liked_at TEXT);",
            )
            .unwrap();
            let add = |id: i64, path: &Path, title: &str, status: &str, note: Option<&str>| {
                con.execute(
                    "INSERT INTO tracks VALUES (?1, ?2, '', ?3, 'A', '', 127.6, '8A', 'House', 200.4, ?4, ?5, '2026-08-01T00:00:00Z')",
                    rusqlite::params![id, path.to_string_lossy(), title, status, note],
                )
                .unwrap();
            };
            add(1, &here, "One", "ok", Some("preview only (policy SNIP)"));
            add(2, &gone, "Two", "ok", None);
            add(3, &here.with_extension("x"), "Three", "failed", None);
        }
        let lib = open(&root).unwrap();
        assert_eq!(lib.tracks.len(), 1);
        let t = lib.track(0);
        assert_eq!((t.db_id, t.title.as_str(), t.bpm, t.key_text.as_str(), t.secs, t.bytes, t.preview), (1, "One", 128, "8A", 200, 1234, true));
        assert_eq!(lib.genre(t).name, "House");
        assert!(!lib.demo && t.art.is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(test)]
mod real {
    use super::*;

    /// Reads the library on this machine. Run with `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the real data folder"]
    fn the_real_library_opens_and_its_audio_can_be_sampled() {
        let root = default_root().unwrap();
        let started = std::time::Instant::now();
        let lib = open(&root).unwrap();
        println!("{} tracks, {} genres, {:.1} GB, {} covers, {} previews, opened in {:?}", lib.tracks.len(), lib.genres.len(), lib.total_bytes as f64 / 1e9,
            lib.tracks.iter().filter(|t| t.art.is_some()).count(), lib.tracks.iter().filter(|t| t.preview).count(), started.elapsed());
        let longest = lib.tracks.iter().max_by_key(|t| t.secs).unwrap();
        let typical = lib.tracks.iter().find(|t| (200..400).contains(&t.secs)).unwrap();
        for t in [typical, longest] {
            let started = std::time::Instant::now();
            let peaks = crate::wave::peaks(t.path.as_ref().unwrap(), 200).expect("a waveform");
            let quiet = peaks.iter().filter(|&&p| p <= 0.05).count();
            println!("{} s track: 200 bars in {:?}, min {:.2} max {:.2}, {} silent bars", t.secs, started.elapsed(), peaks.iter().copied().fold(1.0, f32::min), peaks.iter().copied().fold(0.0, f32::max), quiet);
            assert_eq!(peaks.len(), 200);
        }
    }
}
