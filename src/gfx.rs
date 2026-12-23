//! The compositor: every `theme::fx` slot in the view becomes one rune-fx shader layer. The
//! slot's mark says which effect, its four floats carry the effect's live numbers (hues are in
//! degrees), and its laid-out rect and corner radius are the shape.

use rune::compose::{Compositor, DeviceKey, Frame};
use rune::render::{EffectPhase, EffectSite, KIND_EFFECT};
use rune_fx::*;

use crate::State;
use crate::theme::neon_hex;

/// Flowing mesh gradient. Data: hue, speed, seed, brightness (0..=1).
pub const MESH: u32 = 1;
/// Glow around the shape. Data: style (0 soft, 1 neon rim, 2 flowing aura), hue, intensity, radius.
pub const GLOW: u32 = 2;
/// Rings leaving the shape. Data: style (0 radar, 1 breathe, 2 heartbeat), hue, period, reach.
pub const PULSE: u32 = 3;
/// Lightning round the border. Data: intensity, amplitude, calm (1) or striking (0), hue.
pub const ELECTRIC: u32 = 4;
/// A burst of stars. Data: start time, count, size, hue.
pub const SPARKLES: u32 = 5;
/// A sheen sweeping across. Data: intensity, period, band width.
pub const SHIMMER: u32 = 6;
/// Film grain. Data: amount.
pub const GRAIN: u32 = 7;
/// Liquid chrome. Data: border width (0 fills the shape), flow.
pub const CHROME: u32 = 8;

fn hue(h: f32, light: f32) -> Rgb {
    rgb(neon_hex(h, light))
}

fn layer(kind: u32, d: [f32; 4], shape: Shape, t: f32) -> Option<FxLayer> {
    let fx = match kind {
        MESH => {
            let b = d[3].clamp(0.0, 1.0);
            let colors = Stops::hex(&[
                neon_hex(d[0] - 30.0, 0.06 + 0.06 * b),
                neon_hex(d[0], 0.22 + 0.26 * b),
                neon_hex(d[0] + 70.0, 0.16 + 0.24 * b),
                neon_hex(d[0] - 60.0, 0.12 + 0.2 * b),
                0x07070b,
            ]);
            let p = MeshGradientParams { colors, speed: d[1], ..MeshGradientParams::dusk() };
            return Some(Fx::fill(p).on(shape).at(t).seed(d[2] as u32 + 1));
        }
        GLOW => {
            let style = match d[0] as u32 {
                1 => GlowStyle::Neon,
                2 => GlowStyle::Aura,
                _ => GlowStyle::Soft,
            };
            Fx::glow(GlowParams { style, color: hue(d[1], 0.6), intensity: d[2], radius: if d[3] > 0.0 { d[3] } else { 14.0 }, aura_speed: 0.3, ..Default::default() })
        }
        PULSE => {
            let style = match d[0] as u32 {
                1 => PulseStyle::Breathe,
                2 => PulseStyle::Heartbeat,
                _ => PulseStyle::Radar,
            };
            Fx::pulse(PulseParams { style, color: hue(d[1], 0.62), period: if d[2] > 0.0 { d[2] } else { 2.4 }, reach: d[3], ..Default::default() })
        }
        ELECTRIC => {
            let base = if d[2] > 0.5 { ElectricParams::charged() } else { ElectricParams::default() };
            Fx::electric(ElectricParams { intensity: d[0], amplitude: if d[1] > 0.0 { d[1] } else { base.amplitude }, color: hue(d[3], 0.7), ..base })
        }
        SPARKLES => Fx::sparkles(SparkleParams { burst: (d[0] >= 0.0).then_some(d[0]), count: d[1] as u32, size: d[2], color: hue(d[3], 0.75), margin: 28.0, ..Default::default() }),
        SHIMMER => Fx::shimmer(ShimmerParams { intensity: d[0], period: d[1], band: d[2], ..Default::default() }),
        GRAIN => Fx::grain(GrainParams { amount: d[0], ..Default::default() }),
        CHROME => {
            let p = LiquidMetalParams { flow: d[1], ..LiquidMetalParams::chrome() };
            if d[0] > 0.0 { Fx::fill(p.border(d[0])) } else { Fx::fill(p) }
        }
        _ => return None,
    };
    Some(fx.on(shape).at(t))
}

struct FxCache {
    device_key: DeviceKey,
    format: rune_gpu::TextureFormat,
    fx: FxRenderer,
    compiled_pipelines: usize,
}

#[derive(Default)]
pub struct Gfx {
    fx: Option<FxCache>,
    /// Whether the last frame drew a moving effect: the window keeps drawing only while one does.
    live: bool,
}

impl Compositor<State> for Gfx {
    fn animating(&self) -> bool {
        self.live
    }

    fn release_gpu(&mut self) {
        self.fx = None;
    }

    fn render(&mut self, f: &mut Frame<'_, State>) {
        let (device, queue, size) = (f.device, f.queue, f.size);
        let t = f.rt.t as f32;
        let mut at: Vec<u32> = Vec::new();
        let mut layers: Vec<FxLayer> = Vec::new();
        let mut placements: Vec<FxSlot> = Vec::new();
        {
            let paint = f.rt.paint_buffers_mut();
            for (n, i) in paint.instances.iter().enumerate() {
                if i.params[1] != KIND_EFFECT {
                    continue;
                }
                let kind = paint.marks.get(n).copied().unwrap_or(0) & 0xff;
                let k = i.params[3];
                let [x, y, w, h] = i.rect.map(|v| v / k);
                let r = i.radii.iter().fold(0.0f32, |a, v| a.max(v.abs())) / k;
                let Some(l) = layer(kind, i.uv, Shape::rounded(x, y, w, h, r), t) else { continue };
                at.push(n as u32);
                layers.push(l);
                placements.push(FxSlot::default().scale(k).clip(i.clip, i.fade));
            }
        }
        self.live = layers.iter().any(|l| l.is_animating());

        let device_key = f.device_key();
        if self.fx.as_ref().is_none_or(|c| c.device_key != device_key || c.format != f.format) {
            self.fx = None;
            let cache = f.pipeline_cache();
            let fx = FxRenderer::with_pipeline_cache(device, f.format, FxOptions { dither: true }, cache.as_ref());
            self.fx = Some(FxCache { device_key, format: f.format, fx, compiled_pipelines: 0 });
        }
        let cache_entry = self.fx.as_mut().unwrap();
        let fx = &mut cache_entry.fx;
        fx.add_format(device, f.ui.layer_format());
        fx.set_srgb_blend(f.srgb_blend());
        fx.prepare_with_encoder(device, queue, f.encoder, &FxFrame { viewport: [size.0, size.1], scale: 1.0, layers: &layers, backdrop: None, sources: &[] }, &placements);
        let clear = f.rt.clear_color();
        f.prepare_ui();
        f.ui.draw_with_backdrop(f.encoder, f.target, clear, &mut |phase, s: &EffectSite<'_>| {
            // Effect indices follow paint order, so both render phases look up the same slot.
            let Ok(k) = at.binary_search(&s.index) else { return };
            match phase {
                EffectPhase::Backdrop(enc) => {
                    if let Some(bd) = s.backdrop {
                        fx.blur_backdrop(device, queue, enc, bd, k);
                    }
                }
                EffectPhase::Draw(pass) => fx.draw_layer_in(pass, s.format, s.origin, k),
            }
        });
        let compiled = fx.compiled_pipeline_count();
        if compiled != cache_entry.compiled_pipelines {
            cache_entry.compiled_pipelines = compiled;
            f.note_pipeline_compiled();
        }
    }
}
