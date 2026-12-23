//! The window: top bar, sidebar, library, the set being built, and the player.
//! Under `rune dev`, edits to function bodies in this file and in `ui/` patch live.

use rune::{Color, Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, spacer, text_input};

use crate::data::{Nav, format_bytes, format_count};
use crate::theme::*;
use crate::{Export, State, ui};

pub const SIDEBAR_W: f32 = 216.0;
pub const SET_W: f32 = 332.0;
pub const TOP_BAR_H: f32 = 60.0;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (window_w, _) = cx.window_size();
    let body = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(sidebar(s))
        .child(ui::library::view(s, window_w - SIDEBAR_W - SET_W))
        .child(ui::set::view(s));
    let mut root = col().w_full().h_full().fill(c(BG)).child(top_bar(s, window_w, cx.is_maximized())).child(body).child(ui::player::view(s));
    if !matches!(s.export, Export::Closed) {
        root = root.child(ui::export_dialog::view(s));
    }
    if s.prompt_open {
        root = root.child(ui::prompt_dialog::view(s));
    }
    root
}

fn logo() -> El {
    // Three bars folding in like bellows: the mark.
    let bar = |h: f32| el().w(3.5).h(h).radius(2.0).fill(ca(0xffffff, 0.95));
    let mark = row()
        .size(30.0, 30.0)
        .radius(9.0)
        .center()
        .gap(3.0)
        .linear_gradient(2.2, [(0.0, neon(HOT)), (1.0, neon(DEEP))])
        .child(bar(9.0))
        .child(bar(16.0))
        .child(bar(11.0));
    row().gap(10.0).center_y().child(mark).child(t("accordeo", 18.0, 720.0, TEXT))
}

/// A window control in the top bar. The app draws these itself: the window has no system title bar.
fn window_button(key: &'static str, label: &'static str, kind: Icon, hover: Color) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .size(40.0, 32.0)
        .radius(8.0)
        .center()
        .hover_fill(hover)
        .child(icon(kind, 14.0, c(MUTED)))
}

fn window_controls(maximized: bool) -> El {
    let quiet = ca(0xffffff, 0.09);
    let (label, kind) = if maximized { ("Restore", Icon::Restore) } else { ("Maximize", Icon::Maximize) };
    row()
        .gap(2.0)
        .center_y()
        .child(window_button("win-min", "Minimize", Icon::Minimize, quiet).on_press(|_: &mut State, tx: &mut Tx| tx.minimize()))
        .child(window_button("win-max", label, kind, quiet).on_press(|_: &mut State, tx: &mut Tx| tx.toggle_maximized()))
        .child(window_button("win-close", "Close", Icon::Close, neon_a(HOT, 0.55)).on_press(|_: &mut State, tx: &mut Tx| tx.close_window()))
}

/// The top bar doubles as the title bar: dragging it moves the window, double-click maximizes.
fn top_bar(s: &State, window_w: f32, maximized: bool) -> El {
    let search = row()
        .w(if window_w < 1380.0 { 340.0 } else { 460.0 })
        .h(36.0)
        .px(14.0)
        .gap(10.0)
        .radius(18.0)
        .center_y()
        .fill(c(RAISED))
        .border(1.0, hair())
        .child(icon(Icon::Search, 15.0, c(MUTED)))
        .child(
            text_input(&s.search, TextStyle::new(13.5, 450.0))
                .key("search")
                .label("Search the library")
                .placeholder("Search title, artist, album, genre", c(FAINT))
                .color(c(TEXT))
                .grow(1.0)
                .on_edit(|s: &mut State| &mut s.search)
                .on_input_change(|s: &mut State, _: &mut Tx| s.refilter()),
        );
    let stats = row()
        .gap(8.0)
        .center_y()
        .child(el().size(7.0, 7.0).radius(3.5).fill(neon(COOL)))
        .child(num(format!("{} tracks", format_count(s.lib.tracks.len())), 12.5, 550.0, c(TEXT)))
        .child(num(format_bytes(s.lib.total_bytes), 12.5, 450.0, c(MUTED)));
    // Say so when the list is the generated stand-in rather than the real library.
    let stats = if s.lib.demo {
        let why = s.notice.clone().unwrap_or_else(|| "A generated library, not real tracks".into());
        stats.child(el().px(7.0).py(2.0).radius(6.0).fill(ca(0xffffff, 0.06)).help(why).child(t("Demo library", 11.0, 550.0, MUTED)))
    } else {
        stats
    };
    row()
        .w_full()
        .key("titlebar")
        .h(TOP_BAR_H)
        .pl(20.0)
        .pr(10.0)
        .center_y()
        .fill(c(PANEL))
        .window_drag()
        .child(el().w(SIDEBAR_W - 20.0).child(logo()))
        .child(search)
        .child(
            row()
                .key("prompt-open")
                .role("button")
                .label("Build a set from a prompt")
                .h(36.0)
                .ml(10.0)
                .mr(16.0)
                .px(14.0)
                .gap(8.0)
                .radius(18.0)
                .center_y()
                .border(1.0, neon_a(DEEP, 0.45))
                .hover_fill(neon_a(DEEP, 0.14))
                .on_press(|s: &mut State| s.prompt_open = true)
                .child(icon(Icon::Spark, 13.0, c(neon_hex(DEEP, 0.74))))
                .child(t("Build from a prompt", 13.0, 560.0, TEXT)),
        )
        .child(spacer())
        .child(stats)
        .child(el().w(18.0))
        .child(window_controls(maximized))
}

fn nav_item(key: String, label: &str, count: Option<usize>, on: bool, hue: f32) -> El {
    let dot = el().size(8.0, 8.0).radius(4.0).fill(if on { neon(hue) } else { neon_a(hue, 0.55) });
    let mut item = row()
        .key(key)
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(10.0)
        .radius(8.0)
        .center_y()
        .fill(if on { neon_a(hue, 0.13) } else { ca(0xffffff, 0.0) })
        .hover_fill(if on { neon_a(hue, 0.16) } else { ca(0xffffff, 0.05) })
        .child(dot)
        .child(t(label.to_string(), 13.0, if on { 620.0 } else { 480.0 }, if on { TEXT } else { MUTED }).grow(1.0).truncate());
    if let Some(n) = count {
        item = item.child(num(format_count(n), 11.5, 500.0, c(FAINT)));
    }
    item
}

fn sidebar(s: &State) -> El {
    let nav = s.filter.nav;
    let mut list = col()
        .w_full()
        .px(10.0)
        .pt(18.0)
        .pb(14.0)
        .gap(2.0)
        .child(el().px(10.0).pb(6.0).child(caption("Library")))
        .child(nav_item("nav-all".into(), "All tracks", Some(s.lib.tracks.len()), nav == Nav::All, HOT).on_press(|s: &mut State| s.set_nav(Nav::All)))
        .child(nav_item("nav-recent".into(), "Recently liked", None, nav == Nav::Recent, COOL).on_press(|s: &mut State| s.set_nav(Nav::Recent)))
        .child(nav_item("nav-mixes".into(), "Long mixes", None, nav == Nav::Mixes, DEEP).on_press(|s: &mut State| s.set_nav(Nav::Mixes)))
        .child(el().px(10.0).pt(18.0).pb(6.0).child(caption("Genres")));
    for (i, g) in s.lib.genres.iter().enumerate() {
        let genre = Nav::Genre(i as u16);
        list = list.child(
            nav_item(format!("nav-genre-{i}"), &g.name, Some(s.lib.genre_counts[i] as usize), nav == genre, g.hue).on_press(move |s: &mut State| s.set_nav(genre)),
        );
    }
    // Sets sit above the genres: a real library has dozens of genres, and the sets must not
    // end up below the fold.
    let mut sets = col().w_full().px(10.0).pt(14.0).gap(2.0).child(el().px(10.0).pb(6.0).child(caption("Sets")));
    for (i, p) in s.playlists.iter().enumerate() {
        sets = sets.child(nav_item(format!("set-{i}"), &p.name, Some(p.tracks.len()), i == s.active, p.hue).on_press(move |s: &mut State| s.active = i));
    }
    sets = sets.child(
        row()
            .key("new-set")
            .w_full()
            .h(32.0)
            .px(8.0)
            .gap(8.0)
            .radius(8.0)
            .center_y()
            .hover_fill(ca(0xffffff, 0.05))
            .on_press(|s: &mut State| s.new_playlist())
            .child(icon(Icon::Plus, 12.0, c(MUTED)))
            .child(t("New set", 13.0, 480.0, MUTED)),
    );
    col().w(SIDEBAR_W).h_full().fill(c(PANEL)).child(col().key("sidebar-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(sets).child(list))
}
