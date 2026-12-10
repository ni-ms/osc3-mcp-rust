use super::*;

#[test]
fn filter_envelope_depth_changes_brightness_in_both_directions() {
    let params = SineParams::default();
    crate::tests::support::reset_smoothers(&params);
    for osc in [&params.osc1, &params.osc2, &params.osc3] {
        osc.frequency.smoothed.reset(440.0);
        osc.gain.smoothed.reset(0.5);
    }
    params.filter.cutoff.smoothed.reset(500.0);
    params.filter.drive.smoothed.reset(1.0);
    params.adsr.sustain.smoothed.reset(1.0);
    params.filter_env.sustain.smoothed.reset(1.0);
    let mut frame = FrameParams::next(&params);
    frame.attack = 0.001;
    frame.decay = 0.001;
    frame.filter_attack = 0.001;
    frame.filter_decay = 0.001;
    let energies: Vec<_> = [-3.0, 0.0, 3.0]
        .into_iter()
        .map(|depth| {
            frame.filter_env_amount = depth;
            let mut voice = Voice::new(44100.0);
            voice.note_on(69, 1.0);
            (0..4096)
                .map(|_| {
                    let s = voice.render(&frame, 44100.0);
                    s.left * s.left + s.right * s.right
                })
                .sum::<f32>()
        })
        .collect();
    assert!(energies[0] < energies[1] && energies[1] < energies[2]);
}
