//! Stereo feedback delay line with a tempo-free time in milliseconds.

use crate::dsp::StereoSample;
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
    pub pingpong: bool,
}

impl DelaySnapshot {
    /// Reads the delay parameters once for this sample.
    pub fn next(params: &EffectsParams) -> Self {
        Self {
            enabled: params.delay_on.value(),
            time_ms: params.delay_time.smoothed.next(),
            feedback: params.delay_feedback.smoothed.next(),
            mix: params.delay_mix.smoothed.next(),
            pingpong: params.delay_pingpong.value(),
        }
    }
}

/// Interpolated stereo feedback delay.
pub struct Delay {
    buffer_l: Vec<f32>,
    buffer_r: Vec<f32>,
    write: usize,
    sample_rate: f32,
}

impl Delay {
    /// Builds a delay sized for `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        let mut delay = Self {
            buffer_l: Vec::new(),
            buffer_r: Vec::new(),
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
        self.buffer_l.resize(len, 0.0);
        self.buffer_r.resize(len, 0.0);
        if self.write >= len {
            self.write = 0;
        }
    }

    /// Clears the delay line.
    pub fn reset(&mut self) {
        self.buffer_l.fill(0.0);
        self.buffer_r.fill(0.0);
        self.write = 0;
    }

    /// Writes `sample` into the line and returns the blended output.
    pub fn process(&mut self, sample: StereoSample, snapshot: &DelaySnapshot) -> StereoSample {
        if self.buffer_l.len() < 2 || self.buffer_r.len() < 2 {
            return sample;
        }
        let delayed_l = read_buf(
            &self.buffer_l,
            self.write,
            snapshot.time_ms,
            self.sample_rate,
        );
        let delayed_r = read_buf(
            &self.buffer_r,
            self.write,
            snapshot.time_ms,
            self.sample_rate,
        );
        let feedback = snapshot.feedback.clamp(0.0, 0.95);

        let (fb_l, fb_r) = if snapshot.pingpong {
            (delayed_r, delayed_l)
        } else {
            (delayed_l, delayed_r)
        };

        self.buffer_l[self.write] = (sample.left + fb_l * feedback).clamp(-16.0, 16.0);
        self.buffer_r[self.write] = (sample.right + fb_r * feedback).clamp(-16.0, 16.0);
        let len = self.buffer_l.len();
        self.write = (self.write + 1) % len;

        if !snapshot.enabled {
            return sample;
        }
        let mix = snapshot.mix.clamp(0.0, 1.0);
        let dry = 1.0 - mix;
        StereoSample {
            left: sample.left * dry + delayed_l * mix,
            right: sample.right * dry + delayed_r * mix,
        }
    }
}

/// Linearly interpolated read `time_ms` behind `write` in `buffer`.
fn read_buf(buffer: &[f32], write: usize, time_ms: f32, sample_rate: f32) -> f32 {
    let len = buffer.len();
    let delay =
        (time_ms.clamp(1.0, MAX_DELAY_MS) * sample_rate / 1000.0).clamp(1.0, (len - 2) as f32);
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
