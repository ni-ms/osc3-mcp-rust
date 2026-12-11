use vizia_plug::vizia::{prelude::*, vg};

/// Paths use a fixed design space so resizing or meter repaints only replay them.
pub(super) struct Graph {
    paths: Vec<vg::Path>,
    area: Option<vg::Path>,
}

impl Graph {
    pub(super) fn show(cx: &mut Context, paths: Vec<vg::Path>, accent: Color, height: f32) {
        let area = paths.last().filter(|_| paths.len() == 1).map(|line| {
            let mut area = vg::PathBuilder::new_path(line);
            area.line_to((320.0, 100.0)).line_to((0.0, 100.0)).close();
            area.detach()
        });
        Self { paths, area }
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
        let b = cx.bounds();
        let accent = cx.font_color();
        let mut paint = vg::Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(vg::PaintStyle::Stroke);
        paint.set_stroke_width(1.7);
        canvas.save();
        canvas.translate((b.x, b.y));
        canvas.scale((b.w / 320.0, b.h / 100.0));
        if let Some(area) = &self.area {
            paint.set_style(vg::PaintStyle::Fill);
            paint.set_color(vg::Color::from_argb(36, accent.r(), accent.g(), accent.b()));
            canvas.draw_path(area, &paint);
            paint.set_style(vg::PaintStyle::Stroke);
        }
        for (i, path) in self.paths.iter().enumerate() {
            let alpha = if i + 1 == self.paths.len() {
                240
            } else {
                60 + i as u8 * 12
            };
            paint.set_color(vg::Color::from_argb(
                alpha,
                accent.r(),
                accent.g(),
                accent.b(),
            ));
            canvas.draw_path(path, &paint);
        }
        canvas.restore();
    }
}
