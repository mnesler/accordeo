//! The library: a header for what is being browsed, the filters, sortable columns and the
//! virtualized track list. Only the rows on screen are built, so the list costs the same at
//! 3,000 tracks or 300,000.

use std::borrow::Cow;

use rune::{El, GrowthSpec, ScrollSpec, Tx, col, el, row, spacer};

use crate::data::{BPM_BANDS, Key, Nav, SortBy, format_bytes, format_count, format_duration, totals};
use crate::gfx::{GLOW, GRAIN, MESH};
use crate::theme::*;
use crate::ui::{cover as cover_art, icon_button, key_chip, preview_tag};
use crate::State;

const ROW_H: f32 = 54.0;

/// Which optional columns fit the pane.
#[derive(Clone, Copy)]
struct Columns {
    genre: bool,
}

impl Columns {
    fn fit(width: f32) -> Columns {
        Columns { genre: width >= 640.0 }
    }
}

pub fn view(s: &State, width: f32) -> El {
    let cols = Columns::fit(width);
    let list = col().key("tracks").w_full().growth(GrowthSpec::default()).virtual_rows(
        s.rows.len(),
        ROW_H,
        |s: &State, i| Cow::Owned(format!("t{}", s.rows[i])),
        move |s: &State, i| track_row(s, i, cols),
    );
    let body = if s.rows.is_empty() {
        col()
            .w_full()
            .grow(1.0)
            .center()
            .gap(6.0)
            .child(t("No tracks match", 16.0, 620.0, TEXT))
            .child(t("Try a different search, or clear a filter above.", 13.0, 450.0, MUTED))
    } else {
        col().key("tracks-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(list)
    };
    col().grow(1.0).h_full().min_w(0.0).child(hero(s)).child(filters(s)).child(header(s, cols)).child(body)
}

fn hero(s: &State) -> El {
    let (title, hue): (&str, f32) = match s.filter.nav {
        Nav::All => ("All tracks", HOT),
        Nav::Recent => ("Recently liked", COOL),
        Nav::Mixes => ("Long mixes", DEEP),
        Nav::Genre(g) => (s.lib.genres[g as usize].name.as_str(), s.lib.genres[g as usize].hue),
    };
    let sum = totals(&s.lib, &s.rows);
    let facts = format!("{} tracks  ·  {}  ·  {}", format_count(s.rows.len()), format_duration(sum.secs), format_bytes(sum.bytes));
    el().w_full()
        .h(128.0)
        .clip_rounded(0.0)
        .child(fx(MESH, [hue, 0.22, 3.0, 0.75]).key("hero-mesh").absolute(0.0, 0.0).w_full().h(128.0))
        .child(fx(GRAIN, [0.05, 0.0, 0.0, 0.0]).absolute(0.0, 0.0).w_full().h(128.0))
        // Fade the bottom into the page so the filters sit on a calm surface.
        .child(el().absolute(0.0, 64.0).w_full().h(64.0).linear_gradient(std::f32::consts::PI, [(0.0, ca(BG, 0.0)), (1.0, ca(BG, 0.92))]))
        .child(
            col()
                .absolute(0.0, 0.0)
                .w_full()
                .h(128.0)
                .px(24.0)
                .pb(18.0)
                .gap(4.0)
                .justify_end()
                .child(t(title.to_string(), 34.0, 760.0, TEXT).text_shadow(0.0, 2.0, 16.0, ca(0x000000, 0.45)))
                .child(num(facts, 13.0, 500.0, ca(0xffffff, 0.78))),
        )
}

fn chip(key: String, label: String, on: bool, hue: f32) -> El {
    row()
        .key(key)
        .role("button")
        .h(28.0)
        .px(12.0)
        .radius(14.0)
        .center()
        .fill(if on { neon_a(hue, 0.2) } else { ca(0xffffff, 0.045) })
        .hover_fill(if on { neon_a(hue, 0.26) } else { ca(0xffffff, 0.09) })
        .border(1.0, if on { neon_a(hue, 0.75) } else { hair() })
        .child(num(label, 12.0, if on { 620.0 } else { 500.0 }, if on { c(neon_hex(hue, 0.8)) } else { c(MUTED) }))
}

fn filters(s: &State) -> El {
    let mut bar = row().w_full().h(52.0).px(24.0).gap(6.0).center_y();
    for (i, (label, ..)) in BPM_BANDS.iter().enumerate() {
        bar = bar.child(chip(format!("bpm-{i}"), (*label).into(), s.filter.bpm_band == i, COOL).on_press(move |s: &mut State| {
            s.filter.bpm_band = i;
            s.refilter();
        }));
    }
    bar = bar.child(el().w(1.0).h(18.0).mx(4.0).fill(hair()));

    // Harmonic match: keep only tracks that mix with the selected (or playing) track's key.
    let reference: Option<Key> = s.selected.or(s.player.track).map(|id| s.lib.track(id).key);
    let label = match (s.filter.key_match, reference) {
        (Some(k), _) => format!("In key · {}", k.label()),
        (None, Some(k)) => format!("In key · {}", k.label()),
        (None, None) => "In key".into(),
    };
    bar = bar.child(chip("key-match".into(), label, s.filter.key_match.is_some(), HOT).on_press(move |s: &mut State| {
        s.filter.key_match = if s.filter.key_match.is_some() { None } else { reference };
        s.refilter();
    }));
    // Some tracks are only a short preview of the real thing; this leaves them out.
    bar = bar.child(chip("full-only".into(), "Full tracks".into(), s.filter.full_only, 40.0).on_press(|s: &mut State| {
        s.filter.full_only = !s.filter.full_only;
        s.refilter();
    }));
    bar.child(spacer())
}

fn sort_cell(s: &State, key: &str, label: &str, by: SortBy, width: Option<f32>) -> El {
    let on = s.filter.sort == by;
    let mut cell = row()
        .key(format!("sort-{key}"))
        .role("button")
        .label(format!("Sort by {label}"))
        .h(30.0)
        .gap(4.0)
        .center_y()
        .child(t(label.to_uppercase(), 10.5, 650.0, if on { TEXT } else { FAINT }));
    if on {
        cell = cell.child(icon(if s.filter.ascending { Icon::Up } else { Icon::Down }, 10.0, neon(HOT)));
    }
    cell = cell.on_press(move |s: &mut State| s.sort_by(by));
    match width {
        Some(w) => cell.w(w),
        None => cell.grow(1.0),
    }
}

fn header(s: &State, cols: Columns) -> El {
    let mut h = row()
        .w_full()
        .h(32.0)
        .px(24.0)
        .gap(12.0)
        .center_y()
        .child(sort_cell(s, "added", "#", SortBy::Added, Some(30.0)))
        .child(el().w(38.0))
        .child(row().grow(1.0).gap(14.0).child(sort_cell(s, "title", "Title", SortBy::Title, Some(48.0))).child(sort_cell(s, "artist", "Artist", SortBy::Artist, Some(60.0))));
    if cols.genre {
        h = h.child(sort_cell(s, "genre", "Genre", SortBy::Genre, Some(140.0)));
    }
    h = h.child(sort_cell(s, "bpm", "BPM", SortBy::Bpm, Some(44.0))).child(sort_cell(s, "key", "Key", SortBy::Key, Some(42.0)));
    h = h.child(sort_cell(s, "time", "Time", SortBy::Time, Some(54.0))).child(el().w(30.0));
    col().w_full().child(h).child(el().w_full().h(1.0).fill(hair()))
}

fn track_row(s: &State, i: usize, cols: Columns) -> El {
    let id = s.rows[i];
    let tr = s.lib.track(id);
    let playing = s.player.track == Some(id);
    let selected = s.selected == Some(id);
    let in_set = s.in_set(id);
    let genre = s.lib.genre(tr);
    let hue = genre.hue;

    let lead = if playing {
        row().w(30.0).center().child(icon(if s.player.playing { Icon::Pause } else { Icon::Play }, 12.0, neon(HOT)))
    } else {
        row().w(30.0).child(num((i + 1).to_string(), 12.0, 450.0, c(FAINT)))
    };
    let mut cover = el().size(38.0, 38.0);
    if playing {
        cover = cover.child(fx(GLOW, [0.0, hue, 0.55, 12.0]).absolute(0.0, 0.0).size(38.0, 38.0).radius(5.0).effect_bleed(26.0));
    }
    cover = cover.child(cover_art(s, tr, 38.0).absolute(0.0, 0.0));

    let names = col().min_w(0.0)
        .grow(1.0)
        .gap(3.0)
        .child(t(tr.title.clone(), 13.5, 560.0, TEXT).color(if playing { c(neon_hex(HOT, 0.74)) } else { c(TEXT) }).truncate())
        .child(t(tr.artist.clone(), 12.0, 450.0, MUTED).truncate());
    let names = if tr.preview { row().grow(1.0).min_w(0.0).gap(10.0).center_y().child(names).child(preview_tag()) } else { names };

    let mut r = row()
        .w_full()
        .h(ROW_H)
        .px(24.0)
        .gap(12.0)
        .center_y()
        .fill(if selected { ca(0xffffff, 0.06) } else { ca(0xffffff, 0.0) })
        .hover_fill(ca(0xffffff, if selected { 0.08 } else { 0.035 }))
        .on_press(move |s: &mut State| s.selected = Some(id))
        .on_double_press(move |s: &mut State, tx: &mut Tx| s.play(id, tx.clock()))
        .child(lead)
        .child(cover)
        .child(names);
    if cols.genre {
        r = r.child(
            row()
                .w(140.0)
                .gap(7.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(3.0).fill(neon(hue)))
                .child(t(genre.name.clone(), 12.0, 480.0, MUTED).grow(1.0).truncate()),
        );
    }
    let lit = s.filter.key_match.is_none() && s.selected.is_some_and(|sel| sel != id && s.lib.track(sel).key.mixes_with(tr.key));
    r = r.child(row().w(44.0).child(num(tr.bpm_text.clone(), 13.0, 560.0, c(TEXT)))).child(row().w(42.0).child(key_chip(tr.key, &tr.key_text, lit)));
    let add = icon_button(format!("add-{id}"), if in_set { "Remove from set" } else { "Add to set" }, if in_set { Icon::Check } else { Icon::Plus }, 30.0, if in_set { c(0x0b0b10) } else { c(MUTED) })
        .fill(if in_set { neon(HOT) } else { ca(0xffffff, 0.05) })
        .hover_fill(if in_set { c(neon_hex(HOT, 0.7)) } else { ca(0xffffff, 0.12) })
        .on_press(move |s: &mut State| s.toggle_in_set(id));
    r.child(row().w(54.0).child(num(tr.time_text.clone(), 12.5, 450.0, c(MUTED)))).child(add)
}
