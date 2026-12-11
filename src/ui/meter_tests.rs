use super::*;

#[test]
fn meter_paints_peak_zones_and_leaves_empty_or_collapsed_tracks_clear() {
    let meter = Meter {
        peak: Arc::default(),
    };
    for (w, h, peak, expected) in [
        (0., 10., 1., vg::Color::TRANSPARENT),
        (100., 0., 1., vg::Color::TRANSPARENT),
        (100., 10., 0., vg::Color::TRANSPARENT),
        (100., 10., 0.1, vg::Color::from_rgb(70, 184, 158)),
        (100., 10., 0.5, vg::Color::from_rgb(240, 200, 106)),
        (100., 10., 1., vg::Color::from_rgb(238, 154, 138)),
    ] {
        let mut surface = vg::surfaces::raster_n32_premul((100, 10)).unwrap();
        meter.peak.store(peak);
        meter.paint(surface.canvas(), BoundingBox { x: 0., y: 0., w, h }, 1., 1.);
        assert_eq!(surface.peek_pixels().unwrap().get_color((8, 5)), expected);
    }
}

#[test]
fn meter_timer_requests_a_redraw_after_startup() {
    use vizia_plug::vizia::backend::BackendContext;
    let mut backend = BackendContext::new(Context::new());
    backend
        .context()
        .windows
        .insert(Entity::root(), Default::default());
    let meter = Meter::new(backend.context(), Arc::default()).entity();
    for _ in 0..2 {
        let scheduled = backend.get_next_timer_time().unwrap();
        std::thread::sleep(scheduled.saturating_duration_since(std::time::Instant::now()));
        backend.process_timers();
    }
    assert!(
        backend.context().windows[&Entity::root()]
            .redraw_list
            .contains(&meter)
    );
}

#[test]
fn format_db_shows_inf_when_silent_and_one_decimal_when_active() {
    assert_eq!(format_db(0.0), "-inf dB");
    assert_eq!(format_db(1e-7), "-inf dB");
    assert_eq!(format_db(1.0), "0.0 dB");
    assert_eq!(format_db(0.5), "-6.0 dB");
    assert_eq!(format_db(0.1), "-20.0 dB");
    // A typical level between steps.
    let s = format_db(0.2399);
    assert!(s.ends_with(" dB"));
    assert!(s.starts_with("-12."));
}


/// Regression for the vendored vizia timer fix: two running timers used to
/// make `start_timer` spin forever inside `modify_timer`.
#[test]
fn two_meter_timers_do_not_hang() {
    use vizia_plug::vizia::{backend::BackendContext, events::EventManager};
    let mut backend = BackendContext::new(Context::new());
    let cx = backend.context();
    cx.windows.insert(Entity::root(), Default::default());
    Meter::new(cx, std::sync::Arc::new(PeakMeter::new()));
    Meter::new(cx, std::sync::Arc::new(PeakMeter::new()));
    Meter::new(cx, std::sync::Arc::new(PeakMeter::new()));
    EventManager::new().flush_events(backend.context(), |_| {});
}
