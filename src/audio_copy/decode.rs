//! Decode an uploaded audio file to mono analysis samples and optional stereo difference samples via `symphonia`.
//!
//! This allocates heavily and is only ever called off the audio thread (from the
//! Audio Copy panel's background task).

use std::path::Path;
use std::sync::Arc;

use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Hard cap on decoded length. Keeps separation/analysis bounded and the AI
/// audio-upload payload small; longer clips are truncated.
const MAX_SECONDS: f32 = 30.0;

/// A decoded, downmixed-to-mono audio clip.
#[derive(Clone)]
pub struct Clip {
    /// Stereo difference (L-R)/2 for playback. Analysis uses the mono mid.
    pub side: Option<Arc<Vec<f32>>>,
    pub samples: Arc<Vec<f32>>,
    pub sample_rate: u32,
    pub name: String,
    pub duration_secs: f32,
}

/// Open `path`, probe its container and build a decoder for its first audio track.
struct DecoderSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    sample_rate: u32,
}

fn open_decoder(path: &Path) -> Result<DecoderSource, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("open file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| format!("unsupported or unreadable audio: {e}"))?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "no audio track in file".to_string())?;
    let track_id = track.id;

    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(|| "no audio codec parameters for track".to_string())?;
    let sample_rate = params.sample_rate.unwrap_or(44_100).max(1);
    let decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| format!("no decoder for this format: {e}"))?;

    Ok(DecoderSource {
        format,
        decoder,
        track_id,
        sample_rate,
    })
}

/// Decode every audio packet, downmixing to mono and truncating at `MAX_SECONDS`.
fn decode_samples(
    source: &mut DecoderSource,
    side: &mut Option<Vec<f32>>,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f32>, String> {
    let mut samples: Vec<f32> = Vec::new();
    let mut sample_buf = Vec::new();

    loop {
        if stopped() {
            return Err("Loading stopped or exceeded its time budget.".into());
        }
        let Some(packet) = next_packet(&mut *source.format)? else {
            break;
        };

        if packet.track_id != source.track_id {
            continue;
        }

        match source.decoder.decode(&packet) {
            Ok(decoded) => {
                if append_decoded(
                    &mut source.sample_rate,
                    side,
                    &mut samples,
                    &mut sample_buf,
                    decoded,
                )? {
                    break;
                }
            }
            // A single corrupt packet shouldn't abort the whole decode.
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("decode error: {e}")),
        }
    }

    Ok(samples)
}

/// Read the next packet, treating end-of-stream and a required reset as EOF.
fn next_packet(
    format: &mut dyn FormatReader,
) -> Result<Option<symphonia::core::packet::Packet>, String> {
    match format.next_packet() {
        Ok(packet) => Ok(packet),
        Err(SymphoniaError::ResetRequired) => Ok(None),
        Err(e) => Err(format!("read error: {e}")),
    }
}

/// Downmix one decoded packet and report whether the length cap was reached.
fn append_decoded(
    sample_rate: &mut u32,
    side: &mut Option<Vec<f32>>,
    samples: &mut Vec<f32>,
    scratch: &mut Vec<f32>,
    decoded: GenericAudioBufferRef<'_>,
) -> Result<bool, String> {
    let spec = decoded.spec();
    let rate = spec.rate().max(1);
    let channels = spec.channels().count();
    *sample_rate = rate;
    if rate > 384_000 || decoded.capacity() > 384_000 {
        return Err("Audio rate or packet exceeds the processing budget.".into());
    }
    append_mono(samples, side, scratch, decoded, channels)?;

    let full = samples.len() as f32 / rate as f32 >= MAX_SECONDS;
    if full {
        samples.truncate((MAX_SECONDS * rate as f32) as usize);
    }
    Ok(full)
}

/// Downmix one decoded packet to mono and append it to `samples`.
fn append_mono(
    samples: &mut Vec<f32>,
    side: &mut Option<Vec<f32>>,
    scratch: &mut Vec<f32>,
    decoded: GenericAudioBufferRef<'_>,
    channels: usize,
) -> Result<(), String> {
    // Codecs can change packet capacity/channel layout after the first packet.
    // Grow scratch before copying interleaved data.
    for frame in interleaved_packet(scratch, decoded)?.chunks(channels) {
        let mono = frame.iter().sum::<f32>() / channels as f32;
        if !mono.is_finite() {
            return Err("Audio contains nonfinite samples.".into());
        }
        if channels == 2 {
            let difference = frame[0] * 0.5 - frame[1] * 0.5;
            side.get_or_insert_with(|| vec![0.0; samples.len()])
                .push(difference);
        } else if let Some(v) = side.as_mut() {
            v.push(0.0);
        }
        samples.push(mono);
    }
    Ok(())
}

fn clip_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("clip")
        .to_string()
}

/// Decode `path` to a mono clip. Returns a human-readable error on any failure.
#[cfg(test)]
pub fn load_clip(path: &Path) -> Result<Clip, String> {
    load_clip_cancellable(path, &|| false)
}

/// Cancellation is checked between codec packets; local filesystem/codec calls
/// themselves are synchronous. The absolute frame/rate bounds cap memory.
pub fn load_clip_cancellable(path: &Path, stopped: &dyn Fn() -> bool) -> Result<Clip, String> {
    if stopped() {
        return Err("Loading stopped.".into());
    }
    let mut source = open_decoder(path)?;
    let mut side = None;
    let samples = decode_samples(&mut source, &mut side, stopped)?;
    if samples.is_empty() {
        return Err("decoded zero samples (empty or silent file)".to_string());
    }
    let duration_secs = samples.len() as f32 / source.sample_rate as f32;
    Ok(Clip {
        side: side.map(|mut v| {
            v.truncate(samples.len());
            Arc::new(v)
        }),
        samples: Arc::new(samples),
        sample_rate: source.sample_rate,
        name: clip_name(path),
        duration_secs,
    })
}

fn interleaved_packet<'a>(
    scratch: &'a mut Vec<f32>,
    decoded: GenericAudioBufferRef<'_>,
) -> Result<&'a [f32], String> {
    if decoded.num_planes() == 0 {
        return Err("Decoded packet has no audio channels".into());
    }
    decoded.copy_to_vec_interleaved(scratch);
    Ok(scratch)
}

#[cfg(test)]
mod packet_tests {
    use super::*;
    use symphonia::core::audio::{AudioBuffer, AudioSpec, Channels};

    #[test]
    fn later_larger_stereo_packet_grows_scratch_without_panicking_or_losing_samples() {
        let mut scratch = Vec::new();
        let mut first = AudioBuffer::new(AudioSpec::new(16000, Channels::Discrete(1)), 4);
        first.render(None, &[0.25]);
        assert_eq!(
            interleaved_packet(&mut scratch, GenericAudioBufferRef::F32(&first)).unwrap(),
            &[0.25; 4]
        );
        let mut next = AudioBuffer::new(AudioSpec::new(16000, Channels::Discrete(2)), 8);
        next.render(None, &[0.5, -0.25]);
        let samples = interleaved_packet(&mut scratch, GenericAudioBufferRef::F32(&next)).unwrap();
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
