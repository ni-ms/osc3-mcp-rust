//! Freeverb-style stereo reverb: damped comb filters into series allpasses.
//!
//! Left and right tanks use slightly different tuning lengths for decorrelation.
//! The tunings are Freeverb's classic lengths at 44.1 kHz, scaled to the host
//! sample rate in [`Reverb::set_sample_rate`]. All buffers are allocated there
//! (on `activate`), never while processing audio.

use crate::dsp::StereoSample;
use crate::params::EffectsParams;

/// Freeverb's comb tunings, in samples at 44.1 kHz.
const COMB_TUNING_L: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
/// Right channel comb tunings, offset for stereo decorrelation.
const COMB_TUNING_R: [usize; 8] = [1139, 1211, 1297, 1379, 1445, 1511, 1583, 1637];
/// Freeverb's allpass tunings, in samples at 44.1 kHz.
const ALLPASS_TUNING_L: [usize; 4] = [556, 441, 341, 225];
/// Right channel allpass tunings, offset for stereo decorrelation.
const ALLPASS_TUNING_R: [usize; 4] = [579, 464, 359, 243];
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

struct ReverbTank {
    combs: Vec<Comb>,
    allpasses: Vec<Allpass>,
}

impl ReverbTank {
    fn new(comb_tuning: &[usize; 8], allpass_tuning: &[usize; 4], scale: f32) -> Self {
        Self {
            combs: comb_tuning
                .iter()
                .map(|&t| Comb::new(scaled(t, scale)))
                .collect(),
            allpasses: allpass_tuning
                .iter()
                .map(|&t| Allpass::new(scaled(t, scale)))
                .collect(),
        }
    }

    fn reset(&mut self) {
        for comb in &mut self.combs {
            comb.reset();
        }
        for allpass in &mut self.allpasses {
            allpass.reset();
        }
    }

    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let mut wet = 0.0;
        for comb in &mut self.combs {
            wet += comb.process(input, feedback, damp);
        }
        for allpass in &mut self.allpasses {
            wet = allpass.process(wet);
        }
        wet
    }
}

/// Stereo reverb with room-size and damping controls.
pub struct Reverb {
    left: ReverbTank,
    right: ReverbTank,
    sample_rate: f32,
}

impl Reverb {
    /// Builds a reverb sized for `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        let mut reverb = Self {
            left: ReverbTank::new(&COMB_TUNING_L, &ALLPASS_TUNING_L, 1.0),
            right: ReverbTank::new(&COMB_TUNING_R, &ALLPASS_TUNING_R, 1.0),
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
        self.left = ReverbTank::new(&COMB_TUNING_L, &ALLPASS_TUNING_L, scale);
        self.right = ReverbTank::new(&COMB_TUNING_R, &ALLPASS_TUNING_R, scale);
    }

    /// Clears every filter.
    pub fn reset(&mut self) {
        self.left.reset();
        self.right.reset();
    }

    /// Returns the blended reverb for one stereo input sample.
    pub fn process(&mut self, sample: StereoSample, snapshot: &ReverbSnapshot) -> StereoSample {
        let feedback = 0.70 + snapshot.size.clamp(0.0, 1.0) * 0.28;
        let damp = snapshot.damp.clamp(0.0, 1.0) * 0.4;
        let in_l = sample.left * INPUT_GAIN;
        let in_r = sample.right * INPUT_GAIN;
        let wet_l = self.left.process(in_l, feedback, damp);
        let wet_r = self.right.process(in_r, feedback, damp);
        if !snapshot.enabled {
            return sample;
        }
        let mix = snapshot.mix.clamp(0.0, 1.0);
        let dry = 1.0 - mix;
        StereoSample {
            left: sample.left * dry + wet_l * mix,
            right: sample.right * dry + wet_r * mix,
        }
    }
}

/// Scales a 44.1 kHz tuning to `scale`, keeping at least one sample.
fn scaled(tuning: usize, scale: f32) -> usize {
    ((tuning as f32) * scale).round().max(1.0) as usize
}
