//! Feedback delay line with a tempo-free time in milliseconds.

use crate::params::EffectsParams;

/// Longest delay the buffer is sized for, matching the parameter range.
const MAX_DELAY_MS: f32 = 2000.0;
/// Extra headroom so the fractional read never wraps onto the write head.
const DELAY_MARGIN_MS: f32 = 10.0;

/// Per-sample delay controls.
#[derive(Clone, Copy, Debug, Default)]
pub struct DelaySnapshot {
    pub enabled: bool,
    pub time_ms: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl DelaySnapshot {
    /// Reads the delay parameters once for this sample.
    pub fn next(params: &EffectsParams) -> Self {
        Self {
            enabled: params.delay_on.value(),
            time_ms: params.delay_time.smoothed.next(),
            feedback: params.delay_feedback.smoothed.next(),
            mix: params.delay_mix.smoothed.next(),
        }
    }
}

/// Interpolated feedback delay.
pub struct Delay {
    buffer: Vec<f32>,
    write: usize,
    sample_rate: f32,
}

impl Delay {
    /// Builds a delay sized for `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        let mut delay = Self {
            buffer: Vec::new(),
            write: 0,
            sample_rate: 44_100.0,
        };
        delay.set_sample_rate(sample_rate);
        delay
    }

    /// Resizes the delay line for `sample_rate`. May allocate; call from
    /// `activate` only.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        let len = ((MAX_DELAY_MS + DELAY_MARGIN_MS) * self.sample_rate / 1000.0) as usize + 4;
        self.buffer.resize(len, 0.0);
        if self.write >= len {
            self.write = 0;
        }
    }

    /// Clears the delay line.
    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    /// Writes `sample` into the line and returns the blended output.
    pub fn process(&mut self, sample: f32, snapshot: &DelaySnapshot) -> f32 {
        if self.buffer.len() < 2 {
            return sample;
        }
        let delayed = self.read(snapshot.time_ms);
        let feedback = snapshot.feedback.clamp(0.0, 0.95);
        self.buffer[self.write] = (sample + delayed * feedback).clamp(-16.0, 16.0);
        self.write = (self.write + 1) % self.buffer.len();
        if !snapshot.enabled {
            return sample;
        }
        let mix = snapshot.mix.clamp(0.0, 1.0);
        sample * (1.0 - mix) + delayed * mix
    }

    /// Linearly interpolated read `time_ms` behind the write head.
    fn read(&self, time_ms: f32) -> f32 {
        let len = self.buffer.len();
        let delay = (time_ms.clamp(1.0, MAX_DELAY_MS) * self.sample_rate / 1000.0)
            .clamp(1.0, (len - 2) as f32);
        let position = self.write as f32 - delay;
        let position = if position < 0.0 {
            position + len as f32
        } else {
            position
        };
        let index = position.floor() as usize % len;
        let next = (index + 1) % len;
        let fraction = position - position.floor();
        self.buffer[index] * (1.0 - fraction) + self.buffer[next] * fraction
    }
}
