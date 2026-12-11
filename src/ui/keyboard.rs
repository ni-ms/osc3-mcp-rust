//! Mouse-playable patch audition keyboard. Only an atomic note crosses into DSP.
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};
use vizia_plug::vizia::{prelude::*, vg};

pub(crate) const NOTE_OFF: u8 = 255;

pub(crate) struct AuditionNote(AtomicU8);

impl AuditionNote {
    pub fn new() -> Self {
        Self(AtomicU8::new(NOTE_OFF))
    }
    pub fn load(&self) -> u8 {
        self.0.load(Ordering::Relaxed)
    }
    pub fn set(&self, note: u8) {
        self.0.store(note, Ordering::Relaxed);
    }
}

const WHITE: [u8; 15] = [60, 62, 64, 65, 67, 69, 71, 72, 74, 76, 77, 79, 81, 83, 84];
// Black keys centered on the boundary after the given white key index.
const BLACK: [(usize, u8); 10] = [
    (0, 61),
    (1, 63),
    (3, 66),
    (4, 68),
    (5, 70),
    (7, 73),
    (8, 75),
    (10, 78),
    (11, 80),
    (12, 82),
];

fn hit_note(x: f32, y: f32, width: f32, height: f32) -> u8 {
    let outside_x = x < 0.0 || x >= width;
    let outside_y = y < 0.0 || y >= height;
    if width <= 0.0 || height <= 0.0 || outside_x || outside_y {
        return NOTE_OFF;
    }
    let key_width = width / WHITE.len() as f32;
    if y < height * 0.62 {
        for (index, note) in BLACK {
            let center = (index + 1) as f32 * key_width;
            if (x - center).abs() < key_width * 0.30 {
                return note;
            }
        }
    }
    WHITE[(x / key_width) as usize]
}

pub(crate) struct Keyboard {
    note: Arc<AuditionNote>,
    dragging: bool,
}

impl Keyboard {
    pub fn new(cx: &mut Context, note: Arc<AuditionNote>) -> Handle<'_, Self> {
        Self {
            note,
            dragging: false,
        }
        .build(cx, |_| {})
        .height(Pixels(76.0))
        .width(Stretch(1.0))
        .cursor(CursorIcon::Hand)
    }

    fn release(&mut self, cx: &mut EventContext) {
        self.note.set(NOTE_OFF);
        if !self.dragging {
            return;
        }
        self.dragging = false;
        cx.release();
        cx.set_active(false);
        cx.needs_redraw();
    }
}

impl Keyboard {
    fn paint(&self, canvas: &Canvas, b: BoundingBox, opacity: f32) {
        let w = b.w / WHITE.len() as f32;
        let note = self.note.load();
        let mut paint = vg::Paint::default();
        paint.set_anti_alias(true);
        paint.set_alpha_f(opacity);
        for (i, n) in WHITE.iter().enumerate() {
            let active = *n == note;
            paint.set_style(vg::PaintStyle::Fill);
            paint.set_color(if active {
                vg::Color::from_rgb(213, 221, 246)
            } else {
                vg::Color::from_rgb(250, 250, 252)
            });
            let x = b.x + i as f32 * w;
            let rect = vg::Rect::new(x + 1.0, b.y, x + w - 1.0, b.y + b.h);
            canvas.draw_round_rect(rect, 3.0, 3.0, &paint);
            paint.set_style(vg::PaintStyle::Stroke);
            paint.set_stroke_width(1.0);
            paint.set_color(if active {
                vg::Color::from_rgb(154, 170, 227)
            } else {
                vg::Color::from_rgb(201, 206, 218)
            });
            canvas.draw_round_rect(rect, 3.0, 3.0, &paint);
            if *n % 12 == 0 {
                paint.set_style(vg::PaintStyle::Fill);
                paint.set_color(vg::Color::from_rgb(150, 156, 174));
                canvas.draw_circle((x + w * 0.5, b.y + b.h - 10.0), 2.0, &paint);
            }
        }
        for (i, n) in BLACK {
            let active = n == note;
            paint.set_style(vg::PaintStyle::Fill);
            paint.set_color(if active {
                vg::Color::from_rgb(92, 110, 170)
            } else {
                vg::Color::from_rgb(62, 68, 86)
            });
            let x = b.x + (i + 1) as f32 * w;
            let rect = vg::Rect::new(x - w * 0.30, b.y, x + w * 0.30, b.y + b.h * 0.62);
            canvas.draw_round_rect(rect, 3.0, 3.0, &paint);
        }
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        self.note.set(NOTE_OFF);
    }
}

impl View for Keyboard {
    fn draw(&self, cx: &mut DrawContext, canvas: &Canvas) {
        self.paint(canvas, cx.bounds(), cx.opacity());
    }

    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|e, meta| match e {
            WindowEvent::MouseDown(MouseButton::Left) => {
                cx.capture();
                cx.focus();
                cx.set_active(true);
                self.dragging = true;
                let b = cx.bounds();
                self.note.set(hit_note(
                    cx.mouse().cursor_x - b.x,
                    cx.mouse().cursor_y - b.y,
                    b.w,
                    b.h,
                ));
                cx.needs_redraw();
                meta.consume();
            }
            WindowEvent::MouseMove(x, y) if self.dragging => {
                let b = cx.bounds();
                self.note.set(hit_note(x - b.x, y - b.y, b.w, b.h));
                cx.needs_redraw();
                meta.consume();
            }
            WindowEvent::MouseUp(MouseButton::Left) if self.dragging => {
                self.release(cx);
                meta.consume();
            }
            WindowEvent::FocusOut
            | WindowEvent::WindowFocused(false)
            | WindowEvent::WindowClose => {
                self.release(cx);
            }
            _ => {}
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_testing_prioritizes_black_keys_and_handles_edges() {
        assert_eq!(hit_note(40.0, 10.0, 600.0, 76.0), 61);
        assert_eq!(hit_note(40.0, 70.0, 600.0, 76.0), 62);
        assert_eq!(hit_note(599.0, 70.0, 600.0, 76.0), 84);
        assert_eq!(hit_note(0., 0., 0., 76.), NOTE_OFF);
        assert_eq!(hit_note(0., 0., 600., 0.), NOTE_OFF);
        assert_eq!(hit_note(20., 0., 600., 76.), 60);
        for (x, y) in [(0.0, -1.0), (-1.0, 0.0), (600.0, 0.0), (0.0, 76.0)] {
            assert_eq!(hit_note(x, y, 600.0, 76.0), NOTE_OFF);
        }
    }
}

#[cfg(test)]
#[path = "keyboard_render_tests.rs"]
mod render_tests;
