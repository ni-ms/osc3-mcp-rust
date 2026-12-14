//! Source separation into auditionable, heuristically-labeled stems.
//!
//! The shipping engine is a pure-Rust STFT pipeline that does
//! harmonic/percussive source separation (median-filtered soft masks, after
//! Fitzgerald 2010) and then frequency-band masking, producing a small fixed set
//! of labeled stems. [`MlSeparator`] is a stub behind the same [`Separator`]
//! trait so an ML backend (e.g. Demucs via ONNX) can drop in later.
//!
//! All of this allocates heavily and runs off the audio thread.

use std::sync::Arc;

use rustfft::{Fft, FftPlanner, num_complex::Complex};

use super::decode::Clip;

/// STFT frame size. 2048 @ 44.1 kHz ≈ 21.5 Hz bins — enough low-end resolution to
/// separate bass from kick.
const FRAME: usize = 2048;
/// Hop between frames (75% overlap → COLA-friendly with a Hann window).
const HOP: usize = 512;
/// Half-width of the median filter (window = 2*HALF+1 = 17).
const MEDIAN_HALF: usize = 8;
/// Median window length.
const MEDIAN_WIDTH: usize = 2 * MEDIAN_HALF + 1;

/// Whether a stem is the unprocessed mix, a tonal band, or a percussive band.
/// The local matcher uses this to pick a sensible starting patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StemKind {
    Full,
    Harmonic,
    Percussive,
}

/// One isolated element of the clip.
#[derive(Clone)]
pub struct Stem {
    pub label: String,
    pub samples: Arc<Vec<f32>>,
    pub sample_rate: u32,
    pub kind: StemKind,
}

/// A separation backend.
pub trait Separator {
    fn separate(&self, clip: &Clip) -> Result<Vec<Stem>, String>;
}

/// Placeholder ML backend. Not wired yet — returns an error so the UI can fall
/// back to DSP and tell the user. Future: `ort` + a Demucs-class model.
pub struct MlSeparator;

impl Separator for MlSeparator {
    fn separate(&self, _clip: &Clip) -> Result<Vec<Stem>, String> {
        Err("ML separation isn't available in this build yet.".to_string())
    }
}

/// Which engine the UI selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Dsp,
    Ml,
}

/// Run the chosen engine, falling back to DSP if the ML stub is unavailable. The
/// optional `String` is a user-facing note (e.g. the fallback reason).
#[cfg(test)]
pub fn separate(engine: Engine, clip: &Clip) -> Result<(Vec<Stem>, Option<String>), String> {
    separate_cancellable(engine, clip, &|| false)
}

pub fn separate_cancellable(
    engine: Engine,
    clip: &Clip,
    stopped: &dyn Fn() -> bool,
) -> Result<(Vec<Stem>, Option<String>), String> {
    check_stopped(stopped)?;
    match engine {
        Engine::Dsp => Ok((dsp_separate_cancellable(clip, stopped)?, None)),
        Engine::Ml => match MlSeparator.separate(clip) {
            Ok(stems) => Ok((stems, None)),
            Err(reason) => {
                let stems = dsp_separate_cancellable(clip, stopped)?;
                Ok((stems, Some(format!("{reason} Using DSP instead."))))
            }
        },
    }
}

// --- DSP implementation ------------------------------------------------------

fn hann(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos())
        .collect()
}

/// In-place median of a small slice via quickselect.
fn median(v: &mut [f32]) -> f32 {
    let mid = v.len() / 2;
    v.select_nth_unstable_by(mid, |a, b| {
        a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)
    });
    v[mid]
}

fn rms(sig: &[f32]) -> f32 {
    if sig.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = sig.iter().map(|s| s * s).sum();
    (sum_sq / sig.len() as f32).sqrt()
}

fn check_stopped(stopped: &dyn Fn() -> bool) -> Result<(), String> {
    if stopped() {
        Err("Processing stopped or exceeded its time budget.".into())
    } else {
        Ok(())
    }
}

/// Clamp a median-window tap to the valid index range.
fn clamped_tap(index: usize, offset: usize, half: usize, len: usize) -> usize {
    (index as isize + offset as isize - half as isize).clamp(0, len as isize - 1) as usize
}

/// One forward STFT pass: complex frames plus the half-spectrum magnitude.
struct Spectrogram {
    frames: Vec<Complex<f32>>,
    magnitude: Vec<f32>,
    num_frames: usize,
    nbins: usize,
    window: Vec<f32>,
}

impl Spectrogram {
    fn analyze(signal: &[f32], stopped: &dyn Fn() -> bool) -> Result<Self, String> {
        let nbins = FRAME / 2 + 1;
        let num_frames = signal.len().div_ceil(HOP);
        let window = hann(FRAME);

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FRAME);

        let zero = Complex::new(0.0f32, 0.0f32);
        let mut frames = vec![zero; num_frames * FRAME];
        let mut magnitude = vec![0.0f32; num_frames * nbins];
        let mut scratch = vec![zero; FRAME];

        for t in 0..num_frames {
            check_stopped(stopped)?;
            fill_windowed(&mut scratch, signal, t * HOP, &window);
            fft.process(&mut scratch);
            let fbase = t * FRAME;
            frames[fbase..fbase + FRAME].copy_from_slice(&scratch);
            let mbase = t * nbins;
            for (slot, c) in magnitude[mbase..mbase + nbins]
                .iter_mut()
                .zip(scratch.iter())
            {
                *slot = c.norm();
            }
        }

        Ok(Self {
            frames,
            magnitude,
            num_frames,
            nbins,
            window,
        })
    }
}

/// Window one hop of `signal` into `scratch`, zero-padding past the end.
fn fill_windowed(scratch: &mut [Complex<f32>], signal: &[f32], start: usize, window: &[f32]) {
    for (i, (slot, &w)) in scratch.iter_mut().zip(window.iter()).enumerate() {
        let sample = signal.get(start + i).copied().unwrap_or(0.0);
        *slot = Complex::new(sample * w, 0.0);
    }
}

/// Harmonic/percussive soft masks.
struct Masks {
    harmonic: Vec<f32>,
    percussive: Vec<f32>,
}

impl Masks {
    fn from_spectrogram(s: &Spectrogram, stopped: &dyn Fn() -> bool) -> Result<Self, String> {
        let mut harmonic = median_time(s, stopped)?;
        let mut percussive = median_frequency(s, stopped)?;
        soft_masks(&mut harmonic, &mut percussive, stopped)?;
        Ok(Self {
            harmonic,
            percussive,
        })
    }
}

/// Median along the time axis for each frequency bin.
fn median_time(s: &Spectrogram, stopped: &dyn Fn() -> bool) -> Result<Vec<f32>, String> {
    let mut mask = vec![0.0f32; s.num_frames * s.nbins];
    let mut med = Vec::with_capacity(MEDIAN_WIDTH);
    for k in 0..s.nbins {
        check_stopped(stopped)?;
        for t in 0..s.num_frames {
            check_stopped(stopped)?;
            med.clear();
            med.extend(
                (0..MEDIAN_WIDTH).map(|d| {
                    s.magnitude[clamped_tap(t, d, MEDIAN_HALF, s.num_frames) * s.nbins + k]
                }),
            );
            mask[t * s.nbins + k] = median(&mut med);
        }
    }
    Ok(mask)
}

/// Median along the frequency axis for each frame.
fn median_frequency(s: &Spectrogram, stopped: &dyn Fn() -> bool) -> Result<Vec<f32>, String> {
    let mut mask = vec![0.0f32; s.num_frames * s.nbins];
    let mut med = Vec::with_capacity(MEDIAN_WIDTH);
    for t in 0..s.num_frames {
        check_stopped(stopped)?;
        let mbase = t * s.nbins;
        for k in 0..s.nbins {
            med.clear();
            med.extend(
                (0..MEDIAN_WIDTH)
                    .map(|d| s.magnitude[mbase + clamped_tap(k, d, MEDIAN_HALF, s.nbins)]),
            );
            mask[mbase + k] = median(&mut med);
        }
    }
    Ok(mask)
}

/// Turn the median estimates into power Wiener masks in place.
fn soft_masks(
    harmonic: &mut [f32],
    percussive: &mut [f32],
    stopped: &dyn Fn() -> bool,
) -> Result<(), String> {
    for i in 0..harmonic.len() {
        if i % 4096 == 0 {
            check_stopped(stopped)?;
        }
        let h = harmonic[i];
        let p = percussive[i];
        let denom = h * h + p * p + 1e-9;
        harmonic[i] = h * h / denom;
        percussive[i] = p * p / denom;
    }
    Ok(())
}

/// Overlap-add normalization (sum of window² at each output sample) — shared by
/// every reconstructed stem.
fn overlap_norm(
    window: &[f32],
    num_frames: usize,
    out_len: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f32>, String> {
    let mut norm = vec![0.0f32; out_len];
    for t in 0..num_frames {
        check_stopped(stopped)?;
        add_window_square(&mut norm, window, t * HOP);
    }
    Ok(norm)
}

fn add_window_square(norm: &mut [f32], window: &[f32], start: usize) {
    for (i, &w) in window.iter().enumerate() {
        if let Some(slot) = norm.get_mut(start + i) {
            *slot += w * w;
        }
    }
}

/// One frequency band of a stem, defined against the full spectrum.
struct StemDef {
    label: &'static str,
    harmonic: bool,
    lo: f32,
    hi: f32,
    kind: StemKind,
}

fn stem_defs(nyquist: f32) -> [StemDef; 5] {
    [
        StemDef {
            label: "Bass",
            harmonic: true,
            lo: 0.0,
            hi: 250.0,
            kind: StemKind::Harmonic,
        },
        StemDef {
            label: "Keys / pluck",
            harmonic: true,
            lo: 250.0,
            hi: 2000.0,
            kind: StemKind::Harmonic,
        },
        StemDef {
            label: "Lead / bright",
            harmonic: true,
            lo: 2000.0,
            hi: nyquist,
            kind: StemKind::Harmonic,
        },
        StemDef {
            label: "Kick / low perc",
            harmonic: false,
            lo: 0.0,
            hi: 1500.0,
            kind: StemKind::Percussive,
        },
        StemDef {
            label: "Hi-hats / cymbals",
            harmonic: false,
            lo: 1500.0,
            hi: nyquist,
            kind: StemKind::Percussive,
        },
    ]
}

/// Inverse-STFT overlap-add for one band at a time.
struct Reconstructor<'a> {
    spectrogram: &'a Spectrogram,
    masks: &'a Masks,
    norm: &'a [f32],
    ifft: Arc<dyn Fft<f32>>,
    bin_hz: f32,
    inv_scale: f32,
    out_len: usize,
    sample_rate: u32,
    stopped: &'a dyn Fn() -> bool,
}

impl Reconstructor<'_> {
    fn reconstruct(&mut self, def: &StemDef) -> Result<Vec<f32>, String> {
        let mut out = vec![0.0f32; self.out_len];
        let mut buf = vec![Complex::new(0.0f32, 0.0f32); FRAME];
        for t in 0..self.spectrogram.num_frames {
            check_stopped(self.stopped)?;
            self.mask_frame(&mut buf, t, def);
            self.ifft.process(&mut buf);
            self.overlap_add(&mut out, &buf, t * HOP);
        }
        normalize(&mut out, self.norm);
        out.drain(..FRAME - HOP);
        check_stopped(self.stopped)?;
        Ok(out)
    }

    /// Mask one frame's spectrum, mirroring the upper half so the inverse stays
    /// conjugate-symmetric (→ real iFFT).
    fn mask_frame(&self, buf: &mut [Complex<f32>], t: usize, def: &StemDef) {
        let fbase = t * FRAME;
        let mbase = t * self.spectrogram.nbins;
        for (kk, slot) in buf.iter_mut().enumerate() {
            *slot = self.spectrogram.frames[fbase + kk] * self.bin_mask(kk, mbase, def);
        }
    }

    fn bin_mask(&self, kk: usize, mbase: usize, def: &StemDef) -> f32 {
        let half = FRAME / 2;
        let k = if kk <= half { kk } else { FRAME - kk };
        let mask = if def.harmonic {
            self.masks.harmonic[mbase + k]
        } else {
            self.masks.percussive[mbase + k]
        };
        let freq = k as f32 * self.bin_hz;
        let band = if freq >= def.lo && freq < def.hi {
            1.0
        } else {
            0.0
        };
        mask * band
    }

    fn overlap_add(&self, out: &mut [f32], frame: &[Complex<f32>], start: usize) {
        for (i, (&sample, &w)) in frame.iter().zip(self.spectrogram.window.iter()).enumerate() {
            if let Some(slot) = out.get_mut(start + i) {
                *slot += sample.re * self.inv_scale * w;
            }
        }
    }

    fn stems(&mut self, clip: &Clip, signal: &[f32]) -> Result<Vec<Stem>, String> {
        let nyquist = self.sample_rate as f32 / 2.0;
        let full_rms = rms(signal).max(1e-6);
        // Always offer the unprocessed mix first.
        let mut stems = vec![Stem {
            label: "Full mix".to_string(),
            samples: clip.samples.clone(),
            sample_rate: self.sample_rate,
            kind: StemKind::Full,
        }];
        for def in stem_defs(nyquist) {
            let samples = self.reconstruct(&def)?;
            // Drop near-silent bands so the list isn't cluttered with empty stems.
            if rms(&samples) > 0.04 * full_rms {
                stems.push(Stem {
                    label: def.label.to_string(),
                    samples: Arc::new(samples),
                    sample_rate: self.sample_rate,
                    kind: def.kind,
                });
            }
        }
        Ok(stems)
    }
}

fn normalize(out: &mut [f32], norm: &[f32]) {
    for (o, &nrm) in out.iter_mut().zip(norm.iter()) {
        if nrm > 1e-6 {
            *o /= nrm;
        }
    }
}

fn validate_clip(clip: &Clip) -> Result<(), String> {
    if clip.sample_rate == 0 || clip.sample_rate > 384_000 || clip.samples.len() > 30 * 384_000 {
        return Err("Clip exceeds the processing budget.".into());
    }
    if clip.samples.len() < FRAME {
        return Err("clip is too short to separate (need ≥ ~50 ms)".to_string());
    }
    Ok(())
}

fn dsp_separate_cancellable(clip: &Clip, stopped: &dyn Fn() -> bool) -> Result<Vec<Stem>, String> {
    check_stopped(stopped)?;
    validate_clip(clip)?;
    let signal = clip.samples.as_slice();

    // Give sample zero full Hann overlap. Dividing masked frames by the
    // near-zero window weight at an unpadded edge can produce a loud chirp.
    let mut padded = vec![0.0; FRAME - HOP];
    padded.extend_from_slice(signal);
    let spectrogram = Spectrogram::analyze(&padded, stopped)?;
    let masks = Masks::from_spectrogram(&spectrogram, stopped)?;
    let norm = overlap_norm(
        &spectrogram.window,
        spectrogram.num_frames,
        padded.len(),
        stopped,
    )?;

    let mut planner = FftPlanner::<f32>::new();
    let ifft = planner.plan_fft_inverse(FRAME);
    let mut reconstructor = Reconstructor {
        spectrogram: &spectrogram,
        masks: &masks,
        norm: &norm,
        ifft,
        bin_hz: clip.sample_rate as f32 / FRAME as f32,
        inv_scale: 1.0 / FRAME as f32,
        out_len: padded.len(),
        sample_rate: clip.sample_rate,
        stopped,
    };
    reconstructor.stems(clip, signal)
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn rms_measures_signal_energy_and_treats_empty_input_as_silence() {
        assert_eq!(rms(&[]), 0.);
        assert_eq!(rms(&[-0.5, 0.5]), 0.5);
    }

    #[test]
    fn cancellation_between_fft_stages_stops_work_and_ml_fallback() {
        let clip = Clip {
            side: None,
            name: "cancel.wav".into(),
            samples: Arc::new(vec![0.1; 8192]),
            sample_rate: 16000,
            duration_secs: 0.512,
        };
        for engine in [Engine::Dsp, Engine::Ml] {
            let checks = Cell::new(0);
            let stopped = || {
                checks.set(checks.get() + 1);
                checks.get() == 12
            };
            assert!(
                separate_cancellable(engine, &clip, &stopped)
                    .err()
                    .unwrap()
                    .contains("stopped")
            );
            assert_eq!(checks.get(), 12);
        }
    }
}
