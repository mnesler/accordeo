//! Saved sets: a small text file in the user's app-data folder, so the sets built on a real
//! library are still there next time. Tracks are remembered by their id in the index.
//!
//! The file is a line per set (`# hue<TAB>name`) followed by a line per track id.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::data::{Library, Playlist};

pub fn file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(base).join("Accordeo").join("sets.txt"))
}

pub fn encode(lib: &Library, sets: &[Playlist]) -> String {
    let mut out = String::new();
    for set in sets {
        out.push_str(&format!("# {}\t{}\n", set.hue, set.name.replace(['\n', '\r', '\t'], " ")));
        for &id in &set.tracks {
            out.push_str(&format!("{}\n", lib.track(id).db_id));
        }
    }
    out
}

/// Tracks that are no longer in the library are dropped from their sets.
pub fn decode(lib: &Library, text: &str) -> Vec<Playlist> {
    let by_db: HashMap<i64, u32> = lib.tracks.iter().map(|t| (t.db_id, t.id)).collect();
    let mut sets: Vec<Playlist> = Vec::new();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("# ") {
            let (hue, name) = head.split_once('\t').unwrap_or(("300", head));
            sets.push(Playlist { name: name.to_string(), tracks: Vec::new(), hue: hue.parse().unwrap_or(300.0) });
        } else if let (Some(set), Ok(db_id)) = (sets.last_mut(), line.trim().parse::<i64>())
            && let Some(&id) = by_db.get(&db_id)
        {
            set.tracks.push(id);
        }
    }
    sets
}

pub fn load(lib: &Library) -> Vec<Playlist> {
    file().and_then(|f| std::fs::read_to_string(f).ok()).map(|text| decode(lib, &text)).unwrap_or_default()
}

/// Writes to a temporary file and renames it over the old one, so a crash never leaves half a file.
pub fn save(lib: &Library, sets: &[Playlist]) -> std::io::Result<()> {
    let Some(file) = file() else { return Ok(()) };
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, encode(lib, sets))?;
    std::fs::rename(&tmp, &file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_survive_a_round_trip_and_drop_tracks_that_are_gone() {
        let lib = Library::demo();
        let sets = vec![Playlist { name: "Friday\tNight".into(), tracks: vec![5, 9, 2], hue: 40.0 }, Playlist { name: "Empty".into(), tracks: vec![], hue: 200.0 }];
        let text = encode(&lib, &sets) + "999999999\n";
        let back = decode(&lib, &text);
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].name.as_str(), back[0].tracks.as_slice(), back[0].hue), ("Friday Night", &[5u32, 9, 2][..], 40.0));
        assert!(back[1].tracks.is_empty());
    }
}
