//! The music library: tracks, playlists, and the filter/sort that produces what the list shows.
//!
//! `source::open` fills a `Library` from the real index; `Library::demo` generates a deterministic
//! stand-in for tests and for machines without the data. Everything above this module reads
//! tracks by id and works on a `Vec<u32>` of ids.

use std::cmp::Ordering;
use std::path::PathBuf;

pub const DEMO_TRACKS: usize = 3_400;

pub struct Genre {
    pub name: String,
    /// Hue of the genre's colour, in degrees.
    pub hue: f32,
}

/// The demo's genres: name, BPM range, hue. Real libraries get the same hues for these names.
const DEMO_GENRES: [(&str, (u16, u16), f32); 14] = [
    ("House", (120, 128), 30.0),
    ("Tech House", (124, 130), 55.0),
    ("Deep House", (116, 124), 200.0),
    ("Progressive", (122, 130), 260.0),
    ("Melodic Techno", (120, 126), 285.0),
    ("Techno", (128, 142), 0.0),
    ("Trance", (132, 142), 230.0),
    ("Drum & Bass", (170, 178), 145.0),
    ("Dubstep", (138, 150), 310.0),
    ("Future Bass", (140, 160), 340.0),
    ("UK Garage", (128, 136), 95.0),
    ("Electro", (125, 132), 180.0),
    ("Breaks", (126, 138), 70.0),
    ("Downtempo", (88, 112), 215.0),
];

/// A colour for a genre: the fixed one for names the palette knows, else one hashed from the
/// name so the same genre keeps its colour between runs.
pub fn genre_hue(name: &str) -> f32 {
    if let Some((_, _, hue)) = DEMO_GENRES.iter().find(|(n, ..)| n.eq_ignore_ascii_case(name)) {
        return *hue;
    }
    let hash = name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b.to_ascii_lowercase() as u32).wrapping_mul(0x0100_0193));
    (hash % 360) as f32
}

/// A musical key in Camelot notation: `num` 1..=12 around the wheel, minor (`A`) or major (`B`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
    pub num: u8,
    pub major: bool,
}

impl Key {
    pub fn label(self) -> String {
        format!("{}{}", self.num, if self.major { 'B' } else { 'A' })
    }

    /// The wheel position as a hue, so neighbouring keys get neighbouring colours.
    pub fn hue(self) -> f32 {
        (self.num as f32 - 1.0) * 30.0 + if self.major { 12.0 } else { 0.0 }
    }

    /// Harmonic mixing: the same key, one step round the wheel, or the relative major/minor.
    pub fn mixes_with(self, other: Key) -> bool {
        if self.major == other.major {
            let d = (self.num as i8 - other.num as i8).rem_euclid(12);
            d == 0 || d == 1 || d == 11
        } else {
            self.num == other.num
        }
    }

    /// From a Camelot code such as `8A` (minor) or `11B` (major).
    pub fn parse(code: &str) -> Option<Key> {
        let code = code.trim();
        let major = match code.chars().last()?.to_ascii_uppercase() {
            'A' => false,
            'B' => true,
            _ => return None,
        };
        let num: u8 = code[..code.len() - 1].parse().ok()?;
        (1..=12).contains(&num).then_some(Key { num, major })
    }

    fn order(self) -> u8 {
        self.num * 2 + self.major as u8
    }
}

/// Tracks at least this long are DJ mixes and recordings rather than single tracks.
pub const MIX_SECS: u32 = 20 * 60;

pub struct Track {
    /// Position in `Library::tracks`.
    pub id: u32,
    /// The row's id in the index, which is what saved sets remember.
    pub db_id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Index into `Library::genres`.
    pub genre: u16,
    pub bpm: u16,
    pub key: Key,
    pub secs: u32,
    pub bytes: u64,
    /// Days between this track being liked and the newest like in the library.
    pub added_days: u32,
    /// Only a short preview of the track was available, not the whole thing.
    pub preview: bool,
    /// The audio file. None in the demo library.
    pub path: Option<PathBuf>,
    /// A cached cover thumbnail, when there is one.
    pub art: Option<PathBuf>,
    /// Seeds the generated cover for tracks without one.
    pub seed: u32,
    // Strings the rows show, formatted once.
    pub bpm_text: String,
    pub key_text: String,
    pub time_text: String,
    /// Lower-cased title, artist, album and genre, for search.
    pub haystack: String,
}

impl Track {
    /// The audio file's name on an exported drive.
    pub fn file_name(&self) -> String {
        let clean = |s: &str| s.chars().map(|ch| if r#"<>:"/\|?*"#.contains(ch) || ch.is_control() { '_' } else { ch }).collect::<String>();
        let ext = self.path.as_ref().and_then(|p| p.extension()).and_then(|e| e.to_str()).unwrap_or("mp3").to_lowercase();
        format!("{} - {}.{ext}", clean(self.artist.trim()), clean(self.title.trim()))
    }

    /// A made-up loudness envelope for tracks with no audio file to read (the demo library).
    pub fn demo_waveform(&self, n: usize) -> Vec<f32> {
        let mut rng = Rng::new(self.seed as u64 ^ 0x9e37_79b9);
        let breakdown = 0.38 + rng.unit() * 0.2;
        let width = 0.06 + rng.unit() * 0.06;
        (0..n)
            .map(|i| {
                let x = i as f32 / n.max(2) as f32;
                let intro = (x / 0.08).min(1.0) * ((1.0 - x) / 0.07).min(1.0);
                let dip = 1.0 - 0.6 * (-((x - breakdown) / width).powi(2)).exp();
                let grain = 0.72 + 0.28 * rng.unit();
                (0.7 * (0.35 + 0.65 * intro) * dip * grain).clamp(0.06, 1.0)
            })
            .collect()
    }
}

pub struct Playlist {
    pub name: String,
    pub tracks: Vec<u32>,
    pub hue: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    All,
    /// Liked within a year of the newest like.
    Recent,
    /// Long recordings: DJ mixes and live sets.
    Mixes,
    Genre(u16),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortBy {
    Title,
    Artist,
    Genre,
    Bpm,
    Key,
    Time,
    Added,
}

/// BPM filter chips: label and inclusive range.
pub const BPM_BANDS: [(&str, u16, u16); 6] =
    [("Any BPM", 0, 999), ("< 115", 0, 114), ("115–124", 115, 124), ("125–132", 125, 132), ("133–150", 133, 150), ("150+", 151, 999)];

pub struct Filter {
    pub nav: Nav,
    pub query: String,
    pub bpm_band: usize,
    /// Only tracks that mix harmonically with this key.
    pub key_match: Option<Key>,
    /// Leave out tracks that are only a preview.
    pub full_only: bool,
    pub sort: SortBy,
    pub ascending: bool,
}

impl Default for Filter {
    fn default() -> Self {
        Filter { nav: Nav::All, query: String::new(), bpm_band: 0, key_match: None, full_only: false, sort: SortBy::Added, ascending: true }
    }
}

pub struct Library {
    pub tracks: Vec<Track>,
    /// Most common first, which is also the order the sidebar lists them in.
    pub genres: Vec<Genre>,
    pub genre_counts: Vec<u32>,
    pub total_bytes: u64,
    /// The generated stand-in rather than a real index.
    pub demo: bool,
}

impl Library {
    /// Builds the library from tracks whose `genre` indexes `names`, reordering genres so the
    /// most common come first.
    pub fn build(mut tracks: Vec<Track>, names: Vec<String>, demo: bool) -> Library {
        let mut counts = vec![0u32; names.len()];
        for t in &tracks {
            counts[t.genre as usize] += 1;
        }
        let mut order: Vec<usize> = (0..names.len()).collect();
        if !demo {
            order.sort_by(|&a, &b| counts[b].cmp(&counts[a]).then_with(|| names[a].cmp(&names[b])));
        }
        let mut place = vec![0u16; names.len()];
        for (new, &old) in order.iter().enumerate() {
            place[old] = new as u16;
        }
        for (i, t) in tracks.iter_mut().enumerate() {
            t.id = i as u32;
            t.genre = place[t.genre as usize];
        }
        let genres = order.iter().map(|&i| Genre { hue: genre_hue(&names[i]), name: names[i].clone() }).collect();
        let genre_counts = order.iter().map(|&i| counts[i]).collect();
        let total_bytes = tracks.iter().map(|t| t.bytes).sum();
        Library { tracks, genres, genre_counts, total_bytes, demo }
    }

    pub fn demo() -> Library {
        let mut rng = Rng::new(0xACC0_4DE0);
        let tracks: Vec<Track> = (0..DEMO_TRACKS as u32).map(|id| demo_track(id, &mut rng)).collect();
        Library::build(tracks, DEMO_GENRES.iter().map(|g| g.0.to_string()).collect(), true)
    }

    pub fn track(&self, id: u32) -> &Track {
        &self.tracks[id as usize]
    }

    pub fn genre(&self, t: &Track) -> &Genre {
        &self.genres[t.genre as usize]
    }

    /// Ids of the tracks `f` lets through, in its sort order. One pass and one sort over the
    /// library: well under a millisecond at a few thousand tracks.
    pub fn query(&self, f: &Filter) -> Vec<u32> {
        let words: Vec<String> = f.query.split_whitespace().map(str::to_lowercase).collect();
        let (_, lo, hi) = BPM_BANDS[f.bpm_band];
        let mut ids: Vec<u32> = self
            .tracks
            .iter()
            .filter(|t| match f.nav {
                Nav::All => true,
                Nav::Recent => t.added_days <= 365,
                Nav::Mixes => t.secs >= MIX_SECS,
                Nav::Genre(g) => t.genre == g,
            })
            .filter(|t| (lo..=hi).contains(&t.bpm) && !(f.full_only && t.preview))
            .filter(|t| f.key_match.is_none_or(|k| k.mixes_with(t.key)))
            .filter(|t| words.iter().all(|w| t.haystack.contains(w.as_str())))
            .map(|t| t.id)
            .collect();
        let by = |a: &Track, b: &Track| -> Ordering {
            match f.sort {
                SortBy::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                SortBy::Artist => a.artist.to_lowercase().cmp(&b.artist.to_lowercase()).then_with(|| a.title.cmp(&b.title)),
                SortBy::Genre => self.genre(a).name.cmp(&self.genre(b).name).then(a.bpm.cmp(&b.bpm)),
                SortBy::Bpm => a.bpm.cmp(&b.bpm),
                SortBy::Key => a.key.order().cmp(&b.key.order()).then(a.bpm.cmp(&b.bpm)),
                SortBy::Time => a.secs.cmp(&b.secs),
                SortBy::Added => a.added_days.cmp(&b.added_days),
            }
            .then(a.id.cmp(&b.id))
        };
        ids.sort_by(|&a, &b| {
            let o = by(self.track(a), self.track(b));
            if f.ascending { o } else { o.reverse() }
        });
        ids
    }

    pub fn demo_playlists(&self) -> Vec<Playlist> {
        let pick = |genres: &[u16], lo: u16, hi: u16, n: usize| -> Vec<u32> {
            let mut pool: Vec<&Track> = self.tracks.iter().filter(|t| genres.contains(&t.genre) && (lo..=hi).contains(&t.bpm) && t.seed % 5 < 2).collect();
            pool.sort_unstable_by_key(|t| (t.bpm, t.id));
            // Chain the set the way a DJ would: each next track mixes in key with the last and
            // stays within 3 BPM where one exists, with one deliberate clash left in to show
            // how the set panel flags it.
            let mut ids: Vec<u32> = Vec::with_capacity(n);
            let mut last: Option<&Track> = None;
            while ids.len() < n && !pool.is_empty() {
                let clash = ids.len() == n / 2;
                let next = last
                    .and_then(|prev| pool.iter().position(|t| prev.key.mixes_with(t.key) != clash && t.bpm.abs_diff(prev.bpm) <= 3 && t.bpm >= prev.bpm))
                    .unwrap_or(0);
                let t = pool.remove(next);
                ids.push(t.id);
                last = Some(t);
            }
            ids
        };
        vec![
            Playlist { name: "Friday Warehouse".into(), tracks: pick(&[1, 5, 4], 124, 134, 11), hue: 320.0 },
            Playlist { name: "Sunset Rooftop".into(), tracks: pick(&[0, 2, 3], 116, 126, 9), hue: 40.0 },
            Playlist { name: "Peak Hour".into(), tracks: pick(&[5, 6], 134, 142, 8), hue: 265.0 },
            Playlist { name: "After Hours".into(), tracks: pick(&[13, 2], 88, 122, 6), hue: 195.0 },
        ]
    }

    /// A set for `brief`: the most recently liked full tracks that fit, chained so each one
    /// mixes in key with the last and the tempo only climbs, where the library allows it.
    pub fn draft(&self, brief: &Brief) -> Vec<u32> {
        let mut pool: Vec<&Track> = self
            .tracks
            .iter()
            .filter(|t| !t.preview && t.secs < MIX_SECS)
            .filter(|t| brief.genres.is_empty() || brief.genres.contains(&t.genre))
            .filter(|t| brief.bpm.is_none_or(|(lo, hi)| (lo..=hi).contains(&t.bpm)))
            .collect();
        pool.sort_by_key(|t| (t.added_days, t.id));
        pool.truncate(brief.count * 4);
        pool.sort_by_key(|t| (t.bpm, t.id));
        let mut ids: Vec<u32> = Vec::with_capacity(brief.count);
        let mut last: Option<&Track> = None;
        while ids.len() < brief.count && !pool.is_empty() {
            let next = last
                .and_then(|prev| {
                    pool.iter()
                        .position(|t| prev.key.mixes_with(t.key) && t.bpm >= prev.bpm && t.bpm - prev.bpm <= 3)
                        .or_else(|| pool.iter().position(|t| t.bpm >= prev.bpm))
                })
                .unwrap_or(0);
            let t = pool.remove(next);
            ids.push(t.id);
            last = Some(t);
        }
        ids
    }
}

/// What a prompt asks for, as far as plain word matching can tell. This stands in for the AI
/// until one is connected: it reads genres, tempo and length, and nothing subtler.
#[derive(Debug, PartialEq)]
pub struct Brief {
    pub genres: Vec<u16>,
    pub bpm: Option<(u16, u16)>,
    pub count: usize,
    pub name: String,
}

impl Brief {
    pub fn read(prompt: &str, lib: &Library) -> Brief {
        let mut p = prompt.to_lowercase().replace("drum and bass", "drum & bass").replace("dnb", "drum & bass").replace("hip-hop", "hip hop").replace("hiphop", "hip hop");
        // Longest names first, so "deep house" is not also read as "house".
        let mut order: Vec<usize> = (0..lib.genres.len()).filter(|&i| lib.genres[i].name.len() >= 3 && lib.genres[i].name != "Unknown").collect();
        order.sort_by_key(|&i| std::cmp::Reverse(lib.genres[i].name.len()));
        let mut genres = Vec::new();
        for i in order {
            let name = lib.genres[i].name.to_lowercase();
            // Whole words only: "pop" must not match inside "popular".
            let found = p.match_indices(&name).any(|(at, _)| {
                let before = p[..at].chars().last().is_none_or(|ch| !ch.is_alphanumeric());
                let after = p[at + name.len()..].chars().next().is_none_or(|ch| !ch.is_alphanumeric());
                before && after
            });
            if found {
                p = p.replace(&name, " ");
                genres.push(i as u16);
            }
        }
        genres.sort_unstable();

        // Split into words and numbers, so "130bpm" and "130-136" both come apart.
        let mut tokens: Vec<String> = Vec::new();
        for ch in p.chars() {
            let kind = |c: char| if c.is_ascii_digit() { 1 } else if c.is_alphabetic() { 2 } else { 0 };
            match tokens.last_mut() {
                Some(last) if kind(ch) != 0 && last.chars().last().map(kind) == Some(kind(ch)) => last.push(ch),
                _ if kind(ch) != 0 => tokens.push(ch.to_string()),
                _ => tokens.push(String::new()),
            }
        }
        tokens.retain(|t| !t.is_empty());

        let mut count = None;
        let mut tempos: Vec<u16> = Vec::new();
        for (i, tok) in tokens.iter().enumerate() {
            let Ok(n) = tok.parse::<u32>() else { continue };
            let next = tokens.get(i + 1).map(String::as_str).unwrap_or("");
            if next.starts_with("track") || next.starts_with("song") || next.starts_with("tune") {
                count = Some(n as usize);
            } else if next.starts_with("hour") || next.starts_with("hr") {
                count = Some(n as usize * 10);
            } else if next.starts_with("min") {
                count = Some(n as usize / 6);
            } else if (60..=200).contains(&n) {
                tempos.push(n as u16);
            }
        }
        let bpm = match (tempos.iter().min(), tempos.iter().max()) {
            (Some(&lo), Some(&hi)) if lo != hi => Some((lo, hi)),
            (Some(&at), _) => Some((at.saturating_sub(3), at + 3)),
            _ => None,
        };

        let mut name = String::new();
        for word in prompt.split_whitespace().take(4) {
            let word = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '&');
            if word.is_empty() || name.len() + word.len() > 26 {
                continue;
            }
            if !name.is_empty() {
                name.push(' ');
            }
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                name.extend(first.to_uppercase());
                name.push_str(chars.as_str());
            }
        }
        if name.is_empty() {
            name.push_str("Prompt Draft");
        }
        Brief { genres, bpm, count: count.unwrap_or(12).clamp(3, 40), name }
    }

    /// The brief in a line, for showing the user how their prompt was read.
    pub fn summary(&self, lib: &Library) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.genres.is_empty() {
            parts.push("Any genre".into());
        } else {
            parts.push(self.genres.iter().map(|&g| lib.genres[g as usize].name.as_str()).collect::<Vec<_>>().join(", "));
        }
        if let Some((lo, hi)) = self.bpm {
            parts.push(format!("{lo}–{hi} BPM"));
        }
        parts.push(format!("{} tracks", self.count));
        parts.join("  ·  ")
    }
}

/// Totals a playlist's header and the export dialog show.
pub struct Totals {
    pub secs: u32,
    pub bytes: u64,
    pub bpm: Option<(u16, u16)>,
}

pub fn totals(lib: &Library, ids: &[u32]) -> Totals {
    let mut t = Totals { secs: 0, bytes: 0, bpm: None };
    for &id in ids {
        let tr = lib.track(id);
        t.secs += tr.secs;
        t.bytes += tr.bytes;
        t.bpm = Some(t.bpm.map_or((tr.bpm, tr.bpm), |(lo, hi)| (lo.min(tr.bpm), hi.max(tr.bpm))));
    }
    t
}

pub fn format_bytes(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 1.0 { format!("{gb:.1} GB") } else { format!("{:.0} MB", bytes as f64 / 1e6) }
}

pub fn format_duration(secs: u32) -> String {
    let (h, m) = (secs / 3600, secs % 3600 / 60);
    if h > 0 { format!("{h} h {m:02} min") } else { format!("{m} min") }
}

pub fn format_time(secs: u32) -> String {
    if secs >= 3600 { format!("{}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60) } else { format!("{}:{:02}", secs / 60, secs % 60) }
}

pub fn format_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

// The demo generator. All names are invented.

const TITLE_A: [&str; 40] = [
    "Neon", "Midnight", "Velvet", "Static", "Lunar", "Chrome", "Hollow", "Electric", "Silent", "Golden", "Liquid", "Paper", "Violet", "Broken", "Distant",
    "Fever", "Glass", "Phantom", "Solar", "Crystal", "Burning", "Frozen", "Endless", "Sacred", "Wild", "Hidden", "Lost", "Ultra", "Infinite", "Analog",
    "Digital", "Concrete", "Cosmic", "Feral", "Humid", "Pale", "Radiant", "Subtle", "Tidal", "Magnetic",
];
const TITLE_B: [&str; 40] = [
    "Horizon", "Pulse", "Machine", "Garden", "Signal", "Memory", "Ritual", "Skyline", "Echo", "Dream", "Motion", "Avenue", "Mirage", "Circuit", "Heartbeat",
    "Tides", "Shadows", "Frequency", "Paradise", "Voltage", "Bloom", "Orbit", "Vision", "Embers", "Daybreak", "Afterglow", "Gravity", "Rapture", "Sirens",
    "Tunnels", "Rooms", "Lights", "Waves", "Runner", "Cascade", "Satellite", "Thunder", "Reverie", "Drift", "Arcade",
];
const VERSIONS: [&str; 8] = ["Extended Mix", "Original Mix", "Club Mix", "Dub", "Radio Edit", "VIP", "Night Version", "Rework"];
const ARTIST_A: [&str; 30] = [
    "Kael", "Mira", "Dax", "Ines", "Otto", "Suki", "Renn", "Lio", "Anouk", "Jaro", "Tove", "Zeph", "Nyla", "Bram", "Cleo", "Idris", "Vesna", "Aki", "Odile",
    "Rafe", "Sable", "Teo", "Yuna", "Wren", "Marek", "Liv", "Caspian", "Noor", "Elio", "Petra",
];
const ARTIST_B: [&str; 30] = [
    "Varga", "Solene", "Mercer", "Okoro", "Lindqvist", "Tanaka", "Abara", "Deluca", "Voss", "Nakamura", "Ferreira", "Halloran", "Kowal", "Amari", "Sandoval",
    "Bright", "Keller", "Morrow", "Ashby", "Rivas", "Lund", "Oyelaran", "Petrov", "Castell", "Dunmore", "Ito", "Brandt", "Salo", "Quist", "Navarro",
];
const ACTS: [&str; 24] = [
    "Night Geometry", "Paper Tigers Club", "Low Orbit", "Glasshouse", "Motorik Youth", "Soft Machines", "Third Rail", "Velour", "Pylon Choir", "Halogen",
    "Kino Drift", "Field Day", "Opal Static", "Runaway Signal", "Cold Harbour", "Lumen", "Subterra", "Parallel Park", "Echo Lodge", "Satin Jackal", "Hex Avenue",
    "Mono Lake", "Tall Shadows", "Circuit Bloom",
];
fn demo_track(id: u32, rng: &mut Rng) -> Track {
    let genre = rng.below(DEMO_GENRES.len()) as u16;
    let g = &DEMO_GENRES[genre as usize];
    let bpm = g.1.0 + rng.below((g.1.1 - g.1.0 + 1) as usize) as u16;
    let key = Key { num: 1 + rng.below(12) as u8, major: rng.unit() < 0.35 };
    let artist = if rng.unit() < 0.4 {
        ACTS[rng.below(ACTS.len())].to_string()
    } else {
        format!("{} {}", ARTIST_A[rng.below(ARTIST_A.len())], ARTIST_B[rng.below(ARTIST_B.len())])
    };
    let base = format!("{} {}", TITLE_A[rng.below(TITLE_A.len())], TITLE_B[rng.below(TITLE_B.len())]);
    let title = match rng.below(10) {
        0..=3 => base.clone(),
        4..=7 => format!("{base} ({})", VERSIONS[rng.below(VERSIONS.len())]),
        _ => format!("{base} ({} Remix)", ACTS[rng.below(ACTS.len())]),
    };
    let album = if rng.unit() < 0.5 { format!("{base} EP") } else { format!("{} {}", TITLE_A[rng.below(TITLE_A.len())], TITLE_B[rng.below(TITLE_B.len())]) };
    let secs = 190 + rng.below(260) as u32;
    // Sized as 320 kbps MP3 with a few lossless files, which lands the demo near 50 GB.
    let rate = if rng.below(10) == 0 { 830.0 } else { 320.0 };
    let bytes = (secs as f64 * rate * 1000.0 / 8.0) as u64;
    let haystack = format!("{title} {artist} {album} {}", g.0).to_lowercase();
    Track {
        id,
        db_id: id as i64,
        bpm_text: bpm.to_string(),
        key_text: key.label(),
        time_text: format_time(secs),
        haystack,
        title,
        artist,
        album,
        genre,
        bpm,
        key,
        secs,
        bytes,
        added_days: (rng.unit().powi(2) * 900.0) as u32,
        preview: false,
        path: None,
        art: None,
        seed: rng.next() as u32,
    }
}

/// SplitMix64: small, fast, and the same on every machine, so the demo library never changes.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_library_is_about_fifty_gigabytes() {
        let lib = Library::demo();
        let gb = lib.total_bytes as f64 / 1e9;
        assert!((45.0..55.0).contains(&gb), "library is {gb:.1} GB");
    }

    #[test]
    fn search_and_filters_narrow_the_list_and_sorting_orders_it() {
        let lib = Library::demo();
        let all = lib.query(&Filter::default());
        assert_eq!(all.len(), DEMO_TRACKS);

        let f = Filter { query: "neon techno".into(), sort: SortBy::Bpm, ..Filter::default() };
        let hits = lib.query(&f);
        assert!(!hits.is_empty() && hits.len() < all.len());
        assert!(hits.windows(2).all(|w| lib.track(w[0]).bpm <= lib.track(w[1]).bpm));

        let key = Key { num: 8, major: false };
        let f = Filter { key_match: Some(key), bpm_band: 3, ..Filter::default() };
        for id in lib.query(&f) {
            let t = lib.track(id);
            assert!(key.mixes_with(t.key) && (125..=132).contains(&t.bpm));
        }
    }

    #[test]
    fn harmonic_mixing_follows_the_camelot_wheel() {
        let k = |num, major| Key { num, major };
        assert!(k(8, false).mixes_with(k(9, false)));
        assert!(k(12, false).mixes_with(k(1, false)));
        assert!(k(8, false).mixes_with(k(8, true)));
        assert!(!k(8, false).mixes_with(k(10, false)));
        assert!(!k(8, false).mixes_with(k(9, true)));
        assert_eq!(Key::parse("11B"), Some(k(11, true)));
        assert_eq!(Key::parse("5a"), Some(k(5, false)));
        assert_eq!(Key::parse("13A"), None);
    }

    #[test]
    fn a_prompt_is_read_into_a_brief_and_drafted() {
        let lib = Library::demo();
        let b = Brief::read("Peak-time techno, 130-136 BPM, 90 minutes", &lib);
        assert_eq!((b.genres.clone(), b.bpm, b.count), (vec![5], Some((130, 136)), 15));
        assert_eq!(Brief::read("warm deep house, 8 tracks", &lib).genres, vec![2]);
        let ids = lib.draft(&b);
        assert_eq!(ids.len(), 15);
        assert!(ids.iter().all(|&id| { let t = lib.track(id); t.genre == 5 && (130..=136).contains(&t.bpm) }));
        assert_eq!(Brief::read("", &lib).name, "Prompt Draft");
    }

    #[test]
    fn genres_of_a_real_library_are_ordered_by_how_common_they_are() {
        let mut rng = Rng::new(7);
        let mut tracks: Vec<Track> = (0..6).map(|id| demo_track(id, &mut rng)).collect();
        for (t, g) in tracks.iter_mut().zip([0u16, 1, 1, 2, 1, 2]) {
            t.genre = g;
        }
        let lib = Library::build(tracks, vec!["Rock".into(), "House".into(), "Ambient".into()], false);
        let names: Vec<&str> = lib.genres.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["House", "Ambient", "Rock"]);
        assert_eq!(lib.genre_counts, [3, 2, 1]);
        assert_eq!(lib.genre(lib.track(0)).name, "Rock");
    }
}
