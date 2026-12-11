//! Output-level metering: a real-time-safe atomic the audio thread writes to,
//! and a Skia-drawn [`Meter`] view that reads it on a redraw timer.
//!
//! The audio thread publishes a *decaying block peak* (linear gain) into
//! [`PeakMeter`] via a single relaxed atomic store per process block — no locks,
//! no allocation, so it is safe to call from `SineSynth::process`. The GUI never
//! mutates state in `draw`; it just samples the atomic every frame, so the two
//! threads never contend.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use vizia_plug::vizia::prelude::*;
use vizia_plug::vizia::vg;

/// Lock-free shared output level. Stores an `f32` linear-gain peak in the bit
/// pattern of an `AtomicU32` so the audio thread can publish it allocation-free.
#[derive(Debug)]
pub struct PeakMeter {
    /// Linear-gain peak, bit-cast into a u32.
    bits: AtomicU32,
}

impl Default for PeakMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl PeakMeter {
    pub fn new() -> Self {
        Self {
            bits: AtomicU32::new(0),
        }
    }

    /// Publish the latest peak. Real-time-safe: one relaxed store, no alloc.
    #[inline]
    pub fn store(&self, peak: f32) {
        self.bits.store(peak.to_bits(), Ordering::Relaxed);
    }

    /// Read the published peak (linear gain).
    #[inline]
    pub fn load(&self) -> f32 {
        f32::from_bits(self.bits.load(Ordering::Relaxed))
    }
}

/// CSS for the meter. Colours are read from `draw` directly (zone-based), so the
/// stylesheet only governs sizing/rounding here.
pub const METER_CSS: &str = r#"
    .level-meter {
        width: 224px;
        height: 14px;
        corner-radius: 2px;
        background-color: transparent;
        border-width: 0px;
    }
"#;

/// Floor of the meter's dB scale. Levels at or below this read as empty.
const DB_FLOOR: f32 = -60.0;
/// Redraw cadence for the animated fill (~30 fps).
const REFRESH: Duration = Duration::from_millis(33);
/// Space reserved for the dB readout to the right of the bar.
const LABEL_W: f32 = 56.0;
const LABEL_GAP: f32 = 8.0;

/// Format a linear-gain peak as a dB readout for the header.
pub(crate) fn format_db(peak: f32) -> String {
    let peak = peak.max(0.0);
    if peak <= 1e-6 {
        return "-inf dB".to_owned();
    }
    let db = (20.0 * peak.log10()).max(-99.9);
    format!("{db:.1} dB")
}

/// An animated horizontal output meter. Reads [`PeakMeter`] each redraw tick and
/// paints a green→amber→red fill that tracks the published (audio-decayed) peak.
pub struct Meter {
    peak: Arc<PeakMeter>,
}

impl Meter {
    pub fn new(cx: &mut Context, peak: Arc<PeakMeter>) -> Handle<'_, Self> {
        Self { peak }
            .build(cx, |cx| {
                // A free-running timer that simply marks the view dirty; the
                // fresh atomic value is sampled in `draw`. Timer events target
                // the current (meter) view, so this is self-contained.
                let timer = cx.add_timer(REFRESH, None, |cx, action| {
                    if let TimerAction::Tick(_) = action {
                        cx.needs_redraw();
                    }
                });
                cx.start_timer(timer);
            })
            .class("level-meter")
    }
}

impl View for Meter {
    fn element(&self) -> Option<&'static str> {
        Some("level-meter")
    }

    fn draw(&self, cx: &mut DrawContext, canvas: &Canvas) {
        self.paint(canvas, cx.bounds(), cx.opacity(), cx.scale_factor());
    }
}

impl Meter {
    fn paint(&self, canvas: &Canvas, bounds: BoundingBox, opacity: f32, scale: f32) {
        if bounds.w <= 0.0 || bounds.h <= 0.0 {
            return;
        }

        let peak = self.peak.load().max(0.0);
        let db = 20.0 * peak.max(1e-6).log10();
        let norm = ((db - DB_FLOOR) / -DB_FLOOR).clamp(0.0, 1.0);

        let show_label = bounds.w >= 200.0 * scale.min(1.0);
        let bar_w_total = if show_label {
            (bounds.w - (LABEL_W + LABEL_GAP) * scale).max(0.0)
        } else {
            bounds.w
        };

        // Draw bar centered vertically as a 7px track regardless of total height.
        let bar_h = 7.0_f32.min(bounds.h);
        let bar_y = bounds.y + (bounds.h - bar_h) * 0.5;
        let radius = bar_h * 0.5;

        let pad = 1.0;
        let track_w = (bar_w_total - pad * 2.0).max(0.0);
        let fill_w = (track_w * norm).max(0.0);

        // Track background only in the wide (labeled) layout; the narrow/legacy
        // mode leaves the background to CSS so existing draw tests stay stable.
        if show_label {
            let track_rect = vg::Rect::new(bounds.x, bar_y, bounds.x + bar_w_total, bar_y + bar_h);
            let mut track_paint = vg::Paint::default();
            track_paint.set_anti_alias(true);
            track_paint.set_style(vg::PaintStyle::Fill);
            track_paint.set_color(vg::Color::from_argb(255, 225, 228, 236)); // #E1E4EC
            track_paint.set_alpha_f(opacity);
            canvas.draw_round_rect(track_rect, radius, radius, &track_paint);
        }

        if fill_w > 0.0 {
            let color = if db >= -3.0 {
                vg::Color::from_argb(255, 238, 154, 138) // soft red
            } else if db >= -12.0 {
                vg::Color::from_argb(255, 240, 200, 106) // amber
            } else {
                vg::Color::from_argb(255, 70, 184, 158) // teal-green
            };

            let rect = vg::Rect::new(
                bounds.x + pad,
                bar_y + pad,
                bounds.x + pad + fill_w,
                bar_y + bar_h - pad,
            );

            let mut paint = vg::Paint::default();
            paint.set_anti_alias(true);
            paint.set_style(vg::PaintStyle::Fill);
            paint.set_color(color);
            paint.set_alpha_f(opacity);
            canvas.draw_round_rect(rect, radius, radius, &paint);
        }

        if show_label {
            let text = format_db(peak);
            let font = crate::ui::draw_font::mono(10.0 * scale);
            let mut paint = vg::Paint::default();
            paint.set_anti_alias(true);
            paint.set_style(vg::PaintStyle::Fill);
            paint.set_color(vg::Color::from_argb(255, 95, 103, 122)); // #5F677A
            paint.set_alpha_f(opacity);
            let tx = bounds.x + bar_w_total + LABEL_GAP * scale;
            let ty = bounds.y + bounds.h * 0.5 + 3.5 * scale;
            canvas.draw_str(&text, (tx, ty), &font, &paint);
        }
    }
}

#[cfg(test)]
#[path = "meter_tests.rs"]
mod tests;
