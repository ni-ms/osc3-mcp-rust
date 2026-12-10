//! Stateless drive/`tanh` waveshaper.

use crate::dsp::StereoSample;
use crate::params::EffectsParams;

/// Per-sample distortion controls.
#[derive(Clone, Copy, Debug, Default)]
pub struct DistortionSnapshot {
    pub enabled: bool,
    pub drive: f32,
    pub mix: f32,
}

impl DistortionSnapshot {
    /// Reads the distortion parameters once for this sample.
    pub fn next(params: &EffectsParams) -> Self {
        Self {
            enabled: params.dist_on.value(),
            drive: params.dist_drive.smoothed.next(),
            mix: params.dist_mix.smoothed.next(),
        }
    }
}

/// Soft-clipping distortion with a dry/wet blend.
#[derive(Default)]
pub struct Distortion;

impl Distortion {
    /// The shaper has no sample-rate dependent state.
    pub fn set_sample_rate(&mut self, _sample_rate: f32) {}

    /// The shaper is stateless; nothing to clear.
    pub fn reset(&mut self) {}

    /// Shapes a stereo sample with `tanh` drive and blends it with the dry signal.
    pub fn process(&mut self, sample: StereoSample, snapshot: &DistortionSnapshot) -> StereoSample {
        if !snapshot.enabled {
            return sample;
        }
        let drive = 1.0 + snapshot.drive.clamp(0.0, 1.0) * 24.0;
        let mix = snapshot.mix.clamp(0.0, 1.0);
        let dry = 1.0 - mix;
        StereoSample {
            left: sample.left * dry + (sample.left * drive).tanh() * mix,
            right: sample.right * dry + (sample.right * drive).tanh() * mix,
        }
    }
}
