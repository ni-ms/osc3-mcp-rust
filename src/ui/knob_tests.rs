use super::*;
use crate::SineParams;
use std::sync::Arc;
use vizia_plug::vizia::backend::BackendContext;

#[derive(Lens)]
struct Parameters {
    params: Arc<SineParams>,
}
impl Model for Parameters {}

#[test]
fn knob_draws_value_hover_and_body_only_when_space_permits() {
    fn raster(size: f32, value: f32, hover: bool) -> Vec<u8> {
        let mut surface = vg::surfaces::raster_n32_premul((48, 48)).unwrap();
        paint_knob(
            surface.canvas(),
            &KnobPaint {
                bounds: BoundingBox {
                    x: 1.,
                    y: 1.,
                    w: size,
                    h: size,
                },
                value,
                hovered: hover,
                opacity: 1.,
            },
            &KnobColors {
                track: vg::Color::GRAY,
                accent: vg::Color::BLUE,
            },
        );
        surface.peek_pixels().unwrap().bytes().unwrap().to_vec()
    }
    let empty = raster(0., 0., false);
    assert!(empty.iter().all(|&byte| byte == 0));
    assert_ne!(raster(7., 0., false), empty);
    let idle = raster(44., 0., false);
    assert_ne!(idle, raster(44., 1., false));
    assert_ne!(idle, raster(44., 0., true));
}

#[test]
fn knob_accumulates_drag_and_scroll_and_uses_finer_steps_with_shift() {
    let mut backend = BackendContext::new(Context::new());
    let cx = backend.context();
    cx.mouse.cursor_y = 0.;
    cx.windows.insert(Entity::root(), Default::default());
    Parameters {
        params: Default::default(),
    }
    .build(cx);
    let mut knob = ParamKnob {
        param_base: ParamWidgetBase::new(cx, Parameters::params, |p| &p.osc1.gain),
        hovered: false,
        drag_active: false,
        drag_start_y: 0.,
        drag_value: 0.,
        scrolled_lines: 0.,
    };
    let send = |knob: &mut ParamKnob, backend: &mut BackendContext, e| {
        knob.event(
            &mut EventContext::new(backend.context()),
            &mut Event::new(e),
        );
    };
    send(&mut knob, &mut backend, WindowEvent::MouseMove(0., 10.));
    send(
        &mut knob,
        &mut backend,
        WindowEvent::MouseDown(MouseButton::Left),
    );
    let start = knob.drag_value;
    assert!(knob.drag_active);
    send(&mut knob, &mut backend, WindowEvent::MouseMove(0., 10.));
    assert!((knob.drag_value - (start - 0.05)).abs() < 1e-6);
    backend.modifiers().set(Modifiers::SHIFT, true);
    send(&mut knob, &mut backend, WindowEvent::MouseMove(0., 20.));
    assert!((knob.drag_value - (start - 0.058)).abs() < 1e-6);
    for _ in 0..2 {
        send(
            &mut knob,
            &mut backend,
            WindowEvent::MouseUp(MouseButton::Left),
        );
    }
    assert!(!knob.drag_active);
    for (step, residual) in [(0.5, 0.5), (0.75, 0.25), (-1.5, -0.25)] {
        send(&mut knob, &mut backend, WindowEvent::MouseScroll(0., step));
        assert_eq!(knob.scrolled_lines, residual);
    }
}
