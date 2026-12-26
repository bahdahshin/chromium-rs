// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/audio_pipe_reader.{h,cc}`.
//!
//! The reader reads from a named pipe to which an audio server (PulseAudio)
//! writes the sound that is played back, and sends the data to its observers.
//!
//! The C++ class runs on a dedicated I/O thread, with a file watcher, a file
//! descriptor watcher and a timer. Here those are the methods of
//! [`AudioPipeEnvironment`], which the caller supplies. The reader runs on the
//! thread of its task runner. Its observers are notified on that thread, and
//! the C++ thread-safe observer list is the single-thread list here.
//!
//! The C++ `scoped_refptr<AudioPipeReader>` is [`AudioPipeReaderRef`]. When the
//! last of those is released, `AudioPipeReaderTraits::destruct` posts the
//! deletion to the audio thread, as the C++ `Destruct` does.

use std::any::Any;
use std::cell::RefCell;
use std::fs::File;
use std::io::Read;
use std::ops::Deref;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_proto::remoting::proto::audio::{
    AudioPacket_BytesPerSample, AudioPacket_Channels, AudioPacket_SamplingRate,
};
use remoting_protocol_s1::pairing_registry::SingleThreadTaskRunner;

/// PulseAudio's module-pipe-sink must be configured with these parameters for
/// the sink that is read (`kSamplingRate`).
pub const SAMPLING_RATE: AudioPacket_SamplingRate = AudioPacket_SamplingRate::SAMPLING_RATE_48000;

/// The number of bytes per sample (`kBytesPerSample`).
pub const BYTES_PER_SAMPLE: AudioPacket_BytesPerSample =
    AudioPacket_BytesPerSample::BYTES_PER_SAMPLE_2;

/// The number of channels (`kChannels`).
pub const CHANNELS: AudioPacket_Channels = AudioPacket_Channels::CHANNELS_STEREO;

/// `O_NONBLOCK` on Linux.
const O_NONBLOCK: i32 = 0o4000;

/// `PIPE_BUF` on Linux. It is the value of `fpathconf(_PC_PIPE_BUF)` when that
/// call fails, which the C++ also uses as the fallback.
const DEFAULT_PIPE_BUFFER_SIZE: i64 = 4096;

/// Milliseconds in a second (`base::Time::kMillisecondsPerSecond`).
const MILLISECONDS_PER_SECOND: i64 = 1000;

/// `StreamObserver`: receives the data that is read from the pipe.
pub trait StreamObserver {
    /// Called with the data read from the pipe, on the reader's thread.
    fn on_data_read(&self, data: Rc<Vec<u8>>);
}

/// Runs when a file in the watched directory changes: the path, and whether there was an error.
pub type DirectoryChangeCallback = Box<dyn Fn(&Path, bool)>;

/// The operating system services that the reader uses, which are supplied by
/// the caller. Each guard returned stops its watch or timer when it is dropped.
pub trait AudioPipeEnvironment {
    /// `FilePathWatcher::Watch` on `dir`, recursively. Runs `on_change` with the
    /// path that changed, and whether there was an error. Returns `None` if the
    /// watch could not be started.
    fn watch_directory(
        &self,
        dir: &Path,
        on_change: DirectoryChangeCallback,
    ) -> Option<Box<dyn Any>>;

    /// `FileDescriptorWatcher::WatchReadable` on `pipe`. Runs `on_readable`
    /// when the pipe can be read.
    fn watch_readable(&self, pipe: &File, on_readable: Box<dyn Fn()>) -> Box<dyn Any>;

    /// `RepeatingTimer::Start`: runs `on_fire` every `period`.
    fn start_repeating_timer(&self, period: TimeDelta, on_fire: Box<dyn Fn()>) -> Box<dyn Any>;

    /// `fpathconf(fd, _PC_PIPE_BUF)`. Returns `None` on error.
    fn pipe_buffer_size(&self, pipe: &File) -> Option<i64>;

    /// `base::TimeTicks::Now()`.
    fn now_ticks(&self) -> TimeTicks;
}

/// `AudioPipeReaderTraits`: how the last reference to a reader is released.
pub struct AudioPipeReaderTraits;

impl AudioPipeReaderTraits {
    /// `AudioPipeReaderTraits::Destruct`: destroys `reader` on the audio thread,
    /// by posting the deletion to its task runner.
    fn destruct(reader: Rc<AudioPipeReader>) {
        let task_runner = reader.task_runner.clone();
        task_runner.post_task(Box::new(move || drop(reader)));
    }
}

/// A reference to an `AudioPipeReader`, the C++ `scoped_refptr`. Releasing the
/// last one destroys the reader on the audio thread.
pub struct AudioPipeReaderRef(Rc<AudioPipeReader>);

impl Deref for AudioPipeReaderRef {
    type Target = AudioPipeReader;

    fn deref(&self) -> &AudioPipeReader {
        &self.0
    }
}

impl Drop for AudioPipeReaderRef {
    fn drop(&mut self) {
        let reader = self.0.clone();
        // Count the reference held by `self` and the clone made here.
        if Rc::strong_count(&reader) == 2 {
            AudioPipeReaderTraits::destruct(reader);
        }
    }
}

/// The state that changes while the reader runs.
struct State {
    /// The pipe, if it is open. `None` is the C++ invalid `base::File`.
    pipe: Option<File>,
    /// The watcher of the directory that holds the pipe. The pipe is re-opened
    /// when the directory changes.
    file_watcher: Option<Box<dyn Any>>,
    /// Watches the pipe until it is readable. Dropping it stops the watch.
    pipe_watch: Option<Box<dyn Any>>,
    /// Timer that reads the pipe at each `capture_period`. `None` when stopped.
    timer: Option<Box<dyn Any>>,
    /// Size of the pipe buffer.
    pipe_buffer_size: i64,
    /// Period between pipe reads.
    capture_period: TimeDelta,
    /// Time when capturing was started.
    started_time: TimeTicks,
    /// Stream position of the last capture in bytes. Its zero position is
    /// `started_time`. It is always a multiple of the sample size.
    last_capture_position: i64,
    /// Bytes left over from the previous read.
    left_over_bytes: Vec<u8>,
}

/// Reads from a named pipe and sends the data to the observers.
pub struct AudioPipeReader {
    task_runner: Rc<dyn SingleThreadTaskRunner>,
    pipe_path: PathBuf,
    environment: Rc<dyn AudioPipeEnvironment>,
    observers: ObserverList<dyn StreamObserver>,
    state: RefCell<State>,
    /// This reader, for the callbacks of the watchers and the timer.
    self_weak: Weak<AudioPipeReader>,
}

/// `kSampleBytesPerSecond`.
fn sample_bytes_per_second() -> i64 {
    i64::from(SAMPLING_RATE.0) * i64::from(CHANNELS.0) * i64::from(BYTES_PER_SAMPLE.0)
}

/// Opens `path` for reading without blocking, as `open(O_RDONLY | O_NONBLOCK)`
/// does. Returns `None` if it fails.
fn open_pipe(path: &Path) -> Option<File> {
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open(path)
        .ok()
}

impl AudioPipeReader {
    /// Creates a reader for the pipe at `pipe_path`, and starts it on the thread
    /// of `task_runner`. The start is posted before the reader is returned, so
    /// the reader stays alive until then.
    pub fn create(
        task_runner: Rc<dyn SingleThreadTaskRunner>,
        pipe_path: &Path,
        environment: Rc<dyn AudioPipeEnvironment>,
    ) -> AudioPipeReaderRef {
        let reader = Rc::new_cyclic(|self_weak| {
            AudioPipeReader::new(
                task_runner.clone(),
                pipe_path,
                environment,
                self_weak.clone(),
            )
        });
        let posted = reader.clone();
        task_runner.post_task(Box::new(move || posted.start_on_audio_thread()));
        AudioPipeReaderRef(reader)
    }

    fn new(
        task_runner: Rc<dyn SingleThreadTaskRunner>,
        pipe_path: &Path,
        environment: Rc<dyn AudioPipeEnvironment>,
        self_weak: Weak<AudioPipeReader>,
    ) -> Self {
        Self {
            task_runner,
            pipe_path: pipe_path.to_path_buf(),
            environment,
            observers: ObserverList::default(),
            state: RefCell::new(State {
                pipe: None,
                file_watcher: None,
                pipe_watch: None,
                timer: None,
                pipe_buffer_size: 0,
                capture_period: TimeDelta::default(),
                started_time: TimeTicks::default(),
                last_capture_position: 0,
                left_over_bytes: Vec::new(),
            }),
            self_weak,
        }
    }

    /// Registers an observer. Each observer receives data on the thread on which
    /// it was registered, and is not called after `remove_observer()`.
    pub fn add_observer(&self, observer: &Rc<dyn StreamObserver>) {
        self.observers.add(observer);
    }

    /// Unregisters an observer.
    pub fn remove_observer(&self, observer: &Rc<dyn StreamObserver>) {
        self.observers.remove(observer);
    }

    /// A weak reference to this reader, for the callbacks of the watchers. The
    /// callbacks do nothing once the reader is gone.
    fn weak(&self) -> Weak<AudioPipeReader> {
        self.self_weak.clone()
    }

    fn start_on_audio_thread(&self) {
        debug_assert!(self.task_runner.belongs_to_current_thread());
        let weak = self.weak();
        let watcher = self.environment.watch_directory(
            self.pipe_path.parent().unwrap_or_else(|| Path::new("")),
            Box::new(move |path, error| {
                if let Some(reader) = weak.upgrade() {
                    reader.on_directory_changed(path, error);
                }
            }),
        );
        // A failed watch is logged in C++, and the reader still tries to open
        // the pipe.
        self.state.borrow_mut().file_watcher = watcher;

        self.try_open_pipe();
    }

    fn on_directory_changed(&self, _path: &Path, error: bool) {
        debug_assert!(self.task_runner.belongs_to_current_thread());
        if error {
            // The C++ logs the error and does nothing else.
            return;
        }

        self.try_open_pipe();
    }

    fn try_open_pipe(&self) {
        debug_assert!(self.task_runner.belongs_to_current_thread());

        let new_pipe = open_pipe(&self.pipe_path);

        // If both the old and the new pipe are open, compare their inodes. If
        // the inode has not changed, there is nothing to do.
        {
            let state = self.state.borrow();
            if let (Some(new_pipe), Some(old_pipe)) = (&new_pipe, &state.pipe) {
                if let (Ok(old_stat), Ok(new_stat)) = (old_pipe.metadata(), new_pipe.metadata()) {
                    if old_stat.ino() == new_stat.ino() {
                        return;
                    }
                }
            }
        }

        let mut state = self.state.borrow_mut();
        state.pipe_watch = None;
        state.timer = None;

        state.pipe = new_pipe;

        let Some(pipe) = state.pipe.as_ref() else {
            return;
        };
        // Get the buffer size of the pipe. If that fails, the C++ logs the error
        // and uses 4096.
        let buffer_size = match self.environment.pipe_buffer_size(pipe) {
            Some(size) if size >= 0 => size,
            _ => DEFAULT_PIPE_BUFFER_SIZE,
        };
        state.pipe_buffer_size = buffer_size;

        // Read from the pipe twice per buffer length, to avoid starving the
        // stream. `Seconds(1) * size / bytes_per_second / 2`.
        let period_micros = 1_000_000i64
            .wrapping_mul(buffer_size)
            .wrapping_div(sample_bytes_per_second())
            .wrapping_div(2);
        state.capture_period = TimeDelta::from_micros(period_micros);

        drop(state);
        self.wait_for_pipe_readable();
    }

    fn start_timer(&self) {
        debug_assert!(self.task_runner.belongs_to_current_thread());
        let weak = self.weak();
        let mut state = self.state.borrow_mut();
        state.pipe_watch = None;
        state.started_time = self.environment.now_ticks();
        state.last_capture_position = 0;
        let period = state.capture_period;
        // The timer is stopped by dropping its guard.
        state.timer = Some(self.environment.start_repeating_timer(
            period,
            Box::new(move || {
                if let Some(reader) = weak.upgrade() {
                    reader.do_capture();
                }
            }),
        ));
    }

    fn do_capture(&self) {
        debug_assert!(self.task_runner.belongs_to_current_thread());

        let sample_bytes = sample_bytes_per_second();
        let frame_bytes = i64::from(CHANNELS.0) * i64::from(BYTES_PER_SAMPLE.0);

        let data = {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.pipe.is_some());

            // Work out how much to read from the pipe. PulseAudio does not
            // control how much data it writes, so the stream is paced here.
            let stream_position = self.environment.now_ticks() - state.started_time;
            let stream_position_bytes =
                stream_position.in_millis().wrapping_mul(sample_bytes) / MILLISECONDS_PER_SECOND;
            let bytes_to_read = stream_position_bytes - state.last_capture_position;

            let mut data = std::mem::take(&mut state.left_over_bytes);
            let mut pos = data.len();
            // A negative count cannot be a size, so nothing is read then.
            let to_read = usize::try_from(bytes_to_read).unwrap_or(0);
            data.resize(pos.saturating_add(to_read), 0);

            while let (Some(buffer), Some(pipe)) = (data.get_mut(pos..), state.pipe.as_mut()) {
                if buffer.is_empty() {
                    break;
                }
                match pipe.read(buffer) {
                    Ok(read) if read > 0 => pos += read,
                    // EOF, or no data yet. The C++ logs real read errors.
                    _ => break,
                }
            }

            // Stop reading from the pipe if PulseAudio is not writing anything.
            if pos == 0 {
                drop(state);
                self.wait_for_pipe_readable();
                return;
            }

            // Keep the incomplete samples for later. Each packet holds a whole
            // number of samples.
            let incomplete_samples_bytes =
                usize::try_from(i64::try_from(pos).unwrap_or(i64::MAX) % frame_bytes).unwrap_or(0);
            let keep_from = pos - incomplete_samples_bytes;
            state.left_over_bytes = data.get(keep_from..pos).unwrap_or_default().to_vec();
            data.truncate(keep_from);

            state.last_capture_position += i64::try_from(data.len()).unwrap_or(i64::MAX);
            // PulseAudio normally keeps the pipe buffer full, so `bytes_to_read`
            // is read. If it does not, keep the position in step with the time.
            if stream_position_bytes - state.last_capture_position > state.pipe_buffer_size {
                state.last_capture_position = stream_position_bytes - state.pipe_buffer_size;
            }
            debug_assert!(state.last_capture_position <= stream_position_bytes);
            data
        };

        // Notify the observers asynchronously, with no borrow held.
        let data = Rc::new(data);
        self.observers
            .notify(|observer| observer.on_data_read(data.clone()));
    }

    fn wait_for_pipe_readable(&self) {
        let weak = self.weak();
        let mut state = self.state.borrow_mut();
        state.timer = None;
        debug_assert!(state.pipe_watch.is_none());
        let Some(pipe) = state.pipe.as_ref() else {
            return;
        };
        state.pipe_watch = Some(self.environment.watch_readable(
            pipe,
            Box::new(move || {
                if let Some(reader) = weak.upgrade() {
                    reader.start_timer();
                }
            }),
        ));
    }
}

#[cfg(test)]
mod tests {
    //! The C++ tests use a real FIFO, a file watcher and a thread. These tests
    //! use a regular file as the pipe, and a fake environment whose watchers and
    //! timer run when the test calls them, and whose clock the test advances.
    //! The reader's logic is the same.

    use super::*;
    use std::cell::Cell;
    use std::collections::VecDeque;
    use std::fs;
    use std::io::Write;
    use std::rc::Weak as RcWeak;

    /// A task runner that runs the posted tasks when the test pumps it.
    #[derive(Default)]
    struct FakeRunner {
        tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    }

    impl FakeRunner {
        fn run_pending(&self) {
            loop {
                let task = self.tasks.borrow_mut().pop_front();
                match task {
                    Some(task) => task(),
                    None => break,
                }
            }
        }
    }

    impl SingleThreadTaskRunner for FakeRunner {
        fn belongs_to_current_thread(&self) -> bool {
            true
        }

        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push_back(task);
        }
    }

    /// A directory callback, held by the fake environment.
    type DirectoryCallback = Rc<dyn Fn(&Path, bool)>;

    /// A watcher, or a timer, that runs its callback while its guard is alive.
    type Slot<F> = RefCell<Option<(RcWeak<()>, F)>>;

    /// The state of the fake environment, which the test controls.
    #[derive(Default)]
    struct Events {
        /// The fake clock, in microseconds.
        now_micros: Cell<i64>,
        directory: Slot<DirectoryCallback>,
        readable: Slot<Rc<dyn Fn()>>,
        timer: Slot<Rc<dyn Fn()>>,
    }

    impl Events {
        fn register<F: ?Sized>(slot: &Slot<Rc<F>>, callback: Rc<F>) -> Box<dyn Any> {
            let guard = Rc::new(());
            *slot.borrow_mut() = Some((Rc::downgrade(&guard), callback));
            Box::new(guard)
        }

        fn fire_directory(&self, path: &Path) {
            let callback = Self::live(&self.directory);
            if let Some(callback) = callback {
                callback(path, false);
            }
        }

        /// Returns the callback of a slot if its guard is alive. The borrow ends
        /// before the callback runs, since the callback may change the slot.
        fn live<F: Clone>(slot: &Slot<F>) -> Option<F> {
            let entry = slot.borrow();
            let (guard, callback) = entry.as_ref()?;
            guard.upgrade()?;
            Some(callback.clone())
        }

        fn advance(&self, micros: i64) {
            self.now_micros.set(self.now_micros.get() + micros);
        }
    }

    struct FakeEnvironment(Rc<Events>);

    impl AudioPipeEnvironment for FakeEnvironment {
        fn watch_directory(
            &self,
            _dir: &Path,
            on_change: DirectoryChangeCallback,
        ) -> Option<Box<dyn Any>> {
            let callback: DirectoryCallback = Rc::from(on_change);
            Some(Events::register(&self.0.directory, callback))
        }

        fn watch_readable(&self, _pipe: &File, on_readable: Box<dyn Fn()>) -> Box<dyn Any> {
            let callback: Rc<dyn Fn()> = Rc::from(on_readable);
            Events::register(&self.0.readable, callback)
        }

        fn start_repeating_timer(
            &self,
            _period: TimeDelta,
            on_fire: Box<dyn Fn()>,
        ) -> Box<dyn Any> {
            let callback: Rc<dyn Fn()> = Rc::from(on_fire);
            Events::register(&self.0.timer, callback)
        }

        fn pipe_buffer_size(&self, _pipe: &File) -> Option<i64> {
            Some(4096)
        }

        fn now_ticks(&self) -> TimeTicks {
            TimeTicks::from_origin(TimeDelta::from_micros(self.0.now_micros.get()))
        }
    }

    /// Collects the data that the reader sends.
    #[derive(Default)]
    struct Collector(RefCell<Vec<u8>>);

    impl StreamObserver for Collector {
        fn on_data_read(&self, data: Rc<Vec<u8>>) {
            self.0.borrow_mut().extend_from_slice(&data);
        }
    }

    struct Harness {
        dir: PathBuf,
        path: PathBuf,
        runner: Rc<FakeRunner>,
        events: Rc<Events>,
        _reader: AudioPipeReaderRef,
        collector: Rc<Collector>,
        _observer: Rc<dyn StreamObserver>,
    }

    impl Harness {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join(format!(
                "audio_pipe_reader_test_{}_{}_{}",
                std::process::id(),
                nanos,
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            let path = dir.join("test_pipe");

            let runner = Rc::new(FakeRunner::default());
            let events = Rc::new(Events::default());
            let environment: Rc<dyn AudioPipeEnvironment> =
                Rc::new(FakeEnvironment(events.clone()));
            let reader = AudioPipeReader::create(runner.clone(), &path, environment);
            let collector = Rc::new(Collector::default());
            let observer: Rc<dyn StreamObserver> = collector.clone();
            reader.add_observer(&observer);
            runner.run_pending();
            Self {
                dir,
                path,
                runner,
                events,
                _reader: reader,
                collector,
                _observer: observer,
            }
        }

        /// Runs the events until `expected` bytes have been received. Each step
        /// advances the fake clock by 10 ms, then runs the timer, or the
        /// readable watch if there is no timer.
        fn wait_for_input(&self, expected: usize) {
            for _ in 0..100_000 {
                if self.collector.0.borrow().len() >= expected {
                    return;
                }
                let timer = Events::live(&self.events.timer);
                let readable = Events::live(&self.events.readable);
                if let Some(timer) = timer {
                    timer();
                } else if let Some(readable) = readable {
                    readable();
                }
                self.events.advance(10_000);
                self.runner.run_pending();
            }
            panic!("no data arrived");
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn create_and_destroy_pipe() {
        let h = Harness::new();
        // Create the pipe, write "ABCD", and wait for it.
        let mut output = fs::File::create(&h.path).unwrap();
        h.events.fire_directory(&h.path);
        output.write_all(b"ABCD").unwrap();
        h.wait_for_input(4);
        // Delete the pipe, then create it again.
        drop(output);
        fs::remove_file(&h.path).unwrap();
        h.events.fire_directory(&h.path);

        let mut output = fs::File::create(&h.path).unwrap();
        h.events.fire_directory(&h.path);
        output.write_all(b"abcd").unwrap();
        h.wait_for_input(8);
        drop(output);
        fs::remove_file(&h.path).unwrap();
        h.events.fire_directory(&h.path);

        assert_eq!(*h.collector.0.borrow(), b"ABCDabcd".to_vec());
    }

    #[test]
    fn pacing() {
        let h = Harness::new();
        let test_data_size =
            i64::from(SAMPLING_RATE.0) * i64::from(CHANNELS.0) * i64::from(BYTES_PER_SAMPLE.0) / 2;
        let test_data = vec![0u8; usize::try_from(test_data_size).unwrap()];

        let mut output = fs::File::create(&h.path).unwrap();
        h.events.fire_directory(&h.path);

        let start = h.events.now_micros.get();
        output.write_all(&test_data).unwrap();
        h.wait_for_input(test_data.len());
        let time_passed = h.events.now_micros.get() - start;

        assert_eq!(*h.collector.0.borrow(), test_data);
        // The data must not arrive before 500 ms have passed.
        assert!(time_passed >= 500_000, "{time_passed}");
    }
}
