use super::{bridge, preset::PresetData, tools};
use crate::SineParams;
use nice_plug::prelude::Param;
use serde_json::json;
use vizia_plug::vizia::prelude::GenerationalId;
use vizia_plug::widgets::RawParamEvent;

fn normalized(events: &[RawParamEvent]) -> f32 {
    assert_eq!(events.len(), 3);
    let RawParamEvent::BeginSetParameter(begin) = events[0] else {
        panic!("missing begin");
    };
    let RawParamEvent::SetParameterNormalized(set, value) = events[1] else {
        panic!("missing set");
    };
    let RawParamEvent::EndSetParameter(end) = events[2] else {
        panic!("missing end");
    };
    assert_eq!(begin, set);
    assert_eq!(set, end);
    assert!(value.is_finite() && (0.0..=1.0).contains(&value));
    value
}
#[test]
fn every_preset_parameter_resolves_to_one_distinct_host_gesture() {
    let p = SineParams::default();
    let state = bridge::read_state(&p);
    let mut pointers = std::collections::HashSet::new();
    for (name, value) in state.as_object().unwrap() {
        if [
            "name",
            "schema_version",
            "tags",
            "category",
            "favorite",
            "provenance",
        ]
        .contains(&name.as_str())
        {
            continue;
        }
        let mut events = vec![];
        bridge::apply_write(&p, name, value, &mut |e| events.push(e)).unwrap();
        normalized(&events);
        if let RawParamEvent::BeginSetParameter(ptr) = events[0] {
            pointers.insert(format!("{ptr:?}"));
        }
    }
    assert_eq!(pointers.len(), crate::parameter_access::CATALOG.len());
}
#[test]
fn frequency_writes_parse_numeric_strings_and_clamp_to_host_limits() {
    let p = SineParams::default();
    for (value, expected) in [
        (json!(" 880 "), p.osc1.frequency.preview_normalized(880.0)),
        (json!(-100.0), 0.0),
        (json!(999999.0), 1.0),
    ] {
        let mut events = vec![];
        bridge::apply_write(&p, "frequency1", &value, &mut |e| events.push(e)).unwrap();
        assert!((normalized(&events) - expected).abs() < 1e-6);
    }
}
#[test]
fn invalid_tool_writes_emit_no_partial_gesture() {
    let p = SineParams::default();
    for (name, value) in [
        ("unknown", json!(1)),
        ("frequency1", json!(null)),
        ("octave1", json!("oops")),
        ("waveform1", json!(42)),
        ("filter_mode", json!([])),
    ] {
        let mut events = vec![];
        assert!(bridge::apply_write(&p, name, &value, &mut |e| events.push(e)).is_err());
        assert!(events.is_empty());
    }
}
#[test]
fn enum_aliases_and_canonical_ids_roundtrip() {
    use crate::{FilterMode, Waveform};
    for wave in [
        Waveform::Sine,
        Waveform::Square,
        Waveform::Triangle,
        Waveform::Sawtooth,
    ] {
        assert_eq!(bridge::id_to_wave(bridge::wave_to_id(wave)), wave);
    }
    assert_eq!(bridge::id_to_wave(" SAW "), Waveform::Sawtooth);
    for mode in [
        FilterMode::LowPass,
        FilterMode::HighPass,
        FilterMode::BandPass,
        FilterMode::Notch,
    ] {
        assert_eq!(bridge::id_to_mode(bridge::mode_to_id(mode)), mode);
    }
    assert_eq!(bridge::id_to_mode(" High-Pass "), FilterMode::HighPass);
}
#[test]
fn preset_apply_matches_individual_bridge_writes() {
    let p = SineParams::default();
    let mut preset = PresetData::capture(&p);
    preset.frequency1 = 1234.0;
    preset.waveform2 = "triangle".into();
    preset.filter_env_amount = -3.0;
    let mut all = vec![];
    preset.apply(&p, &mut |e| all.push(e)).unwrap();
    assert_eq!(all.len(), crate::parameter_access::CATALOG.len() * 3);
    for events in all.chunks(3) {
        normalized(events);
    }
    let state = serde_json::to_value(preset).unwrap();
    for (name, value) in state.as_object().unwrap() {
        if [
            "name",
            "schema_version",
            "tags",
            "category",
            "favorite",
            "provenance",
        ]
        .contains(&name.as_str())
        {
            continue;
        }
        let mut single = vec![];
        bridge::apply_write(&p, name, value, &mut |e| single.push(e)).unwrap();
        let RawParamEvent::BeginSetParameter(ptr) = single[0] else {
            unreachable!()
        };
        let found = all
            .chunks(3)
            .find(|e| matches!(e[0], RawParamEvent::BeginSetParameter(p) if p == ptr))
            .unwrap();
        assert_eq!(normalized(found), normalized(&single), "{name}");
    }
}
#[test]
fn tool_schema_exposes_expected_tools_and_required_arguments() {
    let schema = tools::tool_schema();
    let tools = schema.as_array().unwrap();
    let names: Vec<_> = tools
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "get_state",
            "set_parameter",
            "save_preset",
            "load_preset",
            "list_presets"
        ]
    );
    assert_eq!(
        tools[1]["function"]["parameters"]["required"],
        json!(["parameter", "value"])
    );
    for t in tools {
        assert_eq!(t["type"], "function");
        assert_eq!(t["function"]["parameters"]["type"], "object");
    }
}

#[derive(Clone, Default)]
pub(crate) struct CapturedEvents(
    pub std::sync::Arc<std::sync::Mutex<Vec<vizia_plug::vizia::prelude::Event>>>,
);
impl vizia_plug::vizia::context::EventProxy for CapturedEvents {
    fn send(&self, event: vizia_plug::vizia::prelude::Event) -> Result<(), ()> {
        self.0.lock().unwrap().push(event);
        Ok(())
    }
    fn make_clone(&self) -> Box<dyn vizia_plug::vizia::context::EventProxy> {
        Box::new(self.clone())
    }
}
pub(crate) fn proxy() -> (vizia_plug::vizia::prelude::ContextProxy, CapturedEvents) {
    let events = CapturedEvents::default();
    (
        vizia_plug::vizia::prelude::ContextProxy {
            current: vizia_plug::vizia::prelude::Entity::root(),
            event_proxy: Some(Box::new(events.clone())),
        },
        events,
    )
}

#[test]
fn numeric_invalid_values_and_unknown_enums_never_emit() {
    let params = SineParams::default();
    for (name, value) in [
        ("frequency1", json!("NaN")),
        ("gain2", json!("inf")),
        ("release", json!(1e100)),
        ("octave1", json!(2147483648_i64)),
        ("octave1", json!(-2147483649_i64)),
        ("unison_voices2", json!(1e100)),
        ("waveform1", json!("banana")),
        ("filter_mode", json!("unknown")),
    ] {
        let mut events = Vec::new();
        assert!(
            bridge::apply_write(&params, name, &value, &mut |event| events.push(event)).is_err()
        );
        assert!(events.is_empty(), "{name}: {value}");
    }
}

#[test]
fn octave_writes_round_numeric_ties_away_from_zero_and_reject_fractional_strings() {
    let params = SineParams::default();
    for (value, expected) in [(json!(1.5), 2), (json!(-1.5), -2), (json!(" 3 "), 3)] {
        let mut events = Vec::new();
        bridge::apply_write(&params, "octave1", &value, &mut |event| events.push(event)).unwrap();
        assert_eq!(
            normalized(&events),
            params.osc1.octave.preview_normalized(expected)
        );
    }
    assert!(bridge::apply_write(&params, "octave1", &json!("1.5"), &mut |_| {}).is_err());
}

#[test]
fn invalid_late_preset_field_prevents_all_gestures() {
    let params = SineParams::default();
    let mut data = PresetData::capture(&params);
    data.frequency1 = 800.0;
    data.filter_release = f32::NAN;
    let mut events = Vec::new();
    assert!(
        data.apply(&params, &mut |event| events.push(event))
            .is_err()
    );
    assert!(events.is_empty());
    data.filter_release = 1.0;
    data.waveform3 = "invalid".into();
    assert!(
        data.apply(&params, &mut |event| events.push(event))
            .is_err()
    );
    assert!(events.is_empty());
}

#[derive(Clone)]
pub(crate) struct ExecutingEvents {
    captured: CapturedEvents,
    params: std::sync::Arc<SineParams>,
}

impl vizia_plug::vizia::context::EventProxy for ExecutingEvents {
    fn send(&self, mut event: vizia_plug::vizia::prelude::Event) -> Result<(), ()> {
        let mut command = None;
        event.map(|event: &super::chat_ui::ChatEvent, _| {
            if let super::chat_ui::ChatEvent::Command(request) = event {
                command = Some(request.clone());
            }
        });
        event.map(|event: &crate::audio_copy::ui::AudioCopyEvent, _| {
            if let crate::audio_copy::ui::AudioCopyEvent::Command(request) = event {
                command = Some(request.clone());
            }
        });
        if let Some(request) = command {
            request.execute(&self.params, |raw| {
                self.captured.0.lock().unwrap().push(
                    vizia_plug::vizia::prelude::Event::new(raw)
                        .target(vizia_plug::vizia::prelude::Entity::root()),
                );
            });
        }
        self.captured.0.lock().unwrap().push(event);
        Ok(())
    }
    fn make_clone(&self) -> Box<dyn vizia_plug::vizia::context::EventProxy> {
        Box::new(self.clone())
    }
}

pub(crate) fn executing_proxy(
    params: std::sync::Arc<SineParams>,
) -> (vizia_plug::vizia::prelude::ContextProxy, CapturedEvents) {
    let captured = CapturedEvents::default();
    let proxy = ExecutingEvents {
        captured: captured.clone(),
        params,
    };
    (
        vizia_plug::vizia::prelude::ContextProxy {
            current: vizia_plug::vizia::prelude::Entity::root(),
            event_proxy: Some(Box::new(proxy)),
        },
        captured,
    )
}
