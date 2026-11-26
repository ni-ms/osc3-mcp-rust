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
        let devices = host.output_devices().map_err(|e| e.to_string())?;
        Ok(default.into_iter().chain(devices))
    })
}

trait OutputDevice {
    fn name(&self) -> Option<String>;
    fn configs(&self) -> Option<impl Iterator<Item = cpal::SupportedStreamConfigRange>>;
}

impl OutputDevice for cpal::Device {
    fn name(&self) -> Option<String> {
        self.description().ok().map(|d| d.name().to_owned())
    }
    fn configs(&self) -> Option<impl Iterator<Item = cpal::SupportedStreamConfigRange>> {
        self.supported_output_configs().ok()
    }
}

fn configure_with<D: OutputDevice, I: IntoIterator<Item = D>>(
    args: &mut Vec<String>,
    devices: impl FnOnce(bool) -> Result<I, String>,
) -> Result<(), String> {
    let backend = option(args, "--backend", "-b").map(str::to_owned);
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
        || backend
            .as_deref()
            .is_some_and(|value| matches!(value, "dummy" | "jack"))
    {
        return Ok(());
    }
    let requested_device = option(args, "--output-device", "");
    // An empty device name asks the host to list devices.
    if requested_device == Some("") {
        return Ok(());
    }
    let parse = |name, short| -> Result<Option<u32>, String> {
        option(args, name, short)
            .map(|value| {
                value
                    .parse()
                    .map_err(|_| format!("Invalid {name}: {value}"))
            })
            .transpose()
    };
    let requested_rate = parse("--sample-rate", "-r")?;
    let requested_buffer = parse("--period-size", "-p")?;
    for device in devices(requested_device.is_none())? {
        let Some(name) = device.name() else {
            continue;
        };
        if requested_device.is_some_and(|requested| requested != name) {
            continue;
        }
        let Some(configs) = device.configs() else {
            continue;
        };
        for config in configs {
            // This Nice-plug revision requires a known fixed buffer range.
            let cpal::SupportedBufferSize::Range { min, max } = *config.buffer_size() else {
                continue;
            };
            if let Some((rate, buffer)) = compatible_settings(
                config.channels(),
                (config.min_sample_rate(), config.max_sample_rate()),
                (min, max),
                requested_rate,
                requested_buffer,
            ) {
                eprintln!("Audio output: {name}, {rate} Hz, {buffer} samples");
                if requested_device.is_none() {
                    args.extend(["--output-device".into(), name]);
                }
                if requested_rate.is_none() {
                    args.extend(["--sample-rate".into(), rate.to_string()]);
                }
                if requested_buffer.is_none() {
                    args.extend(["--period-size".into(), buffer.to_string()]);
                }
                if backend.is_none() {
                    #[cfg(target_os = "macos")]
                    args.extend(["--backend".into(), "core-audio".into()]);
                    #[cfg(target_os = "windows")]
                    args.extend(["--backend".into(), "wasapi".into()]);
                    #[cfg(target_os = "linux")]
                    args.extend(["--backend".into(), "alsa".into()]);
                }
                return Ok(());
            }
        }
    }
    Err("No compatible stereo audio output found. Check the output device or use --output-device to select one.".into())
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
