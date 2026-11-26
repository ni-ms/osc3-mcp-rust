use crate::FilterMode;

#[derive(Clone)]
pub(crate) struct BiquadFilter {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,

    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,

    sample_rate: f32,
}

impl BiquadFilter {
    pub(crate) fn new(sample_rate: f32) -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
            sample_rate,
        }
    }

    pub(crate) fn set_coefficients(&mut self, mode: FilterMode, cutoff: f32, resonance: f32) {
        let cutoff = cutoff.clamp(20.0, self.sample_rate * 0.49);
        let q = (resonance * 10.0 + 0.5).max(0.1);

        let omega = 2.0 * std::f32::consts::PI * cutoff / self.sample_rate;
        let cos_omega = omega.cos();
        let sin_omega = omega.sin();
        let alpha = sin_omega / (2.0 * q);

        match mode {
            FilterMode::LowPass => {
                let norm = 1.0 + alpha;
                self.b0 = (1.0 - cos_omega) / 2.0 / norm;
                self.b1 = (1.0 - cos_omega) / norm;
                self.b2 = (1.0 - cos_omega) / 2.0 / norm;
                self.a1 = -2.0 * cos_omega / norm;
                self.a2 = (1.0 - alpha) / norm;
            }
            FilterMode::HighPass => {
                let norm = 1.0 + alpha;
                self.b0 = (1.0 + cos_omega) / 2.0 / norm;
                self.b1 = -(1.0 + cos_omega) / norm;
                self.b2 = (1.0 + cos_omega) / 2.0 / norm;
                self.a1 = -2.0 * cos_omega / norm;
                self.a2 = (1.0 - alpha) / norm;
            }
            FilterMode::BandPass => {
                let norm = 1.0 + alpha;
                self.b0 = alpha / norm;
                self.b1 = 0.0;
                self.b2 = -alpha / norm;
                self.a1 = -2.0 * cos_omega / norm;
                self.a2 = (1.0 - alpha) / norm;
            }
            FilterMode::Notch => {
                let norm = 1.0 + alpha;
                self.b0 = 1.0 / norm;
                self.b1 = -2.0 * cos_omega / norm;
                self.b2 = 1.0 / norm;
                self.a1 = -2.0 * cos_omega / norm;
                self.a2 = (1.0 - alpha) / norm;
            }
        }
    }

    /// Small-signal magnitude of the configured biquad at a frequency in Hz.
    pub(crate) fn magnitude_db(&self, hz: f32) -> f32 {
        let omega = std::f64::consts::TAU * hz as f64 / self.sample_rate as f64;
        let (s, c) = omega.sin_cos();
        let (s2, c2) = (2.0 * omega).sin_cos();
        let power = |a: f32, b: f32, d: f32| {
            let re = a as f64 + b as f64 * c + d as f64 * c2;
            let im = b as f64 * s + d as f64 * s2;
            (re * re + im * im).max(1e-24)
        };
        (10.0 * (power(self.b0, self.b1, self.b2) / power(1.0, self.a1, self.a2)).log10()) as f32
    }

    pub(crate) fn process(&mut self, input: f32, drive: f32) -> f32 {
        let driven_input = if drive > 1.0 {
            (input * drive).tanh() / drive.tanh()
        } else {
            input * drive
        };

        let output = self.b0 * driven_input + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;

        self.x2 = self.x1;
        self.x1 = driven_input;
        self.y2 = self.y1;
        self.y1 = output;

        output
    }

    pub(crate) fn reset(&mut self) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
    }

    pub(crate) fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.reset();
    }
}

#[cfg(test)]
mod response_tests {
    use super::*;

    #[test]
    fn chart_matches_measured_impulse_response_for_every_mode() {
        let rate = 48000.0;
        for mode in [
            FilterMode::LowPass,
            FilterMode::HighPass,
            FilterMode::BandPass,
            FilterMode::Notch,
        ] {
            for hz in [150.0, 1400.0, 6700.0] {
                let mut filter = BiquadFilter::new(rate);
                filter.set_coefficients(mode, 1700.0, 0.4);
                let (mut re, mut im) = (0.0, 0.0);
                for n in 0..2048 {
                    let y = filter.process(if n == 0 { 1.0 } else { 0.0 }, 1.0);
                    let (s, c) = (std::f32::consts::TAU * hz * n as f32 / rate).sin_cos();
                    re += y * c;
                    im += y * s;
                }
                assert!((filter.magnitude_db(hz) - 20.0 * re.hypot(im).log10()).abs() < 0.002);
            }
        }
    }
}
