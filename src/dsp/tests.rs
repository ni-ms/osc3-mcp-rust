use super::{
    envelope::Envelope,
    filter::BiquadFilter,
    oscillator::{OscSample, UnisonOscillator},
    voice::{FrameParams, Voice},
};
use crate::{FilterMode, SineParams, Waveform};

#[test]
fn envelope_completes_adsr_and_becomes_idle() {
    let mut env = Envelope::new(1000.0);
    assert!(!env.is_active());
    assert_eq!(env.process(0.01, 0.02, 0.4, 0.03), 0.0);
    env.note_on();
    let levels: Vec<_> = (0..40)
        .map(|_| env.process(0.01, 0.02, 0.4, 0.03))
        .collect();
    assert_eq!(levels[0], 0.0);
    assert!(levels[..10].windows(2).all(|p| p[1] >= p[0]));
    assert_eq!(levels[10], 1.0);
    assert_eq!(levels[39], 0.4);
    env.note_off();
    let tail: Vec<_> = (0..32)
        .map(|_| env.process(0.01, 0.02, 0.4, 0.03))
        .collect();
    assert_eq!(tail[0], 0.4);
    assert!(tail.windows(2).all(|p| p[1] <= p[0]));
    assert_eq!(*tail.last().unwrap(), 0.0);
    assert!(!env.is_active());
}
#[test]
fn envelope_release_during_attack_uses_current_level() {
    let mut env = Envelope::new(1000.0);
    env.note_on();
    let mut last = 0.0;
    for _ in 0..5 {
        last = env.process(0.1, 0.1, 0.7, 0.1);
    }
    env.note_off();
    assert_eq!(env.process(0.1, 0.1, 0.7, 0.1), last);
}
#[test]
fn envelope_zero_durations_are_finite_and_finish() {
    let mut env = Envelope::new(48000.0);
    env.note_on();
    for _ in 0..10 {
        assert!(env.process(0.0, 0.0, 0.5, 0.0).is_finite());
    }
    env.note_off();
    for _ in 0..3 {
        env.process(0.0, 0.0, 0.5, 0.0);
    }
    assert!(!env.is_active());
}
#[test]
fn envelope_sample_rate_controls_attack_duration() {
    let mut env = Envelope::new(1000.0);
    env.set_sample_rate(2000.0);
    env.note_on();
    for _ in 0..20 {
        assert!(env.process(0.01, 0.1, 0.5, 0.1) < 1.0);
    }
    assert_eq!(env.process(0.01, 0.1, 0.5, 0.1), 1.0);
}
#[test]
fn oscillators_match_reference_samples_at_quarter_cycles() {
    for (wave, expected) in [
        (Waveform::Sine, [0.0, 1.0, 0.0, -1.0]),
        (Waveform::Square, [1.0, 1.0, -1.0, -1.0]),
        (Waveform::Triangle, [-1.0, 0.0, 1.0, 0.0]),
        (Waveform::Sawtooth, [-1.0, -0.5, 0.0, 0.5]),
    ] {
        for (i, value) in expected.into_iter().enumerate() {
            let phase = i as f32 * 0.25 * std::f32::consts::TAU;
            let got = UnisonOscillator::generate_waveform(wave, phase);
            assert!(
                (got - value).abs() < 1e-6,
                "{wave:?} phase={phase} got={got} expected={value}"
            );
        }
    }
}

#[test]
fn anti_aliased_oscillators_stay_bounded() {
    for wave in [
        Waveform::Sine,
        Waveform::Square,
        Waveform::Triangle,
        Waveform::Sawtooth,
    ] {
        let mut osc = UnisonOscillator::new(8);
        osc.set_num_voices(1);
        for i in 0..4000 {
            let s = osc.process(&OscSample {
                waveform: wave,
                base_freq: 440.0 + i as f32 * 0.1,
                detune_cents: 0.0,
                phase_offset: 0.0,
                blend: 0.0,
                spread: 0.0,
                sample_rate: 44100.0,
            });
            assert!(
                s.left.is_finite() && s.left.abs() <= 1.5,
                "{wave:?} sample {i} = {}",
                s.left
            );
        }
    }
}
#[test]
fn oscillator_frequency_and_reset_are_deterministic() {
    let mut osc = UnisonOscillator::new(8);
    let mut first = Vec::new();
    for _ in 0..100 {
        first.push(
            osc.process(&OscSample {
                waveform: Waveform::Sine,
                base_freq: 100.0,
                detune_cents: 0.0,
                phase_offset: 0.0,
                blend: 0.0,
                spread: 0.0,
                sample_rate: 10000.0,
            })
            .left,
        );
    }
    // Unison voices start at deterministic initial phases, so output must be
    // bounded and deterministic across reset.
    assert!(first.iter().all(|x| x.is_finite() && x.abs() <= 1.0001));
    osc.reset();
    let mut second = Vec::new();
    for _ in 0..100 {
        second.push(
            osc.process(&OscSample {
                waveform: Waveform::Sine,
                base_freq: 100.0,
                detune_cents: 0.0,
                phase_offset: 0.0,
                blend: 0.0,
                spread: 0.0,
                sample_rate: 10000.0,
            })
            .left,
        );
    }
    assert_eq!(first, second);
}
#[test]
fn unison_counts_clamp_and_output_stays_bounded() {
    for count in [0, 1, 2, 8, 100] {
        let mut osc = UnisonOscillator::new(8);
        osc.set_num_voices(count);
        for _ in 0..10000 {
            let s = osc
                .process(&OscSample {
                    waveform: Waveform::Sawtooth,
                    base_freq: 880.0,
                    detune_cents: 50.0,
                    phase_offset: 0.25,
                    blend: 1.0,
                    spread: 0.0,
                    sample_rate: 44100.0,
                })
                .scale(0.4);
            assert!(s.left.is_finite() && s.left.abs() <= 0.400001);
            assert!(s.right.is_finite() && s.right.abs() <= 0.400001);
        }
    }
}
#[test]
fn unison_spread_pans_voices_and_stays_bounded() {
    let mut osc = UnisonOscillator::new(8);
    osc.set_num_voices(8);
    let mut max_diff = 0.0f32;
    for _ in 0..2000 {
        let s = osc.process(&OscSample {
            waveform: Waveform::Sawtooth,
            base_freq: 220.0,
            detune_cents: 10.0,
            phase_offset: 0.0,
            blend: 1.0,
            spread: 1.0,
            sample_rate: 44100.0,
        });
        assert!(s.left.is_finite() && s.right.is_finite());
        assert!(s.left.abs() <= 1.2 && s.right.abs() <= 1.2);
        max_diff = max_diff.max((s.left - s.right).abs());
    }
    assert!(max_diff > 0.01, "spread should produce L/R difference");
}
fn response(mode: FilterMode, freq: f32) -> f32 {
    let mut filter = BiquadFilter::new(48000.0);
    filter.set_coefficients(mode, 1000.0, 0.0);
    let mut energy = 0.0;
    for i in 0..12000 {
        let x = filter.process(
            (std::f32::consts::TAU * freq * i as f32 / 48000.0).sin(),
            1.0,
        );
        if i >= 6000 {
            energy += x * x;
        }
    }
    (energy / 6000.0).sqrt()
}
#[test]
fn filter_modes_attenuate_frequencies_outside_their_passbands() {
    assert!(response(FilterMode::LowPass, 100.0) > 10.0 * response(FilterMode::LowPass, 10000.0));
    assert!(response(FilterMode::HighPass, 10000.0) > 10.0 * response(FilterMode::HighPass, 100.0));
    assert!(response(FilterMode::BandPass, 1000.0) > 3.0 * response(FilterMode::BandPass, 100.0));
    assert!(response(FilterMode::Notch, 100.0) > 10.0 * response(FilterMode::Notch, 1000.0));
}
#[test]
fn filter_extremes_are_finite_and_reset_clears_history() {
    for sr in [22050.0, 44100.0, 96000.0] {
        for mode in [
            FilterMode::LowPass,
            FilterMode::HighPass,
            FilterMode::BandPass,
            FilterMode::Notch,
        ] {
            for cutoff in [0.0, 20.0, 20000.0, 100000.0] {
                let mut f = BiquadFilter::new(sr);
                f.set_coefficients(mode, cutoff, 1.0);
                for i in 0..1000 {
                    assert!(f.process(if i == 0 { 1.0 } else { 0.0 }, 5.0).is_finite());
                }
                f.reset();
                assert_eq!(f.process(0.0, 1.0), 0.0);
                f.set_sample_rate(48000.0);
                assert_eq!(f.process(0.0, 1.0), 0.0);
            }
        }
    }
}
#[test]
fn voice_velocity_scales_audio_and_release_frees_slot() {
    let params = SineParams::default();
    crate::tests::support::reset_smoothers(&params);
    let frame = FrameParams::next(&params);
    let mut loud = Voice::new(44100.0);
    let mut quiet = Voice::new(44100.0);
    loud.note_on(69, 1.0);
    quiet.note_on(69, 0.5);
    let mut energy = 0.0;
    for _ in 0..1000 {
        let sample = loud.render(&frame, 44100.0);
        energy += sample.left * sample.left;
        let quiet_s = quiet.render(&frame, 44100.0);
        assert!((sample.left * 0.5 - quiet_s.left).abs() < 1e-7);
        assert!((sample.right * 0.5 - quiet_s.right).abs() < 1e-7);
    }
    assert!(energy > 0.01);
    loud.note_off();
    for _ in 0..44102 {
        loud.render(&frame, 44100.0);
    }
    assert!(loud.is_free());
    assert!(!loud.is_active());
}
#[test]
fn shared_frame_does_not_advance_smoothers_per_voice() {
    let params = SineParams::default();
    crate::tests::support::reset_smoothers(&params);
    params.osc1.gain.smoothed.reset(0.0);
    params.osc1.gain.smoothed.set_target(1000.0, 1.0);
    let frame = FrameParams::next(&params);
    let before = params.osc1.gain.smoothed.steps_left();
    for _ in 0..16 {
        let mut voice = Voice::new(1000.0);
        voice.note_on(69, 1.0);
        voice.render(&frame, 1000.0);
    }
    assert_eq!(params.osc1.gain.smoothed.steps_left(), before);
    FrameParams::next(&params);
    assert_eq!(params.osc1.gain.smoothed.steps_left(), before - 1);
}
#[test]
fn voice_age_is_monotonic_across_envelope_stages() {
    let params = SineParams::default();
    crate::tests::support::reset_smoothers(&params);
    let frame = FrameParams::next(&params);
    let mut voice = Voice::new(1000.0);
    voice.note_on(60, 1.0);
    for i in 1..600 {
        voice.render(&frame, 1000.0);
        assert_eq!(voice.age(), i);
    }
    voice.note_on(64, 1.0);
    assert_eq!(voice.age(), 0);
}

#[test]
fn reducing_unison_to_one_voice_restores_the_mono_waveform() {
    let mut mono = UnisonOscillator::new(1);
    let mut unison = UnisonOscillator::new(4);
    unison.set_num_voices(4);
    unison.set_num_voices(1);
    for _ in 0..64 {
        assert_eq!(
            mono.process(&OscSample {
                waveform: Waveform::Sine,
                base_freq: 440.,
                detune_cents: 0.,
                phase_offset: 0.,
                blend: 1.,
                spread: 0.0,
                sample_rate: 48000.,
            }),
            unison.process(&OscSample {
                waveform: Waveform::Sine,
                base_freq: 440.,
                detune_cents: 100.,
                phase_offset: 0.,
                blend: 1.,
                spread: 0.0,
                sample_rate: 48000.,
            })
        );
    }
}

#[test]
fn unison_voices_start_at_different_phases() {
    // Two fresh oscillators with 4 voices should produce the same deterministic
    // output, but the per-voice phases are spread (not all zero), which is
    // observable as a different waveform than a single-voice zero-phase start.
    let mut one = UnisonOscillator::new(4);
    one.set_num_voices(1);
    let mut four = UnisonOscillator::new(4);
    four.set_num_voices(4);
    let sample = OscSample {
        waveform: Waveform::Sine,
        base_freq: 440.0,
        detune_cents: 0.0,
        phase_offset: 0.0,
        blend: 1.0,
        spread: 0.0,
        sample_rate: 44100.0,
    };
    let mut diff = 0.0f32;
    for _ in 0..128 {
        let a = one.process(&sample).left;
        let b = four.process(&sample).left;
        diff += (a - b).abs();
    }
    assert!(
        diff > 0.01,
        "randomized initial phases should differ from mono start"
    );
}
