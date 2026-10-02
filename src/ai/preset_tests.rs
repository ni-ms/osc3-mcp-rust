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
