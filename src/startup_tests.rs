use super::*;
use cpal::{SampleFormat, SupportedBufferSize, SupportedStreamConfigRange as Config};

struct Device(Option<&'static str>, Option<Vec<Config>>);
impl OutputDevice for Device {
    fn name(&self) -> Option<String> {
        self.0.map(str::to_owned)
    }
    fn configs(&self) -> Option<impl Iterator<Item = Config>> {
        self.1.clone().map(Vec::into_iter)
    }
}
fn devices() -> Vec<Device> {
    let range = SupportedBufferSize::Range { min: 64, max: 512 };
    let config = |n, buffer| Config::new(n, 44_100, 48_000, buffer, SampleFormat::F32);
    vec![
        Device(None, None),
        Device(Some("Offline"), None),
        Device(
            Some("Headphones"),
            Some(vec![
                config(2, SupportedBufferSize::Unknown),
                config(1, range),
                config(2, range),
            ]),
        ),
    ]
}
fn configure_test_devices(
    args: &mut Vec<String>,
    expected_probe: Option<bool>,
) -> Result<(), String> {
    configure_with(args, |include_default| {
        assert_eq!(
            Some(include_default),
            expected_probe,
            "unexpected device discovery"
        );
        Ok(devices())
    })
}
#[test]
fn startup_skips_device_discovery_for_help_listing_and_virtual_backends() {
    for input in [
        vec!["-h"],
        vec!["--help"],
        vec!["-b", "dummy"],
        vec!["--backend=jack"],
        vec!["--output-device", ""],
    ] {
        let mut args: Vec<String> = input.iter().map(|s| s.to_string()).collect();
        configure_test_devices(&mut args, None).unwrap();
        assert_eq!(args, input);
    }
}
#[test]
fn startup_skips_unusable_devices_and_fills_missing_options() {
    let mut args = vec!["synth".into()];
    configure_test_devices(&mut args, Some(true)).unwrap();
    let expected = (!cfg!(target_os = "macos")).then_some("Headphones");
    assert_eq!(option(&args, "--output-device", ""), expected);
    assert_eq!(option(&args, "--period-size", "-p"), Some("512"));
    assert_eq!(option(&args, "--sample-rate", "-r"), Some("48000"));
    assert!(option(&args, "--backend", "-b").is_some());
}
#[test]
fn startup_preserves_explicit_device_backend_rate_and_buffer() {
    let input = [
        "synth",
        "--output-device=Headphones",
        "--sample-rate=44100",
        "-p128",
        "-b",
        "auto",
    ];
    let mut args: Vec<String> = input.iter().map(|s| s.to_string()).collect();
    configure_test_devices(&mut args, Some(false)).unwrap();
    assert_eq!(args, input);
}
#[test]
fn startup_reports_invalid_options_and_missing_devices() {
    for (arg, expected) in [
        ("--sample-rate=abc", "Invalid --sample-rate"),
        ("-pbad", "Invalid --period-size"),
        ("--output-device=Missing", "No compatible stereo"),
    ] {
        assert!(
            configure_test_devices(&mut vec!["synth".into(), arg.into()], Some(false))
                .unwrap_err()
                .contains(expected)
        );
    }
    assert_eq!(
        configure_with(&mut vec![], |_| Err::<Vec<Device>, _>(
            "device error".to_owned()
        )),
        Err("device error".into())
    );
}

#[cfg(target_os = "macos")]
#[test]
fn default_output_does_not_require_device_description() {
    let mut args = vec!["synth".into()];
    configure_with(&mut args, |_| {
        let mut headphones = devices().pop().unwrap();
        headphones.0 = None;
        Ok([headphones])
    })
    .unwrap();
    assert_eq!(option(&args, "--output-device", ""), None);
}

#[test]
fn bluetooth_call_rate_listed_first_does_not_win() {
    let config = |rate| {
        Config::new(
            2,
            rate,
            rate,
            SupportedBufferSize::Range { min: 64, max: 1024 },
            SampleFormat::F32,
        )
    };
    let mut args = vec!["synth".into()];
    configure_with(&mut args, |_| {
        Ok([Device(
            Some("Atom"),
            Some(vec![config(16000), config(44100)]),
        )])
    })
    .unwrap();
    assert_eq!(option(&args, "--sample-rate", "-r"), Some("44100"));
}
