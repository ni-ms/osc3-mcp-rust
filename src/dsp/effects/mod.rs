//! Master effects chain applied to the summed stereo voice signal.
//!
//! Everything here is allocation-free once [`EffectsChain::set_sample_rate`] has
//! sized the delay lines and reverb buffers (called from `activate`, never from
//! `process`). Each effect is bypassed bit-exactly while its `*_on` switch is
//! off, so the default patch sounds exactly like the dry synth.

mod delay;
mod distortion;
mod modulated_delay;
mod reverb;

#[cfg(test)]
mod tests;

use crate::dsp::StereoSample;
use crate::params::EffectsParams;

use delay::{Delay, DelaySnapshot};
use distortion::{Distortion, DistortionSnapshot};
use modulated_delay::{ModulatedDelay, ModulatedDelaySnapshot};
use reverb::{Reverb, ReverbSnapshot};

/// One sample's worth of effect controls.
///
/// Built once per sample by [`FxFrame::next`] and shared by the whole chain, so
/// every effects smoother advances exactly once per sample instead of once per
/// effect or per voice.
pub struct FxFrame {
    pub distortion: DistortionSnapshot,
    pub flanger: ModulatedDelaySnapshot,
    pub chorus: ModulatedDelaySnapshot,
    pub delay: DelaySnapshot,
    pub reverb: ReverbSnapshot,
}

impl FxFrame {
    /// Reads every effects parameter and advances each smoother exactly once.
    pub fn next(params: &EffectsParams) -> Self {
        Self {
            distortion: DistortionSnapshot::next(params),
            flanger: ModulatedDelaySnapshot::next_flanger(params),
            chorus: ModulatedDelaySnapshot::next_chorus(params),
            delay: DelaySnapshot::next(params),
            reverb: ReverbSnapshot::next(params),
        }
    }
}

/// Serial effects chain: distortion → flanger → chorus → delay → reverb.
pub struct EffectsChain {
    distortion: Distortion,
    flanger: ModulatedDelay,
    chorus: ModulatedDelay,
    delay: Delay,
    reverb: Reverb,
}

impl EffectsChain {
    /// Builds the chain with buffers sized for `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            distortion: Distortion,
            flanger: ModulatedDelay::flanger(sample_rate),
            chorus: ModulatedDelay::chorus(sample_rate),
            delay: Delay::new(sample_rate),
            reverb: Reverb::new(sample_rate),
        }
    }

    /// Resizes every sample-rate dependent buffer. May allocate, so it is only
    /// called from `activate`, never from the audio callback.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.distortion.set_sample_rate(sample_rate);
        self.flanger.set_sample_rate(sample_rate);
        self.chorus.set_sample_rate(sample_rate);
        self.delay.set_sample_rate(sample_rate);
        self.reverb.set_sample_rate(sample_rate);
    }

    /// Clears all delay lines and filter state.
    pub fn reset(&mut self) {
        self.distortion.reset();
        self.flanger.reset();
        self.chorus.reset();
        self.delay.reset();
        self.reverb.reset();
    }

    /// Processes one summed stereo sample through the chain.
    pub fn process(&mut self, sample: StereoSample, frame: &FxFrame) -> StereoSample {
        let sample = self.distortion.process(sample, &frame.distortion);
        let sample = self.flanger.process(sample, &frame.flanger);
        let sample = self.chorus.process(sample, &frame.chorus);
        let sample = self.delay.process(sample, &frame.delay);
        self.reverb.process(sample, &frame.reverb)
    }
}
