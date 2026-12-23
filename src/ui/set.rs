//! The set being built: its tracks in play order, how each one leads into the next, and Export.

use rune::{El, ScrollSpec, Tx, col, el, row, spacer};

use crate::data::{Track, format_bytes, format_duration, totals};
use crate::theme::*;
use crate::ui::{cover, icon_button, key_chip};
use crate::view::SET_W;
use crate::State;

pub fn view(s: &State) -> El {
    let set = s.set();
    let sum = totals(&s.lib, &set.tracks);
    let in_key = set.tracks.windows(2).filter(|w| s.lib.track(w[0]).key.mixes_with(s.lib.track(w[1]).key)).count();
    let joins = set.tracks.len().saturating_sub(1);

    let mut facts = row().gap(14.0).center_y().child(fact(set.tracks.len().to_string(), "tracks")).child(fact(format_duration(sum.secs), "long"));
    if let Some((lo, hi)) = sum.bpm {
        facts = facts.child(fact(if lo == hi { lo.to_string() } else { format!("{lo}–{hi}") }, "BPM"));
    }
    let flow = if joins == 0 {
        t("Add tracks from the library with +", 12.0, 450.0, MUTED)
    } else {
        let all = in_key == joins;
        row()
            .gap(7.0)
            .center_y()
            .child(el().size(7.0, 7.0).radius(3.5).fill(if all { neon(150.0) } else { neon(40.0) }))
            .child(num(format!("{in_key} of {joins} transitions in key"), 12.0, 480.0, c(MUTED)))
    };

    let head = col()
        .w_full()
        .px(18.0)
        .pt(18.0)
        .pb(14.0)
        .gap(10.0)
        .child(caption("Building set"))
        .child(t(set.name.clone(), 21.0, 720.0, TEXT).truncate())
        .child(facts)
        .child(flow)
        .child(export_button(set.hue, set.tracks.is_empty(), format_bytes(sum.bytes)));

    let mut list = col().w_full().pb(12.0);
    for (i, &id) in set.tracks.iter().enumerate() {
        let tr = s.lib.track(id);
        list = list.child(set_row(s, i, tr, set.tracks.len()));
        if let Some(&next) = set.tracks.get(i + 1) {
            list = list.child(transition(tr, s.lib.track(next), i));
        }
    }
    col()
        .w(SET_W)
        .h_full()
        .fill(c(PANEL))
        .child(head)
        .child(el().w_full().h(1.0).fill(hair()))
        .child(col().key("set-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(list))
}

fn fact(value: String, unit: &str) -> El {
    row().gap(5.0).items_end().child(num(value, 14.0, 650.0, c(TEXT))).child(t(unit.to_string(), 11.5, 450.0, FAINT))
}

fn export_button(hue: f32, empty: bool, size: String) -> El {
    // Quiet on purpose: a tinted outline in the set's colour, no gradient and no glow.
    let ink = c(neon_hex(hue, 0.78));
    let b = row()
        .key("export")
        .role("button")
        .label("Export to USB")
        .w(SET_W - 36.0)
        .h(38.0)
        .mt(4.0)
        .radius(10.0)
        .center()
        .gap(9.0)
        .fill(neon_a(hue, 0.10))
        .border(1.0, neon_a(hue, 0.45))
        .child(icon(Icon::Usb, 15.0, ink))
        .child(t("Export to USB", 13.5, 620.0, TEXT))
        .child(num(size, 12.0, 500.0, c(MUTED)));
    if empty {
        return b.opacity(0.35);
    }
    b.hover_fill(neon_a(hue, 0.18)).press_scale(0.98).on_press(|s: &mut State| s.open_export())
}

fn set_row(s: &State, i: usize, tr: &Track, len: usize) -> El {
    let id = tr.id;
    let playing = s.player.track == Some(id);
    let names = col().min_w(0.0)
        .grow(1.0)
        .gap(2.0)
        .child(t(tr.title.clone(), 13.0, 560.0, TEXT).color(if playing { c(neon_hex(HOT, 0.74)) } else { c(TEXT) }).truncate())
        .child(t(tr.artist.clone(), 11.5, 450.0, MUTED).truncate());
    let faint = c(FAINT);
    let mut tools = row().gap(0.0).center_y();
    if i > 0 {
        tools = tools.child(icon_button(format!("up-{id}"), "Move up", Icon::Up, 24.0, faint).on_press(move |s: &mut State| s.move_in_set(i, -1)));
    }
    if i + 1 < len {
        tools = tools.child(icon_button(format!("down-{id}"), "Move down", Icon::Down, 24.0, faint).on_press(move |s: &mut State| s.move_in_set(i, 1)));
    }
    tools = tools.child(icon_button(format!("drop-{id}"), "Remove from set", Icon::Close, 24.0, faint).on_press(move |s: &mut State| s.toggle_in_set(id)));

    row()
        .key(format!("set-row-{id}"))
        .w_full()
        .h(50.0)
        .pl(18.0)
        .pr(10.0)
        .gap(10.0)
        .center_y()
        .hover_fill(ca(0xffffff, 0.04))
        .on_press(move |s: &mut State| s.selected = Some(id))
        .on_double_press(move |s: &mut State, tx: &mut Tx| s.play(id, tx.clock()))
        .child(row().w(16.0).child(num((i + 1).to_string(), 11.5, 500.0, if playing { neon(HOT) } else { faint })))
        .child(cover(s, tr, 34.0))
        .child(names)
        .child(col().gap(3.0).items_end().child(key_chip(tr.key, &tr.key_text, false)).child(num(tr.bpm_text.clone(), 11.0, 500.0, c(MUTED))))
        .child(tools)
}

/// How one track leads into the next: whether the keys mix and how far the tempo moves.
fn transition(from: &Track, to: &Track, i: usize) -> El {
    let in_key = from.key.mixes_with(to.key);
    let step = to.bpm as i32 - from.bpm as i32;
    let tempo = match step {
        0 => "same tempo".to_string(),
        d => format!("{d:+} BPM"),
    };
    // A jump of more than 6 % is hard to beatmatch without the pitch change being heard.
    let far = step.unsigned_abs() as f32 > from.bpm as f32 * 0.06;
    let hue = if in_key && !far { 150.0 } else { 40.0 };
    row()
        .key(format!("join-{i}"))
        .w_full()
        .h(18.0)
        .pl(22.0)
        .pr(18.0)
        .gap(8.0)
        .center_y()
        .child(el().w(1.0).h(18.0).fill(neon_a(hue, 0.5)))
        .child(el().size(5.0, 5.0).radius(2.5).fill(neon(hue)))
        .child(num(format!("{}  ·  {tempo}", if in_key { "in key" } else { "key clash" }), 10.5, 500.0, if in_key && !far { c(FAINT) } else { c(neon_hex(40.0, 0.62)) }))
        .child(spacer())
}
