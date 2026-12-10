use super::*;
use crate::jobs::JobOwner;
use crate::tests::support::TempDir;

#[test]
fn tool_parameter_metadata_matches_saved_names_and_host_ranges() {
    use nice_plug::prelude::Param;
    use std::collections::BTreeSet;

    let fixture: Value =
        serde_json::from_str(include_str!("../../tests/fixtures/preset-v2-pluck.json")).unwrap();
    let expected_names: BTreeSet<_> = fixture
        .as_object()
        .unwrap()
        .keys()
        .filter(|name| !["name", "schema_version"].contains(&name.as_str()))
        .map(String::as_str)
        .collect();
    // The v2 fixture predates the effects parameters, so it covers the original
    // fields while the advertised enum must also contain the fx_* controls.
    assert_eq!(expected_names.len(), 43);
    let schema = tool_schema();
    let function = &schema[1]["function"];
    let parameter_names = function["parameters"]["properties"]["parameter"]["enum"]
        .as_array()
        .unwrap();
    assert_eq!(parameter_names.len(), 63);
    let advertised_names: BTreeSet<_> = parameter_names
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert!(expected_names.is_subset(&advertised_names));

    let description = function["description"].as_str().unwrap();
    for name in advertised_names {
        assert!(
            description
                .lines()
                .any(|line| line.starts_with(&format!("  {name} ("))),
            "missing metadata for {name}"
        );
    }
    let params = SineParams::default();
    let gain_range = format!(
        "gain1 ({}..{} linear gain)",
        params.osc1.gain.preview_plain(0.0),
        params.osc1.gain.preview_plain(1.0),
    );
    assert!(description.contains(&gain_range));
    assert!(description.contains("waveform1 (sine|square|triangle|sawtooth)"));
    assert!(description.contains("filter_mode (lowpass|highpass|bandpass|notch)"));
    assert!(description.contains("fx_rev_on (off|on)"));
    assert!(description.contains("aliases: sin=sine"));
    assert!(description.contains("hp=highpass"));
    assert_eq!(
        function["parameters"]["properties"]["value"]["type"],
        "string"
    );
}

#[test]
fn malformed_arguments_and_missing_names_have_no_side_effects() {
    let params = SineParams::default();
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let (mut proxy, events) = crate::ai::tests::proxy();
    let dir = TempDir::new();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut executor = ToolExecutor::new(&params, &ticket, CommandTarget::Chat);
    executor.presets_dir = Some(dir.0.clone());
    for (name, args) in [
        ("save_preset", json!({})),
        ("save_preset", json!({"name":null})),
        ("save_preset", json!({"name":"a".repeat(513)})),
        ("save_preset", json!({"name":" "})),
        ("load_preset", json!({})),
        ("get_state", json!([])),
        ("set_parameter", json!({"parameter":"attack","value":"NaN"})),
        (
            "set_parameter",
            json!({"parameter":"waveform3","value":"unknown"}),
        ),
        (
            "set_parameter",
            json!({"parameter":"attack","value":0.1,"typo":true}),
        ),
    ] {
        assert_eq!(
            runtime.block_on(executor.dispatch(&mut proxy, name, &args))["status"],
            "failed"
        );
    }
    for raw in [json!("{"), json!(""), json!("null"), json!([]), json!(null)] {
        assert!(parse_arguments(&raw).is_err());
    }
    assert!(events.0.lock().unwrap().is_empty());
    assert!(std::fs::read_dir(&dir.0).unwrap().next().is_none());
}

#[test]
fn stale_closed_expired_and_invalid_batches_emit_nothing() {
    let params = SineParams::default();
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let write = ParameterWrite::new(&params, "attack", &json!(0.2)).unwrap();
    let (request, receiver) = CommandRequest::new(&ticket, vec![write.clone()]);
    owner.cancel();
    request.execute(&params, |_| panic!("stale gesture"));
    assert_eq!(receiver.blocking_recv().unwrap(), CommandOutcome::Cancelled);

    let ticket = owner.start(None);
    let (request, receiver) = CommandRequest::new(&ticket, vec![write.clone()]);
    drop(receiver);
    request.execute(&params, |_| panic!("late timed-out gesture"));

    let (mut request, receiver) = CommandRequest::new(&ticket, vec![write.clone()]);
    Arc::get_mut(&mut request).unwrap().deadline = Instant::now();
    request.execute(&params, |_| panic!("expired gesture"));
    assert!(matches!(
        receiver.blocking_recv().unwrap(),
        CommandOutcome::TimedOut(_)
    ));

    let (mut request, receiver) = CommandRequest::new(&ticket, vec![write.clone(), write]);
    let request_mut = Arc::get_mut(&mut request).unwrap();
    request_mut.writes[1] = request_mut.writes[1]
        .clone()
        .with_raw_value_for_test(json!("NaN"));
    request.execute(&params, |_| panic!("partial invalid batch"));
    assert!(matches!(
        receiver.blocking_recv().unwrap(),
        CommandOutcome::Failed(_)
    ));

    let (request, receiver) = CommandRequest::new(&ticket, vec![]);
    drop(owner);
    request.execute(&params, |_| panic!("closed editor gesture"));
    assert_eq!(receiver.blocking_recv().unwrap(), CommandOutcome::Cancelled);
}

#[test]
fn queue_acknowledgement_does_not_claim_application() {
    let params = SineParams::default();
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let write = ParameterWrite::new(&params, "attack", &json!(0.2)).unwrap();
    let (request, receiver) = CommandRequest::new(&ticket, vec![write.clone()]);
    let mut events = Vec::new();
    request.execute(&params, |event| events.push(event));
    assert_eq!(receiver.blocking_recv().unwrap(), CommandOutcome::Queued);
    assert_eq!(events.len(), 3);
    assert!(!write.is_applied(&params));
}

#[test]
fn delivery_failure_is_visible_and_emits_no_gesture() {
    let params = SineParams::default();
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let mut proxy = ContextProxy {
        current: Entity::root(),
        event_proxy: None,
    };
    let result = tokio::runtime::Runtime::new().unwrap().block_on(
        ToolExecutor::new(&params, &ticket, CommandTarget::Chat).dispatch(
            &mut proxy,
            "set_parameter",
            &json!({"parameter":"attack","value":0.2}),
        ),
    );
    assert_eq!(result["status"], "failed");
    assert!(result["error"].as_str().unwrap().contains("delivery"));
}

#[test]
fn queued_unobserved_write_times_out_and_blocks_read_and_save() {
    let params = Arc::new(SineParams::default());
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let (mut proxy, _) = crate::ai::tests::executing_proxy(params.clone());
    let dir = TempDir::new();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut executor = ToolExecutor::new(&params, &ticket, CommandTarget::Chat);
    executor.presets_dir = Some(dir.0.clone());
    let result = runtime.block_on(executor.dispatch(
        &mut proxy,
        "set_parameter",
        &json!({"parameter":"attack","value":0.2}),
    ));
    assert_eq!(result["status"], "timed_out");
    assert!(result["error"].as_str().unwrap().contains("queued"));
    assert_eq!(
        runtime.block_on(executor.dispatch(&mut proxy, "get_state", &json!({})))["status"],
        "failed"
    );
    assert_eq!(
        runtime.block_on(executor.dispatch(&mut proxy, "save_preset", &json!({"name":"stale"})))["status"],
        "failed"
    );
    assert_eq!(
        runtime.block_on(executor.dispatch(&mut proxy, "list_presets", &json!({})))["presets"],
        json!([])
    );
    assert!(std::fs::read_dir(&dir.0).unwrap().next().is_none());
}

#[test]
fn delayed_nondefault_write_is_observed_before_read_and_disk_save() {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    let params = Arc::new(SineParams::default());
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let dir = TempDir::new();
    // This injected host observation exists only in the test build. Live code
    // continues to read SineParams atomics and has no second parameter store.
    let observed_attack = Arc::new(AtomicU32::new(0.01_f32.to_bits()));
    let observed_once = Arc::new(AtomicBool::new(false));
    let (waiting_tx, waiting_rx) = std::sync::mpsc::channel();
    let (finished_tx, finished_rx) = std::sync::mpsc::channel();
    let base = preset::PresetData::capture(&params);
    std::thread::scope(|scope| {
        let observed_attack_worker = observed_attack.clone();
        let worker = scope.spawn(|| {
            let (mut proxy, _) = crate::ai::tests::executing_proxy(params.clone());
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let mut executor = ToolExecutor::new(&params, &ticket, CommandTarget::Chat);
            executor.presets_dir = Some(dir.0.clone());
            executor.observe = Some(Arc::new(move || {
                let mut snapshot = base.clone();
                snapshot.attack = f32::from_bits(observed_attack_worker.load(Ordering::Acquire));
                if !observed_once.swap(true, Ordering::AcqRel) {
                    waiting_tx.send(()).unwrap();
                }
                snapshot
            }));
            let applied = runtime.block_on(executor.dispatch(
                &mut proxy,
                "set_parameter",
                &json!({"parameter":"attack","value":0.2}),
            ));
            assert_eq!(applied["status"], "applied");
            let state = runtime.block_on(executor.dispatch(&mut proxy, "get_state", &json!({})));
            assert_eq!(state["attack"], json!(0.2_f32));
            let saved = runtime.block_on(executor.dispatch(
                &mut proxy,
                "save_preset",
                &json!({"name":"observed"}),
            ));
            assert_eq!(saved["status"], "saved");
            finished_tx.send(()).unwrap();
        });
        // The UI has acknowledged queueing and readback still sees the old
        // value. No dependent get/save has run at this deterministic boundary.
        waiting_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(finished_rx.try_recv().is_err());
        assert!(!dir.0.join("observed.json").exists());
        observed_attack.store(0.2_f32.to_bits(), Ordering::Release);
        finished_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        worker.join().unwrap();
    });
    let saved = preset::load_in(&dir.0, "observed").unwrap();
    assert_eq!(saved.attack, 0.2);
}

#[test]
fn pending_work_has_bounded_deadlines_and_can_be_cancelled() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let result = runtime.block_on(bounded(
        &ticket,
        Duration::from_millis(20),
        std::future::pending::<()>(),
    ));
    assert!(matches!(result, Err(CommandOutcome::TimedOut(_))));
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let future = scope.spawn(|| {
            runtime.block_on(bounded(&ticket, Duration::from_secs(1), async {
                started_tx.send(()).unwrap();
                std::future::pending::<()>().await;
            }))
        });
        started_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        owner.cancel();
        assert_eq!(future.join().unwrap(), Err(CommandOutcome::Cancelled));
    });
}

#[test]
fn oversized_historical_preset_load_is_rejected_without_gestures_or_writes() {
    use std::io::Write;
    let dir = TempDir::new();
    let path = dir.0.join("oversized.json");
    let historical = include_bytes!("../../tests/fixtures/preset-v1-bass.json");
    let mut file = std::fs::File::create(&path).unwrap();
    file.write_all(historical).unwrap();
    // Sparse growth tests the bound without allocating a giant JSON fixture.
    file.set_len((preset::MAX_PRESET_BYTES + 1) as u64).unwrap();
    drop(file);
    let params = SineParams::default();
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let (mut proxy, events) = crate::ai::tests::proxy();
    let mut executor = ToolExecutor::new(&params, &ticket, CommandTarget::Chat);
    executor.presets_dir = Some(dir.0.clone());
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(executor.dispatch(&mut proxy, "load_preset", &json!({"name":"oversized"})));
    assert_eq!(result["status"], "failed");
    assert!(
        result["error"]
            .as_str()
            .unwrap()
            .contains("exceeds the 1 MiB input limit")
    );
    assert!(events.0.lock().unwrap().is_empty());
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    assert_eq!(
        std::fs::metadata(&path).unwrap().len(),
        (preset::MAX_PRESET_BYTES + 1) as u64
    );
    let mut prefix = vec![0; historical.len()];
    std::io::Read::read_exact(&mut std::fs::File::open(&path).unwrap(), &mut prefix).unwrap();
    assert_eq!(prefix, historical);
}

#[test]
fn cancelled_commands_emit_no_status_or_parameter_gestures() {
    let params = SineParams::default();
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    assert_eq!(
        runtime.block_on(bounded(&ticket, Duration::from_secs(1), async {
            owner.cancel()
        })),
        Err(CommandOutcome::Cancelled)
    );
    let (mut proxy, events) = crate::ai::tests::proxy();
    CommandTarget::Chat.log(&mut proxy, &ticket, "obsolete".into());
    assert_eq!(
        runtime.block_on(apply_writes(
            &mut proxy,
            &params,
            vec![],
            &ticket,
            CommandTarget::Chat
        )),
        CommandOutcome::Cancelled
    );
    let mut executor = ToolExecutor::new(&params, &ticket, CommandTarget::Chat);
    assert_eq!(
        runtime.block_on(executor.dispatch(&mut proxy, "get_state", &json!({})))["status"],
        "cancelled"
    );
    assert!(events.0.lock().unwrap().is_empty());
}

#[test]
fn rejected_commands_ignore_duplicate_delivery() {
    let mut owner = JobOwner::default();
    let (request, reply) = CommandRequest::new(&owner.start(None), vec![]);
    request.reject();
    request.reject();
    request.execute(&SineParams::default(), |_| panic!("rejected gesture"));
    assert_eq!(reply.blocking_recv().unwrap(), CommandOutcome::Cancelled);
}

#[test]
fn preset_tools_save_and_reapply_the_current_host_patch() {
    let params = Arc::new(SineParams::default());
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (mut proxy, _) = crate::ai::tests::executing_proxy(params.clone());
    let mut executor = ToolExecutor::new(&params, &ticket, CommandTarget::Chat);
    let dir = TempDir::new();
    executor.presets_dir = Some(dir.0.clone());
    let name = json!({"name":"Init"});
    assert_eq!(
        runtime.block_on(executor.dispatch(&mut proxy, "save_preset", &name))["status"],
        "saved"
    );
    assert_eq!(
        runtime.block_on(executor.dispatch(&mut proxy, "load_preset", &name))["status"],
        "applied"
    );
    let state = runtime.block_on(executor.dispatch(&mut proxy, "get_state", &json!({})));
    assert_eq!(state, bridge::read_state(&params));
    let mut proxy = ContextProxy {
        current: Entity::root(),
        event_proxy: None,
    };
    assert_eq!(
        runtime.block_on(executor.dispatch(&mut proxy, "load_preset", &name))["status"],
        "failed"
    );
}

#[test]
fn locked_parameter_is_skipped_and_reports_diff() {
    let params = Arc::new(SineParams::default());
    let mut owner = JobOwner::default();
    let ticket = owner.start(None);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (mut proxy, events) = crate::ai::tests::executing_proxy(params.clone());
    let before = bridge::read_state(&params);
    let mut executor = ToolExecutor::new(&params, &ticket, CommandTarget::Chat)
        .with_locked(["filter_cutoff".to_string()]);

    let result = runtime.block_on(executor.dispatch(
        &mut proxy,
        "set_parameter",
        &json!({"parameter":"filter_cutoff","value":1200.0}),
    ));
    assert_eq!(result["status"], "failed");
    assert_eq!(result["parameter"], "filter_cutoff");
    // No parameter gesture emitted (lock is reported as a tool log only).
    assert!(
        events
            .0
            .lock()
            .unwrap()
            .iter()
            .all(|e| !format!("{:?}", e).contains("RawParamEvent"))
    );
    // Value unchanged.
    let state = bridge::read_state(&params);
    assert_eq!(state["filter_cutoff"], before["filter_cutoff"]);
}

#[test]
fn diff_explains_direction() {
    use crate::parameter_access::ParameterValue as V;
    let why = super::explain_change("filter_cutoff", V::Float(800.0), V::Float(1200.0));
    assert!(why.contains("brighter"));
    let why = super::explain_change("attack", V::Float(0.5), V::Float(0.01));
    assert!(why.contains("snappier"));
    let line = super::diff_line("filter_cutoff", V::Float(800.0), V::Float(1200.0));
    assert!(line.contains("filter_cutoff: 800 -> 1200"));
}
