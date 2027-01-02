// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/agc_audio_stream.h`.
//!
//! `AgcAudioStream` is the platform-independent part of automatic gain control
//! for an audio input stream. The C++ class is a template that a platform
//! class derives from. Here it wraps the stream: the platform class owns an
//! `AgcAudioStream`, calls [`AgcAudioStream::start_agc`] from its `Start`, and
//! [`AgcAudioStream::stop_agc`] from its `Stop`. The stream is reached through
//! [`AgcAudioStream::stream`].
//!
//! The volume is read about once per second while the gain control is on,
//! and stored as an atomic value, so that the real-time capture thread can read
//! it with [`AgcAudioStream::get_agc_volume`] without touching the hardware.
//!
//! The periodic timer of `base::RepeatingTimer` is a task that posts itself
//! again on the [`TaskQueue`] that the stream was created with. The timer and
//! the stream are used on that queue's thread only.

use std::cell::{Cell, Ref, RefCell, RefMut};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use media_base_s10::audio_io::AudioInputStream;

/// `AgcAudioStream::kIntervalBetweenVolumeUpdates`: time between two timer
/// events.
pub const INTERVAL_BETWEEN_VOLUME_UPDATES: TimeDelta = TimeDelta::from_millis(1000);

/// The state that the timer task also uses, so that the timer task can reach
/// the stream without the wrapper.
struct Shared<A> {
    stream: RefCell<A>,
    agc_is_enabled: Cell<bool>,
    max_volume: Cell<f64>,
    /// `normalized_volume_`, as the bits of an `f64`.
    normalized_volume: AtomicU64,
    /// The task of the timer, while the timer runs.
    timer: Cell<Option<TaskId>>,
}

impl<A: AudioInputStream> Shared<A> {
    /// `QueryAndStoreNewMicrophoneVolume`.
    fn query_and_store_new_microphone_volume(&self) {
        let volume = self.stream.borrow_mut().get_volume();
        // The range is normalized to [0.0, 1.0], or [0.0, 1.5] on Linux.
        let normalized = volume / self.max_volume.get();
        self.normalized_volume
            .store(normalized.to_bits(), Ordering::Relaxed);
    }
}

/// `media::AgcAudioStream<AudioInterface>`, for the input stream `A`.
pub struct AgcAudioStream<A: AudioInputStream + 'static> {
    shared: Rc<Shared<A>>,
    queue: TaskQueue,
}

impl<A: AudioInputStream + 'static> AgcAudioStream<A> {
    /// Wraps `stream`. The timer runs on `queue`, the audio manager sequence.
    pub fn new(stream: A, queue: TaskQueue) -> Self {
        Self {
            shared: Rc::new(Shared {
                stream: RefCell::new(stream),
                agc_is_enabled: Cell::new(false),
                max_volume: Cell::new(0.0),
                normalized_volume: AtomicU64::new(0.0f64.to_bits()),
                timer: Cell::new(None),
            }),
            queue,
        }
    }

    /// The stream that this class wraps.
    pub fn stream(&self) -> Ref<'_, A> {
        self.shared.stream.borrow()
    }

    /// The stream that this class wraps, for the platform class.
    pub fn stream_mut(&self) -> RefMut<'_, A> {
        self.shared.stream.borrow_mut()
    }

    /// `StartAgc`: starts the timer that reads the microphone volume. The timer
    /// is only started if the gain control was enabled with
    /// [`Self::set_automatic_gain_control`].
    pub fn start_agc(&mut self) {
        if !self.shared.agc_is_enabled.get() || self.timer_is_running() {
            return;
        }
        let max_volume = self.shared.stream.borrow_mut().get_max_volume();
        self.shared.max_volume.set(max_volume);
        if max_volume <= 0.0 {
            // No maximum from the hardware, so no normalized volume.
            return;
        }
        // Query and cache the volume, so that the gain control does not start
        // from 0 at the beginning of the stream.
        self.shared.query_and_store_new_microphone_volume();
        schedule_tick(&self.shared, &self.queue);
    }

    /// `StopAgc`: stops the timer.
    pub fn stop_agc(&mut self) {
        if let Some(id) = self.shared.timer.take() {
            self.queue.cancel(id);
        }
    }

    /// `UpdateAgcVolume`: takes a new sample, while the timer runs. A new
    /// setting then has an immediate effect, instead of after up to a second.
    pub fn update_agc_volume(&mut self) {
        if !self.timer_is_running() {
            return;
        }
        self.shared.query_and_store_new_microphone_volume();
    }

    /// `GetAgcVolume`: the latest stored volume, normalized.
    pub fn get_agc_volume(&self) -> f64 {
        f64::from_bits(self.shared.normalized_volume.load(Ordering::Relaxed))
    }

    /// `GetAutomaticGainControl`.
    pub fn get_automatic_gain_control(&self) -> bool {
        self.shared.agc_is_enabled.get()
    }

    /// `SetAutomaticGainControl`: records the state only. The timer starts in
    /// [`Self::start_agc`]. Always true, as in the C++ code.
    pub fn set_automatic_gain_control(&mut self, enabled: bool) -> bool {
        self.shared.agc_is_enabled.set(enabled);
        true
    }

    fn timer_is_running(&self) -> bool {
        self.shared.timer.get().is_some()
    }
}

/// Posts the next timer event. The event reads the volume, then posts the next
/// one, until the timer is stopped, which cancels the pending event.
fn schedule_tick<A: AudioInputStream + 'static>(shared: &Rc<Shared<A>>, queue: &TaskQueue) {
    let next_shared = Rc::clone(shared);
    let next_queue = queue.clone();
    let id = queue.post_delayed(INTERVAL_BETWEEN_VOLUME_UPDATES, move || {
        next_shared.query_and_store_new_microphone_volume();
        schedule_tick(&next_shared, &next_queue);
    });
    shared.timer.set(Some(id));
}

impl<A: AudioInputStream + 'static> Drop for AgcAudioStream<A> {
    /// The timer stops when the stream is released, as `RepeatingTimer` does.
    fn drop(&mut self) {
        self.stop_agc();
    }
}

/// Converts a `TimeDelta` to the `Duration` of a real-time wait.
pub fn interval_as_duration() -> Duration {
    Duration::from_millis(INTERVAL_BETWEEN_VOLUME_UPDATES.in_millis().max(0) as u64)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use media_base_s10::audio_io::{AudioInputCallback, OpenOutcome};

    use super::*;

    /// A microphone whose volume the test sets.
    struct FakeMicrophone {
        max_volume: f64,
        volume: Rc<Cell<f64>>,
        volume_reads: Rc<Cell<u32>>,
        agc_calls: Rc<RefCell<Vec<bool>>>,
    }

    impl AudioInputStream for FakeMicrophone {
        fn open(&mut self) -> OpenOutcome {
            OpenOutcome::Success
        }

        fn start(&mut self, _callback: &mut dyn AudioInputCallback) {}

        fn stop(&mut self) {}

        fn close(&mut self) {}

        fn get_max_volume(&mut self) -> f64 {
            self.max_volume
        }

        fn set_volume(&mut self, volume: f64) {
            self.volume.set(volume);
        }

        fn get_volume(&mut self) -> f64 {
            self.volume_reads.set(self.volume_reads.get() + 1);
            self.volume.get()
        }

        fn set_automatic_gain_control(&mut self, enabled: bool) -> bool {
            self.agc_calls.borrow_mut().push(enabled);
            true
        }

        fn get_automatic_gain_control(&mut self) -> bool {
            false
        }

        fn is_muted(&mut self) -> bool {
            false
        }

        fn set_output_device_for_aec(&mut self, _output_device_id: &str) {}
    }

    struct Fixture {
        queue: TaskQueue,
        volume: Rc<Cell<f64>>,
        volume_reads: Rc<Cell<u32>>,
        stream: AgcAudioStream<FakeMicrophone>,
    }

    fn fixture(max_volume: f64, volume: f64) -> Fixture {
        let queue = TaskQueue::default();
        let volume = Rc::new(Cell::new(volume));
        let volume_reads = Rc::new(Cell::new(0));
        let microphone = FakeMicrophone {
            max_volume,
            volume: Rc::clone(&volume),
            volume_reads: Rc::clone(&volume_reads),
            agc_calls: Rc::new(RefCell::new(Vec::new())),
        };
        let stream = AgcAudioStream::new(microphone, queue.clone());
        Fixture {
            queue,
            volume,
            volume_reads,
            stream,
        }
    }

    #[test]
    fn the_interval_is_one_second() {
        assert_eq!(
            INTERVAL_BETWEEN_VOLUME_UPDATES,
            TimeDelta::from_millis(1000)
        );
        assert_eq!(interval_as_duration(), Duration::from_secs(1));
    }

    #[test]
    fn start_agc_does_nothing_while_the_gain_control_is_off() {
        let mut fixture = fixture(100.0, 50.0);
        fixture.stream.start_agc();
        assert_eq!(fixture.volume_reads.get(), 0);
        assert_eq!(fixture.queue.pending_count(), 0);
        assert_eq!(fixture.stream.get_agc_volume(), 0.0);
    }

    #[test]
    fn start_agc_stores_the_normalized_volume_and_starts_the_timer() {
        let mut fixture = fixture(100.0, 50.0);
        assert!(fixture.stream.set_automatic_gain_control(true));
        assert!(fixture.stream.get_automatic_gain_control());
        fixture.stream.start_agc();
        assert_eq!(fixture.volume_reads.get(), 1);
        assert_eq!(fixture.stream.get_agc_volume(), 0.5);
        assert_eq!(fixture.queue.pending_count(), 1);
    }

    #[test]
    fn start_agc_without_a_maximum_volume_does_not_start_the_timer() {
        let mut fixture = fixture(0.0, 50.0);
        fixture.stream.set_automatic_gain_control(true);
        fixture.stream.start_agc();
        assert_eq!(fixture.volume_reads.get(), 0);
        assert_eq!(fixture.queue.pending_count(), 0);
    }

    #[test]
    fn the_timer_reads_the_volume_every_second() {
        let mut fixture = fixture(100.0, 20.0);
        fixture.stream.set_automatic_gain_control(true);
        fixture.stream.start_agc();
        assert_eq!(fixture.stream.get_agc_volume(), 0.2);

        fixture.volume.set(80.0);
        fixture.queue.fast_forward_by(TimeDelta::from_millis(999));
        assert_eq!(fixture.stream.get_agc_volume(), 0.2);

        fixture.queue.fast_forward_by(TimeDelta::from_millis(1));
        assert_eq!(fixture.stream.get_agc_volume(), 0.8);
        assert_eq!(fixture.volume_reads.get(), 2);
    }

    #[test]
    fn stop_agc_stops_the_timer() {
        let mut fixture = fixture(100.0, 20.0);
        fixture.stream.set_automatic_gain_control(true);
        fixture.stream.start_agc();
        fixture.stream.stop_agc();
        assert_eq!(fixture.queue.pending_count(), 0);

        fixture.volume.set(80.0);
        fixture.queue.fast_forward_by(TimeDelta::from_millis(5000));
        assert_eq!(fixture.stream.get_agc_volume(), 0.2);
        assert_eq!(fixture.volume_reads.get(), 1);
    }

    #[test]
    fn start_agc_does_nothing_while_the_timer_runs() {
        let mut fixture = fixture(100.0, 20.0);
        fixture.stream.set_automatic_gain_control(true);
        fixture.stream.start_agc();
        fixture.stream.start_agc();
        assert_eq!(fixture.volume_reads.get(), 1);
        assert_eq!(fixture.queue.pending_count(), 1);
    }

    #[test]
    fn update_agc_volume_samples_only_while_the_timer_runs() {
        let mut fixture = fixture(100.0, 20.0);
        fixture.stream.set_automatic_gain_control(true);
        fixture.volume.set(40.0);
        fixture.stream.update_agc_volume();
        assert_eq!(fixture.volume_reads.get(), 0);

        fixture.stream.start_agc();
        fixture.volume.set(60.0);
        fixture.stream.update_agc_volume();
        assert_eq!(fixture.volume_reads.get(), 2);
        assert_eq!(fixture.stream.get_agc_volume(), 0.6);
    }

    #[test]
    fn dropping_the_stream_cancels_the_timer() {
        let fixture = fixture(100.0, 20.0);
        let Fixture {
            queue, mut stream, ..
        } = fixture;
        stream.set_automatic_gain_control(true);
        stream.start_agc();
        assert_eq!(queue.pending_count(), 1);
        drop(stream);
        assert_eq!(queue.pending_count(), 0);
    }
}
