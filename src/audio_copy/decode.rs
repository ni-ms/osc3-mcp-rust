//! Decode an uploaded audio file to a mono `f32` buffer via `symphonia`.
//!
//! This allocates heavily and is only ever called off the audio thread (from the
//! Audio Copy panel's background task).

use std::path::Path;
use std::sync::Arc;

use symphonia::core::audio::{AudioBufferRef, SampleBuffer};
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Hard cap on decoded length. Keeps separation/analysis bounded and the AI
/// audio-upload payload small; longer clips are truncated.
const MAX_SECONDS: f32 = 30.0;

/// A decoded, downmixed-to-mono audio clip.
#[derive(Clone)]
pub struct Clip {
    pub samples: Arc<Vec<f32>>,
    pub sample_rate: u32,
    pub name: String,
    pub duration_secs: f32,
}

/// Decode `path` to a mono clip. Returns a human-readable error on any failure.
#[cfg(test)]
pub fn load_clip(path: &Path) -> Result<Clip, String> {
    load_clip_cancellable(path, &|| false)
}

/// Cancellation is checked between codec packets; local filesystem/codec calls
/// themselves are synchronous. The absolute frame/rate bounds cap memory.
pub fn load_clip_cancellable(path: &Path, stopped: &impl Fn() -> bool) -> Result<Clip, String> {
    if stopped() {
        return Err("Loading stopped.".into());
    }
    let file = std::fs::File::open(path).map_err(|e| format!("open file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("unsupported or unreadable audio: {e}"))?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| "no audio track in file".to_string())?;
    let track_id = track.id;

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("no decoder for this format: {e}"))?;

    let mut sample_rate = track.codec_params.sample_rate.unwrap_or(44_100).max(1);
    let mut samples: Vec<f32> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        if stopped() {
            return Err("Loading stopped or exceeded its time budget.".into());
        }
        let packet = match format.next_packet() {
            Ok(p) => p,
            // End of stream (symphonia signals EOF as an IO error) — done.
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(e) => return Err(format!("read error: {e}")),
        };

        if packet.track_id() != track_id {
            continue;
        }

        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                sample_rate = spec.rate.max(1);
                if sample_rate > 384_000 || decoded.capacity() > 384_000 {
                    return Err("Audio rate or packet exceeds the processing budget.".into());
                }
                let channels = spec.channels.count().max(1);

                // Codecs can change packet capacity/channel layout after the
                // first packet. Grow scratch before copying interleaved data.
                for frame in interleaved_packet(&mut sample_buf, decoded)?.chunks(channels) {
                    let sum: f32 = frame.iter().sum();
                    let mono = sum / channels as f32;
                    if !mono.is_finite() {
                        return Err("Audio contains nonfinite samples.".into());
                    }
                    samples.push(mono);
                }

                if samples.len() as f32 / sample_rate as f32 >= MAX_SECONDS {
                    samples.truncate((MAX_SECONDS * sample_rate as f32) as usize);
                    break;
                }
            }
            // A single corrupt packet shouldn't abort the whole decode.
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("decode error: {e}")),
        }
    }

    if samples.is_empty() {
        return Err("decoded zero samples (empty or silent file)".to_string());
    }

    let duration_secs = samples.len() as f32 / sample_rate as f32;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("clip")
        .to_string();

    Ok(Clip {
        samples: Arc::new(samples),
        sample_rate,
        name,
        duration_secs,
    })
}

fn interleaved_packet<'a>(
    scratch: &'a mut Option<SampleBuffer<f32>>,
    decoded: AudioBufferRef<'_>,
) -> Result<&'a [f32], String> {
    let spec = *decoded.spec();
    if spec.channels.count() == 0 {
        return Err("Decoded packet has no audio channels".into());
    }
    let required = decoded
        .capacity()
        .checked_mul(spec.channels.count())
        .ok_or("Decoded packet exceeds the processing budget")?;
    if scratch
        .as_ref()
        .is_none_or(|buffer| buffer.capacity() < required)
    {
        *scratch = Some(SampleBuffer::new(decoded.capacity() as u64, spec));
    }
    let buffer = scratch
        .as_mut()
        .ok_or("Decoded packet has no sample buffer")?;
    buffer.copy_interleaved_ref(decoded);
    Ok(buffer.samples())
}

#[cfg(test)]
mod packet_tests {
    use super::*;
    use std::borrow::Cow;
    use symphonia::core::audio::{AudioBuffer, Channels, Signal, SignalSpec};
    #[test]
    fn later_larger_stereo_packet_grows_scratch_without_panicking_or_losing_samples() {
        let mut scratch = None;
        let mut first = AudioBuffer::<f32>::new(4, SignalSpec::new(16000, Channels::FRONT_LEFT));
        first.render_reserved(None);
        first.chan_mut(0).fill(0.25);
        assert_eq!(
            interleaved_packet(&mut scratch, AudioBufferRef::F32(Cow::Borrowed(&first))).unwrap(),
            &[0.25; 4]
        );
        let mut next = AudioBuffer::<f32>::new(
            8,
            SignalSpec::new(16000, Channels::FRONT_LEFT | Channels::FRONT_RIGHT),
        );
        next.render_reserved(None);
        next.chan_mut(0).fill(0.5);
        next.chan_mut(1).fill(-0.25);
        let samples =
            interleaved_packet(&mut scratch, AudioBufferRef::F32(Cow::Borrowed(&next))).unwrap();
        assert_eq!(samples.len(), 16);
        assert!(samples.chunks(2).all(|frame| frame == [0.5, -0.25]));
    }
    #[test]
    fn cancelled_decode_returns_before_opening_a_source() {
        assert!(
            load_clip_cancellable(Path::new("missing.wav"), &|| true)
                .err()
                .unwrap()
                .contains("stopped")
        );
    }
}
