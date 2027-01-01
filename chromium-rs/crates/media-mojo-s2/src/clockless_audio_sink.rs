// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/clockless_audio_sink.h` and `.cc`.
//!
//! `ClocklessAudioSink` is an output sink that consumes the audio as fast as
//! it can. A thread calls the render callback in a loop until the sink is
//! paused, and the time that this took is the playback time.
//!
//! Differences from the C++:
//!
//! - The render callback is an `Arc<dyn RenderCallback + Send + Sync>`, so
//!   that the rendering thread can own it. The `Rc` of the
//!   `AudioRendererSink` trait cannot be moved to another thread, so this
//!   sink does not implement that trait. Its methods are inherent methods with
//!   the names of the trait, except `GetOutputDeviceInfo`, which is
//!   `output_device_info`.
//! - There is no system clock in `chromium-base`, so the times are measured
//!   with `std::time::Instant`.
//! - `get_output_device_info_async` posts the callback to the `TaskQueue`
//!   that the caller names, which stands for the current sequence of C++.
//! - If the thread cannot be started, `play` leaves the sink paused. The C++
//!   starts the thread with a CHECK.
//! - `current_thread_is_rendering_thread` returns `false`, as the C++ does
//!   after its `NOTIMPLEMENTED()`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_glitch_info::AudioGlitchInfo;
use media_base_s1::audio_parameters::AudioParameters;
use media_base_s12::output_device_info::OutputDeviceInfo;
use media_base_s14::audio_hash::AudioHash;
use media_base_s14::audio_renderer_sink::{PauseReason, RenderCallback};

/// What the rendering thread reads. It is shared and never changes while the
/// sink is initialized.
struct RenderInput {
    params: AudioParameters,
    callback: Arc<dyn RenderCallback + Send + Sync>,
}

/// What the rendering thread writes. The thread locks it only to update the
/// values, never while it calls the callback, so that the testing getters do
/// not wait for a whole run.
#[derive(Default)]
struct RenderOutput {
    /// Present when hashing was enabled before `initialize`.
    audio_hash: Option<AudioHash>,
    /// Time taken in the last set of `render` calls.
    playback_time: TimeDelta,
}

fn lock(output: &Mutex<RenderOutput>) -> MutexGuard<'_, RenderOutput> {
    // A panic in a callback leaves the values as they were; they stay usable.
    output.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `ClocklessAudioSinkThread::Run`: calls `render` repeatedly, keeping track of
/// the rendering time, until `stop` is set.
fn run(input: &RenderInput, output: &Mutex<RenderOutput>, stop: &AtomicBool) {
    let mut bus = AudioBus::create_for_params(&input.params);
    let mut start: Option<Instant> = None;
    while !stop.load(Ordering::Acquire) {
        let frames_received = input.callback.render(
            TimeDelta::default(),
            now_ticks(),
            &AudioGlitchInfo::default(),
            &mut bus,
        );
        debug_assert!(frames_received >= 0);
        let mut output = lock(output);
        if let Some(audio_hash) = output.audio_hash.as_mut() {
            audio_hash.update(&bus, frames_received);
        }
        if frames_received == 0 {
            // No data received, so let other threads run to provide data.
            drop(output);
            std::thread::yield_now();
        } else if let Some(started) = start {
            // Keep track of the last time data was rendered.
            output.playback_time = duration_to_delta(started.elapsed());
        } else {
            // First time we processed some audio, so record the starting time.
            start = Some(Instant::now());
        }
    }
}

/// The monotonic time of `TimeTicks::Now()`. `chromium-base` has no system
/// clock, so the ticks count from the first call in the process.
fn now_ticks() -> TimeTicks {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = *ORIGIN.get_or_init(Instant::now);
    TimeTicks::default() + duration_to_delta(origin.elapsed())
}

/// The C++ `base::TimeDelta` of a `std::time::Duration`, saturated at the
/// largest value.
fn duration_to_delta(duration: std::time::Duration) -> TimeDelta {
    TimeDelta::from_micros(i64::try_from(duration.as_micros()).unwrap_or(i64::MAX))
}

/// An output sink that consumes the audio as fast as possible.
pub struct ClocklessAudioSink {
    device_info: OutputDeviceInfo,
    input: Option<Arc<RenderInput>>,
    output: Arc<Mutex<RenderOutput>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    playing: bool,
    hashing: bool,
    is_optimized_for_hw_params: bool,
    prefers_stream_channel_layout: bool,
    /// Time taken in the last `play` and `pause` pair.
    playback_time: TimeDelta,
}

impl Default for ClocklessAudioSink {
    /// `ClocklessAudioSink()`: the default output device info.
    fn default() -> Self {
        Self::new(OutputDeviceInfo::default())
    }
}

impl ClocklessAudioSink {
    /// `ClocklessAudioSink(const OutputDeviceInfo&)`.
    pub fn new(device_info: OutputDeviceInfo) -> Self {
        Self {
            device_info,
            input: None,
            output: Arc::new(Mutex::new(RenderOutput::default())),
            stop: Arc::new(AtomicBool::new(false)),
            worker: None,
            playing: false,
            hashing: false,
            is_optimized_for_hw_params: true,
            prefers_stream_channel_layout: false,
            playback_time: TimeDelta::default(),
        }
    }

    /// `Initialize`: prepares the sink for `params` and `callback`. The sink
    /// must not be initialized already.
    pub fn initialize(
        &mut self,
        params: &AudioParameters,
        callback: Arc<dyn RenderCallback + Send + Sync>,
    ) {
        debug_assert!(self.input.is_none());
        let audio_hash = self.hashing.then(AudioHash::new);
        self.output = Arc::new(Mutex::new(RenderOutput {
            audio_hash,
            playback_time: TimeDelta::default(),
        }));
        self.input = Some(Arc::new(RenderInput {
            params: params.clone(),
            callback,
        }));
    }

    /// `Start`: does nothing more than check the state, as in C++.
    pub fn start(&mut self) {
        debug_assert!(self.input.is_some());
        debug_assert!(!self.playing);
    }

    /// `Stop`: pauses the sink and releases the rendering state.
    pub fn stop(&mut self) {
        if self.input.is_some() {
            self.pause(PauseReason::PlaybackPaused);
            self.input = None;
        }
    }

    /// `Flush`: does nothing, as in C++.
    pub fn flush(&mut self) {}

    /// `Play`: starts the rendering thread. Does nothing when already playing.
    pub fn play(&mut self) {
        let Some(input) = self.input.clone() else {
            debug_assert!(false, "play before initialize");
            return;
        };
        if self.playing {
            return;
        }
        self.playing = true;
        self.stop.store(false, Ordering::Release);
        let output = Arc::clone(&self.output);
        let stop = Arc::clone(&self.stop);
        let spawned = std::thread::Builder::new()
            .name("ClocklessAudioSink".to_string())
            .spawn(move || run(&input, &output, &stop));
        match spawned {
            Ok(worker) => self.worker = Some(worker),
            // The C++ starts the thread with a CHECK. The sink stays paused.
            Err(_) => self.playing = false,
        }
    }

    /// `Pause`: stops the rendering thread and keeps the time it took.
    pub fn pause(&mut self, _reason: PauseReason) {
        debug_assert!(self.input.is_some());
        if !self.playing {
            return;
        }
        self.playing = false;
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            // A panic in the callback ends the thread here; the values that
            // the thread wrote are kept.
            let _ = worker.join();
        }
        self.playback_time = lock(&self.output).playback_time;
    }

    /// `SetVolume`: the audio is always muted, so only zero is accepted.
    pub fn set_volume(&mut self, volume: f64) -> bool {
        volume == 0.0
    }

    /// `GetOutputDeviceInfo`.
    pub fn output_device_info(&self) -> OutputDeviceInfo {
        self.device_info.clone()
    }

    /// `GetOutputDeviceInfoAsync`: the callback runs later, as a task of
    /// `queue`.
    pub fn get_output_device_info_async(
        &self,
        queue: &TaskQueue,
        info_cb: impl FnOnce(OutputDeviceInfo) + 'static,
    ) {
        let device_info = self.device_info.clone();
        queue.post(move || info_cb(device_info));
    }

    /// `IsOptimizedForHardwareParameters`.
    pub fn is_optimized_for_hardware_parameters(&self) -> bool {
        self.is_optimized_for_hw_params
    }

    /// `PrefersStreamChannelLayout`.
    pub fn prefers_stream_channel_layout(&self) -> bool {
        self.prefers_stream_channel_layout
    }

    /// `CurrentThreadIsRenderingThread`: not implemented in C++, and it
    /// returns false.
    pub fn current_thread_is_rendering_thread(&self) -> bool {
        false
    }

    /// `render_time()`: the time taken in the last set of `render` calls.
    pub fn render_time(&self) -> TimeDelta {
        self.playback_time
    }

    /// `StartAudioHashForTesting`: enables audio hashing for the next
    /// `initialize`.
    pub fn start_audio_hash_for_testing(&mut self) {
        debug_assert!(self.input.is_none());
        self.hashing = true;
    }

    /// `GetAudioHashForTesting`: the hash of all the audio frames seen, or
    /// `None` when hashing is not on. It is a copy, because the rendering
    /// thread writes the hash.
    pub fn get_audio_hash_for_testing(&self) -> Option<AudioHash> {
        lock(&self.output).audio_hash.clone()
    }

    /// `SetIsOptimizedForHardwareParametersForTesting`.
    pub fn set_is_optimized_for_hardware_parameters_for_testing(&mut self, value: bool) {
        self.is_optimized_for_hw_params = value;
    }

    /// `SetPrefersStreamChannelLayoutForTesting`.
    pub fn set_prefers_stream_channel_layout_for_testing(&mut self, value: bool) {
        self.prefers_stream_channel_layout = value;
    }
}

impl Drop for ClocklessAudioSink {
    /// The C++ destructor does not stop the thread. Here the thread is stopped
    /// and joined, so that it does not outlive the sink.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s1::audio_parameters::Format;
    use media_base_s1::channel_layout::ChannelLayoutConfig;
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    /// Fills each frame with a constant and counts the calls.
    struct CountingCallback {
        calls: AtomicUsize,
        frames: i32,
    }

    impl RenderCallback for CountingCallback {
        fn render(
            &self,
            _delay: TimeDelta,
            _delay_timestamp: TimeTicks,
            _glitch_info: &AudioGlitchInfo,
            dest: &mut AudioBus<'_>,
        ) -> i32 {
            self.calls.fetch_add(1, Ordering::SeqCst);
            dest.zero();
            self.frames
        }

        fn on_render_error(&self) {}
    }

    /// The params of the tests: stereo, 48 kHz, 480 frames.
    fn params() -> AudioParameters {
        AudioParameters::new(
            Format::PcmLinear,
            ChannelLayoutConfig::stereo(),
            48_000,
            480,
        )
    }

    /// Waits in real time until the callback has been called.
    fn wait_for_calls(callback: &CountingCallback) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while callback.calls.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn set_volume_accepts_only_zero() {
        let mut sink = ClocklessAudioSink::default();
        assert!(sink.set_volume(0.0));
        assert!(!sink.set_volume(0.5));
        assert!(!sink.set_volume(1.0));
    }

    #[test]
    fn output_device_info_is_the_one_given() {
        let info = OutputDeviceInfo::from_status(
            media_base_s12::output_device_info::OutputDeviceStatus::Ok,
        );
        let sink = ClocklessAudioSink::new(info.clone());
        assert_eq!(
            sink.output_device_info().device_status(),
            info.device_status()
        );
    }

    #[test]
    fn the_flags_default_and_can_be_set_for_testing() {
        let mut sink = ClocklessAudioSink::default();
        assert!(sink.is_optimized_for_hardware_parameters());
        assert!(!sink.prefers_stream_channel_layout());
        sink.set_is_optimized_for_hardware_parameters_for_testing(false);
        sink.set_prefers_stream_channel_layout_for_testing(true);
        assert!(!sink.is_optimized_for_hardware_parameters());
        assert!(sink.prefers_stream_channel_layout());
        assert!(!sink.current_thread_is_rendering_thread());
    }

    #[test]
    fn play_renders_until_pause_and_measures_the_time() {
        let callback = Arc::new(CountingCallback {
            calls: AtomicUsize::new(0),
            frames: 64,
        });
        let mut sink = ClocklessAudioSink::default();
        sink.initialize(&params(), callback.clone());
        sink.start();
        sink.play();
        wait_for_calls(&callback);
        sink.pause(PauseReason::PlaybackPaused);
        let calls = callback.calls.load(Ordering::SeqCst);
        assert!(calls > 0);
        // The thread has stopped: no more calls after the pause.
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(callback.calls.load(Ordering::SeqCst), calls);
        assert!(sink.render_time() >= TimeDelta::default());
        sink.stop();
    }

    #[test]
    fn hashing_records_the_frames_when_it_is_started_before_initialize() {
        let callback = Arc::new(CountingCallback {
            calls: AtomicUsize::new(0),
            frames: 16,
        });
        let mut sink = ClocklessAudioSink::default();
        assert!(sink.get_audio_hash_for_testing().is_none());
        sink.start_audio_hash_for_testing();
        sink.initialize(&params(), callback.clone());
        sink.play();
        wait_for_calls(&callback);
        sink.pause(PauseReason::PlaybackPaused);
        assert!(sink.get_audio_hash_for_testing().is_some());
        sink.stop();
    }

    #[test]
    fn async_device_info_is_posted_to_the_queue() {
        let queue = TaskQueue::default();
        let sink = ClocklessAudioSink::default();
        let got = Rc::new(Cell::new(false));
        let got_in_task = Rc::clone(&got);
        sink.get_output_device_info_async(&queue, move |_| got_in_task.set(true));
        assert!(!got.get());
        queue.run_until_idle();
        assert!(got.get());
    }
}
