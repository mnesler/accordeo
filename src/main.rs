//! Accordeo: a DJ's library browser and playlist builder. Sort and filter tracks by their
//! metadata, build a set in order, and export it to a USB drive.
//!
//! The library comes from the data folder (`source`); without one, a generated demo library
//! stands in and "playing" a track only moves its playhead.

#![deny(unsafe_code)]

mod data;
mod export;
mod gfx;
mod source;
mod store;
mod theme;
mod ui;
mod view;
mod wave;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use rune::{App, AppSpec, ColorScheme, Image, ImageCache, Key, KeyEvent, Player as Audio, PlayerState, TextEdit, Titlebar, Tx, Waker};

use data::{Brief, Filter, Library, Nav, Playlist, SortBy, Track, totals};
use export::{Drive, Written};

/// Bars in the player's waveform.
pub const WAVE_BARS: usize = 200;

pub struct Player {
    pub track: Option<u32>,
    pub playing: bool,
    /// Seconds into the track.
    pub pos: f64,
    /// The clock at the last poll, to advance `pos` by real time when there is no audio.
    last: f64,
    /// The playing track's waveform. Flat until the file has been sampled.
    pub wave: Vec<f32>,
    /// The audio itself. None in the demo library, where only the playhead moves.
    audio: Option<Audio>,
    /// The waveform, on its way from the thread that samples the file.
    wave_from: Option<Receiver<Vec<f32>>>,
    /// Why the track would not play.
    pub error: Option<String>,
}

/// What the export thread reports.
pub enum Step {
    /// Tracks finished and bytes copied so far.
    Progress(usize, u64),
    Finished(Result<Written, String>),
}

/// The export dialog, one state at a time.
pub enum Export {
    Closed,
    /// Picking where to export: a listed drive or a folder chosen in the system dialog.
    Choose { drives: Vec<Drive>, pick: Option<usize>, folder: Option<PathBuf> },
    /// Copying. `done` tracks and `bytes` of `total` are on the drive so far.
    Running { tracks: usize, total: u64, done: usize, bytes: u64, steps: Receiver<Step>, cancel: Arc<AtomicBool> },
    Done { dir: PathBuf, tracks: usize, files: usize, bytes: u64, at: f64 },
    Failed { message: String },
}

pub struct State {
    pub lib: Arc<Library>,
    pub filter: Filter,
    pub search: TextEdit,
    /// Ids of the tracks the list shows, filtered and sorted.
    pub rows: Vec<u32>,
    pub playlists: Vec<Playlist>,
    /// The playlist being built, shown in the right panel.
    pub active: usize,
    pub selected: Option<u32>,
    pub player: Player,
    pub export: Export,
    /// The prompt dialog: describe a set and get a draft of it.
    pub prompt_open: bool,
    pub prompt: TextEdit,
    /// Cover thumbnails by track id, for the tracks that have one cached.
    pub covers: Vec<Option<Image>>,
    /// Why the real library could not be opened, when the demo stands in for it.
    pub notice: Option<String>,
    /// Wakes the window from another thread: audio state changes and finished waveforms.
    waker: Option<Waker>,
    images: Option<ImageCache>,
    /// The sets changed since they were last saved.
    unsaved: bool,
}

impl State {
    /// The real library when the data folder has one, else the demo.
    pub fn new() -> State {
        if std::env::var_os("ACCORDEO_DEMO").is_some() {
            return State::demo();
        }
        let opened = source::default_root().ok_or_else(|| "no home folder to look for the library in".to_string()).and_then(|root| source::open(&root));
        match opened {
            Ok(lib) => {
                let mut sets = store::load(&lib);
                if sets.is_empty() {
                    sets.push(Playlist { name: "New Set 1".into(), tracks: Vec::new(), hue: 320.0 });
                }
                State::with(lib, sets, None)
            }
            Err(why) => {
                let mut s = State::demo();
                s.notice = Some(why);
                s
            }
        }
    }

    pub fn demo() -> State {
        let lib = Library::demo();
        let sets = lib.demo_playlists();
        State::with(lib, sets, None)
    }

    fn with(lib: Library, playlists: Vec<Playlist>, notice: Option<String>) -> State {
        let lib = Arc::new(lib);
        let filter = Filter::default();
        let rows = lib.query(&filter);
        State {
            covers: lib.tracks.iter().map(|_| None).collect(),
            lib,
            filter,
            search: TextEdit::default(),
            rows,
            playlists,
            active: 0,
            selected: None,
            player: Player { track: None, playing: false, pos: 0.0, last: 0.0, wave: Vec::new(), audio: None, wave_from: None, error: None },
            export: Export::Closed,
            prompt_open: false,
            prompt: TextEdit::default(),
            notice,
            waker: None,
            images: None,
            unsaved: false,
        }
    }

    /// Called once the window exists: start decoding the cached covers.
    fn setup(&mut self, waker: Waker) {
        let images = ImageCache::new(waker.clone());
        for t in &self.lib.tracks {
            if let Some(path) = &t.art {
                // Thumbnails are small; ask for them at the largest size a cover is drawn.
                self.covers[t.id as usize] = Some(images.file_scaled(path, 64.0, 2.0));
            }
        }
        self.images = Some(images);
        self.waker = Some(waker);
    }

    pub fn refilter(&mut self) {
        self.filter.query.clone_from(&self.search.text);
        self.rows = self.lib.query(&self.filter);
    }

    pub fn set_nav(&mut self, nav: Nav) {
        self.filter.nav = nav;
        self.refilter();
    }

    /// A header click: sort by that column, or flip the direction when it already sorts.
    pub fn sort_by(&mut self, by: SortBy) {
        if self.filter.sort == by {
            self.filter.ascending = !self.filter.ascending;
        } else {
            self.filter.sort = by;
            self.filter.ascending = true;
        }
        self.refilter();
    }

    pub fn set(&self) -> &Playlist {
        &self.playlists[self.active]
    }

    pub fn in_set(&self, id: u32) -> bool {
        self.set().tracks.contains(&id)
    }

    /// Adds the track to the end of the set, or takes it out if it is already there.
    pub fn toggle_in_set(&mut self, id: u32) {
        let tracks = &mut self.playlists[self.active].tracks;
        match tracks.iter().position(|&t| t == id) {
            Some(i) => {
                tracks.remove(i);
            }
            None => tracks.push(id),
        }
        self.unsaved = true;
    }

    /// Moves the set's track at `i` one place up (`-1`) or down (`1`).
    pub fn move_in_set(&mut self, i: usize, by: isize) {
        let tracks = &mut self.playlists[self.active].tracks;
        let j = i as isize + by;
        if j >= 0 && (j as usize) < tracks.len() {
            tracks.swap(i, j as usize);
            self.unsaved = true;
        }
    }

    pub fn new_playlist(&mut self) {
        let n = self.playlists.len() + 1;
        self.playlists.push(Playlist { name: format!("New Set {n}"), tracks: Vec::new(), hue: (n as f32 * 67.0) % 360.0 });
        self.active = self.playlists.len() - 1;
        self.unsaved = true;
    }

    /// Builds a new set from the prompt and makes it the one being built.
    pub fn draft_from_prompt(&mut self) {
        let brief = Brief::read(&self.prompt.text, &self.lib);
        let tracks = self.lib.draft(&brief);
        let hue = (self.playlists.len() as f32 * 67.0 + 20.0) % 360.0;
        self.playlists.push(Playlist { name: brief.name, tracks, hue });
        self.active = self.playlists.len() - 1;
        self.prompt_open = false;
        self.unsaved = true;
    }

    pub fn play(&mut self, id: u32, clock: f64) {
        let lib = self.lib.clone();
        let tr = lib.track(id);
        self.player.audio = None;
        self.player.wave_from = None;
        self.player.error = None;
        match &tr.path {
            Some(path) => {
                let audio = Audio::audio(path.clone());
                if let Some(waker) = &self.waker {
                    audio.set_waker(waker.clone());
                }
                audio.play();
                self.player.audio = Some(audio);
                // Flat bars until the file has been sampled, off this thread.
                self.player.wave = vec![0.1; WAVE_BARS];
                let (send, wave_from) = channel();
                let (path, waker) = (path.clone(), self.waker.clone());
                std::thread::spawn(move || {
                    if let Some(peaks) = wave::peaks(&path, WAVE_BARS)
                        && send.send(peaks).is_ok()
                        && let Some(wake) = waker
                    {
                        wake();
                    }
                });
                self.player.wave_from = Some(wave_from);
            }
            None => self.player.wave = tr.demo_waveform(WAVE_BARS),
        }
        self.player.track = Some(id);
        self.player.playing = true;
        self.player.pos = 0.0;
        self.player.last = clock;
        self.selected = Some(id);
    }

    pub fn toggle_play(&mut self, clock: f64) {
        match self.player.track {
            Some(_) => {
                self.player.playing = !self.player.playing;
                self.player.last = clock;
                if let Some(audio) = &self.player.audio {
                    if self.player.playing { audio.play() } else { audio.pause() }
                }
            }
            None => {
                if let Some(&id) = self.selected.as_ref().or(self.rows.first()) {
                    self.play(id, clock);
                }
            }
        }
    }

    /// Plays the track after (`1`) or before (`-1`) the current one: in the set when the current
    /// track is part of it, otherwise in the list.
    pub fn skip(&mut self, by: isize, clock: f64) {
        let Some(now) = self.player.track else { return };
        let list: &[u32] = if self.in_set(now) { &self.set().tracks } else { &self.rows };
        let Some(i) = list.iter().position(|&t| t == now) else { return };
        if let Some(&id) = list.get((i as isize + by).max(0) as usize) {
            self.play(id, clock);
        }
    }

    pub fn seek(&mut self, fraction: f32) {
        if let Some(id) = self.player.track {
            self.player.pos = fraction.clamp(0.0, 1.0) as f64 * self.lib.track(id).secs as f64;
            if let Some(audio) = &self.player.audio {
                audio.seek(self.player.pos);
            }
        }
    }

    pub fn playing_track(&self) -> Option<&Track> {
        self.player.track.map(|id| self.lib.track(id))
    }

    pub fn open_export(&mut self) {
        let drives = export::removable_drives();
        let pick = (!drives.is_empty()).then_some(0);
        self.export = Export::Choose { drives, pick, folder: None };
    }

    /// Closes the export dialog, stopping a copy that is still running.
    pub fn close_export(&mut self) {
        if let Export::Running { cancel, .. } = &self.export {
            cancel.store(true, Ordering::Relaxed);
        }
        self.export = Export::Closed;
    }

    /// Starts copying the set to the chosen drive or folder on a worker thread.
    pub fn start_export(&mut self) {
        let Export::Choose { drives, pick, folder } = &self.export else { return };
        let Some(root) = folder.clone().or_else(|| pick.and_then(|i| drives.get(i)).map(|d| d.root.clone())) else { return };
        let (send, steps) = channel();
        let lib = self.lib.clone();
        let name = self.set().name.clone();
        let ids = self.set().tracks.clone();
        let total = ids.iter().map(|&id| lib.track(id)).filter(|t| t.path.is_some()).map(|t| t.bytes).sum();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tracks, stop, waker) = (ids.len(), cancel.clone(), self.waker.clone());
        std::thread::spawn(move || {
            let wake = || {
                if let Some(wake) = &waker {
                    wake();
                }
            };
            let result = export::write_playlist(&root, &name, &lib, &ids, &stop, &mut |done, bytes| {
                // The dialog may have been closed; then nobody is listening and that is fine.
                send.send(Step::Progress(done, bytes)).ok();
                wake();
            });
            send.send(Step::Finished(result.map_err(|e| e.to_string()))).ok();
            wake();
        });
        self.export = Export::Running { tracks, total, done: 0, bytes: 0, steps, cancel };
    }

    /// Advances the playhead and a running export, and saves changed sets. True when something
    /// visible changed.
    fn tick(&mut self, clock: f64) -> bool {
        let mut changed = false;
        if let Some(wave) = self.player.wave_from.as_ref().and_then(|from| from.try_recv().ok()) {
            self.player.wave = wave;
            self.player.wave_from = None;
            changed = true;
        }
        if let Some(id) = self.player.track {
            let secs = self.lib.track(id).secs as f64;
            let before = self.player.pos;
            let mut ended = false;
            match self.player.audio.as_ref().map(|a| (a.state(), a.time())) {
                Some((PlayerState::Failed(why), _)) => {
                    self.player.error = Some(why);
                    self.player.audio = None;
                    self.player.playing = false;
                    changed = true;
                }
                Some((PlayerState::Ended, _)) => ended = self.player.playing,
                Some((_, time)) => {
                    if self.player.playing {
                        self.player.pos = time.clamp(0.0, secs.max(time));
                    }
                }
                // No audio (the demo library): the playhead follows the clock.
                None => {
                    if self.player.playing {
                        self.player.pos += (clock - self.player.last).clamp(0.0, 0.5);
                        if self.player.pos >= secs {
                            self.player.pos = secs;
                            ended = true;
                        }
                    }
                }
            }
            if ended {
                // At the end of a track the next one starts, when there is one.
                self.player.playing = false;
                self.skip(1, clock);
                changed = true;
            }
            // A commit every fifth of a second is plenty for the waveform's bars.
            changed |= (before * 5.0) as u64 != (self.player.pos * 5.0) as u64;
        }
        self.player.last = clock;

        if let Export::Running { done, bytes, steps, cancel, .. } = &mut self.export {
            let mut finished = None;
            loop {
                match steps.try_recv() {
                    Ok(Step::Progress(d, b)) => {
                        (*done, *bytes) = (d, b);
                        changed = true;
                    }
                    Ok(Step::Finished(result)) => {
                        finished = Some(result);
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        finished = Some(Err("The export stopped unexpectedly.".into()));
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                }
            }
            match finished {
                Some(Ok(w)) => {
                    self.export = Export::Done { dir: w.dir, tracks: w.tracks, files: w.files, bytes: w.bytes, at: clock };
                    changed = true;
                }
                Some(Err(_)) if cancel.load(Ordering::Relaxed) => {
                    self.export = Export::Closed;
                    changed = true;
                }
                Some(Err(message)) => {
                    self.export = Export::Failed { message };
                    changed = true;
                }
                None => {}
            }
        }

        if self.unsaved {
            self.unsaved = false;
            // The demo's sets are generated each run; only a real library's are kept.
            if !self.lib.demo
                && let Err(why) = store::save(&self.lib, &self.playlists)
            {
                self.notice = Some(format!("Could not save sets: {why}"));
                changed = true;
            }
        }
        changed
    }

    /// Bytes the active set would put on a drive.
    pub fn export_bytes(&self) -> u64 {
        totals(&self.lib, &self.set().tracks).bytes
    }
}

fn setup(s: &mut State, waker: Waker) {
    s.setup(waker);
}

fn poll(s: &mut State, clock: f64, _: &mut Tx) -> bool {
    s.tick(clock)
}

/// Keys no control took: Space plays and pauses.
fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.text_focused() {
        return false;
    }
    match &ev.key {
        Key::Text(t) if t == " " => {
            s.toggle_play(tx.clock());
            true
        }
        _ => false,
    }
}

/// A track part-way through, for snapshots. Sets the playhead without starting any audio.
fn scene_playing(s: &mut State) {
    let Some(&id) = s.playlists.first().and_then(|p| p.tracks.get(2)).or(s.rows.get(2)) else { return };
    s.player.wave = s.lib.track(id).demo_waveform(WAVE_BARS);
    s.player.track = Some(id);
    s.player.playing = true;
    s.player.pos = 96.0;
    s.selected = Some(id);
}

fn main() {
    App::new(AppSpec::<State> {
        min_size: Some((1240.0, 720.0)),
        scenes: &[
            ("playing", scene_playing),
            ("export", |s| {
                scene_playing(s);
                s.export = Export::Choose {
                    drives: vec![Drive { root: PathBuf::from("E:\\"), label: "DJ SETS".into(), free: 21_400_000_000, total: 64_000_000_000 }],
                    pick: Some(0),
                    folder: None,
                };
            }),
            ("exporting", |s| {
                scene_playing(s);
                let (_, steps) = channel();
                // Leak the sender's end being gone: a snapshot draws one frame and never polls.
                s.export = Export::Running { tracks: 11, total: 155_000_000, done: 4, bytes: 61_000_000, steps, cancel: Arc::new(AtomicBool::new(false)) };
            }),
            ("exported", |s| {
                scene_playing(s);
                s.export = Export::Done { dir: PathBuf::from("E:\\Accordeo\\Friday Warehouse"), tracks: 11, files: 11, bytes: 155_000_000, at: 0.0 };
            }),
            ("prompt", |s| {
                scene_playing(s);
                s.prompt_open = true;
                s.prompt.replace_text("Techno, 130-136 BPM, 90 minutes");
            }),
            ("search", |s| {
                s.search.replace_text("neon");
                s.refilter();
                s.sort_by(SortBy::Bpm);
            }),
        ],
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("Accordeo", (1440.0, 900.0), State::new, view::view)
    })
    .color_scheme(ColorScheme::Dark)
    // No system title bar: the top bar is the drag band and draws its own window buttons.
    .titlebar(Titlebar::new(view::TOP_BAR_H).controls(false))
    .compositor(gfx::Gfx::default())
    .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn runtime() -> Runtime<State> {
        let mut rt = Runtime::new(State::demo(), view::view, (1440.0, 900.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt
    }

    fn click(rt: &mut Runtime<State>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element keyed {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn a_header_click_sorts_and_a_second_click_reverses() {
        let mut rt = runtime();
        click(&mut rt, "sort-bpm");
        let bpm = |rt: &Runtime<State>, i: usize| rt.state.lib.track(rt.state.rows[i]).bpm;
        assert!(bpm(&rt, 0) <= bpm(&rt, 200));
        let lowest = bpm(&rt, 0);
        click(&mut rt, "sort-bpm");
        assert!(bpm(&rt, 0) > lowest);
    }

    #[test]
    fn the_add_button_puts_a_track_in_the_set_and_takes_it_out_again() {
        let mut rt = runtime();
        let id = rt.state.rows[1];
        let before = rt.state.set().tracks.len();
        click(&mut rt, &format!("add-{id}"));
        assert_eq!(rt.state.set().tracks.last(), Some(&id));
        click(&mut rt, &format!("add-{id}"));
        assert_eq!(rt.state.set().tracks.len(), before);
    }

    #[test]
    fn a_prompt_drafts_a_new_set() {
        let mut rt = runtime();
        let sets = rt.state.playlists.len();
        rt.state.prompt.replace_text("deep house, 8 tracks");
        click(&mut rt, "prompt-open");
        assert!(rt.state.prompt_open);
        click(&mut rt, "prompt-go");
        assert!(!rt.state.prompt_open);
        assert_eq!(rt.state.playlists.len(), sets + 1);
        assert_eq!(rt.state.set().tracks.len(), 8);
        assert_eq!(rt.state.set().name, "Deep House 8 Tracks");
    }

    #[test]
    fn choosing_a_genre_filters_the_list() {
        let mut rt = runtime();
        click(&mut rt, "nav-genre-5");
        assert!(!rt.state.rows.is_empty());
        assert!(rt.state.rows.iter().all(|&id| rt.state.lib.track(id).genre == 5));
    }

    #[test]
    fn playing_moves_the_playhead_and_the_set_reorders() {
        let mut s = State::demo();
        let first = s.set().tracks[0];
        let second = s.set().tracks[1];
        s.move_in_set(0, 1);
        assert_eq!(&s.set().tracks[..2], &[second, first]);
        s.move_in_set(0, -1);
        assert_eq!(s.set().tracks[0], second);

        s.play(second, 10.0);
        assert!(s.tick(10.4));
        assert!((s.player.pos - 0.4).abs() < 1e-6);
        s.seek(0.5);
        assert!((s.player.pos - s.lib.track(second).secs as f64 / 2.0).abs() < 1e-6);
        // At the end of a set track, the next one starts.
        s.seek(1.0);
        s.tick(10.5);
        assert_eq!(s.player.track, Some(first));
    }
}
