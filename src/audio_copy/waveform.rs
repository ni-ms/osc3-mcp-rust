//! Waveform peak computation and trim range helpers for the Audio Copy UI.
//!
//! Peaks are precomputed once per clip (off the audio thread) and drawn by the
//! custom waveform view. Trim is stored as sample indices into the source clip.

/// One min/max peak column for waveform drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak {
    pub min: f32,
    pub max: f32,
}

/// Compute `width` min/max peaks over `samples`.
///
/// Returns an empty vec for empty input or zero width. Each bucket covers a
/// contiguous range of samples; the last bucket absorbs any remainder so the
/// whole clip is represented.
pub fn compute_peaks(samples: &[f32], width: usize) -> Vec<Peak> {
    if samples.is_empty() || width == 0 {
        return Vec::new();
    }
    let width = width.min(samples.len());
    let mut peaks = Vec::with_capacity(width);
    for i in 0..width {
        let start = i * samples.len() / width;
        let end = ((i + 1) * samples.len() / width).max(start + 1).min(samples.len());
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        for &s in &samples[start..end] {
            let s = if s.is_finite() { s } else { 0.0 };
            if s < min {
                min = s;
            }
            if s > max {
                max = s;
            }
        }
        if !min.is_finite() {
            min = 0.0;
            max = 0.0;
        }
        peaks.push(Peak { min, max });
    }
    peaks
}

/// A trimmed sample range within a clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrimRange {
    pub start: usize,
    pub end: usize,
}

impl TrimRange {
    pub fn full(len: usize) -> Self {
        Self { start: 0, end: len }
    }

    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }

    /// Clamp to `[0, total]` and enforce a minimum selection length.
    pub fn clamped(self, total: usize, min_len: usize) -> Self {
        let total = total.max(0);
        if total == 0 {
            return Self { start: 0, end: 0 };
        }
        let min_len = min_len.min(total).max(1);
        let mut start = self.start.min(total);
        let mut end = self.end.min(total);
        if start > end {
            std::mem::swap(&mut start, &mut end);
        }
        if end - start < min_len {
            if start + min_len <= total {
                end = start + min_len;
            } else if end >= min_len {
                start = end - min_len;
            } else {
                start = 0;
                end = total;
            }
        }
        start = start.min(total);
        end = end.min(total).max(start);
        Self { start, end }
    }

    pub fn duration_secs(&self, sample_rate: u32) -> f32 {
        self.len() as f32 / sample_rate.max(1) as f32
    }

    pub fn start_secs(&self, sample_rate: u32) -> f32 {
        self.start as f32 / sample_rate.max(1) as f32
    }

    pub fn end_secs(&self, sample_rate: u32) -> f32 {
        self.end as f32 / sample_rate.max(1) as f32
    }
}

/// Return the trimmed slice of `samples`.
pub fn trimmed_samples(samples: &[f32], trim: TrimRange) -> &[f32] {
    let start = trim.start.min(samples.len());
    let end = trim.end.min(samples.len()).max(start);
    &samples[start..end]
}

/// Minimum selectable trim length in samples (50 ms).
pub fn min_trim_len(sample_rate: u32) -> usize {
    ((sample_rate.max(1) as usize) / 20).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_peaks_empty_or_zero_width() {
        assert!(compute_peaks(&[], 10).is_empty());
        assert!(compute_peaks(&[1.0, -1.0], 0).is_empty());
    }

    #[test]
    fn compute_peaks_single_bucket_tracks_global_min_max() {
        let samples = [0.0, -0.5, 0.25, 0.9, -1.0, 0.1];
        let peaks = compute_peaks(&samples, 1);
        assert_eq!(peaks.len(), 1);
        assert_eq!(peaks[0], Peak { min: -1.0, max: 0.9 });
    }

    #[test]
    fn compute_peaks_cover_all_samples() {
        // 5 samples into 2 buckets => [0,1,2] and [3,4]
        let samples = [1.0, -2.0, 0.5, 3.0, -4.0];
        let peaks = compute_peaks(&samples, 2);
        assert_eq!(peaks.len(), 2);
        assert_eq!(peaks[0], Peak { min: -2.0, max: 1.0 });
        assert_eq!(peaks[1], Peak { min: -4.0, max: 3.0 });
    }

    #[test]
    fn compute_peaks_clamps_width_to_sample_len() {
        let samples = [0.1, -0.2, 0.3];
        let peaks = compute_peaks(&samples, 10);
        assert_eq!(peaks.len(), 3);
        assert_eq!(peaks[0].max, 0.1);
        assert_eq!(peaks[1].min, -0.2);
        assert_eq!(peaks[2].max, 0.3);
    }

    #[test]
    fn trim_range_full_and_duration() {
        let trim = TrimRange::full(16000);
        assert_eq!(trim.start, 0);
        assert_eq!(trim.end, 16000);
        assert!((trim.duration_secs(16000) - 1.0).abs() < 1e-6);
        assert_eq!(trim.start_secs(16000), 0.0);
    }

    #[test]
    fn trim_range_clamped_swaps_and_bounds() {
        let trim = TrimRange { start: 900, end: 100 }.clamped(1000, 10);
        assert_eq!(trim, TrimRange { start: 100, end: 900 });

        let trim = TrimRange { start: 50, end: 5000 }.clamped(100, 10);
        assert_eq!(trim, TrimRange { start: 50, end: 100 });
    }

    #[test]
    fn trim_range_clamped_enforces_min_length() {
        let trim = TrimRange { start: 100, end: 101 }.clamped(1000, 50);
        assert_eq!(trim.len(), 50);
        assert_eq!(trim.start, 100);
        assert_eq!(trim.end, 150);

        // near end: shifts start back to preserve minimum length
        let trim = TrimRange { start: 990, end: 991 }.clamped(1000, 50);
        assert_eq!(trim.len(), 50);
        assert!(trim.start <= 991);
        assert!(trim.end <= 1000);
        assert_eq!(trim, TrimRange { start: 941, end: 991 });
    }

    #[test]
    fn trim_range_clamped_empty_total() {
        let trim = TrimRange { start: 5, end: 10 }.clamped(0, 10);
        assert_eq!(trim, TrimRange { start: 0, end: 0 });
        assert!(trim.is_empty());
    }

    #[test]
    fn trimmed_samples_returns_selected_region() {
        let samples = [10.0, 20.0, 30.0, 40.0, 50.0];
        let trim = TrimRange { start: 1, end: 4 };
        assert_eq!(trimmed_samples(&samples, trim), &[20.0, 30.0, 40.0]);
    }

    #[test]
    fn trimmed_samples_clamps_out_of_range() {
        let samples = [1.0, 2.0, 3.0];
        let trim = TrimRange { start: 2, end: 99 };
        assert_eq!(trimmed_samples(&samples, trim), &[3.0]);
    }
}
