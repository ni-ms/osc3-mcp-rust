use vizia_plug::vizia::{prelude::*, vg};

/// Paths use a fixed design space so resizing or meter repaints only replay them.
pub(super) struct Graph {
    paths: Vec<vg::Path>,
    area: Option<vg::Path>,
    filter: Option<FilterOverlay>,
    adsr: Option<AdsrOverlay>,
    osc_hz: Option<f32>,
}

pub(super) struct FilterOverlay {
    pub min_hz: f32,
    pub max_hz: f32,
    pub db_min: f32,
    pub db_max: f32,
    pub cutoff_hz: f32,
    pub cutoff_db: f32,
}

pub(super) struct AdsrOverlay {
    pub a: f32,
    pub d: f32,
    pub hold: f32,
    pub r: f32,
    pub s: f32,
}

/// Maps a frequency to 0..1 on a log axis.
pub(crate) fn freq_norm(freq: f32, min_hz: f32, max_hz: f32) -> f32 {
    let min_hz = min_hz.max(1.0);
    let max_hz = max_hz.max(min_hz + 1.0);
    let freq = freq.clamp(min_hz, max_hz);
    (freq / min_hz).ln() / (max_hz / min_hz).ln()
}

/// Maps a dB value to 0..1 (top = db_max).
pub(crate) fn db_norm(db: f32, db_min: f32, db_max: f32) -> f32 {
    ((db - db_min) / (db_max - db_min)).clamp(0.0, 1.0)
}

pub(crate) fn format_hz(hz: f32) -> String {
    if hz >= 1000.0 {
        let khz = hz / 1000.0;
        format!("{khz:.1} kHz")
    } else {
        format!("{:.0} Hz", hz)
    }
}

#[cfg(test)]
mod tests {
    use super::{db_norm, freq_norm, format_hz};

    #[test]
    fn freq_norm_maps_logarithmically() {
        let min = 20.0;
        let max = 20_000.0;
        assert!((freq_norm(min, min, max) - 0.0).abs() < 1e-6);
        assert!((freq_norm(max, min, max) - 1.0).abs() < 1e-6);
        let n = freq_norm(200.0, min, max);
        assert!((n - (200.0_f32 / 20.0).ln() / (1000.0_f32).ln()).abs() < 1e-6);
        let n1k = freq_norm(1000.0, min, max);
        let n500 = freq_norm(500.0, min, max);
        let n5k = freq_norm(5000.0, min, max);
        assert!(n1k > n500 && n1k < n5k);
        assert_eq!(freq_norm(1.0, min, max), 0.0);
        assert_eq!(freq_norm(100_000.0, min, max), 1.0);
    }

    #[test]
    fn db_norm_maps_range() {
        assert!((db_norm(12.0, -30.0, 12.0) - 1.0).abs() < 1e-6);
        assert!((db_norm(-30.0, -30.0, 12.0) - 0.0).abs() < 1e-6);
        assert!((db_norm(0.0, -30.0, 12.0) - (30.0 / 42.0)).abs() < 1e-6);
    }

    #[test]
    fn format_hz_formats_readably() {
        assert_eq!(format_hz(440.0), "440 Hz");
        assert_eq!(format_hz(1000.0), "1.0 kHz");
        assert_eq!(format_hz(2400.0), "2.4 kHz");
    }
}


impl Graph {
    pub(super) fn show(cx: &mut Context, paths: Vec<vg::Path>, accent: Color, height: f32) {
        let area = paths.last().filter(|_| paths.len() == 1).map(|line| {
            let mut area = vg::PathBuilder::new_path(line);
            area.line_to((320.0, 100.0)).line_to((0.0, 100.0)).close();
            area.detach()
        });
        Self { paths, area, filter: None, adsr: None, osc_hz: None }
            .build(cx, |_| {})
            .class("plot")
            .color(accent)
            .height(Pixels(height));
    }

    pub(super) fn show_filter(
        cx: &mut Context,
        curve: vg::Path,
        accent: Color,
        height: f32,
        min_hz: f32,
        max_hz: f32,
        cutoff_hz: f32,
        cutoff_db: f32,
    ) {
        let mut area = vg::PathBuilder::new_path(&curve);
        area.line_to((320.0, 100.0)).line_to((0.0, 100.0)).close();
        let area = Some(area.detach());
        Self {
            paths: vec![curve],
            area,
            filter: Some(FilterOverlay { min_hz, max_hz, db_min: -30.0, db_max: 12.0, cutoff_hz, cutoff_db }),
            adsr: None,
            osc_hz: None,
        }
        .build(cx, |_| {})
        .class("plot")
        .color(accent)
        .height(Pixels(height));
    }

    pub(super) fn show_adsr(
        cx: &mut Context,
        curve: vg::Path,
        accent: Color,
        height: f32,
        a: f32,
        d: f32,
        hold: f32,
        r: f32,
        s: f32,
    ) {
        let mut area = vg::PathBuilder::new_path(&curve);
        area.line_to((320.0, 100.0)).line_to((0.0, 100.0)).close();
        let area = Some(area.detach());
        Self {
            paths: vec![curve],
            area,
            filter: None,
            adsr: Some(AdsrOverlay { a, d, hold, r, s }),
            osc_hz: None,
        }
        .build(cx, |_| {})
        .class("plot")
        .color(accent)
        .height(Pixels(height));
    }

    pub(super) fn show_osc(cx: &mut Context, paths: Vec<vg::Path>, accent: Color, height: f32, hz: f32) {
        Self { paths, area: None, filter: None, adsr: None, osc_hz: Some(hz) }
            .build(cx, |_| {})
            .class("plot")
            .color(accent)
            .height(Pixels(height));
    }

    pub(super) fn curve(sample: impl Fn(f32) -> f32) -> vg::Path {
        let mut path = vg::PathBuilder::new();
        path.move_to((0.0, sample(0.0) * 100.0));
        for i in 1..=320 {
            path.line_to((i as f32, sample(i as f32 / 320.0) * 100.0));
        }
        path.detach()
    }
}

impl View for Graph {
    fn draw(&self, cx: &mut DrawContext, canvas: &Canvas) {
        // A custom draw replaces vizia's default, so paint the `.plot`
        // inset background and border from CSS ourselves.
        cx.draw_background(canvas);
        cx.draw_border(canvas);
        let b = cx.bounds();
        let accent = cx.font_color();
        let mut paint = vg::Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(vg::PaintStyle::Stroke);
        paint.set_stroke_width(1.7);
        canvas.save();
        canvas.translate((b.x, b.y));
        canvas.scale((b.w / 320.0, b.h / 100.0));

        if let Some(f) = &self.filter {
            draw_filter_grid(canvas, f);
        }
        if let Some(a) = &self.adsr {
            draw_adsr_grid(canvas, a);
        }
        if self.osc_hz.is_some() {
            let mut p = vg::Paint::default();
            p.set_anti_alias(true);
            p.set_style(vg::PaintStyle::Stroke);
            p.set_stroke_width(0.7);
            p.set_color(vg::Color::from_argb(255, 220, 225, 235)); // #DCE1EB
            let mut line = vg::PathBuilder::new();
            line.move_to((0.0, 50.0));
            line.line_to((320.0, 50.0));
            canvas.draw_path(&line.detach(), &p);
        }

        if let Some(area) = &self.area {
            paint.set_style(vg::PaintStyle::Fill);
            let alpha = if self.filter.is_some() || self.adsr.is_some() { 34 } else { 36 };
            paint.set_color(vg::Color::from_argb(alpha, accent.r(), accent.g(), accent.b()));
            canvas.draw_path(area, &paint);
            paint.set_style(vg::PaintStyle::Stroke);
        }
        for (i, path) in self.paths.iter().enumerate() {
            let alpha = if i + 1 == self.paths.len() {
                240
            } else {
                60 + i as u8 * 12
            };
            paint.set_stroke_width(1.7);
            paint.set_color(vg::Color::from_argb(
                alpha,
                accent.r(),
                accent.g(),
                accent.b(),
            ));
            canvas.draw_path(path, &paint);
        }

        if let Some(f) = &self.filter {
            draw_filter_overlay(canvas, f, accent);
        }
        if let Some(a) = &self.adsr {
            draw_adsr_markers(canvas, a, accent);
        }
        canvas.restore();

        // Text labels in screen space (avoid anisotropic scaling).
        if let Some(f) = &self.filter {
            draw_filter_labels(canvas, b, f, cx.scale_factor());
        }
        if let Some(a) = &self.adsr {
            draw_adsr_labels(canvas, b, a, cx.scale_factor());
        }
        if let Some(hz) = self.osc_hz {
            let scale = cx.scale_factor();
            let font = crate::ui::draw_font::mono(9.0 * scale);
            let mut tp = vg::Paint::default();
            tp.set_anti_alias(true);
            tp.set_style(vg::PaintStyle::Fill);
            tp.set_color(vg::Color::from_argb(255, 132, 139, 154));
            let label = format_hz(hz);
            let x = (b.x + b.w - label.len() as f32 * 5.6 * scale - 6.0 * scale).max(b.x + 4.0);
            canvas.draw_str(&label, (x, b.y + 12.0 * scale), &font, &tp);
        }
    }
}

fn draw_filter_grid(canvas: &Canvas, f: &FilterOverlay) {
    let mut p = vg::Paint::default();
    p.set_anti_alias(true);
    p.set_style(vg::PaintStyle::Stroke);
    p.set_stroke_width(0.7);
    p.set_color(vg::Color::from_argb(255, 220, 225, 235)); // #DCE1EB
    for &db in &[12.0_f32, 0.0, -12.0, -24.0] {
        let y = (1.0 - db_norm(db, f.db_min, f.db_max)) * 100.0;
        let mut path = vg::PathBuilder::new();
        path.move_to((0.0, y));
        path.line_to((320.0, y));
        canvas.draw_path(&path.detach(), &p);
    }
    for &hz in &[100.0_f32, 500.0, 1000.0, 5000.0, 10000.0] {
        if hz < f.min_hz || hz > f.max_hz { continue; }
        let x = freq_norm(hz, f.min_hz, f.max_hz) * 320.0;
        let mut path = vg::PathBuilder::new();
        path.move_to((x, 0.0));
        path.line_to((x, 100.0));
        canvas.draw_path(&path.detach(), &p);
    }
}

fn draw_filter_labels(canvas: &Canvas, b: BoundingBox, f: &FilterOverlay, scale: f32) {
    let sx = b.w / 320.0;
    let sy = b.h / 100.0;
    let font = crate::ui::draw_font::mono(9.0 * scale);
    let mut tp = vg::Paint::default();
    tp.set_anti_alias(true);
    tp.set_style(vg::PaintStyle::Fill);
    tp.set_color(vg::Color::from_argb(255, 132, 139, 154)); // #848B9A
    for &(db, label) in &[(12.0_f32, "+12"), (0.0, "0"), (-12.0, "-12"), (-24.0, "-24")] {
        let y = b.y + (1.0 - db_norm(db, f.db_min, f.db_max)) * 100.0 * sy;
        canvas.draw_str(label, (b.x + 4.0 * scale, (y - 2.0 * scale).max(b.y + 10.0 * scale)), &font, &tp);
    }
    for &(hz, label) in &[(100.0_f32, "100"), (500.0, "500"), (1000.0, "1k"), (5000.0, "5k"), (10000.0, "10k")] {
        if hz < f.min_hz || hz > f.max_hz { continue; }
        let x = b.x + freq_norm(hz, f.min_hz, f.max_hz) * 320.0 * sx;
        canvas.draw_str(label, (x + 2.0 * scale, b.y + b.h - 4.0 * scale), &font, &tp);
    }
}

fn draw_filter_overlay(canvas: &Canvas, f: &FilterOverlay, accent: Color) {
    let x = freq_norm(f.cutoff_hz, f.min_hz, f.max_hz) * 320.0;
    let y = (1.0 - db_norm(f.cutoff_db.clamp(f.db_min, f.db_max), f.db_min, f.db_max)) * 100.0;

    // Dashed vertical cutoff marker.
    let mut p = vg::Paint::default();
    p.set_anti_alias(true);
    p.set_style(vg::PaintStyle::Stroke);
    p.set_stroke_width(1.0);
    p.set_color(vg::Color::from_argb(115, accent.r(), accent.g(), accent.b()));
    let dash = vg::PathEffect::dash(&[4.0, 3.0], 0.0);
    if let Some(effect) = dash {
        p.set_path_effect(effect);
    }
    let mut line = vg::PathBuilder::new();
    line.move_to((x, 0.0));
    line.line_to((x, 100.0));
    canvas.draw_path(&line.detach(), &p);

    // Handle circle at cutoff point.
    let mut fill = vg::Paint::default();
    fill.set_anti_alias(true);
    fill.set_style(vg::PaintStyle::Fill);
    fill.set_color(vg::Color::from_argb(255, 255, 255, 255));
    canvas.draw_circle((x, y), 3.5, &fill);
    let mut stroke = vg::Paint::default();
    stroke.set_anti_alias(true);
    stroke.set_style(vg::PaintStyle::Stroke);
    stroke.set_stroke_width(1.5);
    stroke.set_color(vg::Color::from_argb(230, accent.r(), accent.g(), accent.b()));
    canvas.draw_circle((x, y), 3.5, &stroke);
}

fn draw_adsr_grid(canvas: &Canvas, _a: &AdsrOverlay) {
    let mut p = vg::Paint::default();
    p.set_anti_alias(true);
    p.set_style(vg::PaintStyle::Stroke);
    p.set_stroke_width(0.7);
    p.set_color(vg::Color::from_argb(255, 220, 225, 235));
    // Baseline
    let y = 94.0;
    let mut path = vg::PathBuilder::new();
    path.move_to((0.0, y));
    path.line_to((320.0, y));
    canvas.draw_path(&path.detach(), &p);
}

fn draw_adsr_markers(canvas: &Canvas, a: &AdsrOverlay, accent: Color) {
    let total = (a.a + a.d + a.hold + a.r).max(1e-6);
    let x_a = (a.a / total) * 320.0;
    let x_d = ((a.a + a.d) / total) * 320.0;
    let x_s = ((a.a + a.d + a.hold) / total) * 320.0;
    let x_r = 320.0;
    let y_top = 0.94_f32 - 0.88;
    let y_s = 0.94_f32 - 0.88 * a.s;
    let y_base = 0.94_f32;
    let pts = [
        (0.0_f32, y_base * 100.0),
        (x_a, y_top * 100.0),
        (x_d, y_s * 100.0),
        (x_s, y_s * 100.0),
        (x_r, y_base * 100.0),
    ];

    let mut fill = vg::Paint::default();
    fill.set_anti_alias(true);
    fill.set_style(vg::PaintStyle::Fill);
    fill.set_color(vg::Color::from_argb(255, 255, 255, 255));
    let mut stroke = vg::Paint::default();
    stroke.set_anti_alias(true);
    stroke.set_style(vg::PaintStyle::Stroke);
    stroke.set_stroke_width(1.2);
    stroke.set_color(vg::Color::from_argb(230, accent.r(), accent.g(), accent.b()));
    for (x, y) in pts {
        canvas.draw_circle((x, y), 2.8, &fill);
        canvas.draw_circle((x, y), 2.8, &stroke);
    }
}

fn draw_adsr_labels(canvas: &Canvas, b: BoundingBox, a: &AdsrOverlay, scale: f32) {
    let total = (a.a + a.d + a.hold + a.r).max(1e-6);
    let sx = b.w / 320.0;
    let x_a = (a.a / total) * 320.0;
    let x_d = ((a.a + a.d) / total) * 320.0;
    let x_s = ((a.a + a.d + a.hold) / total) * 320.0;
    let x_r = 320.0;
    let font = crate::ui::draw_font::mono(9.0 * scale);
    let mut tp = vg::Paint::default();
    tp.set_anti_alias(true);
    tp.set_style(vg::PaintStyle::Fill);
    tp.set_color(vg::Color::from_argb(255, 132, 139, 154));
    let labels = [("A", x_a * 0.5), ("D", (x_a + x_d) * 0.5), ("S", (x_d + x_s) * 0.5), ("R", (x_s + x_r) * 0.5)];
    for (label, x) in labels {
        canvas.draw_str(label, (b.x + x * sx - 3.0, b.y + b.h - 4.0), &font, &tp);
    }
}
