# Accordeo

![Accordeo](accordeo.png)

A desktop app for DJs: browse a music library by its metadata, build a set in order, and
export it to a USB drive. Dark mode only, built on [Rune](https://github.com/anomalyco/rune).

## The library

Accordeo reads the data folder read-only: `library.db` (SQLite, table `tracks`), the MP3s its
rows point at, and cover thumbnails in `cache/art`. It never writes there.

- The folder is `%USERPROFILE%\mp2-ext`, or whatever `ACCORDEO_LIBRARY` names.
- Only rows with `status = 'ok'` whose file is still on disk are listed.
- Covers show when a thumbnail is already cached; other tracks get generated art. Rune has no
  HTTP client on desktop, so Accordeo does not fetch missing covers itself.
- Tracks noted as `preview only` are tagged PREVIEW; the "Full tracks" filter hides them.
- If the folder or database is missing, a generated demo library stands in (the top bar says
  "Demo library"; hover it for the reason). `ACCORDEO_DEMO=1` forces the demo.

Sets are saved to `%APPDATA%\Accordeo\sets.txt` whenever they change (real library only).

## What works

- Search, BPM bands, harmonic "In key" filter, genre and sortable columns over a virtualized list.
- Playback of the real files, with a waveform sampled from the audio that you can click or drag
  to seek. Space plays and pauses.
- Sets: add, remove, reorder, with key and tempo hints between neighbours.
- Export: copies the set's audio to a removable drive or any folder, numbered in set order, with
  an M3U8 playlist and a CSV track list. Shows real progress, can be cancelled, and skips files
  already on the drive.
- "Build from a prompt": a stand-in for the AI feature. It matches genre, tempo and length words
  only (`Brief` in `src/data.rs`); the dialog says the AI is not connected.

Not built yet: renaming or deleting sets, drag-and-drop reordering, volume control, the AI.

## Run

```
cargo run --release
```

`cargo test` runs the tests on the demo library. `cargo test -- --ignored --nocapture` also opens
the real library on this machine and samples waveforms from it.

Debug builds take snapshots without opening a window:

```
target/debug/accordeo.exe --scene playing --snap out.png --size 1440x900
```

Scenes: `playing`, `export`, `exporting`, `exported`, `prompt`, `search`.

## Layout

| file | what |
|---|---|
| `src/main.rs` | app state: filters, sets, player, export, saving |
| `src/data.rs` | tracks, genres, filter and sort, the prompt matcher, the demo generator |
| `src/source.rs` | reads `library.db` and finds cached covers |
| `src/store.rs` | saved sets |
| `src/wave.rs` | waveform sampling from MP3 |
| `src/export.rs` | removable drives, copying, playlist files |
| `src/gfx.rs`, `src/theme.rs` | shader effects, colours, icons, cover art |
| `src/view.rs`, `src/ui/` | the window and its panes |

Rune is pinned to one revision in `Cargo.toml`; keep every Rune crate on the same one.
