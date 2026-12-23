//! The look: one dark palette, neon accents by hue, text styles, icons and placeholder artwork.
//! Dark mode only by design, so nothing here reads the system appearance.

use rune::{Color, El, Image, LineCap, Shape, SurfaceFit, TextStyle, canvas, el, text};

use crate::data::Track;

pub const BG: u32 = 0x08080c;
pub const PANEL: u32 = 0x0f0f16;
pub const RAISED: u32 = 0x171722;
pub const TEXT: u32 = 0xf2f1f7;
pub const MUTED: u32 = 0x9c9ab0;
pub const FAINT: u32 = 0x5d5b72;

/// The app's own accent hues, in degrees: magenta, cyan and violet.
pub const HOT: f32 = 322.0;
pub const COOL: f32 = 188.0;
pub const DEEP: f32 = 268.0;

pub fn c(hex: u32) -> Color {
    Color::srgb(hex)
}

pub fn ca(hex: u32, a: f32) -> Color {
    Color::srgb(hex).alpha(a)
}

pub fn hair() -> Color {
    ca(0xffffff, 0.07)
}

/// A saturated colour at `hue` degrees as sRGB hex; `light` 0..=1 (0.6 is a vivid neon).
/// Plain HSL at full saturation: the same number feeds UI colours and the effect shaders.
pub fn neon_hex(hue: f32, light: f32) -> u32 {
    let h = hue.rem_euclid(360.0) / 60.0;
    let chroma = 1.0 - (2.0 * light - 1.0).abs();
    let x = chroma * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = light - chroma / 2.0;
    let ch = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(r) << 16) | (ch(g) << 8) | ch(b)
}

pub fn neon(hue: f32) -> Color {
    c(neon_hex(hue, 0.62))
}

pub fn neon_a(hue: f32, a: f32) -> Color {
    ca(neon_hex(hue, 0.62), a)
}

pub fn t(s: impl rune::IntoTextStr, size: f32, weight: f32, color: u32) -> El {
    text(s).font(TextStyle::new(size, weight)).color(c(color))
}

/// Numbers that line up in columns.
pub fn num(s: impl rune::IntoTextStr, size: f32, weight: f32, color: Color) -> El {
    text(s).font(TextStyle::new(size, weight).features("'tnum' 1")).color(color)
}

/// A small all-caps section label.
pub fn caption(s: &str) -> El {
    text(s.to_uppercase()).font(TextStyle::new(10.5, 650.0)).color(c(FAINT))
}

/// An effect slot the compositor (`gfx`) fills: `kind` is a `gfx` constant, `data` its numbers.
pub fn fx(kind: u32, data: [f32; 4]) -> El {
    rune::effect(kind).effect_data(data)
}

#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Pause,
    Plus,
    Check,
    Close,
    Minimize,
    Spark,
    Maximize,
    Restore,
    Up,
    Down,
    Search,
    Usb,
    Next,
    Prev,
    Folder,
}

/// A 16 pt icon drawn as vector strokes, scaled to `size`.
pub fn icon(kind: Icon, size: f32, color: Color) -> El {
    let s = Shape::new();
    let line = |s: Shape, a: [f32; 2], b: [f32; 2]| s.line(a, b, 1.7, LineCap::Round, color);
    let s = match kind {
        Icon::Play => s.fill(vec![[4.5, 2.5], [13.5, 8.0], [4.5, 13.5]], color),
        Icon::Pause => s.rounded_rect([3.5, 2.5, 3.2, 11.0], 1.0, color).rounded_rect([9.3, 2.5, 3.2, 11.0], 1.0, color),
        Icon::Plus => line(line(s, [8.0, 3.0], [8.0, 13.0]), [3.0, 8.0], [13.0, 8.0]),
        Icon::Check => s.stroke(vec![[3.0, 8.5], [6.5, 12.0], [13.0, 4.5]], 1.8, color),
        Icon::Close => line(line(s, [4.0, 4.0], [12.0, 12.0]), [12.0, 4.0], [4.0, 12.0]),
        Icon::Spark => s.fill(vec![[8.0, 1.5], [9.7, 6.3], [14.5, 8.0], [9.7, 9.7], [8.0, 14.5], [6.3, 9.7], [1.5, 8.0], [6.3, 6.3]], color),
        Icon::Minimize => line(s, [3.5, 8.0], [12.5, 8.0]),
        Icon::Maximize => s.stroke(vec![[3.5, 3.5], [12.5, 3.5], [12.5, 12.5], [3.5, 12.5], [3.5, 3.5]], 1.5, color),
        Icon::Restore => s
            .stroke(vec![[3.0, 5.5], [10.5, 5.5], [10.5, 13.0], [3.0, 13.0], [3.0, 5.5]], 1.5, color)
            .stroke(vec![[5.5, 5.5], [5.5, 3.0], [13.0, 3.0], [13.0, 10.5], [10.5, 10.5]], 1.5, color),
        Icon::Up => s.stroke(vec![[4.0, 10.0], [8.0, 6.0], [12.0, 10.0]], 1.7, color),
        Icon::Down => s.stroke(vec![[4.0, 6.0], [8.0, 10.0], [12.0, 6.0]], 1.7, color),
        Icon::Search => {
            let ring: Vec<[f32; 2]> = (0..=24).map(|i| (i as f32 / 24.0 * std::f32::consts::TAU).sin_cos()).map(|(y, x)| [7.0 + 4.2 * x, 7.0 + 4.2 * y]).collect();
            line(s.stroke(ring, 1.6, color), [10.2, 10.2], [13.5, 13.5])
        }
        Icon::Usb => {
            let s = s.stroke(vec![[4.5, 6.5], [11.5, 6.5], [11.5, 13.0], [4.5, 13.0], [4.5, 6.5]], 1.5, color);
            let s = s.stroke(vec![[6.0, 6.5], [6.0, 2.5], [10.0, 2.5], [10.0, 6.5]], 1.5, color);
            line(s, [8.0, 9.0], [8.0, 10.8])
        }
        Icon::Next => line(s.fill(vec![[3.5, 3.0], [10.5, 8.0], [3.5, 13.0]], color), [12.5, 3.5], [12.5, 12.5]),
        Icon::Prev => line(s.fill(vec![[12.5, 3.0], [5.5, 8.0], [12.5, 13.0]], color), [3.5, 3.5], [3.5, 12.5]),
        Icon::Folder => s.stroke(vec![[2.5, 4.0], [6.5, 4.0], [8.0, 5.8], [13.5, 5.8], [13.5, 12.5], [2.5, 12.5], [2.5, 4.0]], 1.5, color),
    };
    canvas(s.view_box(16.0, 16.0)).size(size, size)
}

/// A track's cover: its cached thumbnail once decoded, else a generated one (a two-hue gradient
/// with a motif, both chosen by the track's seed, so every track keeps one recognisable cover).
pub fn art(track: &Track, hue: f32, cover: Option<&Image>, size: f32) -> El {
    let radius = (size * 0.12).max(4.0);
    if let Some(image) = cover.filter(|image| image.is_ready() && image.error().is_none()) {
        return el().size(size, size).radius(radius).clip_rounded(radius).fill(c(RAISED)).pixels_fit(image.pixels(), SurfaceFit::Fill);
    }
    let seed = track.seed;
    let h1 = hue + (seed % 40) as f32 - 20.0;
    let h2 = h1 + 50.0 + (seed >> 8 & 63) as f32;
    let angle = (seed >> 3 & 7) as f32 * 0.8;
    let ink = ca(0xffffff, 0.34);
    let dark = ca(0x000000, 0.3);
    let motif = match seed >> 16 & 3 {
        // Concentric rings.
        0 => {
            let ring = |r: f32| -> Vec<[f32; 2]> { (0..=28).map(|i| (i as f32 / 28.0 * std::f32::consts::TAU).sin_cos()).map(|(y, x)| [20.0 + r * x, 20.0 + r * y]).collect() };
            Shape::new().stroke(ring(7.0), 1.6, ink).stroke(ring(12.5), 1.2, ink).stroke(ring(18.0), 0.8, ink)
        }
        // Rising bars.
        1 => (0..6).fold(Shape::new(), |s, i| {
            let h = 8.0 + ((seed >> (i * 3)) & 15) as f32 * 1.4;
            s.rect([6.0 + i as f32 * 5.0, 34.0 - h, 3.0, h], ink)
        }),
        // A setting disc.
        2 => {
            let disc: Vec<[f32; 2]> = (0..=28).map(|i| (i as f32 / 28.0 * std::f32::consts::TAU).sin_cos()).map(|(y, x)| [20.0 + 10.0 * x, 21.0 + 10.0 * y]).collect();
            Shape::new().fill(disc, ink).rect([0.0, 25.0, 40.0, 2.0], dark).rect([0.0, 29.0, 40.0, 2.5], dark)
        }
        // Diagonal slashes.
        _ => (0..4).fold(Shape::new(), |s, i| s.line([4.0 + i as f32 * 9.0, 34.0], [14.0 + i as f32 * 9.0, 6.0], 2.4, LineCap::Round, ink)),
    };
    el().size(size, size)
        .radius(radius)
        .clip_rounded(radius)
        .linear_gradient(angle, [(0.0, c(neon_hex(h1, 0.5))), (1.0, c(neon_hex(h2, 0.26)))])
        .child(canvas(motif.view_box(40.0, 40.0)).size(size, size))
}

/// A waveform as mirrored bars; bars left of `played` (0..=1) take the hot colour.
pub fn waveform(levels: &[f32], w: f32, h: f32, played: f32, hot: Color, rest: Color) -> El {
    let n = levels.len().max(1);
    let pitch = w / n as f32;
    let bar = (pitch * 0.62).max(1.0);
    let mut s = Shape::with_capacity(n);
    for (i, &v) in levels.iter().enumerate() {
        let bh = (v * h).max(1.5);
        let color = if (i as f32 + 0.5) / n as f32 <= played { hot } else { rest };
        s = s.rounded_rect([i as f32 * pitch, (h - bh) / 2.0, bar, bh], bar / 2.0, color);
    }
    canvas(s.view_box(w, h)).size(w, h)
}
