//! The export dialog: pick a drive (or a folder), watch it write, see where it went.

use rune::{El, FileDialogOptions, Tx, col, el, row, spacer};

use crate::data::{format_bytes, totals};
use crate::export::Drive;
use crate::gfx::{ELECTRIC, GLOW, SHIMMER, SPARKLES};
use crate::theme::*;
use crate::{Export, State};

const W: f32 = 520.0;

pub fn view(s: &State) -> El {
    let set = s.set();
    let sum = totals(&s.lib, &set.tracks);
    let body = match &s.export {
        Export::Closed => col(),
        Export::Choose { drives, pick, folder } => choose(s, drives, *pick, folder.as_deref(), sum.bytes),
        Export::Running { tracks, total, done, bytes, .. } => running(*tracks, *total, *done, *bytes),
        Export::Done { dir, tracks, files, bytes, at } => done(dir, *tracks, *files, *bytes, *at),
        Export::Failed { message } => failed(message),
    };
    let title = match &s.export {
        Export::Done { .. } => "Export complete".to_string(),
        Export::Failed { .. } => "Export failed".to_string(),
        _ => format!("Export “{}”", set.name),
    };
    let mut dialog = col()
        .key("export-dialog")
        .w(W)
        .radius(20.0)
        .fill(c(PANEL))
        .border(1.0, ca(0xffffff, 0.1))
        .shadow(24.0, 70.0, ca(0x000000, 0.7))
        .modal(true, |s: &mut State| s.close_export())
        .on_escape(|s: &mut State, _: &mut Tx| s.close_export());
    if matches!(s.export, Export::Running { .. }) {
        // Lightning round the dialog's edge while the drive is being written.
        dialog = dialog.child(fx(ELECTRIC, [0.9, 3.0, 1.0, set.hue]).absolute(0.0, 0.0).w_full().h_full().radius(20.0).effect_bleed(24.0));
    }
    dialog = dialog.child(
        col()
            .w_full()
            .padding(26.0)
            .gap(18.0)
            .child(
                col().gap(5.0).child(t(title, 20.0, 720.0, TEXT)).child(num(
                    format!("{} tracks  ·  {}", set.tracks.len(), format_bytes(sum.bytes)),
                    12.5,
                    480.0,
                    c(MUTED),
                )),
            )
            .child(body),
    );
    el().key("export-backdrop").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().backdrop_blur(14.0).fill(ca(0x05050a, 0.62)).child(dialog)
}

pub fn button(key: &str, label: &str, primary: bool, enabled: bool) -> El {
    let b = row()
        .key(key.to_string())
        .role("button")
        .h(38.0)
        .px(18.0)
        .radius(19.0)
        .center()
        .child(t(label.to_string(), 13.5, 640.0, if primary { 0xffffff } else { TEXT }));
    let b = if primary {
        b.linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, neon(HOT)), (1.0, neon(DEEP))])
    } else {
        b.fill(ca(0xffffff, 0.07)).hover_fill(ca(0xffffff, 0.12))
    };
    if enabled { b.press_scale(0.96) } else { b.opacity(0.35) }
}

fn target_row(key: String, on: bool, kind: Icon, title: String, detail: String, meter: Option<f32>) -> El {
    let mut text = col().grow(1.0).min_w(0.0).gap(3.0).child(t(title, 13.5, 600.0, TEXT).truncate()).child(num(detail, 12.0, 450.0, c(MUTED)).truncate());
    if let Some(used) = meter {
        text = text.child(
            el().w_full().h(4.0).mt(4.0).radius(2.0).fill(ca(0xffffff, 0.08)).child(el().absolute(0.0, 0.0).w(((W - 52.0 - 28.0 - 54.0) * used.clamp(0.0, 1.0)).max(4.0)).h(4.0).radius(2.0).fill(neon(COOL))),
        );
    }
    row()
        .key(key)
        .role("button")
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(14.0)
        .radius(12.0)
        .center_y()
        .fill(if on { neon_a(HOT, 0.12) } else { ca(0xffffff, 0.04) })
        .hover_fill(if on { neon_a(HOT, 0.15) } else { ca(0xffffff, 0.07) })
        .border(1.0, if on { neon_a(HOT, 0.8) } else { hair() })
        .child(row().size(40.0, 40.0).radius(10.0).center().fill(ca(0xffffff, 0.06)).child(icon(kind, 18.0, if on { neon(HOT) } else { c(MUTED) })))
        .child(text)
}

fn choose(s: &State, drives: &[Drive], pick: Option<usize>, folder: Option<&std::path::Path>, bytes: u64) -> El {
    let mut list = col().w_full().gap(8.0);
    for (i, d) in drives.iter().enumerate() {
        let on = folder.is_none() && pick == Some(i);
        let detail = format!("{}  ·  {} free of {}", d.root.display(), format_bytes(d.free), format_bytes(d.total));
        let used = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
        list = list.child(target_row(format!("drive-{i}"), on, Icon::Usb, d.label.clone(), detail, Some(used)).on_press(move |s: &mut State| {
            if let Export::Choose { pick, folder, .. } = &mut s.export {
                *pick = Some(i);
                *folder = None;
            }
        }));
    }
    if drives.is_empty() {
        list = list.child(
            col()
                .w_full()
                .px(14.0)
                .py(12.0)
                .gap(3.0)
                .radius(12.0)
                .border(1.0, hair())
                .child(t("No USB drive found", 13.5, 600.0, TEXT))
                .child(t("Plug one in and reopen this dialog, or choose a folder below.", 12.0, 450.0, MUTED)),
        );
    }
    let (title, detail) = match folder {
        Some(p) => ("Folder".to_string(), p.display().to_string()),
        None => ("Choose a folder…".to_string(), "Any drive or folder, including USB drives not listed above".to_string()),
    };
    list = list.child(target_row("pick-folder".into(), folder.is_some(), Icon::Folder, title, detail, None).on_press(|_: &mut State, tx: &mut Tx| {
        let options = FileDialogOptions { title: "Export set to".into(), ..FileDialogOptions::default() };
        tx.open_folder(options, |s: &mut State, answer, _: &mut Tx| {
            if let (Ok(Some(path)), Export::Choose { folder, .. }) = (answer, &mut s.export) {
                *folder = Some(path);
            }
        });
    }));

    let free = if folder.is_some() { None } else { pick.and_then(|i| drives.get(i)).map(|d| d.free) };
    let fits = free.is_none_or(|f| f >= bytes);
    let ready = (folder.is_some() || pick.is_some()) && !s.set().tracks.is_empty() && fits;
    let note = if !fits {
        t("This set is larger than the free space on that drive.", 12.0, 550.0, 0xffb547)
    } else if s.lib.demo {
        t("Writes the playlist (M3U8) and a track list (CSV) into an Accordeo folder. The demo library has no audio files to copy.", 12.0, 450.0, FAINT)
    } else {
        t(
            "Copies the audio files, numbered in set order, into an Accordeo folder on the drive, with a playlist (M3U8) and a track list (CSV). Files already there are kept.",
            12.0,
            450.0,
            FAINT,
        )
    };
    let mut go = button("export-go", "Export", true, ready);
    if ready {
        go = go.on_press(|s: &mut State| s.start_export());
    }
    col()
        .w_full()
        .gap(16.0)
        .child(list)
        .child(note.wrap())
        .child(row().w_full().gap(10.0).center_y().child(spacer()).child(button("export-cancel", "Cancel", false, true).on_press(|s: &mut State| s.close_export())).child(go))
}

fn running(tracks: usize, total: u64, done: usize, bytes: u64) -> El {
    let w = W - 52.0;
    // By bytes when there is audio to copy, so one long mix does not stall the bar.
    let progress = if total > 0 { (bytes as f64 / total as f64) as f32 } else { done as f32 / tracks.max(1) as f32 }.clamp(0.0, 1.0);
    let fill = (w * progress).max(8.0);
    let bar = el().w(w).h(8.0).radius(4.0).fill(ca(0xffffff, 0.08)).child(
        el().absolute(0.0, 0.0)
            .w(fill)
            .h(8.0)
            .radius(4.0)
            .linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, neon(HOT)), (1.0, neon(COOL))])
            .child(fx(SHIMMER, [0.6, 1.1, 46.0, 0.0]).absolute(0.0, 0.0).w(fill).h(8.0).radius(4.0)),
    );
    let amount = if total > 0 { format!("{} of {}", format_bytes(bytes), format_bytes(total)) } else { String::new() };
    col()
        .w_full()
        .gap(12.0)
        .child(bar)
        .child(row().w_full().child(t("Copying to drive…", 13.0, 500.0, MUTED)).child(spacer()).child(num(format!("{} of {tracks} tracks", done.min(tracks)), 13.0, 600.0, c(TEXT))))
        .child(row().w_full().center_y().child(t("Keep the drive plugged in.", 12.0, 450.0, FAINT)).child(spacer()).child(num(amount, 12.0, 450.0, c(FAINT))))
        .child(row().w_full().child(spacer()).child(button("export-stop", "Cancel", false, true).on_press(|s: &mut State| s.close_export())))
}

fn done(dir: &std::path::Path, tracks: usize, files: usize, bytes: u64, at: f64) -> El {
    let what = if files > 0 { format!("{tracks} tracks on the drive  ·  {}", format_bytes(bytes)) } else { format!("{tracks} tracks listed") };
    let shown = dir.to_path_buf();
    let badge = el()
        .size(52.0, 52.0)
        .child(fx(GLOW, [0.0, 150.0, 0.8, 18.0]).absolute(0.0, 0.0).size(52.0, 52.0).radius(26.0).effect_bleed(46.0))
        .child(fx(SPARKLES, [at as f32, 16.0, 10.0, 150.0]).absolute(0.0, 0.0).size(52.0, 52.0).radius(26.0).effect_bleed(90.0))
        .child(row().absolute(0.0, 0.0).size(52.0, 52.0).radius(26.0).center().fill(neon(150.0)).child(icon(Icon::Check, 24.0, c(0x06140c))));
    col()
        .w_full()
        .gap(16.0)
        .child(
            row()
                .w_full()
                .gap(16.0)
                .center_y()
                .child(badge)
                .child(col().grow(1.0).min_w(0.0).gap(4.0).child(t(what, 15.0, 650.0, TEXT)).child(t(dir.display().to_string(), 12.5, 450.0, MUTED).truncate_middle())),
        )
        .child(t("Eject the drive from Windows before unplugging it.", 12.0, 450.0, FAINT))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(spacer())
                .child(button("export-reveal", "Show in Explorer", false, true).on_press(move |_: &mut State, tx: &mut Tx| {
                    // A drive unplugged since the export makes this fail; there is then nothing to show.
                    tx.reveal_path(&shown).ok();
                }))
                .child(button("export-close", "Done", true, true).on_press(|s: &mut State| s.close_export())),
        )
}

fn failed(message: &str) -> El {
    col()
        .w_full()
        .gap(16.0)
        .child(t("Nothing was exported. The drive may be full, write-protected or unplugged.", 13.0, 500.0, TEXT).wrap())
        .child(el().w_full().padding(12.0).radius(10.0).fill(ca(0xff4d4d, 0.1)).border(1.0, ca(0xff4d4d, 0.4)).child(t(message.to_string(), 12.5, 500.0, 0xff8f8f).wrap()))
        .child(row().w_full().gap(10.0).child(spacer()).child(button("export-retry", "Choose another drive", false, true).on_press(|s: &mut State| s.open_export())).child(button("export-close", "Close", true, true).on_press(|s: &mut State| s.close_export())))
}
