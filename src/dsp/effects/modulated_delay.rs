//! Shared fractional delay line for the flanger and chorus.
//!
//! Both effects are the same structure with different delay ranges: the flanger
//! uses one short tap with feedback, the chorus two longer taps without it.
//! The right channel uses a quadrature LFO phase for a wide stereo image.

use std::f32::consts::TAU;

use crate::dsp::StereoSample;
use crate::params::EffectsParams;

/// Per-sample controls for one modulated delay.
#[derive(Clone, Copy, Debug, Default)]
pub struct ModulatedDelaySnapshot {
    pub enabled: bool,
    pub rate_hz: f32,
    pub depth: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl ModulatedDelaySnapshot {
    /// Reads the flanger parameters once for this sample.
    pub fn next_flanger(params: &EffectsParams) -> Self {
        Self {
            enabled: params.flanger_on.value(),
            rate_hz: params.flanger_rate.smoothed.next(),
            depth: params.flanger_depth.smoothed.next(),
            feedback: params.flanger_feedback.smoothed.next(),
            mix: params.flanger_mix.smoothed.next(),
        }
    }

    /// Reads the chorus parameters once for this sample. The chorus has no
    /// feedback control, so its feedback is always zero.
    pub fn next_chorus(params: &EffectsParams) -> Self {
        Self {
            enabled: params.chorus_on.value(),
            rate_hz: params.chorus_rate.smoothed.next(),
            depth: params.chorus_depth.smoothed.next(),
            feedback: 0.0,
            mix: params.chorus_mix.smoothed.next(),
        }
    }
}

/// A delay line whose read position is swept by a sine LFO.
pub struct ModulatedDelay {
    buffer_l: Vec<f32>,
    buffer_r: Vec<f32>,
    write: usize,
    sample_rate: f32,
    phase: f32,
    base_ms: f32,
    sweep_ms: f32,
    taps: usize,
}

impl ModulatedDelay {
    /// A single-tap flanger: short base delay, wide sweep.
    pub fn flanger(sample_rate: f32) -> Self {
        Self::new(sample_rate, 1, 2.0, 6.0)
    }

    /// A two-tap chorus: longer base delay, slower sweep.
    pub fn chorus(sample_rate: f32) -> Self {
        Self::new(sample_rate, 2, 12.0, 10.0)
    }

    fn new(sample_rate: f32, taps: usize, base_ms: f32, sweep_ms: f32) -> Self {
        let mut effect = Self {
            buffer_l: Vec::new(),
            buffer_r: Vec::new(),
            write: 0,
            sample_rate: 44_100.0,
            phase: 0.0,
            base_ms,
            sweep_ms,
            taps,
        };
        effect.set_sample_rate(sample_rate);
        effect
    }

    /// Resizes the delay line for `sample_rate`. May allocate; call from
    /// `activate` only.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        let capacity_ms = self.base_ms + self.sweep_ms + 8.0;
        let len = (capacity_ms * self.sample_rate / 1000.0).ceil() as usize + 4;
        self.buffer_l.resize(len, 0.0);
        self.buffer_r.resize(len, 0.0);
        if self.write >= len {
            self.write = 0;
        }
    }

    /// Clears the delay line and restarts the LFO.
    pub fn reset(&mut self) {
        self.buffer_l.fill(0.0);
        self.buffer_r.fill(0.0);
        self.write = 0;
        self.phase = 0.0;
    }

    /// Writes `sample` into the line and returns the blended output.
    pub fn process(
        &mut self,
        sample: StereoSample,
        snapshot: &ModulatedDelaySnapshot,
    ) -> StereoSample {
        if self.buffer_l.len() < 2 {
            return sample;
        }
        let wet = self.read_taps(snapshot.depth);
        self.write_sample(sample, wet, snapshot.feedback);
        self.advance_lfo(snapshot.rate_hz);
        if !snapshot.enabled {
            return sample;
        }
        let mix = snapshot.mix.clamp(0.0, 1.0);
        let dry = 1.0 - mix;
        StereoSample {
            left: sample.left * dry + wet.left * mix,
            right: sample.right * dry + wet.right * mix,
        }
    }

    /// Averaged output of every tap at the current LFO position.
    /// Right channel uses quadrature (0.25 phase offset) for stereo width.
    fn read_taps(&self, depth: f32) -> StereoSample {
        let depth = depth.clamp(0.0, 1.0);
        let mut sum_l = 0.0;
        let mut sum_r = 0.0;
        for tap in 0..self.taps {
            let base_phase = (self.phase + tap as f32 * 0.37).fract();
            let lfo_l = 0.5 + 0.5 * (base_phase * TAU).sin();
            let lfo_r = 0.5 + 0.5 * ((base_phase + 0.25).fract() * TAU).sin();
            sum_l += read_buf(
                &self.buffer_l,
                self.write,
                self.base_ms + self.sweep_ms * depth * lfo_l,
                self.sample_rate,
            );
            sum_r += read_buf(
                &self.buffer_r,
                self.write,
                self.base_ms + self.sweep_ms * depth * lfo_r,
                self.sample_rate,
            );
        }
        let inv = 1.0 / self.taps.max(1) as f32;
        StereoSample {
            left: sum_l * inv,
            right: sum_r * inv,
        }
    }

    fn write_sample(&mut self, sample: StereoSample, wet: StereoSample, feedback: f32) {
        let feedback = feedback.clamp(0.0, 0.95);
        let len = self.buffer_l.len();
        self.buffer_l[self.write] = (sample.left + wet.left * feedback).clamp(-16.0, 16.0);
        self.buffer_r[self.write] = (sample.right + wet.right * feedback).clamp(-16.0, 16.0);
        self.write = (self.write + 1) % len;
    }

    fn advance_lfo(&mut self, rate_hz: f32) {
        self.phase = (self.phase + rate_hz.max(0.0) / self.sample_rate).fract();
    }
}

/// Linearly interpolated read `delay_ms` behind `write` in `buffer`.
fn read_buf(buffer: &[f32], write: usize, delay_ms: f32, sample_rate: f32) -> f32 {
    let len = buffer.len();
    let max_delay = (len - 2) as f32;
    let delay = (delay_ms.max(0.0) * sample_rate / 1000.0).clamp(1.0, max_delay);
    let position = write as f32 - delay;
    let position = if position < 0.0 {
        position + len as f32
    } else {
        position
    };
    let index = position.floor() as usize % len;
    let next = (index + 1) % len;
    let fraction = position - position.floor();
    buffer[index] * (1.0 - fraction) + buffer[next] * fraction
}
