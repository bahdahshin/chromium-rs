// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/processing_audio_fifo.h` and
//! `services/audio/processing_audio_fifo.cc`.
//!
//! The fifo hands audio from the capture thread to its own processing thread.
//! The C++ class uses `base::WaitableEvent`, `base::Thread` and
//! `audio::RealtimeAudioThread`, which no crate has in full. Here they are
//! traits: [`WaitableEvent`] is the event, and [`ProcessingThread`] is the
//! thread, which `services-device-s1` has the `BaseThread` part of. The caller
//! supplies them with a [`ProcessingPlatform`]. The histograms are passed in,
//! as in `chromium-base`.
//!
//! The fifo is shared with the processing thread through an `Arc`. Each slot of
//! the fifo is a `Mutex`, and the indices are a `Mutex`. The C++ code reads and
//! writes the slots without a lock, which is safe there because the indices say
//! which slot is in use. Here the same rule holds, and the locks are not
//! contended.
//!
//! The log callback and the histograms are used on the thread that owns the
//! fifo, and `push_data` runs on that thread too. The C++ capture sequence may be
//! another thread; this port does not allow that, because the histograms are
//! `Rc`-based.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_glitch_info::{Accumulator, AudioGlitchInfo};
use media_base_s1::audio_parameters::AudioParameters;
use services_device_s1::realtime_audio_thread::BaseThread;

/// `base::WaitableEvent` with the AUTOMATIC reset policy: a signal wakes one
/// waiter, and is then cleared.
pub trait WaitableEvent: Send + Sync {
    /// `Signal()`.
    fn signal(&self);
    /// `Wait()`: blocks until the event is signaled.
    fn wait(&self);
    /// `TimedWait()`: blocks until the event is signaled or `max_time` has
    /// passed. Returns true if the event was signaled.
    fn timed_wait(&self, max_time: TimeDelta) -> bool;
}

/// The thread of the fifo: the part of `audio::RealtimeAudioThread` that the
/// fifo uses, which is a `base::Thread` with its task runner.
pub trait ProcessingThread: BaseThread {
    /// `task_runner()->PostTask()`: runs `task` on the thread, in order with the
    /// tasks posted before it.
    fn post_task(&self, task: Box<dyn FnOnce() + Send>);
}

/// The platform that a fifo runs on. It makes the event and the thread, which
/// are not in the workspace.
pub trait ProcessingPlatform {
    /// Makes an event with the AUTOMATIC reset policy, not signaled.
    fn new_event(&self) -> Arc<dyn WaitableEvent>;

    /// Starts a thread named `name`, with a realtime period of
    /// `realtime_period`. The thread is real-time when `realtime` is set.
    fn start_thread(
        &self,
        name: &str,
        realtime: bool,
        realtime_period: TimeDelta,
    ) -> Box<dyn ProcessingThread>;
}

/// `ProcessAudioCallback`: called on the processing thread with the data of one
/// buffer. It is a `base::RepeatingCallback`, so it can be called many times.
pub type ProcessAudioCallback =
    Arc<dyn Fn(&AudioBus<'_>, TimeTicks, f64, &AudioGlitchInfo) + Send + Sync>;

/// `LogCallback`: receives the messages of the stats reporter.
pub type LogCallback = Box<dyn Fn(&str)>;

/// `ProcessingAudioFifo::FifoType`: which histograms the fifo records to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FifoType {
    Apm,
    VoiceIsolation,
}

/// `StatsReporter::kCallbacksPerLogPeriod`. Log once every 10s, assuming 10ms
/// buffers.
pub const CALLBACKS_PER_LOG_PERIOD: i32 = 1000;

/// `StatsReporter::kMaxLoggedOverrunCount`. Capped at 10% of callbacks.
pub const MAX_LOGGED_OVERRUN_COUNT: i32 = CALLBACKS_PER_LOG_PERIOD / 10;

/// `StatsReporter::kMaxFifoSize`: the upper bound of the max usage histogram.
/// The histograms here record the value and do not apply the bounds.
pub const MAX_FIFO_SIZE: i32 = 200;

/// Locks `mutex`. A poisoned lock is used as it is: the data of the fifo is
/// only indices and buffers, and a panic on another thread does not make them
/// invalid.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `ProcessingAudioFifo::StatsReporter`: counts the pushes, records the histograms
/// once every log period, and logs the totals when it is dropped.
pub struct StatsReporter {
    fifo_size: i32,
    log_callback: LogCallback,
    max_usage_metric: &'static str,
    overruns_metric: &'static str,
    histograms: Histograms,
    total_callback_count: i32,
    total_overrun_count: i32,
    max_fifo_space_used_during_log_period: i32,
    last_logged_overrun_count: i32,
}

impl StatsReporter {
    /// `StatsReporter(FifoType, int fifo_size, LogCallback)`.
    fn new(
        fifo_type: FifoType,
        fifo_size: i32,
        log_callback: LogCallback,
        histograms: Histograms,
    ) -> Self {
        let voice_isolation = fifo_type == FifoType::VoiceIsolation;
        Self {
            fifo_size,
            log_callback,
            max_usage_metric: if voice_isolation {
                "Media.Audio.Capture.VoiceIsolation.ProcessingAudioFifo.MaxUsage"
            } else {
                "Media.Audio.Capture.ProcessingAudioFifo.MaxUsage"
            },
            overruns_metric: if voice_isolation {
                "Media.Audio.Capture.VoiceIsolation.ProcessingAudioFifo.Overruns"
            } else {
                "Media.Audio.Capture.ProcessingAudioFifo.Overruns"
            },
            histograms,
            total_callback_count: 0,
            total_overrun_count: 0,
            max_fifo_space_used_during_log_period: 0,
            last_logged_overrun_count: 0,
        }
    }

    /// `LogPush()`: called on each push, with the space that was free before it.
    fn log_push(&mut self, fifo_space_available: i32) {
        if fifo_space_available == 0 {
            self.total_overrun_count = self.total_overrun_count.saturating_add(1);
        }

        let fifo_space_used = self.fifo_size - fifo_space_available;
        if self.max_fifo_space_used_during_log_period < fifo_space_used {
            self.max_fifo_space_used_during_log_period = fifo_space_used;
        }

        self.total_callback_count = self.total_callback_count.saturating_add(1);

        if self.total_callback_count % CALLBACKS_PER_LOG_PERIOD != 0 {
            return;
        }

        self.histograms.record(
            self.max_usage_metric,
            i64::from(self.max_fifo_space_used_during_log_period),
        );
        self.histograms.record(
            self.overruns_metric,
            i64::from(self.total_overrun_count - self.last_logged_overrun_count),
        );
        self.max_fifo_space_used_during_log_period = 0;
        self.last_logged_overrun_count = self.total_overrun_count;
    }
}

impl Drop for StatsReporter {
    /// `~StatsReporter()`: logs the totals.
    fn drop(&mut self) {
        (self.log_callback)(&format!(
            "~ProcessingFifo() => (total_callbacks={}, total_overruns={})",
            self.total_callback_count, self.total_overrun_count
        ));
    }
}

/// `ProcessingAudioFifo::CaptureData`: one buffer of the fifo. The C++ slot is an
/// `AudioBus`. Here the samples are a plain vector, channel after channel, since
/// an `AudioBus` is not `Send`. The processing thread copies them into its own
/// bus, which is made on that thread.
struct CaptureData {
    samples: Vec<f32>,
    capture_time: TimeTicks,
    volume: f64,
    audio_glitch_info: AudioGlitchInfo,
}

/// Copies the channels of `audio_bus` into `samples`, channel after channel.
/// Each channel has `frames` samples.
fn copy_bus_to_samples(audio_bus: &AudioBus<'_>, samples: &mut [f32], frames: usize) {
    if frames == 0 {
        return;
    }
    for (channel, dest) in (0..audio_bus.channels()).zip(samples.chunks_exact_mut(frames)) {
        for (out, sample) in dest.iter_mut().zip(audio_bus.channel(channel)) {
            *out = *sample;
        }
    }
}

/// Copies `samples`, channel after channel, into `audio_bus`.
fn copy_samples_to_bus(samples: &[f32], frames: usize, audio_bus: &mut AudioBus<'_>) {
    if frames == 0 {
        return;
    }
    for (channel, source) in (0..audio_bus.channels()).zip(samples.chunks_exact(frames)) {
        for (out, sample) in audio_bus.channel_mut(channel).iter_mut().zip(source) {
            *out = *sample;
        }
    }
}

/// `write_count_` and `read_count_`, guarded by `fifo_index_lock_`.
#[derive(Default)]
struct FifoIndices {
    /// Total number of segments written to the fifo.
    write_count: i32,
    /// Total number of segments read from the fifo, and processed.
    read_count: i32,
}

/// The state that the capture and the processing threads share.
struct Shared {
    /// `input_params_`, used to make the bus of the processing thread.
    input_params: AudioParameters,
    /// The number of frames in each channel of a slot.
    frames: usize,
    indices: Mutex<FifoIndices>,
    /// `fifo_`: the pre-allocated circular buffer. Its length is `fifo_size_`.
    fifo: Vec<Mutex<CaptureData>>,
    /// `fifo_stopping_`.
    stopping: AtomicBool,
    /// `processing_callback_`. Changed only before the thread starts.
    processing_callback: Mutex<ProcessAudioCallback>,
}

impl Shared {
    /// `GetDataAtIndex()`: the slot for `idx`. Only called when the fifo has a
    /// slot, that is, when its size is not zero.
    fn slot(&self, idx: i32) -> &Mutex<CaptureData> {
        let index = usize::try_from(idx).unwrap_or(0);
        &self.fifo[index % self.fifo.len()]
    }
}

/// `ProcessingAudioFifo`: a ring buffer that runs its processing callback on its
/// own real-time thread.
///
/// The fifo is used with three threads: the owner, which starts, stops and
/// drops it; the capture thread, which calls [`ProcessingAudioFifo::push_data`];
/// and the processing thread, on which the callback runs.
pub struct ProcessingAudioFifo {
    /// `fifo_size_`.
    fifo_size: i32,
    /// `input_params_`.
    input_params: AudioParameters,
    shared: Arc<Shared>,
    platform: Box<dyn ProcessingPlatform>,
    /// `audio_processing_thread_`, while it is started.
    thread: Option<Box<dyn ProcessingThread>>,
    /// `new_data_captured_`: signaled when there is new data to process.
    new_data_captured: Arc<dyn WaitableEvent>,
    /// `stats_reporter_`.
    stats_reporter: Mutex<StatsReporter>,
    /// `glitch_info_accumulator_`. Used by the capture thread.
    glitch_info_accumulator: Mutex<Accumulator>,
}

impl ProcessingAudioFifo {
    /// `ProcessingAudioFifo(params, fifo_size, processing_callback,
    /// log_callback, fifo_type)`. The thread is not started until
    /// [`ProcessingAudioFifo::start`].
    ///
    /// # Panics
    ///
    /// If `fifo_size` is negative. The C++ code fails to allocate such a fifo.
    pub fn new(
        input_params: &AudioParameters,
        fifo_size: i32,
        processing_callback: ProcessAudioCallback,
        log_callback: LogCallback,
        fifo_type: FifoType,
        platform: Box<dyn ProcessingPlatform>,
        histograms: Histograms,
    ) -> Self {
        assert!(fifo_size >= 0, "ProcessingAudioFifo: negative fifo size");
        let channels = usize::try_from(input_params.channels()).unwrap_or(0);
        let frames = usize::try_from(input_params.frames_per_buffer()).unwrap_or(0);
        // Pre-allocate FIFO memory.
        let fifo = (0..fifo_size)
            .map(|_| {
                Mutex::new(CaptureData {
                    samples: vec![0.0; channels * frames],
                    capture_time: TimeTicks::default(),
                    volume: 0.0,
                    audio_glitch_info: AudioGlitchInfo::default(),
                })
            })
            .collect();
        let new_data_captured = platform.new_event();
        let stats_reporter = StatsReporter::new(fifo_type, fifo_size, log_callback, histograms);
        Self {
            fifo_size,
            input_params: input_params.clone(),
            shared: Arc::new(Shared {
                input_params: input_params.clone(),
                frames,
                indices: Mutex::new(FifoIndices::default()),
                fifo,
                stopping: AtomicBool::new(false),
                processing_callback: Mutex::new(processing_callback),
            }),
            platform,
            thread: None,
            new_data_captured,
            stats_reporter: Mutex::new(stats_reporter),
            glitch_info_accumulator: Mutex::new(Accumulator::default()),
        }
    }

    /// `fifo_size()`.
    pub fn fifo_size(&self) -> i32 {
        self.fifo_size
    }

    /// `PushData()`: adds data to the fifo, and wakes the processing thread. If
    /// the fifo is full, the data is dropped, and its glitch is kept for the next
    /// buffer that is pushed. Called on the capture thread.
    pub fn push_data(
        &self,
        audio_bus: &AudioBus<'_>,
        capture_time: TimeTicks,
        volume: f64,
        audio_glitch_info: &AudioGlitchInfo,
    ) {
        debug_assert_eq!(audio_bus.frames(), self.input_params.frames_per_buffer());
        lock(&self.glitch_info_accumulator).add(audio_glitch_info);

        let (fifo_space, write_index) = {
            let indices = lock(&self.shared.indices);
            debug_assert!(indices.write_count >= indices.read_count);
            let unread_buffers = indices.write_count - indices.read_count;
            (self.fifo_size - unread_buffers, indices.write_count)
        };

        lock(&self.stats_reporter).log_push(fifo_space);

        if fifo_space == 0 {
            // Overrun.
            lock(&self.glitch_info_accumulator).add(&AudioGlitchInfo {
                duration: self.input_params.get_buffer_duration(),
                count: 1,
            });
            return;
        }

        // Write to the FIFO. The processing thread does not read this slot until
        // the write count is raised below.
        {
            let mut slot = lock(self.shared.slot(write_index));
            slot.capture_time = capture_time;
            slot.volume = volume;
            slot.audio_glitch_info = lock(&self.glitch_info_accumulator).get_and_reset();
            copy_bus_to_samples(audio_bus, &mut slot.samples, self.shared.frames);
        }

        // The processing thread can process this data now.
        lock(&self.shared.indices).write_count += 1;

        self.new_data_captured.signal();
    }

    /// `Start()`: starts the processing thread, which waits for new data on the
    /// fifo's own event.
    ///
    /// # Panics
    ///
    /// If the thread is already started. The C++ code DCHECKs this.
    pub fn start(&mut self) {
        let new_data_captured = Arc::clone(&self.new_data_captured);
        self.start_internal(new_data_captured, true);
    }

    /// `StartForTesting()`: starts the processing thread, which waits for new
    /// data on `fake_new_data_captured`. The thread is not real-time, since
    /// real-time priority is flaky on Linux.
    ///
    /// # Panics
    ///
    /// If the thread is already started. The C++ code DCHECKs this.
    pub fn start_for_testing(&mut self, fake_new_data_captured: Arc<dyn WaitableEvent>) {
        self.start_internal(fake_new_data_captured, false);
    }

    /// `AttachOnProcessedCallbackForTesting()`: adds a closure that runs after the
    /// processing callback, on the processing thread. Only before the start.
    pub fn attach_on_processed_callback_for_testing(
        &mut self,
        on_processed_callback: impl Fn() + Send + Sync + 'static,
    ) {
        debug_assert!(self.thread.is_none());
        let mut callback = lock(&self.shared.processing_callback);
        let previous = Arc::clone(&callback);
        let combined: ProcessAudioCallback = Arc::new(
            move |audio_bus: &AudioBus<'_>,
                  capture_time: TimeTicks,
                  volume: f64,
                  audio_glitch_info: &AudioGlitchInfo| {
                previous(audio_bus, capture_time, volume, audio_glitch_info);
                on_processed_callback();
            },
        );
        *callback = combined;
    }

    /// `StartInternal()`.
    fn start_internal(&mut self, new_data_captured: Arc<dyn WaitableEvent>, realtime: bool) {
        debug_assert!(self.thread.is_none());
        let thread = self.platform.start_thread(
            "AudioProcessingThread",
            realtime,
            self.input_params.get_buffer_duration(),
        );
        let shared = Arc::clone(&self.shared);
        thread.post_task(Box::new(move || {
            process_audio_loop(&shared, new_data_captured.as_ref());
        }));
        self.thread = Some(thread);
    }

    /// `StopProcessingLoop()`: sets the stopping flag, wakes the processing
    /// thread and waits for it to stop. Pending data is not processed.
    fn stop_processing_loop(&mut self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        self.new_data_captured.signal();
        if let Some(mut thread) = self.thread.take() {
            thread.stop();
        }
    }
}

impl Drop for ProcessingAudioFifo {
    /// `~ProcessingAudioFifo()`: waits for the processing thread to stop. The
    /// stats reporter logs its totals after this, as the last field.
    fn drop(&mut self) {
        self.stop_processing_loop();
    }
}

/// `ProcessAudioLoop()`: runs on the processing thread. Waits for new data, and
/// processes all the data that is available, until the fifo stops.
fn process_audio_loop(shared: &Shared, new_data_captured: &dyn WaitableEvent) {
    let callback = Arc::clone(&lock(&shared.processing_callback));
    // The bus of this thread, which holds the data while the callback runs.
    let mut audio_bus = AudioBus::create_for_params(&shared.input_params);
    while !shared.stopping.load(Ordering::SeqCst) {
        // Wait for new data.
        new_data_captured.wait();

        // Keep processing data until we shut down, or we have processed all
        // available data.
        while !shared.stopping.load(Ordering::SeqCst) {
            let read_index = {
                let indices = lock(&shared.indices);
                debug_assert!(indices.write_count >= indices.read_count);
                // No data to read.
                if indices.read_count == indices.write_count {
                    break;
                }
                indices.read_count
            };

            // Read from the FIFO, and process the data.
            {
                let data = lock(shared.slot(read_index));
                copy_samples_to_bus(&data.samples, shared.frames, &mut audio_bus);
                callback(
                    &audio_bus,
                    data.capture_time,
                    data.volume,
                    &data.audio_glitch_info,
                );
            }

            // The capture thread can overwrite this slot now.
            lock(&shared.indices).read_count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::mpsc;
    use std::sync::Condvar;
    use std::thread::JoinHandle;
    use std::time::Duration;

    use media_base_s1::audio_parameters::Format;
    use media_base_s1::channel_layout::ChannelLayoutConfig;

    const SAMPLE_RATE: i32 = 48000;
    const FRAMES_PER_BUFFER: i32 = SAMPLE_RATE / 200; // 5ms, for testing.
    const TEST_TONE_FREQUENCY: f64 = 440.0;
    const TEST_FIFO_SIZE: i32 = 4;
    const TEST_VOLUME: f64 = 0.567;

    const APM_MAX_USAGE: &str = "Media.Audio.Capture.ProcessingAudioFifo.MaxUsage";
    const APM_OVERRUNS: &str = "Media.Audio.Capture.ProcessingAudioFifo.Overruns";
    const VOICE_MAX_USAGE: &str = "Media.Audio.Capture.VoiceIsolation.ProcessingAudioFifo.MaxUsage";
    const VOICE_OVERRUNS: &str = "Media.Audio.Capture.VoiceIsolation.ProcessingAudioFifo.Overruns";

    /// `base::WaitableEvent` with the AUTOMATIC reset policy.
    #[derive(Default)]
    struct AutoResetEvent {
        signaled: Mutex<bool>,
        condition: Condvar,
    }

    impl WaitableEvent for AutoResetEvent {
        fn signal(&self) {
            *lock(&self.signaled) = true;
            self.condition.notify_one();
        }

        fn wait(&self) {
            let mut signaled = lock(&self.signaled);
            while !*signaled {
                signaled = self
                    .condition
                    .wait(signaled)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            *signaled = false;
        }

        fn timed_wait(&self, max_time: TimeDelta) -> bool {
            let timeout = Duration::from_micros(u64::try_from(max_time.in_micros()).unwrap_or(0));
            let guard = lock(&self.signaled);
            let (mut signaled, _) = self
                .condition
                .wait_timeout_while(guard, timeout, |signaled| !*signaled)
                .unwrap_or_else(PoisonError::into_inner);
            if *signaled {
                *signaled = false;
                true
            } else {
                false
            }
        }
    }

    type Task = Box<dyn FnOnce() + Send>;

    /// A thread that runs the tasks posted to it, in order. Stopping it lets the
    /// queued tasks run, then joins the thread.
    struct StdThread {
        sender: Option<mpsc::Sender<Task>>,
        handle: Option<JoinHandle<()>>,
    }

    impl StdThread {
        fn start() -> Self {
            let (sender, receiver) = mpsc::channel::<Task>();
            let handle = std::thread::spawn(move || {
                for task in receiver {
                    task();
                }
            });
            Self {
                sender: Some(sender),
                handle: Some(handle),
            }
        }
    }

    impl BaseThread for StdThread {
        fn stop(&mut self) {
            self.sender.take();
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    impl ProcessingThread for StdThread {
        fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
            if let Some(sender) = &self.sender {
                let _ = sender.send(task);
            }
        }
    }

    struct StdPlatform;

    impl ProcessingPlatform for StdPlatform {
        fn new_event(&self) -> Arc<dyn WaitableEvent> {
            Arc::new(AutoResetEvent::default())
        }

        fn start_thread(
            &self,
            _name: &str,
            _realtime: bool,
            _realtime_period: TimeDelta,
        ) -> Box<dyn ProcessingThread> {
            Box::new(StdThread::start())
        }
    }

    /// Stands in for `media::SineWaveAudioSource`, which is not in the workspace.
    /// The tests compare the data that is pushed with the data that is processed,
    /// so the content of the tone is not checked.
    struct TestToneSource {
        next_frame: Cell<u64>,
    }

    impl TestToneSource {
        fn fill(&self, audio_bus: &mut AudioBus<'_>) {
            let frames = usize::try_from(audio_bus.frames()).unwrap_or(0);
            let first_frame = self.next_frame.get();
            for channel in 0..audio_bus.channels() {
                for (i, sample) in audio_bus
                    .channel_mut(channel)
                    .iter_mut()
                    .take(frames)
                    .enumerate()
                {
                    let time = (first_frame + i as u64) as f64 / f64::from(SAMPLE_RATE);
                    let phase = 2.0 * std::f64::consts::PI * TEST_TONE_FREQUENCY * time;
                    *sample = phase.sin() as f32;
                }
            }
            self.next_frame.set(first_frame + frames as u64);
        }
    }

    /// `TestCaptureData`. The samples are kept as vectors, so that the data can be
    /// shared with the processing thread. The bus is made when it is pushed.
    struct TestCaptureData {
        channels: Vec<Vec<f32>>,
        capture_time: TimeTicks,
        volume: f64,
        audio_glitch_info: AudioGlitchInfo,
    }

    /// The failures that the processing thread saw. A callback that fails does not
    /// panic, since the test would then wait forever for its event. The test checks
    /// the list after it has waited.
    type Failures = Arc<Mutex<Vec<String>>>;

    fn record(failures: &Failures, errors: Vec<String>) {
        lock(failures).extend(errors);
    }

    fn assert_no_failures(failures: &Failures) {
        let errors = lock(failures).clone();
        assert!(errors.is_empty(), "{errors:?}");
    }

    fn channels_of(audio_bus: &AudioBus<'_>) -> Vec<Vec<f32>> {
        audio_bus
            .all_channels()
            .iter()
            .map(|channel| channel.to_vec())
            .collect()
    }

    fn verify_processing_data(
        expected: &TestCaptureData,
        audio_bus: &AudioBus<'_>,
        capture_time: TimeTicks,
        volume: f64,
        audio_glitch_info: &AudioGlitchInfo,
    ) -> Vec<String> {
        let mut errors = Vec::new();
        let expected_channels: Vec<&[f32]> = expected.channels.iter().map(Vec::as_slice).collect();
        if expected_channels != audio_bus.all_channels() {
            errors.push("audio data differs".to_string());
        }
        if expected.capture_time != capture_time {
            errors.push("capture time differs".to_string());
        }
        if expected.volume != volume {
            errors.push(format!("volume {volume} != {}", expected.volume));
        }
        if expected.audio_glitch_info != *audio_glitch_info {
            errors.push("glitch info differs".to_string());
        }
        errors
    }

    /// Makes a callback from a closure, so that the closure gets the argument types
    /// of the callback.
    fn process_callback(
        callback: impl Fn(&AudioBus<'_>, TimeTicks, f64, &AudioGlitchInfo) + Send + Sync + 'static,
    ) -> ProcessAudioCallback {
        Arc::new(callback)
    }

    fn noop_log() -> LogCallback {
        Box::new(|_: &str| {})
    }

    /// `capture_time += base::Milliseconds(5)`.
    fn capture_time_plus_5ms(capture_time: TimeTicks) -> TimeTicks {
        TimeTicks::from_origin(capture_time.since_origin() + TimeDelta::from_millis(5))
    }

    struct Fixture {
        params: AudioParameters,
        source: TestToneSource,
        fifo: Option<ProcessingAudioFifo>,
        using_fake_event: bool,
        fake_new_capture_event: Arc<AutoResetEvent>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                params: AudioParameters::new(
                    Format::PcmLinear,
                    ChannelLayoutConfig::stereo(),
                    SAMPLE_RATE,
                    FRAMES_PER_BUFFER,
                ),
                source: TestToneSource {
                    next_frame: Cell::new(0),
                },
                fifo: None,
                using_fake_event: false,
                fake_new_capture_event: Arc::new(AutoResetEvent::default()),
            }
        }

        fn new_fifo(
            &self,
            callback: ProcessAudioCallback,
            log_callback: LogCallback,
            fifo_type: FifoType,
            histograms: Histograms,
        ) -> ProcessingAudioFifo {
            ProcessingAudioFifo::new(
                &self.params,
                TEST_FIFO_SIZE,
                callback,
                log_callback,
                fifo_type,
                Box::new(StdPlatform),
                histograms,
            )
        }

        fn setup_fifo(&mut self, callback: ProcessAudioCallback) {
            let mut fifo =
                self.new_fifo(callback, noop_log(), FifoType::Apm, Histograms::default());
            fifo.start();
            self.fifo = Some(fifo);
        }

        fn setup_fifo_with_fake_event(&mut self, callback: ProcessAudioCallback) {
            let mut fifo =
                self.new_fifo(callback, noop_log(), FifoType::Apm, Histograms::default());
            self.using_fake_event = true;
            let fake: Arc<dyn WaitableEvent> = self.fake_new_capture_event.clone();
            fifo.start_for_testing(fake);
            self.fifo = Some(fifo);
        }

        fn fifo(&self) -> &ProcessingAudioFifo {
            self.fifo.as_ref().expect("the fifo is set up")
        }

        fn set_fifo_stopping_flag(&self) {
            self.fifo().shared.stopping.store(true, Ordering::SeqCst);
        }

        fn signal_fake_new_capture_event(&self) {
            assert!(self.using_fake_event);
            self.fake_new_capture_event.signal();
        }

        fn tear_down_fifo(&mut self) {
            if self.using_fake_event {
                // Manually set the FIFO stopping flag, and allow the processing thread to
                // exit, otherwise the stop would wait forever.
                self.set_fifo_stopping_flag();
                self.signal_fake_new_capture_event();
            }
            self.fifo = None;
        }

        fn create_audio_data(&self) -> AudioBus<'static> {
            let mut audio_bus = AudioBus::create_for_params(&self.params);
            self.source.fill(&mut audio_bus);
            audio_bus
        }

        /// Pushes `channels` with the given capture time, volume and glitch info.
        fn push_channels(
            &self,
            channels: &[Vec<f32>],
            capture_time: TimeTicks,
            volume: f64,
            audio_glitch_info: &AudioGlitchInfo,
        ) {
            let mut audio_bus = AudioBus::create_for_params(&self.params);
            for (channel, samples) in channels.iter().enumerate() {
                let Ok(channel) = i32::try_from(channel) else {
                    continue;
                };
                for (out, sample) in audio_bus.channel_mut(channel).iter_mut().zip(samples) {
                    *out = *sample;
                }
            }
            self.fifo()
                .push_data(&audio_bus, capture_time, volume, audio_glitch_info);
        }

        /// `GenerateTestCaptureData()` with the volume of each buffer stepped.
        fn generate_test_capture_data_stepped(&self, count: usize) -> Vec<TestCaptureData> {
            let volume_step = 1.0 / count as f64;
            let mut capture_time = TimeTicks::from_origin(TimeDelta::from_millis(1000));
            (0..count)
                .map(|i| {
                    let data = TestCaptureData {
                        channels: channels_of(&self.create_audio_data()),
                        capture_time,
                        volume: i as f64 * volume_step,
                        audio_glitch_info: AudioGlitchInfo::default(),
                    };
                    capture_time = capture_time_plus_5ms(capture_time);
                    data
                })
                .collect()
        }

        /// `GenerateTestCaptureData()` with a fixed volume.
        fn generate_test_capture_data_with_volume(
            &self,
            count: usize,
            volume: f64,
        ) -> Vec<TestCaptureData> {
            let mut capture_time = TimeTicks::from_origin(TimeDelta::from_millis(1000));
            (0..count)
                .map(|_| {
                    let data = TestCaptureData {
                        channels: channels_of(&self.create_audio_data()),
                        capture_time,
                        volume,
                        audio_glitch_info: AudioGlitchInfo::default(),
                    };
                    capture_time = capture_time_plus_5ms(capture_time);
                    data
                })
                .collect()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            if self.fifo.is_some() {
                self.tear_down_fifo();
            }
        }
    }

    /// Pushes `data` with its own volume and no glitch.
    fn push_capture(fixture: &Fixture, data: &TestCaptureData) {
        fixture.push_channels(
            &data.channels,
            data.capture_time,
            data.volume,
            &AudioGlitchInfo::default(),
        );
    }

    /// Checks the data of a buffer that the processing callback gets, against the
    /// buffer in `expected`, which is the one at `number`.
    fn verify_numbered(
        expected: &[TestCaptureData],
        number: usize,
        audio_bus: &AudioBus<'_>,
        capture_time: TimeTicks,
        volume: f64,
        audio_glitch_info: &AudioGlitchInfo,
    ) -> Vec<String> {
        match expected.get(number) {
            Some(expected) => {
                verify_processing_data(expected, audio_bus, capture_time, volume, audio_glitch_info)
            }
            None => vec!["more buffers than pushed".to_string()],
        }
    }

    #[test]
    fn construct_destroy() {
        let fixture = Fixture::new();
        let fifo = fixture.new_fifo(
            process_callback(|_, _, _, _| {}),
            noop_log(),
            FifoType::Apm,
            Histograms::default(),
        );
        drop(fifo);
    }

    #[test]
    fn construct_start_destroy() {
        let fixture = Fixture::new();
        let mut fifo = fixture.new_fifo(
            process_callback(|_, _, _, _| {}),
            noop_log(),
            FifoType::Apm,
            Histograms::default(),
        );
        fifo.start();
        drop(fifo);
    }

    #[test]
    fn push_data_one_buffer() {
        let mut fixture = Fixture::new();
        let test_data = Arc::new(TestCaptureData {
            channels: channels_of(&fixture.create_audio_data()),
            capture_time: TimeTicks::default(),
            volume: TEST_VOLUME,
            audio_glitch_info: AudioGlitchInfo {
                duration: TimeDelta::from_millis(123),
                count: 5,
            },
        });

        let data_processed = Arc::new(AutoResetEvent::default());
        let failures: Failures = Arc::default();

        // The processing callback should receive the same data that was pushed into the
        // fifo.
        let expected = Arc::clone(&test_data);
        let processed = Arc::clone(&data_processed);
        let thread_failures = Arc::clone(&failures);
        fixture.setup_fifo(process_callback(
            move |audio_bus, capture_time, volume, audio_glitch_info| {
                let errors = verify_processing_data(
                    &expected,
                    audio_bus,
                    capture_time,
                    volume,
                    audio_glitch_info,
                );
                record(&thread_failures, errors);
                processed.signal();
            },
        ));

        fixture.push_channels(
            &test_data.channels,
            test_data.capture_time,
            test_data.volume,
            &test_data.audio_glitch_info,
        );

        data_processed.wait();
        assert_no_failures(&failures);
    }

    #[test]
    fn push_data_multiple_buffers_single_batch() {
        // Stay below the FIFO's size to avoid dropping buffers.
        let number_of_buffers = TEST_FIFO_SIZE as usize;

        let mut fixture = Fixture::new();
        let capture_buffers =
            Arc::new(fixture.generate_test_capture_data_stepped(number_of_buffers));

        let all_data_processed = Arc::new(AutoResetEvent::default());
        let buffer_number = Arc::new(Mutex::new(0usize));
        let failures: Failures = Arc::default();

        // Callbacks should receive buffers from |capture_buffers| in the order in which
        // they are pushed.
        let buffers = Arc::clone(&capture_buffers);
        let number = Arc::clone(&buffer_number);
        let done = Arc::clone(&all_data_processed);
        let thread_failures = Arc::clone(&failures);
        fixture.setup_fifo(process_callback(
            move |audio_bus, capture_time, volume, audio_glitch_info| {
                let mut buffer_number = lock(&number);
                let errors = verify_numbered(
                    &buffers,
                    *buffer_number,
                    audio_bus,
                    capture_time,
                    volume,
                    audio_glitch_info,
                );
                record(&thread_failures, errors);
                *buffer_number += 1;
                if *buffer_number == number_of_buffers {
                    done.signal();
                }
            },
        ));

        // Push all data at once.
        for data in capture_buffers.iter() {
            push_capture(&fixture, data);
        }

        all_data_processed.wait();
        assert_eq!(*lock(&buffer_number), number_of_buffers);
        assert_no_failures(&failures);
    }

    #[test]
    fn push_data_multiple_buffers_wait_between_buffers() {
        // Make sure push enough buffers to overwrite old ones.
        let number_of_buffers = TEST_FIFO_SIZE as usize * 3;

        let mut fixture = Fixture::new();
        let capture_buffers =
            Arc::new(fixture.generate_test_capture_data_stepped(number_of_buffers));

        let single_buffer_processed = Arc::new(AutoResetEvent::default());
        let buffer_number = Arc::new(Mutex::new(0usize));
        let failures: Failures = Arc::default();

        let buffers = Arc::clone(&capture_buffers);
        let number = Arc::clone(&buffer_number);
        let done = Arc::clone(&single_buffer_processed);
        let thread_failures = Arc::clone(&failures);
        fixture.setup_fifo(process_callback(
            move |audio_bus, capture_time, volume, audio_glitch_info| {
                let mut buffer_number = lock(&number);
                let errors = verify_numbered(
                    &buffers,
                    *buffer_number,
                    audio_bus,
                    capture_time,
                    volume,
                    audio_glitch_info,
                );
                record(&thread_failures, errors);
                *buffer_number += 1;
                done.signal();
            },
        ));

        // Wait for the previous buffer to be processed before pushing a new one. This
        // should guarantee we never drop buffers.
        for data in capture_buffers.iter() {
            push_capture(&fixture, data);
            single_buffer_processed.wait();
        }
        assert_eq!(*lock(&buffer_number), number_of_buffers);
        assert_no_failures(&failures);
    }

    #[test]
    fn processes_all_available_data() {
        // Stay below the FIFO's size to avoid dropping buffers.
        let number_of_buffers = TEST_FIFO_SIZE as usize;

        let mut fixture = Fixture::new();
        let capture_buffers =
            Arc::new(fixture.generate_test_capture_data_stepped(number_of_buffers));

        let any_buffer_processed = Arc::new(AutoResetEvent::default());
        let all_buffers_processed = Arc::new(AutoResetEvent::default());
        let buffer_number = Arc::new(Mutex::new(0usize));
        let failures: Failures = Arc::default();

        let buffers = Arc::clone(&capture_buffers);
        let number = Arc::clone(&buffer_number);
        let any = Arc::clone(&any_buffer_processed);
        let all = Arc::clone(&all_buffers_processed);
        let thread_failures = Arc::clone(&failures);
        // The processing thread won't be woken up when new data is pushed.
        fixture.setup_fifo_with_fake_event(process_callback(
            move |audio_bus, capture_time, volume, audio_glitch_info| {
                let mut buffer_number = lock(&number);
                let errors = verify_numbered(
                    &buffers,
                    *buffer_number,
                    audio_bus,
                    capture_time,
                    volume,
                    audio_glitch_info,
                );
                record(&thread_failures, errors);
                *buffer_number += 1;
                any.signal();
                if *buffer_number == number_of_buffers {
                    all.signal();
                }
            },
        ));

        // Push all data.
        for data in capture_buffers.iter() {
            push_capture(&fixture, data);
        }

        // No data should have been processed by now.
        assert!(!any_buffer_processed.timed_wait(TimeDelta::from_millis(10)));
        assert_eq!(*lock(&buffer_number), 0);

        // The processing thread should process all pending data at once.
        fixture.signal_fake_new_capture_event();

        all_buffers_processed.wait();
        assert_no_failures(&failures);
    }

    #[test]
    fn no_data_to_process() {
        let mut fixture = Fixture::new();
        let processing_callback_called = Arc::new(AutoResetEvent::default());
        let failures: Failures = Arc::default();

        let called = Arc::clone(&processing_callback_called);
        let thread_failures = Arc::clone(&failures);
        fixture.setup_fifo_with_fake_event(process_callback(
            move |_audio_bus, _capture_time, _volume, _audio_glitch_info| {
                record(
                    &thread_failures,
                    vec!["processing callback unexpectedly called".to_string()],
                );
                called.signal();
            },
        ));

        // Wake up the processing thread without any queued data. This might not happen in
        // practice, but the processing thread should be resilient to race conditions
        // nonetheless.
        fixture.signal_fake_new_capture_event();

        assert!(!processing_callback_called.timed_wait(TimeDelta::from_millis(10)));
        assert_no_failures(&failures);
    }

    #[test]
    fn dont_process_pending_data_during_stop() {
        let mut fixture = Fixture::new();
        let processing_callback_called = Arc::new(AutoResetEvent::default());
        let failures: Failures = Arc::default();

        let called = Arc::clone(&processing_callback_called);
        let thread_failures = Arc::clone(&failures);
        fixture.setup_fifo_with_fake_event(process_callback(
            move |_audio_bus, _capture_time, _volume, _audio_glitch_info| {
                record(
                    &thread_failures,
                    vec!["processing callback unexpectedly called".to_string()],
                );
                called.signal();
            },
        ));

        // Push data into the FIFO, without calling signal_fake_new_capture_event().
        let audio_bus = fixture.create_audio_data();
        fixture.fifo().push_data(
            &audio_bus,
            TimeTicks::default(),
            TEST_VOLUME,
            &AudioGlitchInfo::default(),
        );

        // The pushed data should not be processed when we stop and destroy the FIFO.
        fixture.tear_down_fifo();

        assert!(!processing_callback_called.timed_wait(TimeDelta::from_millis(10)));
        assert_no_failures(&failures);
    }

    #[derive(Default)]
    struct DroppedFramesState {
        total_buffers_processed: usize,
        glitch_info_was_verified: bool,
    }

    #[test]
    fn fifo_full_dropped_frames_saves_glitch_info() {
        let number_of_buffers = TEST_FIFO_SIZE as usize;

        let max_volume = 1.0;
        let min_volume = 0.0;

        let mut fixture = Fixture::new();
        let mut initial_buffers =
            fixture.generate_test_capture_data_with_volume(number_of_buffers, max_volume);
        let dropped_buffers =
            fixture.generate_test_capture_data_with_volume(number_of_buffers, max_volume);

        // Set the last buffer's volume to min_volume, to help the test's control flow. It
        // identifies when all buffers are done processing.
        if let Some(last) = initial_buffers.last_mut() {
            last.volume = min_volume;
        }

        let buffer_batch_processed = Arc::new(AutoResetEvent::default());

        // Keep track of how many buffers we have processed. The first one after dropped
        // buffers should have glitch info.
        let state = Arc::new(Mutex::new(DroppedFramesState::default()));
        let expected_buffer_with_glitch_info = initial_buffers.len() + 1;
        let expected_glitch_info = AudioGlitchInfo {
            count: dropped_buffers.len() as u32,
            duration: fixture
                .params
                .get_buffer_duration()
                .mul(dropped_buffers.len() as i64),
        };
        let failures: Failures = Arc::default();

        let thread_state = Arc::clone(&state);
        let done = Arc::clone(&buffer_batch_processed);
        let thread_failures = Arc::clone(&failures);
        fixture.setup_fifo_with_fake_event(process_callback(
            move |_audio_bus, _capture_time, volume, audio_glitch_info| {
                let should_have_glitch_info = {
                    let mut state = lock(&thread_state);
                    state.total_buffers_processed += 1;
                    state.total_buffers_processed == expected_buffer_with_glitch_info
                };

                let mut errors = Vec::new();
                if should_have_glitch_info {
                    if audio_glitch_info.count != expected_glitch_info.count {
                        errors.push("glitch count differs".to_string());
                    }
                    if audio_glitch_info.duration != expected_glitch_info.duration {
                        errors.push("glitch duration differs".to_string());
                    }
                    lock(&thread_state).glitch_info_was_verified = true;
                } else {
                    if audio_glitch_info.count != 0 {
                        errors.push("unexpected glitch count".to_string());
                    }
                    if audio_glitch_info.duration != TimeDelta::default() {
                        errors.push("unexpected glitch duration".to_string());
                    }
                }
                record(&thread_failures, errors);

                // min_volume is a special value that marks the end of the batch.
                if volume == min_volume {
                    done.signal();
                }
            },
        ));

        // Push all the initial buffers, filling up the fifo completely. The processing
        // thread is not woken, since the fake event is not signaled.
        for buffer in &initial_buffers {
            push_capture(&fixture, buffer);
        }

        // Push in more buffers, which should all be dropped.
        for buffer in &initial_buffers {
            push_capture(&fixture, buffer);
        }

        // Allow the FIFO to process data, and wait until it is done with all the data from
        // |initial_buffers|.
        fixture.signal_fake_new_capture_event();
        buffer_batch_processed.wait();

        // Send in two extra buffers. When the first one is processed, it has the glitch
        // info, which is compared with |expected_glitch_info|.
        let extra_buffer = &initial_buffers[0];
        fixture.push_channels(
            &extra_buffer.channels,
            extra_buffer.capture_time,
            max_volume,
            &AudioGlitchInfo::default(),
        );
        fixture.signal_fake_new_capture_event();

        // The second buffer uses min_volume, to end the batch. It also shows that no more
        // glitch info is given.
        fixture.push_channels(
            &extra_buffer.channels,
            extra_buffer.capture_time,
            min_volume,
            &AudioGlitchInfo::default(),
        );
        fixture.signal_fake_new_capture_event();
        buffer_batch_processed.wait();

        assert!(lock(&state).glitch_info_was_verified);
        assert_no_failures(&failures);
    }

    #[test]
    fn stop_during_batch_process() {
        let number_of_buffers = TEST_FIFO_SIZE as usize;

        let mut fixture = Fixture::new();
        let capture_buffers = fixture.generate_test_capture_data_stepped(number_of_buffers);

        let any_buffer_processed = Arc::new(AutoResetEvent::default());
        let stop_flag_set = Arc::new(AutoResetEvent::default());
        let number_of_calls = Arc::new(Mutex::new(0i32));
        let failures: Failures = Arc::default();

        let any = Arc::clone(&any_buffer_processed);
        let stop = Arc::clone(&stop_flag_set);
        let calls = Arc::clone(&number_of_calls);
        let thread_failures = Arc::clone(&failures);
        fixture.setup_fifo_with_fake_event(process_callback(
            move |_audio_bus, _capture_time, _volume, _audio_glitch_info| {
                // Only one processing callback should run, since setting the stopping flag
                // prevents further data from being processed.
                let mut calls = lock(&calls);
                *calls += 1;
                if *calls > 1 {
                    record(&thread_failures, vec!["more than one call".to_string()]);
                }
                drop(calls);

                any.signal();
                stop.wait();
            },
        ));

        // Queue data but don't process it.
        for data in &capture_buffers {
            push_capture(&fixture, data);
        }

        // Process a single buffer.
        fixture.signal_fake_new_capture_event();
        any_buffer_processed.wait();

        // Simulate StopProcessingLoop() being called, without stopping the processing
        // thread.
        fixture.set_fifo_stopping_flag();
        stop_flag_set.signal();

        // The remaining buffers in the FIFO should not be processed.
        assert!(!any_buffer_processed.timed_wait(TimeDelta::from_millis(10)));
        assert_eq!(*lock(&number_of_calls), 1);

        // Explicitly destroy the FIFO, so that the thread has stopped.
        fixture.tear_down_fifo();
        assert_no_failures(&failures);
    }

    /// Pushes 1000 buffers into a fifo that is not started. Returns the message that
    /// the stats reporter logs, and the histograms.
    fn push_into_stats_fifo(fifo_type: FifoType) -> (String, Histograms) {
        let fixture = Fixture::new();
        let histograms = Histograms::default();
        let logged = Rc::new(RefCell::new(String::new()));
        let sink = Rc::clone(&logged);
        let log_callback: LogCallback = Box::new(move |message: &str| {
            *sink.borrow_mut() = message.to_string();
        });

        let audio_data = fixture.create_audio_data();
        {
            let fifo = fixture.new_fifo(
                process_callback(|_, _, _, _| {}),
                log_callback,
                fifo_type,
                histograms.clone(),
            );
            for _ in 0..1000 {
                fifo.push_data(
                    &audio_data,
                    TimeTicks::default(),
                    TEST_VOLUME,
                    &AudioGlitchInfo::default(),
                );
            }
        }
        let message = logged.borrow().clone();
        (message, histograms)
    }

    #[test]
    fn apm_stats_reporter_logs_and_metrics() {
        let (logged_message, histograms) = push_into_stats_fifo(FifoType::Apm);

        assert!(
            logged_message.starts_with("~ProcessingFifo()"),
            "{logged_message}"
        );
        assert!(
            logged_message.contains("total_callbacks=1000"),
            "{logged_message}"
        );
        assert_eq!(histograms.total(APM_MAX_USAGE), 1);
        assert_eq!(histograms.total(APM_OVERRUNS), 1);
        assert_eq!(histograms.total(VOICE_MAX_USAGE), 0);
        assert_eq!(histograms.total(VOICE_OVERRUNS), 0);
    }

    #[test]
    fn voice_isolation_stats_reporter_logs_and_metrics() {
        let (logged_message, histograms) = push_into_stats_fifo(FifoType::VoiceIsolation);

        assert!(
            logged_message.starts_with("~ProcessingFifo()"),
            "{logged_message}"
        );
        assert!(
            logged_message.contains("total_callbacks=1000"),
            "{logged_message}"
        );
        assert_eq!(histograms.total(VOICE_MAX_USAGE), 1);
        assert_eq!(histograms.total(VOICE_OVERRUNS), 1);
        assert_eq!(histograms.total(APM_MAX_USAGE), 0);
        assert_eq!(histograms.total(APM_OVERRUNS), 0);
    }
}
