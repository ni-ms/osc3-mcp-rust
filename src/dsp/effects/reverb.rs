//! Freeverb-style mono reverb: damped comb filters into series allpasses.
//!
//! The tunings are Freeverb's classic lengths at 44.1 kHz, scaled to the host
//! sample rate in [`Reverb::set_sample_rate`]. All buffers are allocated there
//! (on `activate`), never while processing audio.

use crate::params::EffectsParams;

/// Freeverb's comb tunings, in samples at 44.1 kHz.
const COMB_TUNING: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
/// Freeverb's allpass tunings, in samples at 44.1 kHz.
const ALLPASS_TUNING: [usize; 4] = [556, 441, 341, 225];
/// Input trim keeping the eight summed combs inside a sane range.
const INPUT_GAIN: f32 = 0.02;

/// Per-sample reverb controls.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReverbSnapshot {
    pub enabled: bool,
    pub size: f32,
    pub damp: f32,
    pub mix: f32,
}

impl ReverbSnapshot {
    /// Reads the reverb parameters once for this sample.
    pub fn next(params: &EffectsParams) -> Self {
        Self {
            enabled: params.reverb_on.value(),
            size: params.reverb_size.smoothed.next(),
            damp: params.reverb_damp.smoothed.next(),
            mix: params.reverb_mix.smoothed.next(),
        }
    }
}

/// A lowpass-damped feedback comb filter.
struct Comb {
    buffer: Vec<f32>,
    index: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buffer: vec![0.0; len.max(1)],
            index: 0,
            store: 0.0,
        }
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
        self.store = 0.0;
    }

    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let output = self.buffer[self.index];
        self.store = output * (1.0 - damp) + self.store * damp;
        self.buffer[self.index] = (input + self.store * feedback).clamp(-16.0, 16.0);
        self.index = (self.index + 1) % self.buffer.len();
        output
    }
}

/// A fixed-feedback allpass filter used to diffuse the comb output.
struct Allpass {
    buffer: Vec<f32>,
    index: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self {
            buffer: vec![0.0; len.max(1)],
            index: 0,
        }
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
    }

    fn process(&mut self, input: f32) -> f32 {
        let buffered = self.buffer[self.index];
        let output = -input + buffered;
        self.buffer[self.index] = (input + buffered * 0.5).clamp(-16.0, 16.0);
        self.index = (self.index + 1) % self.buffer.len();
        output
    }
}

/// Mono reverb with room-size and damping controls.
pub struct Reverb {
    combs: Vec<Comb>,
    allpasses: Vec<Allpass>,
    sample_rate: f32,
}

impl Reverb {
    /// Builds a reverb sized for `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        let mut reverb = Self {
            combs: Vec::new(),
            allpasses: Vec::new(),
            sample_rate: 44_100.0,
        };
        reverb.set_sample_rate(sample_rate);
        reverb
    }

    /// Rescales every comb/allpass length for `sample_rate`. May allocate; call
    /// from `activate` only.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        let scale = self.sample_rate / 44_100.0;
        self.combs = COMB_TUNING
            .iter()
            .map(|&tuning| Comb::new(scaled(tuning, scale)))
            .collect();
        self.allpasses = ALLPASS_TUNING
            .iter()
            .map(|&tuning| Allpass::new(scaled(tuning, scale)))
            .collect();
    }

    /// Clears every filter.
    pub fn reset(&mut self) {
        for comb in &mut self.combs {
            comb.reset();
        }
        for allpass in &mut self.allpasses {
            allpass.reset();
        }
    }

    /// Returns the blended reverb for one input sample.
    pub fn process(&mut self, sample: f32, snapshot: &ReverbSnapshot) -> f32 {
        let feedback = 0.70 + snapshot.size.clamp(0.0, 1.0) * 0.28;
        let damp = snapshot.damp.clamp(0.0, 1.0) * 0.4;
        let input = sample * INPUT_GAIN;
        let mut wet = 0.0;
        for comb in &mut self.combs {
            wet += comb.process(input, feedback, damp);
        }
        for allpass in &mut self.allpasses {
            wet = allpass.process(wet);
        }
        if !snapshot.enabled {
            return sample;
        }
        let mix = snapshot.mix.clamp(0.0, 1.0);
        sample * (1.0 - mix) + wet * mix
    }
}

/// Scales a 44.1 kHz tuning to `scale`, keeping at least one sample.
fn scaled(tuning: usize, scale: f32) -> usize {
    ((tuning as f32) * scale).round().max(1.0) as usize
}
