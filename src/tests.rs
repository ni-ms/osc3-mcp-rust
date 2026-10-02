use super::*;
#[path = "../tests/support/mod.rs"]
pub(crate) mod support;

#[test]
fn velocity_zero_does_not_allocate_voice() {
    let mut synth = SineSynth::default();
    synth.handle_note_event(NoteEvent::NoteOn {
        timing: 0,
        voice_id: None,
        channel: 0,
        note: 69,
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
    synth.preview.set_buffer(Arc::new(vec![0.1; 4096]), 16000);
    synth.preview.play();
    let mut host = support::Host {
        events: (40..60).map(|n| support::on(n, 0)).collect(),
    };
    let mut channels = vec![vec![0.0; 1024]; 2];
    support::with_buffer(&mut channels, |buffer| {
        assert_no_alloc::assert_no_alloc(|| {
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
