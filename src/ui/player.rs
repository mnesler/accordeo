//! The player bar: the current track, transport, and a waveform to click or drag through.
//! Real tracks play their audio; in the demo library only the playhead moves.

use rune::{El, Phase, Tx, col, el, row};

use crate::data::format_time;
use crate::gfx::{GLOW, PULSE};
use crate::theme::*;
use crate::ui::{cover as cover_art, icon_button, key_chip, preview_tag};
use crate::State;

const H: f32 = 88.0;

pub fn view(s: &State) -> El {
    let bar = row().w_full().h(H).px(20.0).gap(22.0).center_y().fill(c(PANEL));
    let top_line = el().w_full().h(1.0).fill(hair());
    let Some(tr) = s.playing_track() else {
        return col().w_full().child(top_line).child(
            bar.child(transport(s, HOT))
                .child(col().gap(3.0).child(t("Nothing playing", 14.0, 600.0, TEXT)).child(t("Double-click a track, or press Space, to play it.", 12.5, 450.0, MUTED))),
        );
    };
    let hue = s.lib.genre(tr).hue;
    let live = s.player.playing;

    let mut cover = el().size(56.0, 56.0);
    if live {
        cover = cover.child(fx(GLOW, [2.0, hue, 0.7, 16.0]).absolute(0.0, 0.0).size(56.0, 56.0).radius(7.0).effect_bleed(40.0));
    }
    cover = cover.child(cover_art(s, tr, 56.0).absolute(0.0, 0.0));
    let now = row()
        .w(300.0)
        .gap(14.0)
        .center_y()
        .child(cover)
        .child(col().grow(1.0).min_w(0.0).gap(3.0).child(t(tr.title.clone(), 14.5, 620.0, TEXT).truncate()).child(match &s.player.error {
            // Say why when a file would not play, in place of the artist.
            Some(why) => t(format!("Can't play this file: {why}"), 12.5, 500.0, 0xff8f8f).truncate(),
            None => t(tr.artist.clone(), 12.5, 450.0, MUTED).truncate(),
        }));

    let played = if tr.secs > 0 { (s.player.pos / tr.secs as f64) as f32 } else { 0.0 };
    let wave = el()
        .key("seek")
        .role("slider")
        .label("Position in track")
        .grow(1.0)
        .h(44.0)
        .child(waveform(&s.player.wave, 640.0, 44.0, played, neon(hue), ca(0xffffff, 0.2)).absolute(0.0, 0.0).w_full().h(44.0))
        .on_drag(|s: &mut State, drag, _: &mut Tx| {
            if matches!(drag.phase, Phase::Down | Phase::Move) && drag.w > 0.0 {
                s.seek(drag.x / drag.w);
            }
        });
    let timeline = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(12.0)
        .center_y()
        .child(row().w(52.0).justify_end().child(num(format_time(s.player.pos as u32), 12.0, 500.0, c(TEXT))))
        .child(wave)
        .child(row().w(52.0).child(num(tr.time_text.clone(), 12.0, 450.0, c(MUTED))));

    let meta = row()
        .gap(12.0)
        .center_y()
        .child(col().items_end().gap(1.0).child(num(tr.bpm_text.clone(), 15.0, 680.0, c(TEXT))).child(t("BPM", 10.0, 600.0, FAINT)))
        .child(key_chip(tr.key, &tr.key_text, true));
    let meta = if tr.preview { meta.child(preview_tag()) } else { meta };

    col().w_full().child(top_line).child(bar.child(transport(s, hue)).child(now).child(timeline).child(meta))
}

fn transport(s: &State, hue: f32) -> El {
    let live = s.player.playing;
    let mut play = el().key("play").role("button").label(if live { "Pause" } else { "Play" }).size(46.0, 46.0).press_scale(0.93);
    if live {
        play = play.child(fx(PULSE, [0.0, hue, 2.2, 14.0]).absolute(0.0, 0.0).size(46.0, 46.0).radius(23.0).effect_bleed(30.0));
    }
    play = play
        .child(row().absolute(0.0, 0.0).size(46.0, 46.0).radius(23.0).center().fill(c(0xffffff)).child(icon(if live { Icon::Pause } else { Icon::Play }, 18.0, c(0x0b0b10))))
        .on_press(|s: &mut State, tx: &mut Tx| s.toggle_play(tx.clock()));
    row()
        .gap(6.0)
        .center_y()
        .child(icon_button("prev".into(), "Previous track", Icon::Prev, 34.0, c(MUTED)).on_press(|s: &mut State, tx: &mut Tx| s.skip(-1, tx.clock())))
        .child(play)
        .child(icon_button("next".into(), "Next track", Icon::Next, 34.0, c(MUTED)).on_press(|s: &mut State, tx: &mut Tx| s.skip(1, tx.clock())))
}
