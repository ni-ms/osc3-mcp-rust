//! Bounded preview commands and callback-owned stereo playback.
//!
//! Control requests contain one coherent clip/rate/transport command. The audio
//! callback owns playback position and returns replaced clips to a retirement
//! queue. Control submissions reclaim that queue outside the callback. If it is
//! full, replacement and later commands are deferred while ownership is kept in
//! the audio state. Idle retention is bounded by both queues plus the current
//! clip and one pending command.
//!
//! As with the synth's voices, the host must stop processing before destroying
//! the plugin. Teardown then destroys retained clips on the lifecycle thread;
//! neither queue nor loaded-clip destruction takes place inside `mix_into`.

use nice_plug::buffer::Buffer;
use rtrb::{Consumer, Producer, PushError, RingBuffer};
use std::fmt;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Fixed audition gain, preserving the original playback behavior.
const PREVIEW_GAIN: f32 = 0.9;
const QUEUE_CAPACITY: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewGeneration(u64);

/// The rejected request is destroyed by the submitting control thread. No
/// queued command is overwritten when the queue is full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewQueueFull;

impl fmt::Display for PreviewQueueFull {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Preview command queue is full. Try again.")
    }
}

// Blackman-windowed sinc, sampled densely once outside the audio callback.
const RADIUS: usize = 32;
const RESOLUTION: usize = 1024;
fn kernel_table() -> Vec<f32> {
    (0..=RADIUS * RESOLUTION)
        .map(|i| {
            if i == 0 {
                return 1.0;
            }
            let x = std::f64::consts::PI * i as f64 / RESOLUTION as f64;
            let w = x / RADIUS as f64;
            (x.sin() / x * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())) as f32
        })
        .collect()
}

fn interpolate(data: &[f32], pos: f64, step: f64, table: &[f32]) -> f32 {
    let i = pos as usize;
    let frac = (pos - i as f64) as f32;
    if step <= 1.0 && frac == 0.0 {
        return data[i];
    }
    if data.len() < RADIUS {
        return data[i] + frac * (data[(i + 1).min(data.len() - 1)] - data[i]);
    }
    // Narrow the passband on downsampling. Bound work for extreme rate ratios.
    let cutoff = if step > 1.0 { 0.95 / step as f32 } else { 1.0 };
    let radius = (RADIUS as f32 / cutoff).ceil().min(256.0) as usize;
    let mut sum = 0.0;
    let mut weight = 0.0;
    for j in i.saturating_sub(radius - 1)..(i + radius + 1).min(data.len()) {
        let x = ((j as isize - i as isize) as f32 - frac).abs() * cutoff * RESOLUTION as f32;
        let k = x as usize;
        if k + 1 >= table.len() {
            continue;
        }
        let w = table[k] + (x - k as f32) * (table[k + 1] - table[k]);
        sum += w * (data[j] - data[i]);
        weight += w;
    }
    data[i] + sum / weight.max(1e-6)
}

struct PreviewClip {
    side: Option<Arc<Vec<f32>>>,
    samples: Arc<Vec<f32>>,
    sample_rate: u32,
}

enum PreviewAction {
    Start(PreviewClip),
    /// Restart the current clip from the beginning.
    Play,
    /// Continue playing from the current position.
    Resume,
    Pause,
    Stop,
}

struct PreviewCommand {
    generation: PreviewGeneration,
    action: PreviewAction,
}

struct PreviewControl {
    commands: Producer<PreviewCommand>,
    retired: Consumer<PreviewClip>,
    generation: u64,
}

/// Lock-free playback state published by the audio callback for the UI.
struct SharedPlayback {
    /// Source-frame position (index into the clip samples).
    position: AtomicU64,
    clip_len: AtomicU64,
    sample_rate: AtomicU32,
    playing: AtomicU32,
}

impl SharedPlayback {
    fn new() -> Self {
        Self {
            position: AtomicU64::new(0),
            clip_len: AtomicU64::new(0),
            sample_rate: AtomicU32::new(1),
            playing: AtomicU32::new(0),
        }
    }
}

/// UI-facing command producer. The mutex only serializes control submissions;
/// the audio callback never acquires it.
pub struct PreviewPlayer {
    control: Mutex<PreviewControl>,
    shutdown_generation: Arc<AtomicU64>,
    shared: Arc<SharedPlayback>,
}

/// Owned by the plugin and used exclusively through a mutable callback borrow.
/// There is exactly one audio consumer for each controller.
pub struct PreviewPlayback {
    commands: Consumer<PreviewCommand>,
    retired: Producer<PreviewClip>,
    shutdown_generation: Arc<AtomicU64>,
    shared: Arc<SharedPlayback>,
    clip: Option<PreviewClip>,
    pending: Option<PreviewCommand>,
    generation: PreviewGeneration,
    kernel: Vec<f32>,
    // Fractional source frame, preserved across host rate changes.
    position: f64,
    /// Last known source-sample index, for UI playhead.
    source_position: usize,
    playing: bool,
}

impl PreviewPlayer {
    /// Allocate both bounded queues before processing begins.
    pub fn channel() -> (Arc<Self>, PreviewPlayback) {
        let (commands_tx, commands_rx) = RingBuffer::new(QUEUE_CAPACITY);
        let (retired_tx, retired_rx) = RingBuffer::new(QUEUE_CAPACITY);
        let shutdown_generation = Arc::new(AtomicU64::new(0));
        let shared = Arc::new(SharedPlayback::new());
        (
            Arc::new(Self {
                control: Mutex::new(PreviewControl {
                    commands: commands_tx,
                    retired: retired_rx,
                    generation: 0,
                }),
                shutdown_generation: shutdown_generation.clone(),
                shared: shared.clone(),
            }),
            PreviewPlayback {
                commands: commands_rx,
                retired: retired_tx,
                shutdown_generation,
                shared,
                clip: None,
                pending: None,
                generation: PreviewGeneration(0),
                kernel: kernel_table(),
                position: 0.0,
                source_position: 0,
                playing: false,
            },
        )
    }

    /// Queue one atomic load-and-play request with immutable mono samples.
    pub fn audition(
        &self,
        samples: Arc<Vec<f32>>,
        sample_rate: u32,
    ) -> Result<PreviewGeneration, PreviewQueueFull> {
        self.audition_stereo(samples, None, sample_rate)
    }

    pub fn audition_stereo(
        &self,
        samples: Arc<Vec<f32>>,
        side: Option<Arc<Vec<f32>>>,
        sample_rate: u32,
    ) -> Result<PreviewGeneration, PreviewQueueFull> {
        self.submit(PreviewAction::Start(PreviewClip {
            side: side.filter(|v| v.len() == samples.len()),
            samples,
            sample_rate: sample_rate.max(1),
        }))
    }

    /// Replay the current clip from the beginning at the next block boundary.
    pub fn play(&self) -> Result<PreviewGeneration, PreviewQueueFull> {
        self.submit(PreviewAction::Play)
    }

    /// Pause playback, keeping position for a later resume.
    pub fn pause(&self) -> Result<PreviewGeneration, PreviewQueueFull> {
        self.submit(PreviewAction::Pause)
    }

    /// Resume paused playback from the current position.
    pub fn resume(&self) -> Result<PreviewGeneration, PreviewQueueFull> {
        self.submit(PreviewAction::Resume)
    }

    /// Stop at the next block boundary. Commands behind a replacement waiting
    /// for retirement space are deferred in order, including this stop request.
    pub fn stop(&self) -> Result<PreviewGeneration, PreviewQueueFull> {
        self.submit(PreviewAction::Stop)
    }

    /// Editor shutdown supersedes queued auditions even when either queue is
    /// full. Already-consumed old commands become stale at the next boundary.
    /// Their samples remain owned until retirement space is available.
    pub fn stop_and_clear(&self) {
        let mut control = self
            .control
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        control.generation = control.generation.wrapping_add(1);
        self.shutdown_generation
            .store(control.generation, Ordering::Release);
        self.shared.playing.store(0, Ordering::Release);
        self.shared.position.store(0, Ordering::Release);
        // Only the callback may consume the command endpoint. It retires
        // superseded queued payloads while this cutoff guarantees silence,
        // even if a payload must remain pending due to retirement saturation.
        Self::reclaim_control(&mut control);
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed) != 0
    }

    /// Current playback position as a source-sample index.
    pub fn position_samples(&self) -> usize {
        self.shared.position.load(Ordering::Relaxed) as usize
    }

    pub fn clip_len_samples(&self) -> usize {
        self.shared.clip_len.load(Ordering::Relaxed) as usize
    }

    fn submit(&self, action: PreviewAction) -> Result<PreviewGeneration, PreviewQueueFull> {
        let mut control = self
            .control
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Self::reclaim_control(&mut control);
        control.generation = control.generation.wrapping_add(1);
        let generation = PreviewGeneration(control.generation);
        control
            .commands
            .push(PreviewCommand { generation, action })
            .map(|()| generation)
            .map_err(|_rejected| PreviewQueueFull)
    }

    /// Explicit control-side drain for reclamation regressions. Production
    /// submissions/shutdown invoke the same bounded drain while holding their
    /// existing control borrow. No callback uses this mutex or drops a buffer.
    #[cfg(test)]
    pub fn reclaim_retired(&self) {
        let mut control = self
            .control
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Self::reclaim_control(&mut control);
    }

    fn reclaim_control(control: &mut PreviewControl) {
        // Keep reclamation work bounded even if processing runs concurrently.
        for _ in 0..QUEUE_CAPACITY {
            let Ok(retired) = control.retired.pop() else {
                break;
            };
            drop(retired);
        }
    }
}

impl PreviewPlayback {
    fn publish_state(&self) {
        self.shared
            .position
            .store(self.source_position as u64, Ordering::Relaxed);
        self.shared
            .playing
            .store(u32::from(self.playing), Ordering::Relaxed);
        if let Some(clip) = &self.clip {
            self.shared
                .clip_len
                .store(clip.samples.len() as u64, Ordering::Relaxed);
            self.shared
                .sample_rate
                .store(clip.sample_rate.max(1), Ordering::Relaxed);
        } else {
            self.shared.clip_len.store(0, Ordering::Relaxed);
        }
    }

    fn consume_commands(&mut self) {
        let shutdown = self.shutdown_generation.load(Ordering::Acquire);
        if self.generation.0 <= shutdown {
            self.playing = false;
        }
        // Bound control work per callback even if the producer keeps submitting.
        for _ in 0..QUEUE_CAPACITY {
            let Some(command) = self.pending.take().or_else(|| self.commands.pop().ok()) else {
                break;
            };
            if command.generation.0 <= shutdown {
                if let PreviewAction::Start(clip) = command.action
                    && let Err(PushError::Full(clip)) = self.retired.push(clip)
                {
                    self.pending = Some(PreviewCommand {
                        generation: command.generation,
                        action: PreviewAction::Start(clip),
                    });
                    break;
                }
                continue;
            }
            if matches!(command.action, PreviewAction::Start(_))
                && let Some(old) = self.clip.take()
                && let Err(PushError::Full(old)) = self.retired.push(old)
            {
                self.clip = Some(old);
                self.pending = Some(command);
                break;
            }

            self.generation = command.generation;
            match command.action {
                PreviewAction::Start(clip) => {
                    // `self.clip` was moved into retirement above.
                    self.clip = Some(clip);
                    self.position = 0.0;
                    self.source_position = 0;
                    self.playing = true;
                }
                PreviewAction::Play => {
                    self.position = 0.0;
                    self.source_position = 0;
                    self.playing = true;
                }
                PreviewAction::Resume => {
                    if self.clip.is_some() {
                        self.playing = true;
                    }
                }
                PreviewAction::Pause => self.playing = false,
                PreviewAction::Stop => self.playing = false,
            }
        }
    }

    /// Consume commands at the block boundary and mix into host outputs.
    pub fn mix_into(&mut self, buffer: &mut Buffer, host_sr: f32) {
        self.consume_commands();
        self.mix_loaded(buffer, host_sr);
        self.publish_state();
    }

    fn mix_loaded(&mut self, buffer: &mut Buffer, host_sr: f32) {
        if !self.playing {
            return;
        }
        let Some(clip) = &self.clip else {
            self.playing = false;
            return;
        };
        if clip.samples.is_empty() {
            self.playing = false;
            return;
        }

        let step = clip.sample_rate as f64 / host_sr.max(1.0) as f64;
        for channel_samples in buffer.iter_samples() {
            let src = self.position as usize;
            if src >= clip.samples.len() {
                self.playing = false;
                self.position = 0.0;
                self.source_position = 0;
                return;
            }
            self.source_position = src;
            let mid = interpolate(&clip.samples, self.position, step, &self.kernel);
            let side = clip
                .side
                .as_ref()
                .map_or(0.0, |v| interpolate(v, self.position, step, &self.kernel));
            for (ch, out) in channel_samples.into_iter().enumerate() {
                *out += (if ch == 0 { mid + side } else { mid - side }) * PREVIEW_GAIN;
            }
            self.position += step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::support::with_buffer;

    fn render(playback: &mut PreviewPlayback, len: usize, sample_rate: f32) -> Vec<f32> {
        let mut channels = vec![vec![0.0; len]; 2];
        with_buffer(&mut channels, |buffer| {
            nice_assert_no_alloc::assert_no_alloc(|| playback.mix_into(buffer, sample_rate));
        });
        assert_eq!(channels[0], channels[1]);
        channels.remove(0)
    }

    #[test]
    fn fresh_callback_thread_does_not_allocate_or_deallocate() {
        let (player, playback) = PreviewPlayer::channel();
        player.audition(Arc::new(vec![0.25; 128]), 16_000).unwrap();
        // Neither this thread nor its first callback has loaded a preview before.
        let (playback, audio) = std::thread::spawn(move || {
            let mut playback = playback;
            let audio = render(&mut playback, 64, 48_000.0);
            (playback, audio)
        })
        .join()
        .unwrap();
        assert_eq!(audio, vec![0.25 * PREVIEW_GAIN; 64]);
        // Lifecycle teardown is outside the guarded callback.
        drop(playback);
    }

    #[test]
    fn callback_does_not_wait_for_a_paused_control_producer() {
        let (player, mut playback) = PreviewPlayer::channel();
        player.audition(Arc::new(vec![0.25; 128]), 16_000).unwrap();
        let paused = player.control.lock().unwrap();
        let (done, completed) = std::sync::mpsc::sync_channel(1);
        let callback = std::thread::spawn(move || {
            let audio = render(&mut playback, 64, 16_000.0);
            done.send(()).unwrap();
            (playback, audio)
        });
        let result = completed.recv_timeout(std::time::Duration::from_secs(2));
        // Unlock before joining so a failed regression cannot leave a hung
        // worker behind. Successful completion precedes releasing the producer.
        drop(paused);
        let (_, audio) = callback.join().unwrap();
        assert!(result.is_ok(), "callback waited for the control producer");
        assert_eq!(audio, vec![0.25 * PREVIEW_GAIN; 64]);
    }

    #[test]
    fn replacement_near_eof_resets_audio_owned_position_and_rate_together() {
        let (player, mut playback) = PreviewPlayer::channel();
        let original = Arc::new(vec![0.25; 3]);
        let retired = Arc::downgrade(&original);
        player.audition(original, 16_000).unwrap();
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.225, 0.225]);

        player
            .audition(Arc::new(vec![0.5, -0.5, 0.25]), 8_000)
            .unwrap();
        assert_eq!(
            render(&mut playback, 4, 16_000.0),
            [0.45, 0.0, -0.45, -0.125 * PREVIEW_GAIN]
        );
        assert!(
            retired.upgrade().is_some(),
            "callback retains retired ownership"
        );
        player.reclaim_retired();
        assert!(
            retired.upgrade().is_none(),
            "control thread destroys retired clip"
        );
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.225, 0.225]);
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.0, 0.0]);
        player.play().unwrap();
        assert_eq!(render(&mut playback, 1, 16_000.0), [0.45]);
    }

    #[test]
    fn shutdown_discards_pending_transport_commands_before_a_new_audition() {
        let (player, mut playback) = PreviewPlayer::channel();
        player.audition(Arc::new(vec![1.; 8]), 16000).unwrap();
        player.stop().unwrap();
        player.play().unwrap();
        player.stop_and_clear();
        assert_eq!(render(&mut playback, 2, 16000.), [0., 0.]);
        player.audition(Arc::new(vec![0.5; 8]), 16000).unwrap();
        assert_eq!(render(&mut playback, 2, 16000.), [0.45, 0.45]);
    }
    #[test]
    fn rapid_play_stop_play_is_consumed_in_order() {
        let (player, mut playback) = PreviewPlayer::channel();
        player
            .audition(Arc::new(vec![0.25, 0.5, 0.75]), 16_000)
            .unwrap();
        render(&mut playback, 1, 16_000.0);
        player.play().unwrap();
        player.stop().unwrap();
        let newest = player.play().unwrap();
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.225, 0.45]);
        assert_eq!(playback.generation, newest);
        player.stop().unwrap();
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.0, 0.0]);
    }

    #[test]
    fn old_block_eof_cannot_stop_a_replacement_enqueued_during_that_block() {
        let (player, mut playback) = PreviewPlayer::channel();
        player.audition(Arc::new(vec![0.25; 1]), 16_000).unwrap();
        // Model the exact boundary: the callback has already consumed commands,
        // then control publishes its next audition before old playback hits EOF.
        playback.consume_commands();
        let newest = player.audition(Arc::new(vec![0.5; 128]), 8_000).unwrap();
        let mut old_block = vec![vec![0.0; 2]; 2];
        with_buffer(&mut old_block, |buffer| {
            nice_assert_no_alloc::assert_no_alloc(|| playback.mix_loaded(buffer, 16_000.0));
        });
        assert_eq!(old_block[0], [0.225, 0.0]);
        assert!(!playback.playing);
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.45, 0.45]);
        assert_eq!(playback.generation, newest);
    }

    #[test]
    fn host_rate_changes_preserve_source_position() {
        let (player, mut playback) = PreviewPlayer::channel();
        player
            .audition(Arc::new(vec![0.25, 0.5, 0.75, 1.0]), 8_000)
            .unwrap();
        assert_eq!(
            render(&mut playback, 2, 16_000.0),
            [0.225, 0.375 * PREVIEW_GAIN]
        );
        assert_eq!(
            render(&mut playback, 2, 8_000.0),
            [0.5 * PREVIEW_GAIN, 0.75 * PREVIEW_GAIN]
        );
    }

    #[test]
    fn full_command_queue_rejects_and_destroys_unaccepted_clip_on_control_thread() {
        let (player, mut playback) = PreviewPlayer::channel();
        for _ in 0..QUEUE_CAPACITY {
            player.play().unwrap();
        }
        let rejected = Arc::new(vec![0.25; 128]);
        let witness = Arc::downgrade(&rejected);
        assert_eq!(player.audition(rejected, 16_000), Err(PreviewQueueFull));
        assert!(witness.upgrade().is_none());
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.0, 0.0]);
        player.audition(Arc::new(vec![0.5; 128]), 16_000).unwrap();
        assert_eq!(render(&mut playback, 1, 16_000.0), [0.45]);
    }

    #[test]
    fn full_retirement_queue_defers_replacement_and_stop_without_callback_destruction() {
        let (player, mut playback) = PreviewPlayer::channel();
        player.audition(Arc::new(vec![0.25; 128]), 16_000).unwrap();
        render(&mut playback, 1, 16_000.0);
        let current = Arc::downgrade(&playback.clip.as_ref().unwrap().samples);

        // Deterministically model the producer having filled command slots
        // before the callback filled retirement slots. Bypass submit's normal
        // reclamation to force the concurrent saturation state without sleeps.
        let mut retired = Vec::new();
        for _ in 0..QUEUE_CAPACITY {
            let samples = Arc::new(vec![0.75; 128]);
            retired.push(Arc::downgrade(&samples));
            assert!(
                playback
                    .retired
                    .push(PreviewClip {
                        side: None,
                        samples,
                        sample_rate: 16_000
                    })
                    .is_ok()
            );
        }
        let replacement = Arc::new(vec![0.5; 128]);
        let replacement_witness = Arc::downgrade(&replacement);
        assert!(
            player
                .control
                .lock()
                .unwrap()
                .commands
                .push(PreviewCommand {
                    generation: PreviewGeneration(2),
                    action: PreviewAction::Start(PreviewClip {
                        side: None,
                        samples: replacement,
                        sample_rate: 8_000
                    }),
                })
                .is_ok()
        );
        assert!(
            player
                .control
                .lock()
                .unwrap()
                .commands
                .push(PreviewCommand {
                    generation: PreviewGeneration(3),
                    action: PreviewAction::Stop,
                })
                .is_ok()
        );

        assert_eq!(render(&mut playback, 2, 16_000.0), [0.225, 0.225]);
        assert!(current.upgrade().is_some());
        assert!(replacement_witness.upgrade().is_some());
        assert!(retired.iter().all(|clip| clip.upgrade().is_some()));
        assert!(playback.pending.is_some());

        player.reclaim_retired();
        assert!(retired.iter().all(|clip| clip.upgrade().is_none()));
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.0, 0.0]);
        assert_eq!(playback.generation, PreviewGeneration(3));
        player.play().unwrap();
        assert!(current.upgrade().is_none());
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.45, 0.45]);
    }

    #[test]
    fn shutdown_invalidates_a_full_command_queue_and_reclaims_outside_callback() {
        let (player, mut playback) = PreviewPlayer::channel();
        player.audition(Arc::new(vec![0.25; 128]), 16_000).unwrap();
        render(&mut playback, 1, 16_000.0);
        let mut queued = Vec::new();
        for _ in 0..QUEUE_CAPACITY {
            let samples = Arc::new(vec![0.5; 128]);
            queued.push(Arc::downgrade(&samples));
            player.audition(samples, 16_000).unwrap();
        }
        assert_eq!(player.stop(), Err(PreviewQueueFull));
        player.stop_and_clear();
        assert!(queued.iter().all(|clip| clip.upgrade().is_some()));
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.0, 0.0]);
        assert!(queued.iter().all(|clip| clip.upgrade().is_some()));
        player.reclaim_retired();
        assert!(queued.iter().all(|clip| clip.upgrade().is_none()));
        player.audition(Arc::new(vec![0.75; 128]), 16_000).unwrap();
        assert_eq!(render(&mut playback, 1, 16_000.0), [0.75 * PREVIEW_GAIN]);
    }

    #[test]
    fn shutdown_stops_even_an_audio_held_replacement_with_full_retirement() {
        let (player, mut playback) = PreviewPlayer::channel();
        player.audition(Arc::new(vec![0.25; 128]), 16_000).unwrap();
        render(&mut playback, 1, 16_000.0);
        let replacement = Arc::new(vec![0.5; 128]);
        let witness = Arc::downgrade(&replacement);
        player.audition(replacement, 16_000).unwrap();

        fn fill_retirement(playback: &mut PreviewPlayback) {
            for _ in 0..QUEUE_CAPACITY {
                assert!(
                    playback
                        .retired
                        .push(PreviewClip {
                            side: None,
                            samples: Arc::new(vec![0.75; 128]),
                            sample_rate: 16_000,
                        })
                        .is_ok()
                );
            }
        }
        fill_retirement(&mut playback);
        assert_eq!(render(&mut playback, 1, 16_000.0), [0.225]);
        assert!(playback.pending.is_some());
        player.stop_and_clear();
        // Model retirement refilling concurrently after the control-side drain.
        fill_retirement(&mut playback);
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.0, 0.0]);
        assert!(witness.upgrade().is_some());
        assert!(playback.pending.is_some());
        player.reclaim_retired();
        assert_eq!(render(&mut playback, 2, 16_000.0), [0.0, 0.0]);
        player.reclaim_retired();
        assert!(witness.upgrade().is_none());
    }
}
