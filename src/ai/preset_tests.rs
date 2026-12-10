use super::*;
use crate::tests::support::TempDir;
use nice_plug::prelude::Params;

// The historical preset application order is an independent contract, rather
// than an expected value constructed from the new parameter catalog.
const PRESET_HOST_ORDER: [&str; 67] = [
    "osc1_waveform",
    "osc1_freq",
    "osc1_detune",
    "osc1_phase",
    "osc1_gain",
    "osc1_octave",
    "osc1_unison_voices",
    "osc1_unison_detune",
    "osc1_unison_blend",
    "osc1_unison_volume",
    "osc1_unison_spread",
    "osc2_waveform",
    "osc2_freq",
    "osc2_detune",
    "osc2_phase",
    "osc2_gain",
    "osc2_octave",
    "osc2_unison_voices",
    "osc2_unison_detune",
    "osc2_unison_blend",
    "osc2_unison_volume",
    "osc2_unison_spread",
    "osc3_waveform",
    "osc3_freq",
    "osc3_detune",
    "osc3_phase",
    "osc3_gain",
    "osc3_octave",
    "osc3_unison_voices",
    "osc3_unison_detune",
    "osc3_unison_blend",
    "osc3_unison_volume",
    "osc3_unison_spread",
    "filter_mode",
    "filter_cutoff",
    "filter_resonance",
    "filter_drive",
    "filter_env_amount",
    "attack",
    "decay",
    "sustain",
    "release",
    "fenv_attack",
    "fenv_decay",
    "fenv_sustain",
    "fenv_release",
    "fx_dist_on",
    "fx_dist_drive",
    "fx_dist_mix",
    "fx_fl_on",
    "fx_fl_rate",
    "fx_fl_depth",
    "fx_fl_fb",
    "fx_fl_mix",
    "fx_ch_on",
    "fx_ch_rate",
    "fx_ch_depth",
    "fx_ch_mix",
    "fx_dly_on",
    "fx_dly_time",
    "fx_dly_fb",
    "fx_dly_mix",
    "fx_dly_pingpong",
    "fx_rev_on",
    "fx_rev_size",
    "fx_rev_damp",
    "fx_rev_mix",
];

fn gesture_trace(params: &SineParams, events: &[RawParamEvent]) -> Vec<(String, f32)> {
    assert_eq!(events.len(), 67 * 3);
    let ids = params.param_map();
    events
        .as_chunks::<3>()
        .0
        .iter()
        .map(|gesture| {
            let (
                RawParamEvent::BeginSetParameter(begin),
                RawParamEvent::SetParameterNormalized(set, normalized),
                RawParamEvent::EndSetParameter(end),
            ) = (&gesture[0], &gesture[1], &gesture[2])
            else {
                panic!("unbalanced preset gesture");
            };
            assert_eq!(begin, set);
            assert_eq!(set, end);
            let (id, _, _) = ids.iter().find(|(_, pointer, _)| pointer == set).unwrap();
            (id.clone(), *normalized)
        })
        .collect()
}

#[test]
fn preset_application_keeps_historical_host_gesture_order() {
    let params = SineParams::default();
    for text in [
        include_str!("../../tests/fixtures/preset-v2-pluck.json"),
        include_str!("../../tests/fixtures/preset-v1-bass.json"),
        include_str!("../../tests/fixtures/preset-unversioned-bass.json"),
    ] {
        let data: PresetData = serde_json::from_str(text).unwrap();
        let mut events = Vec::new();
        data.apply(&params, &mut |event| events.push(event))
            .unwrap();
        let trace = gesture_trace(&params, &events);
        assert_eq!(
            trace.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            PRESET_HOST_ORDER
        );
    }
}

#[test]
fn queued_preset_writes_match_direct_application_order_and_values() {
    let params = SineParams::default();
    for text in [
        include_str!("../../tests/fixtures/preset-v2-pluck.json"),
        include_str!("../../tests/fixtures/preset-v1-bass.json"),
        include_str!("../../tests/fixtures/preset-unversioned-bass.json"),
    ] {
        let data: PresetData = serde_json::from_str(text).unwrap();
        let mut direct = Vec::new();
        data.apply(&params, &mut |event| direct.push(event))
            .unwrap();
        let mut queued = Vec::new();
        for write in data.writes(&params).unwrap() {
            write
                .emit(&params, &mut |event| queued.push(event))
                .unwrap();
        }
        // Previously the queued path iterated an alphabetical JSON map while
        // direct preset loads emitted oscillator/filter/envelope order.
        assert_eq!(
            gesture_trace(&params, &queued),
            gesture_trace(&params, &direct)
        );
    }
}

#[test]
fn nondefault_capture_preserves_every_flat_field_and_reads_values_not_smoothers() {
    use crate::{FilterMode, Waveform};
    use nice_plug::prelude::{EnumParam, FloatParam, FloatRange, IntParam, IntRange};

    let mut expected: PresetData =
        serde_json::from_str(include_str!("../../tests/fixtures/preset-v2-pluck.json")).unwrap();
    expected.name.clear();
    let mut params = SineParams::default();
    // Set the public parameters' initial atomic values. Independently list the
    // DTO/host mapping so a wrong catalog or adapter entry cannot define both
    // sides of the assertion. A different smoother value detects accidental
    // migration from effective atomics to DSP smoother state.
    macro_rules! floats {
        ($($group:ident.$param:ident => $field:ident),+ $(,)?) => {
            $(params.$group.$param = FloatParam::new(
                "fixture",
                expected.$field,
                FloatRange::Linear { min: -20_000.0, max: 20_000.0 },
            );
            params.$group.$param.smoothed.reset(-1234.0);)+
        };
    }
    floats! {
        osc1.frequency => frequency1,
        osc1.detune => detune1,
        osc1.phase => phase1,
        osc1.gain => gain1,
        osc1.unison_detune => unison_detune1,
        osc1.unison_blend => unison_blend1,
        osc1.unison_volume => unison_volume1,
        osc2.frequency => frequency2,
        osc2.detune => detune2,
        osc2.phase => phase2,
        osc2.gain => gain2,
        osc2.unison_detune => unison_detune2,
        osc2.unison_blend => unison_blend2,
        osc2.unison_volume => unison_volume2,
        osc3.frequency => frequency3,
        osc3.detune => detune3,
        osc3.phase => phase3,
        osc3.gain => gain3,
        osc3.unison_detune => unison_detune3,
        osc3.unison_blend => unison_blend3,
        osc3.unison_volume => unison_volume3,
        filter.cutoff => filter_cutoff,
        filter.resonance => filter_resonance,
        filter.drive => filter_drive,
        filter.env_amount => filter_env_amount,
        adsr.attack => attack,
        adsr.decay => decay,
        adsr.sustain => sustain,
        adsr.release => release,
        filter_env.attack => filter_attack,
        filter_env.decay => filter_decay,
        filter_env.sustain => filter_sustain,
        filter_env.release => filter_release,
    }
    macro_rules! integers {
        ($($group:ident.$param:ident => $field:ident),+ $(,)?) => {
            $(params.$group.$param = IntParam::new(
                "fixture", expected.$field, IntRange::Linear { min: -100, max: 100 },
            );)+
        };
    }
    integers! {
        osc1.octave => octave1,
        osc1.unison_voices => unison_voices1,
        osc2.octave => octave2,
        osc2.unison_voices => unison_voices2,
        osc3.octave => octave3,
        osc3.unison_voices => unison_voices3,
    }
    let waveform = |name: &str| match name {
        "sine" => Waveform::Sine,
        "square" => Waveform::Square,
        "triangle" => Waveform::Triangle,
        "sawtooth" => Waveform::Sawtooth,
        _ => panic!("invalid fixture waveform"),
    };
    params.osc1.waveform = EnumParam::new("fixture", waveform(&expected.waveform1));
    params.osc2.waveform = EnumParam::new("fixture", waveform(&expected.waveform2));
    params.osc3.waveform = EnumParam::new("fixture", waveform(&expected.waveform3));
    params.filter.mode = EnumParam::new(
        "fixture",
        match expected.filter_mode.as_str() {
            "lowpass" => FilterMode::LowPass,
            "highpass" => FilterMode::HighPass,
            "bandpass" => FilterMode::BandPass,
            "notch" => FilterMode::Notch,
            _ => panic!("invalid fixture filter mode"),
        },
    );
    assert_eq!(
        serde_json::to_value(PresetData::capture(&params)).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}

#[test]
fn preset_enum_aliases_use_the_same_validated_values_as_individual_writes() {
    use crate::{FilterMode, Waveform};
    use nice_plug::prelude::Param;

    let params = SineParams::default();
    for (alias, waveform) in [
        (" sine ", Waveform::Sine),
        ("SIN", Waveform::Sine),
        ("square", Waveform::Square),
        ("sqr", Waveform::Square),
        ("triangle", Waveform::Triangle),
        ("TRI", Waveform::Triangle),
        ("sawtooth", Waveform::Sawtooth),
        (" saw ", Waveform::Sawtooth),
    ] {
        let mut data = PresetData::capture(&params);
        data.waveform1 = alias.into();
        data.waveform2 = alias.into();
        data.waveform3 = alias.into();
        let mut events = Vec::new();
        data.apply(&params, &mut |event| events.push(event))
            .unwrap();
        let trace = gesture_trace(&params, &events);
        for (host_id, param) in [
            ("osc1_waveform", &params.osc1.waveform),
            ("osc2_waveform", &params.osc2.waveform),
            ("osc3_waveform", &params.osc3.waveform),
        ] {
            let (_, observed) = trace.iter().find(|(id, _)| id == host_id).unwrap();
            assert_eq!(*observed, param.preview_normalized(waveform), "{alias}");
        }
    }
    for (alias, mode) in [
        ("lowpass", FilterMode::LowPass),
        ("LP", FilterMode::LowPass),
        (" high-pass ", FilterMode::HighPass),
        ("hp", FilterMode::HighPass),
        ("band_pass", FilterMode::BandPass),
        ("BP", FilterMode::BandPass),
        ("Notch", FilterMode::Notch),
    ] {
        let mut data = PresetData::capture(&params);
        data.filter_mode = alias.into();
        let mut events = Vec::new();
        data.apply(&params, &mut |event| events.push(event))
            .unwrap();
        let trace = gesture_trace(&params, &events);
        let (_, observed) = trace.iter().find(|(id, _)| id == "filter_mode").unwrap();
        assert_eq!(
            *observed,
            params.filter.mode.preview_normalized(mode),
            "{alias}"
        );
    }
}
#[test]
fn saved_presets_round_trip_and_list_in_alphabetical_order() {
    let dir = TempDir::new();
    let p = SineParams::default();
    assert!(list_in(&dir.0.join("missing")).is_empty());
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
fn presets_without_effects_fields_load_bypassed_defaults() {
    let mut value = serde_json::to_value(PresetData::capture(&SineParams::default())).unwrap();
    let object = value.as_object_mut().unwrap();
    for name in PRESET_HOST_ORDER
        .iter()
        .filter(|name| name.starts_with("fx_"))
    {
        object.remove(*name);
    }
    let loaded: PresetData = serde_json::from_value(value).unwrap();
    assert_eq!(
        serde_json::to_value(loaded).unwrap(),
        serde_json::to_value(PresetData::capture(&SineParams::default())).unwrap()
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

#[test]
fn legacy_preset_without_metadata_loads_with_defaults() {
    let data: PresetData =
        serde_json::from_str(include_str!("../../tests/fixtures/preset-v1-bass.json")).unwrap();
    assert!(data.tags.is_empty());
    assert_eq!(data.category, "");
    assert!(!data.favorite);
    assert_eq!(data.provenance, PresetProvenance::User);
}

#[test]
fn metadata_round_trips_through_save_and_load() {
    let dir = TempDir::new();
    let mut data = PresetData::capture(&SineParams::default());
    data.name = "Meta".into();
    data.tags = vec!["bass".into(), "dark".into()];
    data.category = "Bass".into();
    data.favorite = true;
    data.provenance = PresetProvenance::AiGenerated;
    save_snapshot_in(&dir.0, &data).unwrap();

    let loaded = load_in(&dir.0, "Meta").unwrap();
    assert_eq!(loaded.tags, vec!["bass", "dark"]);
    assert_eq!(loaded.category, "Bass");
    assert!(loaded.favorite);
    assert_eq!(loaded.provenance, PresetProvenance::AiGenerated);

    let entries = list_entries_in(&dir.0);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "Meta");
    assert_eq!(entries[0].tags, vec!["bass", "dark"]);
    assert_eq!(entries[0].category, "Bass");
    assert!(entries[0].favorite);
    assert_eq!(entries[0].provenance, PresetProvenance::AiGenerated);
}

#[test]
fn browser_entries_merge_factory_and_user_and_filter() {
    let dir = TempDir::new();
    let mut data = PresetData::capture(&SineParams::default());
    data.name = "My Bass".into();
    data.tags = vec!["bass".into()];
    data.category = "Bass".into();
    data.provenance = PresetProvenance::User;
    save_snapshot_in(&dir.0, &data).unwrap();

    let entries = list_browser_entries_in(&dir.0);
    assert!(
        entries
            .iter()
            .any(|e| e.name == "My Bass" && e.provenance == PresetProvenance::User)
    );
    assert!(entries.iter().any(|e| e.is_factory()));

    let bass: Vec<_> = entries
        .iter()
        .filter(|e| e.matches_query("bass"))
        .cloned()
        .collect();
    assert!(bass.iter().any(|e| e.name == "My Bass"));
    assert!(bass.iter().all(|e| e.matches_query("BASS")));

    let factory_only: Vec<_> = entries.iter().filter(|e| e.is_factory()).cloned().collect();
    assert!(!factory_only.is_empty());
    assert!(factory_only.iter().all(|e| e.path.is_none()));
}

#[test]
fn user_favorite_toggle_persists_in_file() {
    let dir = TempDir::new();
    let mut data = PresetData::capture(&SineParams::default());
    data.name = "FavMe".into();
    save_snapshot_in(&dir.0, &data).unwrap();

    let entry = list_entries_in(&dir.0).pop().unwrap();
    assert!(!entry.favorite);
    set_favorite_in(&dir.0, &entry, true).unwrap();
    let updated = list_entries_in(&dir.0).pop().unwrap();
    assert!(updated.favorite);

    set_favorite_in(&dir.0, &updated, false).unwrap();
    let updated2 = list_entries_in(&dir.0).pop().unwrap();
    assert!(!updated2.favorite);
}

#[test]
fn factory_favorite_toggle_persists_in_store() {
    let dir = TempDir::new();
    let factory = factory_entries();
    assert!(!factory.is_empty());
    let (entry, _) = factory[0].clone();
    assert!(entry.is_factory());

    set_favorite_in(&dir.0, &entry, true).unwrap();
    let entries = list_browser_entries_in(&dir.0);
    let fav = entries.iter().find(|e| e.name == entry.name).unwrap();
    assert!(fav.favorite);

    set_favorite_in(&dir.0, &entry, false).unwrap();
    let entries = list_browser_entries_in(&dir.0);
    let fav = entries.iter().find(|e| e.name == entry.name).unwrap();
    assert!(!fav.favorite);
}

#[test]
fn factory_presets_load_and_validate() {
    let dir = TempDir::new();
    let factory = factory_entries();
    assert!(factory.len() >= 3);
    for (entry, data) in &factory {
        assert_eq!(entry.provenance, PresetProvenance::Factory);
        assert!(entry.path.is_none());
        data.writes(&SineParams::default()).unwrap();
        let loaded = load_entry(entry, &dir.0).unwrap();
        loaded.writes(&SineParams::default()).unwrap();
        assert_eq!(loaded.name, data.name);
    }
}

#[test]
fn save_with_meta_preserves_existing_favorite() {
    let dir = TempDir::new();
    let params = SineParams::default();
    save_with_meta_in(
        &dir.0,
        &params,
        "KeepFav",
        vec!["pad".into()],
        "Pad".into(),
        PresetProvenance::User,
    )
    .unwrap();
    let entry = list_entries_in(&dir.0).pop().unwrap();
    set_favorite_in(&dir.0, &entry, true).unwrap();

    // Save again (overwrite) - favorite should be preserved.
    save_with_meta_in(
        &dir.0,
        &params,
        "KeepFav",
        vec!["pad".into(), "warm".into()],
        "Pad".into(),
        PresetProvenance::AiGenerated,
    )
    .unwrap();
    let loaded = load_in(&dir.0, "KeepFav").unwrap();
    assert!(loaded.favorite);
    assert_eq!(loaded.tags, vec!["pad", "warm"]);
    assert_eq!(loaded.provenance, PresetProvenance::AiGenerated);
}

#[test]
fn preset_entry_matches_query_across_fields() {
    let entry = PresetEntry {
        name: "Warm Pad".into(),
        tags: vec!["ambient".into(), "slow".into()],
        category: "Pad".into(),
        favorite: false,
        provenance: PresetProvenance::User,
        path: None,
        id: "Warm Pad".into(),
    };
    assert!(entry.matches_query("warm"));
    assert!(entry.matches_query("ambient"));
    assert!(entry.matches_query("pad"));
    assert!(entry.matches_query("  PAD  "));
    assert!(!entry.matches_query("bass"));
    assert!(entry.matches_query(""));
}
