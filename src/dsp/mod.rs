//! Pure DSP primitives. These types contain only `f32` math and depend on the
//! parameter enums (`Waveform`, `FilterMode`) but never on `nice_plug` plumbing.

pub mod effects;
pub mod envelope;
pub mod filter;
pub mod oscillator;
pub mod voice;

pub use effects::{EffectsChain, FxFrame};
pub(crate) use oscillator::StereoSample;
pub use voice::{FrameParams, Voice};
#[cfg(test)]
mod tests;
