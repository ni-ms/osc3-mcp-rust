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
        let y = b.y + b.h * 0.5;
        let pad = 6.0;
        let left = b.x + pad;
        let right = (b.x + b.w - pad).max(left);
        let x = left + (right - left) * self.parameter.modulated_normalized_value();
        let mut p = vg::Paint::default();
        p.set_anti_alias(true);
        p.set_stroke_cap(vg::PaintCap::Butt);
        p.set_stroke_width(4.0);
        p.set_color(vg::Color::from_rgb(222, 226, 236));
        canvas.draw_line((left, y), (right, y), &p);
        let accent = cx.font_color();
        p.set_color(vg::Color::from_rgb(accent.r(), accent.g(), accent.b()));
        if x > left {
            canvas.draw_line((left, y), (x, y), &p);
        }
        // rectangular thumb
        let tw = 10.0;
        let th = 14.0;
        let rect = vg::Rect::new(x - tw * 0.5, y - th * 0.5, x + tw * 0.5, y + th * 0.5);
        p.set_style(vg::PaintStyle::Fill);
        p.set_color(vg::Color::from_rgb(255, 255, 255));
        canvas.draw_round_rect(rect, 2.0, 2.0, &p);
        p.set_style(vg::PaintStyle::Stroke);
        p.set_stroke_width(1.0);
        p.set_color(vg::Color::from_rgb(170, 178, 200));
        canvas.draw_round_rect(rect, 2.0, 2.0, &p);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SineParams;
    use std::sync::Arc;
    use vizia_plug::vizia::{backend::BackendContext, events::EventManager};
    use vizia_plug::widgets::RawParamEvent;

    #[derive(Lens)]
    struct Recorder {
        params: Arc<SineParams>,
        gesture: Vec<&'static str>,
    }

    impl Model for Recorder {
        fn event(&mut self, _: &mut EventContext, event: &mut Event) {
            event.map(|e, _| {
                let (kind, ptr) = match *e {
                    RawParamEvent::BeginSetParameter(p) => ("begin", p),
                    RawParamEvent::SetParameterNormalized(p, _) => ("value", p),
                    RawParamEvent::EndSetParameter(p) => ("end", p),
                    RawParamEvent::ParametersChanged => return,
                };
                assert_eq!(ptr, self.params.osc2.phase.as_ptr());
                self.gesture.push(kind);
            });
        }
    }

    #[test]
    fn drag_brackets_only_its_parameter_and_closes_on_focus_loss() {
        let mut backend = BackendContext::new(Context::new());
        let cx = backend.context();
        cx.windows.insert(Entity::root(), Default::default());
        Recorder {
            params: Default::default(),
            gesture: vec![],
        }
        .build(cx);
        let mut slider = ParamSlider {
            parameter: ParamWidgetBase::new(cx, Recorder::params, |p| &p.osc2.phase),
            dragging: false,
        };
        use WindowEvent::*;
        let left = MouseButton::Left;
        for e in [
            MouseMove(10., 0.),
            MouseUp(left),
            MouseDown(left),
            MouseDown(left),
            MouseMove(20., 0.),
            WindowFocused(false),
            MouseUp(left),
            MouseDown(left),
            MouseUp(left),
        ] {
            slider.event(&mut EventContext::new(cx), &mut Event::new(e));
        }
        EventManager::new().flush_events(cx, |_| {});
        assert_eq!(
            Recorder::gesture.get(cx),
            ["begin", "value", "value", "end", "begin", "value", "end"]
        );
    }
}
