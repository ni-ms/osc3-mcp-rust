use super::*;
use crate::tests::support::TempDir;
#[test]
fn disk_save_load_list_roundtrip_and_sorted_names() {
    let dir = TempDir::new();
    let p = SineParams::default();
    assert!(list_in(&dir.0).is_empty());
    save_in(&dir.0, &p, "Zulu").unwrap();
    save_in(&dir.0, &p, "Alpha").unwrap();
    std::fs::write(dir.0.join("ignored.txt"), "ignore").unwrap();
    assert_eq!(list_in(&dir.0), ["Alpha", "Zulu"]);
    let loaded = load_in(&dir.0, "Alpha").unwrap();
    let mut expected = PresetData::capture(&p);
    expected.name = "Alpha".into();
    assert_eq!(
        serde_json::to_value(loaded).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}
#[test]
fn missing_malformed_and_future_presets_report_errors() {
    let dir = TempDir::new();
    assert!(load_in(&dir.0, "missing").unwrap_err().contains("read"));
    std::fs::write(dir.0.join("bad.json"), "{").unwrap();
    assert!(load_in(&dir.0, "bad").unwrap_err().contains("parse"));
    let mut p = PresetData::capture(&SineParams::default());
    p.schema_version = SCHEMA_VERSION + 1;
    std::fs::write(
        dir.0.join("future.json"),
        serde_json::to_string(&p).unwrap(),
    )
    .unwrap();
    assert!(
        load_in(&dir.0, "future")
            .unwrap_err()
            .contains("schema version")
    );
}
#[test]
fn v1_presets_receive_filter_envelope_defaults() {
    let mut v = serde_json::to_value(PresetData::capture(&SineParams::default())).unwrap();
    let o = v.as_object_mut().unwrap();
    o.insert("schema_version".into(), 1.into());
    for name in [
        "filter_env_amount",
        "filter_attack",
        "filter_decay",
        "filter_sustain",
        "filter_release",
    ] {
        o.remove(name);
    }
    let p: PresetData = serde_json::from_value(v).unwrap();
    assert_eq!(
        (
            p.filter_env_amount,
            p.filter_attack,
            p.filter_decay,
            p.filter_sustain,
            p.filter_release
        ),
        (0.0, 0.01, 0.5, 0.7, 1.0)
    );
}
#[test]
fn preset_names_cannot_escape_storage_directory() {
    let dir = TempDir::new();
    let path = save_in(&dir.0, &SineParams::default(), "../../outside").unwrap();
    assert_eq!(path.parent(), Some(dir.0.as_path()));
    assert!(load_in(&dir.0, "../../outside").is_ok());
    assert_eq!(sanitize("   "), "untitled");
    assert_eq!(sanitize(" Warm Pad-2_ "), "Warm Pad-2_");
}

#[test]
fn invalid_complete_presets_are_rejected_before_disk_write_or_application() {
    let dir = TempDir::new();
    let mut data = PresetData::capture(&SineParams::default());
    data.name = "invalid".into();
    data.filter_release = f32::INFINITY;
    assert!(save_snapshot_in(&dir.0, &data).is_err());
    assert!(std::fs::read_dir(&dir.0).unwrap().next().is_none());
    data.filter_release = 1.0;
    data.waveform2 = "unknown".into();
    std::fs::write(
        dir.0.join("invalid.json"),
        serde_json::to_string(&data).unwrap(),
    )
    .unwrap();
    assert!(load_in(&dir.0, "invalid").unwrap_err().contains("waveform"));
    let mut value = serde_json::to_value(data).unwrap();
    value.as_object_mut().unwrap().remove("gain3");
    std::fs::write(
        dir.0.join("missing.json"),
        serde_json::to_string(&value).unwrap(),
    )
    .unwrap();
    assert!(load_in(&dir.0, "missing").unwrap_err().contains("gain3"));
}

#[test]
fn preset_reader_limits_growing_input_and_accepts_exact_boundary() {
    let historical = include_bytes!("../../tests/fixtures/preset-v1-bass.json");
    // A stream with no declared size models growth after an initial file-size
    // observation. Only the sentinel byte beyond the cap may be consumed.
    struct CountReads<R> {
        inner: R,
        bytes: usize,
    }
    impl<R: Read> Read for CountReads<R> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let count = self.inner.read(buffer)?;
            self.bytes += count;
            Ok(count)
        }
    }
    let mut stream = CountReads {
        inner: std::io::Cursor::new(historical).chain(std::io::repeat(b' ')),
        bytes: 0,
    };
    assert!(
        read_preset_text(&mut stream, Path::new("growing.json"))
            .unwrap_err()
            .contains("exceeds the 1 MiB input limit")
    );
    assert_eq!(stream.bytes, MAX_PRESET_BYTES + 1);
    let mut exact = historical.to_vec();
    exact.resize(MAX_PRESET_BYTES, b' ');
    let text = read_preset_text(exact.as_slice(), Path::new("exact.json")).unwrap();
    let data: PresetData = serde_json::from_str(&text).unwrap();
    data.writes(&SineParams::default()).unwrap();
}
