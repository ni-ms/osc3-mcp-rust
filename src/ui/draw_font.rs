//! Typefaces for text drawn directly on a skia canvas.
//!
//! `vg::Font::default()` has no typeface, so `draw_str` with it renders
//! nothing. Custom views use these helpers instead.

use vizia_plug::vizia::vg;

thread_local! {
    static SANS: Option<vg::Typeface> = load(&["Helvetica Neue", "Segoe UI", "Arial", "DejaVu Sans"]);
    static MONO: Option<vg::Typeface> = load(&["Menlo", "SF Mono", "Consolas", "DejaVu Sans Mono"]);
}

fn load(families: &[&str]) -> Option<vg::Typeface> {
    let mgr = vg::FontMgr::default();
    families
        .iter()
        .find_map(|family| mgr.match_family_style(family, vg::FontStyle::normal()))
        .or_else(|| mgr.legacy_make_typeface(None, vg::FontStyle::normal()))
}

fn font(typeface: Option<vg::Typeface>, size: f32) -> vg::Font {
    let mut font = match typeface {
        Some(typeface) => vg::Font::from_typeface(typeface, size),
        None => vg::Font::default(),
    };
    font.set_size(size);
    font.set_subpixel(true);
    font
}

/// Proportional UI font at `size` logical pixels.
pub(crate) fn sans(size: f32) -> vg::Font {
    SANS.with(|t| font(t.clone(), size))
}

/// Monospaced font for values and tick labels.
pub(crate) fn mono(size: f32) -> vg::Font {
    MONO.with(|t| font(t.clone(), size))
}
