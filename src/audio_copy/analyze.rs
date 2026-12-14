//! Local, offline "match" — turn a stem into a synth patch ([`PresetData`])
//! with FFT spectral analysis and amplitude-envelope tracking.
//!
//! The synth re-pitches per MIDI note (the osc `frequency` param is a 440-Hz
//! *ratio*, see `dsp/voice.rs::render_osc`), so absolute pitch is intentionally
//! NOT matched here — we copy timbre: partials from spectral peaks, filter cutoff
//! from spectral centroid, and ADSR from the amplitude envelope.

use rustfft::{FftPlanner, num_complex::Complex};

#[cfg(test)]
use crate::SineParams;
use crate::ai::preset::PresetData;

use super::separate::{Stem, StemKind};

/// Extracted descriptors used to choose patch parameters.
struct Analysis {
    partials: Option<[(f32, f32); 3]>,
    /// Spectral centroid in Hz (brightness).
    centroid: f32,
    /// 0 = noise-like, 1 = pure tone (1 − spectral flatness).
    harmonicity: f32,
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
}

/// Build a synth patch that approximates `stem`. `base` provides a valid
/// starting snapshot (every field already in range) that we selectively override.
#[cfg(test)]
pub fn match_local(stem: &Stem, base: &SineParams) -> PresetData {
    match_local_snapshot(stem, PresetData::capture(base), &|| false)
        .expect("uncancelled local analysis")
}

/// The worker inherits untouched fields from the patch captured at click time.
pub fn match_local_snapshot(
    stem: &Stem,
    mut p: PresetData,
    stopped: &dyn Fn() -> bool,
) -> Result<PresetData, String> {
    if stem.sample_rate > 384_000 || stem.samples.len() > 30 * 384_000 {
        return Err("Stem exceeds the processing budget.".into());
    }
    if stopped() {
        return Err("Local matching stopped.".into());
    }
    let a = analyze(&stem.samples, stem.sample_rate, stem.kind, stopped)?;
    if stopped() {
        return Err("Local matching stopped or exceeded its time budget.".into());
    }
    let wave = pick_waveform(a.harmonicity, stem.kind);
    let bass_register = a.centroid < 400.0 || stem.label.eq_ignore_ascii_case("bass");

    // Fallback for percussion and spectra without a clear tonal peak.
    let w: String = wave.to_string();
    p.waveform1 = w.clone();
    p.frequency1 = 440.0;
    p.octave1 = 0;
    p.detune1 = 0.0;
    p.phase1 = 0.0;
    p.gain1 = 1.0;
    p.unison_voices1 = 1;

    p.waveform2 = w.clone();
    p.frequency2 = 440.0;
    p.octave2 = 0;
    p.detune2 = 7.0;
    p.gain2 = 0.3;
    p.unison_voices2 = 1;

    p.waveform3 = w;
    p.frequency3 = 440.0;
    p.octave3 = if bass_register { -1 } else { 0 };
    p.detune3 = -7.0;
    p.gain3 = 0.2;
    p.unison_voices3 = 1;

    p.filter_mode = "lowpass".to_string();
    p.filter_cutoff = a.centroid.clamp(80.0, 18_000.0);
    p.filter_resonance = 0.12;
    p.filter_drive = 1.0;
    p.filter_env_amount = 0.0;

    p.unison_volume1 = 1.0;
    p.unison_volume2 = 1.0;
    p.unison_volume3 = 1.0;
    if let Some([(root, level), (second, g2), (third, g3)]) = a.partials {
        p.waveform1 = "sine".into();
        p.waveform2 = "sine".into();
        p.waveform3 = "sine".into();
        p.gain1 = level;
        p.detune2 = 0.0;
        p.detune3 = 0.0;
        p.frequency2 = 440.0 * second;
        p.frequency3 = 440.0 * third;
        p.unison_volume2 = g2;
        p.unison_volume3 = g3;
        p.gain2 = 1.0;
        p.gain3 = 1.0;
        if g3 > 0.0 {
            p.octave3 = 0;
        }
        // Keep the low-pass from erasing measured overtones.
        if g2 > 0.0 {
            p.filter_cutoff = (root.max(440.0) * second.max(third) * 2.0).clamp(80.0, 18000.0);
        } else {
            p.filter_cutoff = root.clamp(80.0, 18000.0);
        }
    }
    // Budget the summed oscillator peaks like the factory default patch.
    // Preserve partial ratios and leave room for chords before the limiter.
    let peak = p.gain1 * p.unison_volume1 + p.gain2 * p.unison_volume2 + p.gain3 * p.unison_volume3;
    let trim = 0.85 / peak.max(0.85);
    p.gain1 *= trim;
    p.gain2 *= trim;
    p.gain3 *= trim;

    p.attack = a.attack;
    p.decay = a.decay;
    p.sustain = a.sustain;
    p.release = a.release;

    p.name = format!("AudioCopy — {}", stem.label);
    Ok(p)
}

fn pick_waveform(harmonicity: f32, kind: StemKind) -> &'static str {
    if kind == StemKind::Percussive {
        // Noisy/percussive: a rich waveform under a moving filter reads best.
        return "sawtooth";
    }
    if harmonicity > 0.85 {
        "sine"
    } else if harmonicity > 0.6 {
        "triangle"
    } else {
        "sawtooth"
    }
}

fn analyze(
    samples: &[f32],
    sample_rate: u32,
    kind: StemKind,
    stopped: &dyn Fn() -> bool,
) -> Result<Analysis, String> {
    let sr = sample_rate.max(1) as f32;
    let (centroid, harmonicity, partials) = spectral(samples, sr);
    if stopped() {
        return Err("Local matching stopped or exceeded its time budget.".into());
    }
    let (attack, decay, mut sustain, release) = envelope(samples, sr);

    // Percussive elements don't sustain.
    if kind == StemKind::Percussive {
        sustain = sustain.min(0.1);
    }

    Ok(Analysis {
        partials: if kind == StemKind::Percussive {
            None
        } else {
            partials
        },
        centroid,
        harmonicity,
        attack,
        decay,
        sustain,
        release,
    })
}

// First pair is Hz and relative level, remaining pairs are harmonic
// numbers and relative levels. Ignore unrelated notes in the same band.
type Partials = [(f32, f32); 3];

fn harmonic_family(buf: &[Complex<f32>], bin: f32) -> Option<Partials> {
    let mags: Vec<_> = buf[..buf.len() / 2].iter().map(|v| v.norm()).collect();
    let mut peaks = Vec::new();
    for (i, w) in mags.windows(3).enumerate() {
        let [l, m, r] = [w[0], w[1], w[2]];
        if m > l && m >= r && m > 1e-6 {
            // Parabolic interpolation between FFT bins.
            let offset = 0.5 * (r - l) / ((m - l) + (m - r));
            let hz = (i as f32 + 1.0 + offset) * bin;
            if hz >= 25.0 {
                peaks.push((hz, m));
            }
        }
    }
    peaks.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
    let strongest = peaks.first()?.1;
    if strongest * strongest < 0.04 * mags.iter().map(|x| x * x).sum::<f32>() {
        return None;
    }
    let mut best = 0.0;
    let mut result = None;
    for &(root, amp) in peaks.iter().take(12) {
        if amp < strongest * 0.18 {
            break;
        }
        let mut family = [(root, amp / strongest), (1., 0.), (1., 0.)];
        let mut next = 1;
        let mut score = amp;
        for &(hz, m) in peaks.iter().take(48) {
            let h = (hz / root).round();
            if m < strongest * 0.04 {
                break;
            }
            if (2.0..=32.0).contains(&h)
                && (hz - h * root).abs() <= bin.min(root * 0.2).max(hz * 0.008)
                && h != family[1].0
            {
                family[next] = (h, m / strongest);
                score += 0.9 * m;
                next += 1;
                if next == 3 {
                    break;
                }
            }
        }
        if score > best {
            best = score;
            result = Some(family);
        }
    }
    result
}

fn spectral(samples: &[f32], sr: f32) -> (f32, f32, Option<Partials>) {
    if samples.len() < 64 {
        return (1000.0, 0.5, None);
    }
    let n = 8192.min(samples.len());
    // Prefer sustained energy over an isolated peak sample.
    let start = (0..=samples.len() - n)
        .step_by(n / 4)
        .max_by_key(|&i| {
            samples[i..i + n]
                .iter()
                .map(|x| x.abs())
                .sum::<f32>()
                .to_bits()
        })
        .unwrap_or(0);

    let mut buf: Vec<Complex<f32>> = (0..n)
        .map(|i| {
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos();
            Complex::new(samples[start + i] * w, 0.0)
        })
        .collect();

    let mut planner = FftPlanner::<f32>::new();
    planner.plan_fft_forward(n).process(&mut buf);

    let bin_hz = sr / n as f32;
    let mut weighted = 0.0f32;
    let mut total = 0.0f32;
    let mut log_sum = 0.0f32;
    let mut count = 0u32;
    for (k, c) in buf.iter().enumerate().take(n / 2).skip(1) {
        let m = c.norm();
        weighted += k as f32 * bin_hz * m;
        total += m;
        log_sum += (m + 1e-9).ln();
        count += 1;
    }

    let centroid = if total > 1e-9 {
        weighted / total
    } else {
        1000.0
    };

    // Spectral flatness = geometric mean / arithmetic mean of the magnitudes.
    let flatness = if total > 1e-9 {
        let geo = (log_sum / count as f32).exp();
        let arith = total / count as f32;
        (geo / arith).clamp(0.0, 1.0)
    } else {
        0.5
    };

    (centroid, 1.0 - flatness, harmonic_family(&buf, bin_hz))
}

/// Track the amplitude envelope and derive ADSR (seconds, seconds, 0..1, seconds).
fn envelope(samples: &[f32], sr: f32) -> (f32, f32, f32, f32) {
    const WIN: usize = 256;
    const HOP: usize = 128;

    if samples.len() < WIN * 2 {
        return (0.005, 0.1, 0.5, 0.2);
    }

    // Short-window RMS envelope.
    let mut env = Vec::new();
    let mut i = 0;
    while i + WIN <= samples.len() {
        let r = (samples[i..i + WIN].iter().map(|s| s * s).sum::<f32>() / WIN as f32).sqrt();
        env.push(r);
        i += HOP;
    }

    let tstep = HOP as f32 / sr;
    let (peak_idx, peak) = env
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, v)| (i, *v))
        .unwrap_or((0, 0.0));

    if peak < 1e-6 {
        return (0.005, 0.1, 0.5, 0.2);
    }

    // Onset: first crossing of 15% of the peak before the peak.
    let onset_idx = (0..=peak_idx).find(|&j| env[j] > 0.15 * peak).unwrap_or(0);
    let rise = (onset_idx..=peak_idx)
        .find(|&j| env[j] >= peak * 0.9)
        .unwrap_or(peak_idx);
    let attack = ((rise - onset_idx) as f32 * tstep).clamp(0.005, 5.0);

    // Tail: last index above 10% of the peak.
    let tail_idx = (0..env.len())
        .rev()
        .find(|&j| env[j] > 0.10 * peak)
        .unwrap_or(env.len().saturating_sub(1));

    // Sustain level: envelope at the midpoint of the held portion, vs the peak.
    let mid = (peak_idx + tail_idx) / 2;
    let sustain = (env[mid] / peak).clamp(0.0, 1.0);

    // Decay: time from the peak to where the envelope first falls to the sustain
    // level (a little above it, to land on the knee).
    let knee = (sustain * 1.05 * peak).max(0.1 * peak);
    let decay_idx = (peak_idx..env.len())
        .find(|&j| env[j] <= knee)
        .unwrap_or(tail_idx);
    let decay = ((decay_idx.saturating_sub(peak_idx)) as f32 * tstep).clamp(0.005, 3.0);

    // Release: from the tail to the end of the signal.
    let release = (((env.len().saturating_sub(tail_idx)) as f32 * tstep) + 0.05).clamp(0.01, 5.0);

    (attack, decay, sustain, release)
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::Arc;
    #[test]
    fn local_worker_inherits_click_time_snapshot_and_checks_between_stages() {
        let stem = Stem {
            label: "tone".into(),
            samples: Arc::new(vec![0.1; 8192]),
            sample_rate: 16000,
            kind: StemKind::Harmonic,
        };
        let mut base = PresetData::capture(&SineParams::default());
        base.phase2 = 0.37;
        base.filter_attack = 0.23;
        let matched = match_local_snapshot(&stem, base.clone(), &|| false).unwrap();
        assert_eq!(matched.phase2, 0.37);
        assert_eq!(matched.filter_attack, 0.23);
        for stop_at in 1..=3 {
            let checks = Cell::new(0);
            let stopped = || {
                checks.set(checks.get() + 1);
                checks.get() == stop_at
            };
            assert!(match_local_snapshot(&stem, base.clone(), &stopped).is_err());
            assert_eq!(checks.get(), stop_at);
        }
    }

    #[test]
    fn harmonicity_thresholds_select_saw_triangle_and_sine_patches() {
        for (value, expected) in [
            (0.6, "sawtooth"),
            (0.61, "triangle"),
            (0.85, "triangle"),
            (0.86, "sine"),
        ] {
            assert_eq!(pick_waveform(value, StemKind::Harmonic), expected);
        }
    }
}
