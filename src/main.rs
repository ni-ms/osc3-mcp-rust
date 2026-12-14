#![cfg_attr(windows, windows_subsystem = "windows")]
use cpal::traits::{DeviceTrait, HostTrait};
use nice_plug::wrapper::standalone::nice_export_standalone_with_args;
use osc3_mcp_rust::SineSynth;

fn option<'a>(args: &'a [String], long: &str, short: &str) -> Option<&'a str> {
    args.iter().enumerate().find_map(|(index, arg)| {
        if arg == long || (!short.is_empty() && arg == short) {
            args.get(index + 1).map(String::as_str)
        } else {
            arg.strip_prefix(&format!("{long}=")).or_else(|| {
                (!short.is_empty())
                    .then(|| arg.strip_prefix(short))
                    .flatten()
            })
        }
    })
}

fn compatible_settings(
    channels: u16,
    rate_range: (u32, u32),
    buffer_range: (u32, u32),
    requested_rate: Option<u32>,
    requested_buffer: Option<u32>,
) -> Option<(u32, u32)> {
    if channels != 2 {
        return None;
    }
    let rate = requested_rate.unwrap_or(48_000_u32.clamp(rate_range.0, rate_range.1));
    let buffer = requested_buffer.unwrap_or(512_u32.clamp(buffer_range.0, buffer_range.1));
    ((rate_range.0..=rate_range.1).contains(&rate)
        && (buffer_range.0..=buffer_range.1).contains(&buffer))
    .then_some((rate, buffer))
}

/// Nice-plug's fixed defaults can fail on headphones and other output devices,
/// leaving a working editor attached to a silent dummy backend. Probe supported
/// stereo configurations before starting the host; explicit CLI choices win.
fn configure_audio(args: &mut Vec<String>) -> Result<(), String> {
    configure_with(args, |include_default| {
        let host = cpal::default_host();
        let default = include_default
            .then(|| host.default_output_device())
            .flatten();
        // Keep CoreAudio on its default route. Resolving a device by name
        // causes CPAL to query input formats too, even for playback.
        let others = if cfg!(target_os = "macos") && include_default {
            None
        } else {
            Some(host.output_devices().map_err(|e| e.to_string())?)
        };
        Ok(default.into_iter().chain(others.into_iter().flatten()))
    })
}

trait OutputDevice {
    fn current_stereo_rate(&self) -> Option<u32> {
        None
    }
    fn name(&self) -> Option<String>;
    fn configs(&self) -> Option<impl Iterator<Item = cpal::SupportedStreamConfigRange>>;
}

impl OutputDevice for cpal::Device {
    fn current_stereo_rate(&self) -> Option<u32> {
        let config = self.default_output_config().ok()?;
        (config.channels() == 2).then_some(config.sample_rate())
    }

    fn name(&self) -> Option<String> {
        self.description().ok().map(|d| d.name().to_owned())
    }
    fn configs(&self) -> Option<impl Iterator<Item = cpal::SupportedStreamConfigRange>> {
        self.supported_output_configs().ok()
    }
}

/// CLI audio settings. `None` means "not requested, so fill it in".
struct RequestedAudio {
    device: Option<String>,
    rate: Option<u32>,
    buffer: Option<u32>,
    backend: Option<String>,
}

/// A stereo output configuration that the host can actually open.
struct AudioChoice {
    device: String,
    rate: u32,
    buffer: u32,
}

fn parse_number(args: &[String], long: &str, short: &str) -> Result<Option<u32>, String> {
    option(args, long, short)
        .map(|value| {
            value
                .parse()
                .map_err(|_| format!("Invalid {long}: {value}"))
        })
        .transpose()
}

fn passthrough_requested(args: &[String], backend: Option<&str>) -> bool {
    let help = args
        .iter()
        .any(|arg| matches!(arg.as_str(), "--help" | "-h"));
    let special_backend = backend.is_some_and(|value| matches!(value, "dummy" | "jack"));
    help || special_backend
}

fn choose_output<D: OutputDevice, I: IntoIterator<Item = D>>(
    devices: I,
    requested: &RequestedAudio,
) -> Option<AudioChoice> {
    devices
        .into_iter()
        .find_map(|device| device_choice(device, requested))
}

fn device_choice<D: OutputDevice>(device: D, requested: &RequestedAudio) -> Option<AudioChoice> {
    let name = if cfg!(target_os = "macos") && requested.device.is_none() {
        "macOS default output".to_owned()
    } else {
        device.name()?
    };
    if requested
        .device
        .as_deref()
        .is_some_and(|wanted| wanted != name)
    {
        return None;
    }
    // CoreAudio can advertise hands-free rates first, with the *current*
    // stereo channel count attached to every rate. Selecting one switches profiles.
    let current = requested.rate.or_else(|| device.current_stereo_rate());
    device
        .configs()?
        .filter_map(|config| config_choice(&name, config, requested))
        .min_by_key(|choice| (Some(choice.rate) != current, choice.rate.abs_diff(48_000)))
}

fn config_choice(
    name: &str,
    config: cpal::SupportedStreamConfigRange,
    requested: &RequestedAudio,
) -> Option<AudioChoice> {
    // This Nice-plug revision requires a known fixed buffer range.
    let cpal::SupportedBufferSize::Range { min, max } = *config.buffer_size() else {
        return None;
    };
    let (rate, buffer) = compatible_settings(
        config.channels(),
        (config.min_sample_rate(), config.max_sample_rate()),
        (min, max),
        requested.rate,
        requested.buffer,
    )?;
    if cfg!(target_os = "macos") && requested.rate.is_none() && rate < 44_100 {
        return None;
    }
    Some(AudioChoice {
        device: name.to_owned(),
        rate,
        buffer,
    })
}

fn default_backend() -> Option<&'static str> {
    #[cfg(target_os = "macos")]
    {
        Some("core-audio")
    }
    #[cfg(target_os = "windows")]
    {
        Some("wasapi")
    }
    #[cfg(target_os = "linux")]
    {
        Some("alsa")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        None
    }
}

impl RequestedAudio {
    fn apply(&self, args: &mut Vec<String>, choice: &AudioChoice) {
        if self.device.is_none() && !cfg!(target_os = "macos") {
            args.extend(["--output-device".into(), choice.device.clone()]);
        }
        if self.rate.is_none() {
            args.extend(["--sample-rate".into(), choice.rate.to_string()]);
        }
        if self.buffer.is_none() {
            args.extend(["--period-size".into(), choice.buffer.to_string()]);
        }
        if self.backend.is_none()
            && let Some(backend) = default_backend()
        {
            args.extend(["--backend".into(), backend.into()]);
        }
    }
}

fn configure_with<D: OutputDevice, I: IntoIterator<Item = D>>(
    args: &mut Vec<String>,
    devices: impl FnOnce(bool) -> Result<I, String>,
) -> Result<(), String> {
    let backend = option(args, "--backend", "-b").map(str::to_owned);
    if passthrough_requested(args, backend.as_deref()) {
        return Ok(());
    }
    let requested_device = option(args, "--output-device", "");
    // An empty device name asks the host to list devices.
    if requested_device == Some("") {
        return Ok(());
    }
    let requested = RequestedAudio {
        device: requested_device.map(str::to_owned),
        rate: parse_number(args, "--sample-rate", "-r")?,
        buffer: parse_number(args, "--period-size", "-p")?,
        backend,
    };
    let choice = choose_output(devices(requested.device.is_none())?, &requested).ok_or_else(|| {
        if cfg!(target_os = "macos") && requested.device.is_none() {
            return "No compatible stereo configuration for the macOS default output. If Bluetooth is in call mode, close Sound settings and mic apps, reconnect the headphones and retry. Or select a stereo device with --output-device.".to_string();
        }
        "No compatible stereo audio output found. Check the output device or use --output-device to select one.".to_string()
    })?;
    eprintln!(
        "Audio output: {}, {} Hz, {} samples",
        choice.device, choice.rate, choice.buffer
    );
    requested.apply(args, &choice);
    Ok(())
}

fn main() {
    let mut args: Vec<_> = std::env::args().collect();
    if let Err(error) = configure_audio(&mut args) {
        eprintln!("Could not start audio: {error}");
        std::process::exit(1);
    }
    if !nice_export_standalone_with_args::<SineSynth, _>(args) {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_supported_defaults_instead_of_silent_fallback() {
        assert_eq!(
            compatible_settings(2, (44_100, 44_100), (32, 256), None, None),
            Some((44_100, 256))
        );
        assert_eq!(
            compatible_settings(1, (44_100, 48_000), (32, 1024), None, None),
            None
        );
    }

    #[test]
    fn explicit_audio_settings_are_preserved_or_rejected() {
        assert_eq!(
            compatible_settings(2, (44_100, 48_000), (32, 1024), Some(44_100), Some(128)),
            Some((44_100, 128))
        );
        assert_eq!(
            compatible_settings(2, (44_100, 44_100), (32, 256), Some(48_000), None),
            None
        );
        assert_eq!(
            compatible_settings(2, (44_100, 48_000), (32, 256), None, Some(512)),
            None
        );
    }

    #[test]
    fn option_parser_reads_long_short_and_inline_values() {
        let args = vec![
            "synth".into(),
            "--sample-rate=44100".into(),
            "-p128".into(),
            "--output-device".into(),
            "Speakers".into(),
        ];
        assert_eq!(option(&args, "--sample-rate", "-r"), Some("44100"));
        assert_eq!(option(&args, "--period-size", "-p"), Some("128"));
        assert_eq!(option(&args, "--output-device", ""), Some("Speakers"));
    }
}

#[cfg(test)]
#[path = "startup_tests.rs"]
mod startup_tests;
