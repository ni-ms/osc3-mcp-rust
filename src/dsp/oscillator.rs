use crate::Waveform;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StereoSample {
    pub left: f32,
    pub right: f32,
}

impl StereoSample {
    pub const ZERO: Self = Self {
        left: 0.0,
        right: 0.0,
    };

    #[inline]
    pub fn add_assign(&mut self, other: Self) {
        self.left += other.left;
        self.right += other.right;
    }

    #[inline]
    pub fn scale(self, gain: f32) -> Self {
        Self {
            left: self.left * gain,
            right: self.right * gain,
        }
    }
}

#[derive(Clone)]
pub(crate) struct OscillatorVoice {
    phase: f32,
    detune_offset: f32,
    /// Leaky integrator state for anti-aliased triangle generation.
    tri_state: f32,
}

#[derive(Clone)]
pub(crate) struct UnisonOscillator {
    voices: Vec<OscillatorVoice>,
    num_voices: usize,
}

/// One sample's oscillator input, grouped to keep the hot path's argument list
/// small.
#[derive(Clone, Copy)]
pub(crate) struct OscSample {
    pub waveform: Waveform,
    pub base_freq: f32,
    pub detune_cents: f32,
    pub phase_offset: f32,
    pub blend: f32,
    pub spread: f32,
    pub sample_rate: f32,
}

impl UnisonOscillator {
    pub(crate) fn new(max_voices: usize) -> Self {
        let mut voices = Vec::with_capacity(max_voices);
        for i in 0..max_voices {
            let detune_offset = voice_offset(i, max_voices);
            voices.push(OscillatorVoice {
                phase: initial_phase(i),
                detune_offset,
                tri_state: 0.0,
            });
        }

        Self {
            voices,
            num_voices: 1,
        }
    }

    pub(crate) fn set_num_voices(&mut self, num_voices: usize) {
        let num_voices = num_voices.min(self.voices.len()).max(1);
        if num_voices == self.num_voices {
            return;
        }
        self.num_voices = num_voices;

        for (i, voice) in self.voices.iter_mut().enumerate() {
            voice.detune_offset = voice_offset(i, self.num_voices);
        }
    }

    pub(crate) fn process(&mut self, input: &OscSample) -> StereoSample {
        let OscSample {
            waveform,
            base_freq,
            detune_cents,
            phase_offset,
            blend,
            spread,
            sample_rate,
        } = *input;
        if self.num_voices == 1 {
            let phase_incr = base_freq / sample_rate * TAU;
            let phase0 = self.voices[0].phase;
            let current_phase = phase0 + phase_offset * TAU;
            let dt = (base_freq / sample_rate).abs();
            let sample =
                generate_waveform_aa(waveform, current_phase, dt, &mut self.voices[0].tri_state);

            self.voices[0].phase = wrap_phase(phase0 + phase_incr);
            let s = StereoSample {
                left: sample,
                right: sample,
            };
            return s;
        }

        let mut sum_l = 0.0f32;
        let mut sum_r = 0.0f32;
        let mut mono_l = 0.0f32;
        let mut mono_r = 0.0f32;
        let inv_n = 1.0 / self.num_voices as f32;

        for i in 0..self.num_voices {
            let voice = &mut self.voices[i];

            let detune_factor = 2.0_f32.powf(voice.detune_offset * detune_cents / 1200.0);
            let detuned_freq = base_freq * detune_factor;
            let phase_incr = detuned_freq / sample_rate * TAU;

            let current_phase = voice.phase + phase_offset * TAU;
            let dt = (detuned_freq / sample_rate).abs();
            let sample = generate_waveform_aa(waveform, current_phase, dt, &mut voice.tri_state);

            let pan = voice.detune_offset * spread.clamp(0.0, 1.0);
            let (l, r) = pan_sample(sample, pan);

            if i == 0 {
                mono_l = l;
                mono_r = r;
            }

            sum_l += l;
            sum_r += r;

            voice.phase = wrap_phase(voice.phase + phase_incr);
        }

        let unison_l = sum_l * inv_n;
        let unison_r = sum_r * inv_n;
        let dry = 1.0 - blend;
        StereoSample {
            left: mono_l * dry + unison_l * blend,
            right: mono_r * dry + unison_r * blend,
        }
    }

    /// Naive waveform (kept for UI preview / existing tests).
    pub(crate) fn generate_waveform(waveform: Waveform, phase: f32) -> f32 {
        match waveform {
            Waveform::Sine => phase.sin(),
            Waveform::Square => {
                if (phase % TAU) < std::f32::consts::PI {
                    1.0
                } else {
                    -1.0
                }
            }
            Waveform::Triangle => {
                let normalized_phase = (phase % TAU) / TAU;
                if normalized_phase < 0.5 {
                    4.0 * normalized_phase - 1.0
                } else {
                    3.0 - 4.0 * normalized_phase
                }
            }
            Waveform::Sawtooth => 2.0 * ((phase % TAU) / TAU) - 1.0,
        }
    }

    pub(crate) fn reset(&mut self) {
        for (i, voice) in self.voices.iter_mut().enumerate() {
            voice.phase = initial_phase(i);
            voice.tri_state = 0.0;
        }
    }
}

#[inline]
fn voice_offset(i: usize, count: usize) -> f32 {
    if count <= 1 {
        0.0
    } else {
        (i as f32 - (count - 1) as f32 / 2.0) / ((count - 1) as f32 / 2.0)
    }
}

/// Deterministic initial phase per unison voice in [0, TAU).
#[inline]
fn initial_phase(index: usize) -> f32 {
    // Simple deterministic hash -> [0,1)
    let x = ((index as f32 + 1.0) * 0.618_034).fract();
    x * TAU
}

#[inline]
fn wrap_phase(phase: f32) -> f32 {
    if phase >= TAU { phase - TAU } else { phase }
}

#[inline]
fn pan_sample(sample: f32, pan: f32) -> (f32, f32) {
    // Constant-power pan: pan -1 = left, 0 = center, 1 = right.
    let p = (pan.clamp(-1.0, 1.0) + 1.0) * 0.25; // 0..0.5
    let angle = p * std::f32::consts::PI;
    (sample * angle.cos(), sample * angle.sin())
}

/// Anti-aliased waveform generation using PolyBLEP (saw/square) and
/// PolyBLEP-integrated square (triangle).
#[inline]
fn generate_waveform_aa(waveform: Waveform, phase: f32, dt: f32, tri_state: &mut f32) -> f32 {
    let t = (phase / TAU).rem_euclid(1.0);
    let dt = dt.clamp(0.0, 0.5);
    match waveform {
        Waveform::Sine => phase.sin(),
        Waveform::Sawtooth => {
            let naive = 2.0 * t - 1.0;
            naive - poly_blep(t, dt)
        }
        Waveform::Square => {
            let naive = if t < 0.5 { 1.0 } else { -1.0 };
            naive + poly_blep(t, dt) - poly_blep((t + 0.5).fract(), dt)
        }
        Waveform::Triangle => {
            // Integrate a polyBLEP-corrected square for a bandlimited triangle.
            let square = if t < 0.5 { 1.0 } else { -1.0 } + poly_blep(t, dt)
                - poly_blep((t + 0.5).fract(), dt);
            // Leaky integrator: frequency-scaled step keeps amplitude ~[-1,1].
            // The 4*dt factor gives the correct slope; leak prevents DC drift.
            *tri_state = *tri_state * (1.0 - dt.min(0.5) * 2.0) + 4.0 * dt * square;
            tri_state.clamp(-1.5, 1.5)
        }
    }
}

/// PolyBLEP correction for a unit discontinuity at phase t (normalized 0..1).
#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        return 0.0;
    }
    if t < dt {
        let x = t / dt;
        2.0 * x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}
