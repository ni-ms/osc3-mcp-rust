use nice_plug::prelude::Param;
use vizia_plug::vizia::{prelude::*, vg};
use vizia_plug::widgets::param_base::ParamWidgetBase;

/// Horizontal track with a captured pointer and a single host gesture per drag.
pub(super) struct ParamSlider {
    parameter: ParamWidgetBase,
    dragging: bool,
}

impl ParamSlider {
    pub(super) fn new<L, P, F>(cx: &mut Context, params: L, map: F) -> Handle<'_, Self>
    where
        L: Lens + Copy,
        P: Param + 'static,
        F: Fn(&L::Target) -> &P + Copy + 'static,
    {
        let parameter = ParamWidgetBase::new(cx, params, map);
        let mut handle = Self {
            parameter,
            dragging: false,
        }
        .build(cx, |_| {});
        let entity = handle.entity();
        Binding::new(
            handle.context(),
            ParamWidgetBase::make_lens(params, map, Param::modulated_normalized_value),
            move |cx, _| cx.needs_redraw(entity),
        );
        handle.cursor(CursorIcon::Hand)
    }

    fn set_at(&self, cx: &mut EventContext, x: f32) {
        let b = cx.bounds();
        let inset = b.h * 0.28;
        self.parameter.set_normalized_value(
            cx,
            ((x - b.x - inset) / (b.w - 2.0 * inset).max(1.0)).clamp(0.0, 1.0),
        );
    }
}

impl View for ParamSlider {
    fn draw(&self, cx: &mut DrawContext, canvas: &Canvas) {
        let b = cx.bounds();
        let r = b.h * 0.28;
        let y = b.y + b.h * 0.5;
        let left = b.x + r;
        let right = (b.x + b.w - r).max(left);
        let x = left + (right - left) * self.parameter.modulated_normalized_value();
        let mut p = vg::Paint::default();
        p.set_anti_alias(true);
        p.set_stroke_cap(vg::PaintCap::Round);
        p.set_stroke_width(b.h * 0.2);
        p.set_color(vg::Color::from_rgb(181, 179, 213));
        canvas.draw_line((left, y), (right, y), &p);
        let accent = cx.font_color();
        p.set_color(vg::Color::from_rgb(accent.r(), accent.g(), accent.b()));
        canvas.draw_line((left, y), (x, y), &p);
        canvas.draw_circle((x, y), r, &p);
        p.set_color(vg::Color::WHITE);
        canvas.draw_circle((x, y), r * 0.76, &p);
    }

    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|e, meta| match e {
            WindowEvent::MouseDown(MouseButton::Left) if !self.dragging => {
                self.dragging = true;
                cx.capture();
                self.parameter.begin_set_parameter(cx);
                self.set_at(cx, cx.mouse().cursor_x);
                meta.consume();
            }
            WindowEvent::MouseMove(x, _) if self.dragging => {
                self.set_at(cx, *x);
                meta.consume();
            }
            WindowEvent::MouseUp(MouseButton::Left) | WindowEvent::WindowFocused(false)
                if self.dragging =>
            {
                self.dragging = false;
                self.parameter.end_set_parameter(cx);
                cx.release();
                meta.consume();
            }
            _ => {}
        });
    }
}
