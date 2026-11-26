use super::*;

#[test]
fn keyboard_highlights_only_the_sounding_white_or_black_key() {
    let keyboard = Keyboard {
        note: Arc::new(AuditionNote::new()),
        dragging: false,
    };
    let idle_white = vg::Color::from_rgb(218, 226, 237);
    let idle_black = vg::Color::from_rgb(22, 29, 42);
    for (note, white, black) in [
        (NOTE_OFF, idle_white, idle_black),
        (60, vg::Color::from_rgb(129, 140, 248), idle_black),
        (61, idle_white, vg::Color::from_rgb(99, 102, 241)),
    ] {
        keyboard.note.set(note);
        let mut surface = vg::surfaces::raster_n32_premul((300, 60)).unwrap();
        keyboard.paint(
            surface.canvas(),
            BoundingBox {
                x: 0.,
                y: 0.,
                w: 300.,
                h: 60.,
            },
            1.,
        );
        let pixels = surface.peek_pixels().unwrap();
        assert_eq!(pixels.get_color((10, 40)), white);
        assert_eq!(pixels.get_color((20, 10)), black);
        assert_eq!(
            pixels.get_color((10, 50)),
            vg::Color::from_rgb(100, 116, 139)
        );
    }
}

#[test]
fn keyboard_tracks_dragged_notes_and_releases_on_mouse_up_or_focus_loss() {
    use vizia_plug::vizia::backend::BackendContext;
    let mut backend = BackendContext::new(Context::new());
    backend
        .context()
        .windows
        .insert(Entity::root(), Default::default());
    backend.cache().set_bounds(
        Entity::root(),
        BoundingBox {
            x: 0.,
            y: 0.,
            w: 300.,
            h: 60.,
        },
    );
    backend.context().mouse.cursor_x = 10.;
    backend.context().mouse.cursor_y = 40.;
    let mut keyboard = Keyboard {
        note: Arc::new(AuditionNote::new()),
        dragging: false,
    };
    let mut send = |e| {
        keyboard.event(
            &mut EventContext::new(backend.context()),
            &mut Event::new(e),
        );
        keyboard.note.load()
    };
    assert_eq!(send(WindowEvent::MouseMove(20., 10.)), NOTE_OFF);
    assert_eq!(send(WindowEvent::MouseDown(MouseButton::Left)), 60);
    assert_eq!(send(WindowEvent::MouseMove(20., 10.)), 61);
    assert_eq!(send(WindowEvent::MouseUp(MouseButton::Left)), NOTE_OFF);
    assert_eq!(send(WindowEvent::MouseUp(MouseButton::Left)), NOTE_OFF);
    assert_eq!(send(WindowEvent::FocusOut), NOTE_OFF);
    assert_eq!(send(WindowEvent::MouseDown(MouseButton::Left)), 60);
    assert_eq!(send(WindowEvent::WindowFocused(false)), NOTE_OFF);
}
