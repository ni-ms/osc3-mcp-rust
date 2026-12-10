use super::delay::DelaySnapshot;
use super::distortion::DistortionSnapshot;
use super::modulated_delay::ModulatedDelaySnapshot;
use super::reverb::ReverbSnapshot;
use super::{EffectsChain, FxFrame};
use crate::dsp::StereoSample;
use crate::params::EffectsParams;

const SR: f32 = 48_000.0;

fn ss(v: f32) -> StereoSample {
    StereoSample { left: v, right: v }
}

/// Deterministic white-ish noise in `[-1, 1]` (no RNG dependency).
fn white(index: usize) -> f32 {
    let bits = (index as u32)
        .wrapping_mul(1_664_525)
        .wrapping_add(1_013_904_223);
    (bits as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// Frame built from the default parameters: every effect is off.
fn bypass_frame() -> FxFrame {
    let params = EffectsParams::default();
    crate::tests::support::reset_smoothers(&params);
    FxFrame::next(&params)
}

/// Frame with every effect enabled and pushed to its most extreme settings.
fn full_frame() -> FxFrame {
    FxFrame {
        distortion: DistortionSnapshot {
            enabled: true,
            drive: 1.0,
            mix: 1.0,
        },
        flanger: ModulatedDelaySnapshot {
            enabled: true,
            rate_hz: 5.0,
            depth: 1.0,
            feedback: 0.9,
            mix: 1.0,
        },
        chorus: ModulatedDelaySnapshot {
            enabled: true,
            rate_hz: 5.0,
            depth: 1.0,
            feedback: 0.0,
            mix: 1.0,
        },
        delay: DelaySnapshot {
            enabled: true,
            time_ms: 120.0,
            feedback: 0.95,
            mix: 1.0,
            pingpong: false,
        },
        reverb: ReverbSnapshot {
            enabled: true,
            size: 1.0,
            damp: 0.0,
            mix: 1.0,
        },
    }
}

#[test]
fn bypassed_chain_is_bit_identical_passthrough() {
    let mut chain = EffectsChain::new(SR);
    let frame = bypass_frame();
    for i in 0..10_000 {
        let input = white(i) * 0.5;
        let out = chain.process(ss(input), &frame);
        assert_eq!(out.left.to_bits(), input.to_bits());
        assert_eq!(out.right.to_bits(), input.to_bits());
    }
    for input in [0.0, -0.0, 1.0e-30, -1.0e-30, 0.999] {
        let out = chain.process(ss(input), &frame);
        assert_eq!(out.left.to_bits(), input.to_bits());
        assert_eq!(out.right.to_bits(), input.to_bits());
    }
}

#[test]
fn reset_clears_state_so_silence_in_is_silence_out() {
    let mut chain = EffectsChain::new(SR);
    let frame = full_frame();
    for i in 0..5_000 {
        chain.process(ss(white(i) * 0.5), &frame);
    }
    chain.reset();
    for _ in 0..10_000 {
        let out = chain.process(StereoSample::ZERO, &frame);
        assert_eq!(out.left, 0.0);
        assert_eq!(out.right, 0.0);
    }
}

#[test]
fn full_settings_stay_finite_for_one_second_of_input() {
    let mut chain = EffectsChain::new(SR);
    let frame = full_frame();
    let mut peak = 0.0f32;
    for i in 0..SR as usize {
        let output = chain.process(ss(white(i) * 0.8), &frame);
        assert!(output.left.is_finite(), "non-finite output at sample {i}");
        assert!(output.right.is_finite(), "non-finite output at sample {i}");
        peak = peak.max(output.left.abs().max(output.right.abs()));
    }
    assert!(peak > 0.0, "chain produced no output");
    assert!(peak < 100.0, "chain blew up: peak {peak}");
}

#[test]
fn fx_frame_advances_each_smoother_exactly_once() {
    let params = EffectsParams::default();
    crate::tests::support::reset_smoothers(&params);
    params.reverb_mix.smoothed.reset(0.0);
    params.reverb_mix.smoothed.set_target(48_000.0, 1.0);
    let before = params.reverb_mix.smoothed.steps_left();
    FxFrame::next(&params);
    assert_eq!(params.reverb_mix.smoothed.steps_left(), before - 1);
}

#[test]
fn reverb_tail_decays_after_the_input_stops() {
    let mut chain = EffectsChain::new(SR);
    let mut frame = full_frame();
    frame.distortion.enabled = false;
    frame.flanger.enabled = false;
    frame.chorus.enabled = false;
    frame.delay.enabled = false;
    frame.reverb.size = 0.9;
    frame.reverb.mix = 1.0;
    chain.process(ss(1.0), &frame);
    let window_rms = |chain: &mut EffectsChain| {
        let sum: f32 = (0..4096)
            .map(|_| {
                let output = chain.process(StereoSample::ZERO, &frame);
                output.left * output.left + output.right * output.right
            })
            .sum();
        (sum / 8192.0).sqrt()
    };
    let early = window_rms(&mut chain);
    for _ in 0..8 {
        window_rms(&mut chain);
    }
    let late = window_rms(&mut chain);
    assert!(
        late < early * 0.5,
        "reverb tail did not decay: early {early}, late {late}"
    );
}

#[test]
fn pingpong_delay_crosses_channels() {
    let mut chain = EffectsChain::new(SR);
    let mut frame = full_frame();
    frame.distortion.enabled = false;
    frame.flanger.enabled = false;
    frame.chorus.enabled = false;
    frame.reverb.enabled = false;
    frame.delay.enabled = true;
    frame.delay.pingpong = true;
    frame.delay.time_ms = 10.0;
    frame.delay.feedback = 0.6;
    frame.delay.mix = 1.0;

    // Impulse on left only.
    let out0 = chain.process(
        StereoSample {
            left: 1.0,
            right: 0.0,
        },
        &frame,
    );
    // 10ms at 48kHz = 480 samples. First echo returns on left (stored there),
    // but feedback crosses to right, so the second echo appears on right.
    let mut right_energy = 0.0f32;
    let mut left_energy = 0.0f32;
    for i in 1..2200 {
        let out = chain.process(StereoSample::ZERO, &frame);
        if i > 900 && i < 1100 {
            right_energy += out.right * out.right;
            left_energy += out.left * out.left;
        }
    }
    assert!(out0.left.is_finite());
    assert!(
        right_energy > left_energy,
        "ping-pong should cross feedback to right: r={right_energy} l={left_energy}"
    );
}

#[test]
fn reverb_is_decorrelated_stereo() {
    let mut chain = EffectsChain::new(SR);
    let mut frame = full_frame();
    frame.distortion.enabled = false;
    frame.flanger.enabled = false;
    frame.chorus.enabled = false;
    frame.delay.enabled = false;
    frame.reverb.enabled = true;
    frame.reverb.mix = 1.0;
    frame.reverb.size = 0.8;
    chain.process(ss(1.0), &frame);
    let mut diff = 0.0f32;
    let mut sum = 0.0f32;
    for _ in 0..8000 {
        let out = chain.process(StereoSample::ZERO, &frame);
        diff += (out.left - out.right).abs();
        sum += out.left.abs() + out.right.abs();
    }
    assert!(sum > 0.0);
    assert!(diff / sum > 0.01, "reverb L/R should be decorrelated");
}
