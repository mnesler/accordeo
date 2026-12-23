//! The window's panes.

pub mod export_dialog;
pub mod library;
pub mod player;
pub mod prompt_dialog;
pub mod set;

use rune::{Color, El, el, row};

use crate::State;
use crate::data::{Key, Track};
use crate::theme::*;

/// A key in its wheel colour. `lit` marks a key that mixes with the track being matched.
pub fn key_chip(key: Key, label: &str, lit: bool) -> El {
    let hue = key.hue();
    row()
        .w(38.0)
        .h(21.0)
        .radius(6.0)
        .center()
        .fill(neon_a(hue, if lit { 0.3 } else { 0.14 }))
        .border(1.0, neon_a(hue, if lit { 0.9 } else { 0.0 }))
        .child(num(label.to_string(), 11.5, 650.0, c(neon_hex(hue, 0.74))))
}

/// The track's cover at `size`: its thumbnail when one is cached, else generated art.
pub fn cover(s: &State, tr: &Track, size: f32) -> El {
    art(tr, s.lib.genre(tr).hue, s.covers.get(tr.id as usize).and_then(Option::as_ref), size)
}

/// Marks a track that is only a short preview of the full thing.
pub fn preview_tag() -> El {
    el().px(5.0).py(1.0).radius(4.0).fill(neon_a(40.0, 0.16)).child(t("PREVIEW", 9.0, 700.0, 0xe0a04a))
}

/// A round icon button.
pub fn icon_button(key: String, label: &str, kind: Icon, size: f32, color: Color) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .size(size, size)
        .radius(size / 2.0)
        .center()
        .hover_fill(ca(0xffffff, 0.09))
        .press_scale(0.92)
        .child(icon(kind, (size * 0.5).max(11.0), color))
}
