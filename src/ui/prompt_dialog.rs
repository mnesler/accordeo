//! Describe a set in words and get a draft of it. The AI is not connected yet: the draft comes
//! from `Brief`, which only matches genre, tempo and length words, and the dialog says so.

use rune::{El, TextEdit, TextStyle, Tx, col, el, row, spacer, text_input};

use crate::State;
use crate::data::Brief;
use crate::theme::*;
use crate::ui::export_dialog::button;

const W: f32 = 560.0;

const EXAMPLES: [&str; 3] = ["Techno, 130-136 BPM, 90 minutes", "Deep house, 118-124 BPM, 12 tracks", "Drum & bass, 1 hour"];

pub fn view(s: &State) -> El {
    let brief = Brief::read(&s.prompt.text, &s.lib);
    let matches = s.lib.draft(&brief).len();
    let empty = s.prompt.text.trim().is_empty();

    let field = el().w_full().h(96.0).padding(14.0).radius(12.0).fill(c(RAISED)).border(1.0, neon_a(DEEP, 0.5)).child(
        text_input(&s.prompt, TextStyle::new(14.0, 450.0))
            .key("prompt-text")
            .label("Describe the set")
            .placeholder("Describe the set: genre, tempo, how long", c(FAINT))
            .color(c(TEXT))
            .w_full()
            .h_full()
            .autofocus()
            .on_edit(|s: &mut State| &mut s.prompt),
    );

    let mut examples = col().w_full().gap(6.0).child(caption("Try"));
    for (i, ex) in EXAMPLES.into_iter().enumerate() {
        examples = examples.child(
            row()
                .key(format!("prompt-example-{i}"))
                .role("button")
                .w_full()
                .h(32.0)
                .px(12.0)
                .radius(8.0)
                .center_y()
                .fill(ca(0xffffff, 0.04))
                .hover_fill(ca(0xffffff, 0.08))
                .on_press(move |s: &mut State| s.prompt = TextEdit::new(ex))
                .child(t(ex, 12.5, 480.0, MUTED)),
        );
    }

    // How the prompt was read, live, so the stand-in matcher never pretends to understand more.
    let reading = if empty {
        t("Nothing to read yet.", 12.5, 480.0, FAINT)
    } else if matches == 0 {
        t(format!("{}  ·  no tracks fit", brief.summary(&s.lib)), 12.5, 550.0, 0xffb547)
    } else {
        t(brief.summary(&s.lib), 12.5, 550.0, TEXT)
    };
    let read = col().w_full().gap(6.0).child(caption("Reads as")).child(reading.wrap());

    let ready = !empty && matches > 0;
    let mut go = button("prompt-go", "Build set", true, ready);
    if ready {
        go = go.on_press(|s: &mut State| s.draft_from_prompt());
    }
    let dialog = col()
        .key("prompt-dialog")
        .w(W)
        .radius(20.0)
        .padding(26.0)
        .gap(18.0)
        .fill(c(PANEL))
        .border(1.0, ca(0xffffff, 0.1))
        .shadow(24.0, 70.0, ca(0x000000, 0.7))
        .modal(true, |s: &mut State| s.prompt_open = false)
        .on_escape(|s: &mut State, _: &mut Tx| s.prompt_open = false)
        .child(
            row().w_full().gap(10.0).center_y().child(icon(Icon::Spark, 16.0, c(neon_hex(DEEP, 0.74)))).child(t("Build a set from a prompt", 20.0, 720.0, TEXT)).child(spacer()).child(
                el().px(8.0).py(3.0).radius(6.0).fill(ca(0xffffff, 0.06)).child(t("AI not connected", 11.0, 550.0, MUTED)),
            ),
        )
        .child(field)
        .child(read)
        .child(examples)
        .child(
            t("For now the draft is built by matching genre, tempo and length words against the library, picking recently liked full tracks, then ordering them to mix in key. It becomes a new set you can edit.", 12.0, 450.0, FAINT)
                .wrap(),
        )
        .child(row().w_full().gap(10.0).center_y().child(spacer()).child(button("prompt-cancel", "Cancel", false, true).on_press(|s: &mut State| s.prompt_open = false)).child(go));
    el().key("prompt-backdrop").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().backdrop_blur(14.0).fill(ca(0x05050a, 0.62)).child(dialog)
}
