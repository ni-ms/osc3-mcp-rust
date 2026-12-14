use super::{
    analyze,
    decode::{Clip, load_clip},
    playback::{PreviewPlayback, PreviewPlayer},
    separate::{self, Engine, Stem, StemKind},
};
use crate::{
    SineParams,
    ai::preset::PresetData,
    tests::support::{TempDir, with_buffer},
};
use std::sync::Arc;

fn tone(freq: f32, sr: u32, len: usize) -> Vec<f32> {
    (0..len)
        .map(|i| 0.5 * (std::f32::consts::TAU * freq * i as f32 / sr as f32).sin())
        .collect()
}
fn clip(samples: Vec<f32>) -> Clip {
    let duration_secs = samples.len() as f32 / 16000.0;
    Clip {
        side: None,
        samples: Arc::new(samples),
        sample_rate: 16000,
        name: "fixture.wav".into(),
        duration_secs,
    }
}
// Independent WAV fixture writer: does not use the encoder under test.
pub(super) fn wav(samples: &[i16], channels: u16, sr: u32) -> Vec<u8> {
    let data_len = samples.len() as u32 * 2;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data_len).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(sr.to_le_bytes());
    out.extend((sr * channels as u32 * 2).to_le_bytes());
    out.extend((channels * 2).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data_len.to_le_bytes());
    for s in samples {
        out.extend(s.to_le_bytes());
    }
    out
}
#[test]
fn decode_stereo_wav_downmixes_and_reports_metadata() {
    let dir = TempDir::new();
    let path = dir.0.join("stereo.wav");
    std::fs::write(
        &path,
        wav(&[16384, -16384, 16384, 16384, -16384, -16384], 2, 8000),
    )
    .unwrap();
    let clip = load_clip(&path).unwrap();
    assert_eq!(clip.sample_rate, 8000);
    assert_eq!(clip.name, "stereo.wav");
    assert_eq!(*clip.samples, [0.0, 0.5, -0.5]);
    assert!((clip.duration_secs - 3.0 / 8000.0).abs() < 1e-8);
}
#[test]
fn decode_caps_long_clips_at_thirty_seconds() {
    let dir = TempDir::new();
    let path = dir.0.join("long.wav");
    std::fs::write(&path, wav(&vec![0; 31 * 8000], 1, 8000)).unwrap();
    let clip = load_clip(&path).unwrap();
    assert_eq!(clip.samples.len(), 30 * 8000);
    assert_eq!(clip.duration_secs, 30.0);
}
#[test]
fn decoder_rejects_missing_invalid_and_empty_files() {
    let dir = TempDir::new();
    let path = dir.0.join("bad.wav");
    assert!(load_clip(&path).is_err());
    std::fs::write(&path, b"not audio").unwrap();
    assert!(load_clip(&path).is_err());
    std::fs::write(&path, wav(&[], 1, 16000)).unwrap();
    assert!(load_clip(&path).is_err());
}
#[test]
fn separation_rejects_short_clips_and_prunes_silent_bands() {
    assert!(separate::separate(Engine::Dsp, &clip(vec![0.0; 2047])).is_err());
    let c = clip(vec![0.0; 4096]);
    let (stems, note) = separate::separate(Engine::Dsp, &c).unwrap();
    assert!(note.is_none());
    assert_eq!(stems.len(), 1);
    assert_eq!(stems[0].kind, StemKind::Full);
    assert!(Arc::ptr_eq(&stems[0].samples, &c.samples));
}
#[test]
fn tonal_separation_preserves_length_and_finds_bass() {
    let c = clip(tone(125.0, 16000, 8192));
    let (stems, _) = separate::separate(Engine::Dsp, &c).unwrap();
    assert_eq!(stems[0].label, "Full mix");
    assert!(
        stems
            .iter()
            .any(|s| s.label == "Bass" && s.kind == StemKind::Harmonic)
    );
    for stem in stems {
        assert_eq!(stem.sample_rate, 16000);
        assert_eq!(stem.samples.len(), c.samples.len());
        assert!(stem.samples.iter().all(|x| x.is_finite()));
    }
}
#[test]
fn ml_backend_falls_back_with_user_visible_reason() {
    let (stems, note) = separate::separate(Engine::Ml, &clip(vec![0.0; 2048])).unwrap();
    assert_eq!(stems.len(), 1);
    assert!(note.unwrap().contains("Using DSP instead"));
}
#[test]
fn local_matching_distinguishes_tonal_and_percussive_patches() {
    let base = SineParams::default();
    let mut stem = Stem {
        label: "Bass".into(),
        samples: Arc::new(tone(125.0, 16000, 8192)),
        sample_rate: 16000,
        kind: StemKind::Harmonic,
    };
    let p = analyze::match_local(&stem, &base);
    assert_eq!(p.waveform1, "sine");
    assert_eq!(p.frequency1, 440.0);
    assert_eq!(p.octave3, -1);
    assert!((p.filter_cutoff - 125.0).abs() < 30.0);
    stem.kind = StemKind::Percussive;
    let p = analyze::match_local(&stem, &base);
    assert_eq!(p.waveform1, "sawtooth");
    assert!(p.sustain <= 0.1);
}
#[test]
fn local_matching_returns_valid_patches_for_empty_silent_and_short_stems() {
    for samples in [vec![], vec![0.0; 16], vec![0.0; 8192]] {
        let stem = Stem {
            label: "empty".into(),
            samples: Arc::new(samples),
            sample_rate: 0,
            kind: StemKind::Full,
        };
        let p = analyze::match_local(&stem, &SineParams::default());
        assert!((80.0..=18000.0).contains(&p.filter_cutoff));
        assert!(
            p.attack > 0.0 && p.decay > 0.0 && p.release > 0.0 && (0.0..=1.0).contains(&p.sustain)
        );
        assert!(serde_json::to_value(p).is_ok());
    }
}
fn mix(playback: &mut PreviewPlayback, len: usize, sr: f32) -> Vec<Vec<f32>> {
    let mut channels = vec![vec![0.1; len]; 2];
    with_buffer(&mut channels, |b| playback.mix_into(b, sr));
    channels
}
#[test]
fn preview_mixes_stereo_and_tracks_cursor_across_blocks() {
    let (p, mut playback) = PreviewPlayer::channel();
    p.audition(Arc::new(vec![1.0, 0.5, -0.5]), 16000).unwrap();
    let a = mix(&mut playback, 2, 16000.0);
    assert_eq!(a[0], a[1]);
    assert!((a[0][0] - 1.0).abs() < 1e-6);
    assert!((a[0][1] - 0.55).abs() < 1e-6);
    let b = mix(&mut playback, 2, 16000.0);
    assert!((b[0][0] + 0.35).abs() < 1e-6);
    assert_eq!(b[0][1], 0.1);
    assert_eq!(mix(&mut playback, 2, 16000.0)[0], [0.1, 0.1]);
    p.play().unwrap();
    assert!((mix(&mut playback, 1, 16000.0)[0][0] - 1.0).abs() < 1e-6);
}
#[test]
fn preview_resamples_and_stop_preserves_existing_audio() {
    let (p, mut playback) = PreviewPlayer::channel();
    p.audition(Arc::new(vec![0.0, 1.0]), 8000).unwrap();
    let audio = mix(&mut playback, 4, 16000.0);
    assert_eq!(audio[0], [0.1, 0.55, 1.0, 1.0]);
    p.stop().unwrap();
    assert_eq!(mix(&mut playback, 2, 16000.0)[0], [0.1, 0.1]);
}
#[test]
fn preview_preserves_output_when_no_samples_are_available() {
    let (p, mut playback) = PreviewPlayer::channel();
    p.play().unwrap();
    assert_eq!(mix(&mut playback, 2, 44100.0)[0], [0.1, 0.1]);
    p.audition(Arc::new(vec![]), 0).unwrap();
    assert_eq!(mix(&mut playback, 2, 0.0)[0], [0.1, 0.1]);
}
#[test]
fn uploaded_tone_produces_a_matched_preset_that_round_trips() {
    let dir = TempDir::new();
    let path = dir.0.join("tone.wav");
    let pcm: Vec<_> = tone(125.0, 16000, 8192)
        .iter()
        .map(|x| (x * 32767.0) as i16)
        .collect();
    std::fs::write(&path, wav(&pcm, 1, 16000)).unwrap();
    let clip = load_clip(&path).unwrap();
    let (stems, _) = separate::separate(Engine::Dsp, &clip).unwrap();
    let bass = stems.iter().find(|s| s.label == "Bass").unwrap();
    let patch = analyze::match_local(bass, &SineParams::default());
    let serialized = serde_json::to_string(&patch).unwrap();
    let restored: PresetData = serde_json::from_str(&serialized).unwrap();
    let mut events = vec![];
    restored
        .apply(&SineParams::default(), &mut |e| events.push(e))
        .unwrap();
    assert_eq!(events.len(), crate::parameter_access::CATALOG.len() * 3);
    assert_eq!(restored.name, "AudioCopy — Bass");
}

#[test]
fn decoder_recognizes_extensionless_wav_and_honors_packet_cancellation() {
    let dir = TempDir::new();
    let path = dir.0.join("clip");
    std::fs::write(&path, wav(&[16384; 256], 1, 16000)).unwrap();
    assert_eq!(load_clip(&path).unwrap().samples[0], 0.5);
    let entered = std::cell::Cell::new(false);
    let error = super::decode::load_clip_cancellable(&path, &|| entered.replace(true))
        .err()
        .unwrap();
    assert!(error.contains("stopped"));
    std::fs::write(&path, wav(&[0; 256], 1, 384001)).unwrap();
    assert!(load_clip(&path).err().unwrap().contains("budget"));
}

#[test]
fn analysis_and_separation_reject_inputs_above_rate_and_sample_limits() {
    for (rate, samples) in [(384001, vec![0.; 64]), (384000, vec![0.; 30 * 384000 + 1])] {
        let mut c = clip(samples);
        c.sample_rate = rate;
        assert!(
            separate::separate(Engine::Dsp, &c)
                .err()
                .unwrap()
                .contains("budget")
        );
        let stem = Stem {
            sample_rate: rate,
            samples: c.samples,
            kind: StemKind::Full,
            label: "mix".into(),
        };
        let base = PresetData::capture(&SineParams::default());
        assert!(
            analyze::match_local_snapshot(&stem, base, &|| false)
                .err()
                .unwrap()
                .contains("budget")
        );
    }
}

#[test]
fn decoder_rejects_nonfinite_ieee_float_samples() {
    let dir = TempDir::new();
    let path = dir.0.join("invalid.wav");
    let mut bytes = wav(&[0, 0], 1, 16000);
    bytes[20..22].copy_from_slice(&3u16.to_le_bytes());
    bytes[28..32].copy_from_slice(&64000u32.to_le_bytes());
    bytes[32..34].copy_from_slice(&4u16.to_le_bytes());
    bytes[34..36].copy_from_slice(&32u16.to_le_bytes());
    bytes[44..48].copy_from_slice(&f32::NAN.to_le_bytes());
    std::fs::write(&path, bytes).unwrap();
    let error = load_clip(&path).err().unwrap();
    assert!(error.contains("nonfinite"), "{error}");
}

#[test]
fn local_match_uses_only_trimmed_samples() {
    use super::waveform::{TrimRange, trimmed_samples};

    let sr = 16000u32;
    let mut samples = tone(100.0, sr, 8000);
    samples.extend(tone(2000.0, sr, 8000));
    let base = PresetData::capture(&SineParams::default());

    let low = Stem {
        label: "low".into(),
        samples: Arc::new(
            trimmed_samples(
                &samples,
                TrimRange {
                    start: 0,
                    end: 8000,
                },
            )
            .to_vec(),
        ),
        sample_rate: sr,
        kind: StemKind::Harmonic,
    };
    let high = Stem {
        label: "high".into(),
        samples: Arc::new(
            trimmed_samples(
                &samples,
                TrimRange {
                    start: 8000,
                    end: 16000,
                },
            )
            .to_vec(),
        ),
        sample_rate: sr,
        kind: StemKind::Harmonic,
    };

    let p_low = analyze::match_local_snapshot(&low, base.clone(), &|| false).unwrap();
    let p_high = analyze::match_local_snapshot(&high, base, &|| false).unwrap();
    assert!(
        p_high.filter_cutoff > p_low.filter_cutoff * 1.5,
        "high trim should yield brighter cutoff: low={} high={}",
        p_low.filter_cutoff,
        p_high.filter_cutoff
    );
}

#[test]
fn local_match_tracks_overtones_and_rejects_unrelated_peaks() {
    let mut samples = tone(220., 16000, 32000);
    for (freq, level) in [(440., 0.6), (660., 0.3), (311., 0.5)] {
        for (x, y) in samples.iter_mut().zip(tone(freq, 16000, 32000)) {
            *x += level * y;
        }
    }
    for (x, y) in samples.iter_mut().zip(tone(5000., 16000, 100)) {
        *x += 4. * y;
    }
    let stem = Stem {
        samples: Arc::new(samples),
        label: "tone".into(),
        kind: StemKind::Harmonic,
        sample_rate: 16000,
    };
    let p = analyze::match_local(&stem, &SineParams::default());
    assert!(p.gain1 + p.gain2 * p.unison_volume2 + p.gain3 * p.unison_volume3 <= 0.85001);
    assert_eq!((p.frequency2, p.frequency3), (880., 1320.));
    assert!((p.gain2 * p.unison_volume2 / p.gain1 - 0.6).abs() < 0.08);
    assert!((p.gain3 * p.unison_volume3 / p.gain1 - 0.3).abs() < 0.05);
}

#[test]
fn separated_tone_has_no_opening_spike() {
    let input = clip(tone(125., 16000, 16000));
    let (stems, _) = separate::separate(Engine::Dsp, &input).unwrap();
    assert!(stems.len() > 1);
    for stem in &stems[1..] {
        assert_eq!(stem.samples.len(), input.samples.len());
        assert!(stem.samples[..512].iter().all(|x| x.abs() < 0.75));
    }
}

#[test]
fn imported_stereo_survives_mono_analysis() {
    let dir = TempDir::new();
    let path = dir.0.join("stereo.wav");
    std::fs::write(&path, wav(&[16384, -16384, 0, 8192], 2, 48000)).unwrap();
    let clip = load_clip(&path).unwrap();
    assert_eq!(clip.samples[0], 0.0);
    let (player, mut playback) = PreviewPlayer::channel();
    player
        .audition_stereo(clip.samples, clip.side, 48000)
        .unwrap();
    let out = mix(&mut playback, 2, 48000.0);
    assert!((out[0][0] - 0.55).abs() < 1e-5);
    assert!((out[1][0] + 0.35).abs() < 1e-5);
    assert!((out[0][1] - 0.1).abs() < 1e-5);
}

#[test]
fn preview_conversion_preserves_treble_and_rejects_aliases() {
    for (source, host, hz, reject) in [(44100, 48000, 12000., false), (96000, 48000, 32000., true)]
    {
        let (player, mut playback) = PreviewPlayer::channel();
        player
            .audition(Arc::new(tone(hz, source, 8192)), source)
            .unwrap();
        let out = mix(&mut playback, 4096, host as f32);
        let mut power = 0.0;
        for i in 128..3968 {
            let phase = std::f64::consts::TAU * hz as f64 * i as f64 / host as f64;
            let expected = if reject {
                0.0
            } else {
                0.45 * phase.sin() as f32
            };
            power += (out[0][i] - 0.1 - expected).powi(2);
        }
        let rms = (power / 3840.0).sqrt();
        eprintln!(
            "{source} to {host} at {hz} Hz: {} dBFS RMS error",
            20.0 * rms.log10()
        );
        assert!(rms < 0.001);
    }
}
