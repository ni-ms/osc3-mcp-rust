use super::*;
#[path = "../tests/support/mod.rs"]
pub(crate) mod support;

#[test]
fn velocity_zero_does_not_allocate_voice() {
    let mut synth = SineSynth::default();
    synth.handle_note_event(NoteEvent::NoteOn {
        timing: 0,
        voice_id: nice_plug::midi::VoiceID::Wildcard,
        channel: nice_plug::midi::Channel::Number(0),
        key: nice_plug::midi::Key::Number(69),
        velocity: 0.0,
    });
    assert!(synth.voices.iter().all(Voice::is_free));
}
#[test]
fn meter_tracks_audio_and_decays_on_silent_blocks() {
    let mut synth = support::synth(44100.0);
    let audio = support::render(&mut synth, 2048, vec![support::on(69, 0)]);
    let peak = audio[0].iter().map(|x| x.abs()).fold(0.0, f32::max);
    assert_eq!(synth.peak_meter.load(), peak);
    synth.reset();
    support::render(&mut synth, 128, vec![]);
    assert_eq!(synth.peak_meter.load(), peak * METER_DECAY);
}
#[test]
fn full_pool_steals_oldest_note() {
    let mut synth = SineSynth::default();
    for note in 40..56 {
        synth.handle_note_event(support::on(note, 0));
        support::render(&mut synth, 10, vec![]);
    }
    synth.handle_note_event(support::on(80, 0));
    // Releasing the new note must release the first slot, which held note 40.
    synth.voices[0].release_if_matches(80);
    for _ in 0..4500 {
        support::render(&mut synth, 10, vec![]);
    }
    assert!(synth.voices[0].is_free());
    assert!(synth.voices[1..].iter().all(|v| !v.is_free()));
}
#[test]
fn process_and_preview_do_not_allocate_on_audio_thread() {
    let mut synth = support::synth(48000.0);
    synth.audition_note.set(72);
    synth
        .preview
        .audition(Arc::new(vec![0.1; 4096]), 16000)
        .unwrap();
    let mut host = support::Host {
        events: (40..60).map(|n| support::on(n, 0)).collect(),
    };
    let mut channels = vec![vec![0.0; 1024]; 2];
    support::with_buffer(&mut channels, |buffer| {
        nice_assert_no_alloc::assert_no_alloc(|| {
            synth.process(
                buffer,
                &mut AuxiliaryBuffers {
                    inputs: &mut [],
                    outputs: &mut [],
                },
                &mut host,
            );
        });
    });
    assert!(channels[0].iter().any(|s| s.abs() > 0.01));
}

#[test]
fn fresh_thread_process_and_preview_replacement_do_not_allocate_or_deallocate() {
    let mut synth = support::synth(48000.0);
    let preview = synth.preview.clone();
    let first = Arc::new(vec![0.25; 65]);
    let retired = Arc::downgrade(&first);
    preview.audition(first, 48000).unwrap();

    fn callback(mut synth: SineSynth) -> (SineSynth, Vec<Vec<f32>>) {
        std::thread::spawn(move || {
            let mut channels = vec![vec![0.0; 64]; 2];
            let mut host = support::Host::default();
            support::with_buffer(&mut channels, |buffer| {
                nice_assert_no_alloc::assert_no_alloc(|| {
                    synth.process(
                        buffer,
                        &mut AuxiliaryBuffers {
                            inputs: &mut [],
                            outputs: &mut [],
                        },
                        &mut host,
                    );
                });
            });
            (synth, channels)
        })
        .join()
        .unwrap()
    }

    let (returned, first_audio) = callback(synth);
    synth = returned;
    assert_eq!(first_audio[0], vec![0.225; 64]);
    // Replace one sample before old EOF; transfer sole ownership in the command.
    preview.audition(Arc::new(vec![0.5; 128]), 24000).unwrap();
    let (returned, replacement_audio) = callback(synth);
    synth = returned;
    assert_eq!(replacement_audio[0], vec![0.45; 64]);
    assert!(retired.upgrade().is_some());
    preview.reclaim_retired();
    assert!(retired.upgrade().is_none());
    preview.stop().unwrap();
    preview.play().unwrap();
    let (_, replay) = callback(synth);
    assert_eq!(replay[0], vec![0.45; 64]);
}

#[test]
fn keyboard_audition_sounds_releases_and_resets() {
    let mut synth = support::synth(44100.0);
    synth.audition_note.set(60);
    let audio = support::render(&mut synth, 4096, vec![]);
    assert!(audio[0].iter().any(|x| x.abs() > 0.01));
    assert_eq!(audio[0], audio[1]);
    synth.audition_note.set(ui::keyboard::NOTE_OFF);
    for _ in 0..16 {
        support::render(&mut synth, 4096, vec![]);
    }
    assert!(
        support::render(&mut synth, 128, vec![])[0]
            .iter()
            .all(|x| *x == 0.0)
    );
    synth.audition_note.set(72);
    support::render(&mut synth, 4096, vec![]);
    synth.reset();
    assert!(
        support::render(&mut synth, 128, vec![])[0]
            .iter()
            .all(|x| *x == 0.0)
    );
}

#[test]
fn keyboard_release_does_not_release_host_midi_on_same_pitch() {
    let mut synth = support::synth(44100.0);
    synth.audition_note.set(60);
    support::render(&mut synth, 4096, vec![support::on(60, 0)]);
    synth.audition_note.set(ui::keyboard::NOTE_OFF);
    for _ in 0..16 {
        support::render(&mut synth, 4096, vec![]);
    }
    assert!(
        support::render(&mut synth, 128, vec![])[0]
            .iter()
            .any(|x| x.abs() > 0.01)
    );
}
pub(crate) mod ui_workers;

#[test]
fn soft_limit_is_transparent_below_threshold_and_limits_above() {
    for &x in &[-0.1, 0.0, 0.1, 0.8, -0.891] {
        assert_eq!(super::soft_limit(x), x);
    }
    let limited = super::soft_limit(2.0);
    assert!(limited > 0.891 && limited <= 1.0);
    let limited_neg = super::soft_limit(-2.0);
    assert!(limited_neg < -0.891 && limited_neg >= -1.0);
}

#[test]
fn keyboard_drag_preserves_output_across_retriggers() {
    for rate in [44100.0, 48000.0, 96000.0] {
        let mut synth = support::synth(rate);
        synth.audition_note.set(60);
        let mut previous = support::render(&mut synth, 4096, vec![]);
        for (note, frames) in [(64, 17), (67, 256), (ui::keyboard::NOTE_OFF, 23), (69, 512)] {
            synth.audition_note.set(note);
            let next = support::render(&mut synth, frames, vec![]);
            if note != ui::keyboard::NOTE_OFF {
                for ch in 0..2 {
                    assert_eq!(next[ch][0], *previous[ch].last().unwrap());
                }
            }
            previous = next;
        }
        assert!(previous[0][256..].iter().any(|s| s.abs() > 0.01));
    }
}
