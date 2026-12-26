// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The delayed, atomic file writer that `SeedReaderWriter` uses, which is
//! `base::ImportantFileWriter` (`base/files/important_file_writer.h`) for the
//! seed file.
//!
//! The stand-in in `components-prefs-s1` is not enough for the seed file. It
//! always waits 10 seconds, where the seed file waits 1 second, and it has no
//! way to report that the data could not be serialized, which the seed file
//! needs for its write count. It also writes its temporary file under a fixed
//! name with default permissions. This writer does the same as C++ on those
//! points.
//!
//! The write runs on the calling sequence, where C++ runs it on the file task
//! runner. A timer is a task posted to a [`TaskQueue`], or a [`OneShotTimer`]
//! that a test supplies.
//!
//! This is not a port of `important_file_writer.cc`. It is not counted in
//! `PORTED.tsv`.

use std::cell::{Cell, RefCell};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::Instant;

use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `kSeedWriterHistogramSuffix` of `seed_reader_writer.cc`: the suffix of the
/// histograms that the seed file writes record.
pub const SEED_WRITER_HISTOGRAM_SUFFIX: &str = "VariationsSeedsV2";

/// `ImportantFile.FileReplaceResult` value for `ReplaceResult::kSuccessWithoutRetry`.
const REPLACE_RESULT_SUCCESS_WITHOUT_RETRY: i64 = 0;
/// `ImportantFile.FileReplaceResult` value for `ReplaceResult::kFailure`.
const REPLACE_RESULT_FAILURE: i64 = 2;

/// `base::JoinString({name, suffix}, ".")`, or `name` when the suffix is empty.
fn suffixed_name(name: &str, suffix: &str) -> String {
    if suffix.is_empty() {
        name.to_owned()
    } else {
        format!("{name}.{suffix}")
    }
}

/// Records `sample` under `name` with the suffix and under `name.All`, as the
/// `UmaHistogram*WithSuffix` helpers of `important_file_writer.cc` do. With an
/// empty suffix only `name` and `name.All` are recorded.
fn record_with_suffix(histograms: &Histograms, name: &str, suffix: &str, sample: i64) {
    histograms.record(&suffixed_name(name, suffix), sample);
    histograms.record(&format!("{name}.All"), sample);
}

/// `UmaHistogramTimesWithSuffix`: records the time since `start` in
/// milliseconds.
fn record_duration(histograms: &Histograms, name: &str, suffix: &str, start: Instant) {
    let millis = i64::try_from(start.elapsed().as_millis()).unwrap_or(i64::MAX);
    record_with_suffix(histograms, name, suffix, millis);
}

/// The data producer of `ImportantFileWriter::BackgroundDataProducerCallback`.
/// `None` means that the data could not be serialized: nothing is written, and
/// the `after` callback does not run.
pub type DataProducer = Box<dyn FnOnce() -> Option<Vec<u8>>>;

/// A callback that runs before the next write.
type BeforeWrite = Box<dyn FnOnce()>;

/// A callback that runs after the next write, with whether it succeeded.
type AfterWrite = Box<dyn FnOnce(bool)>;

/// `base::OneShotTimer`: runs a task once after a delay.
pub trait OneShotTimer {
    /// Starts the timer. A task that is already running is replaced.
    fn start(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);
    /// Stops the timer. The task does not run.
    fn stop(&self);
    /// Whether the task is waiting to run.
    fn is_running(&self) -> bool;
}

/// A [`OneShotTimer`] that posts its task to a [`TaskQueue`].
pub struct QueueTimer {
    queue: TaskQueue,
    id: Cell<Option<TaskId>>,
}

impl QueueTimer {
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            id: Cell::new(None),
        }
    }
}

impl OneShotTimer for QueueTimer {
    fn start(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        self.stop();
        self.id.set(Some(self.queue.post_delayed(delay, task)));
    }

    fn stop(&self) {
        if let Some(id) = self.id.take() {
            self.queue.cancel(id);
        }
    }

    fn is_running(&self) -> bool {
        self.id.get().is_some_and(|id| self.queue.is_pending(id))
    }
}

/// `ImportantFileWriter::BackgroundDataSerializer`. The writer asks for the
/// producer when a scheduled write runs.
pub trait SeedDataSerializer {
    /// Returns the producer of the data to write. Called once per write, on the
    /// sequence of the writer. The implementation registers the callbacks of
    /// that write on `writer`.
    fn get_serialized_data_producer_for_background_sequence(
        &self,
        writer: &SeedFileWriter,
    ) -> DataProducer;
}

struct Inner {
    path: PathBuf,
    queue: TaskQueue,
    commit_interval: TimeDelta,
    timer: RefCell<Rc<dyn OneShotTimer>>,
    serializer: RefCell<Option<Weak<dyn SeedDataSerializer>>>,
    before_next_write: RefCell<Option<BeforeWrite>>,
    after_next_write: RefCell<Option<AfterWrite>>,
    /// Only set by the `DataSerializer` path of C++, which this writer does not
    /// have, so it stays 0, as in C++ for the background serializer.
    previous_data_size: Cell<usize>,
    histograms: Histograms,
    histogram_suffix: String,
}

/// Writes a file atomically after a delay. Clones share the same writer.
#[derive(Clone)]
pub struct SeedFileWriter(Rc<Inner>);

impl SeedFileWriter {
    /// `ImportantFileWriter(path, task_runner, commit_interval)`. The default
    /// timer posts to `queue`. The histograms go to a sink nobody reads: use
    /// [`SeedFileWriter::with_histograms`] to record them.
    pub fn new(path: PathBuf, queue: TaskQueue, commit_interval: TimeDelta) -> Self {
        Self::with_histograms(path, queue, commit_interval, Histograms::default(), "")
    }

    /// `ImportantFileWriter(path, task_runner, commit_interval, histogram_suffix)`:
    /// the `ImportantFile.*` histograms are recorded to `histograms`, with
    /// `histogram_suffix` and the `.All` suffix.
    pub fn with_histograms(
        path: PathBuf,
        queue: TaskQueue,
        commit_interval: TimeDelta,
        histograms: Histograms,
        histogram_suffix: &str,
    ) -> Self {
        let timer: Rc<dyn OneShotTimer> = Rc::new(QueueTimer::new(queue.clone()));
        Self(Rc::new(Inner {
            path,
            queue,
            commit_interval,
            timer: RefCell::new(timer),
            serializer: RefCell::new(None),
            before_next_write: RefCell::new(None),
            after_next_write: RefCell::new(None),
            previous_data_size: Cell::new(0),
            histograms,
            histogram_suffix: histogram_suffix.to_owned(),
        }))
    }

    /// The file that is written.
    pub fn path(&self) -> &Path {
        &self.0.path
    }

    /// The size of the data written last, or 0.
    pub fn previous_data_size(&self) -> usize {
        self.0.previous_data_size.get()
    }

    /// `ImportantFileWriter::SetTimerForTesting()`: the timer used from now on.
    pub fn set_timer_for_testing(&self, timer: Rc<dyn OneShotTimer>) {
        *self.0.timer.borrow_mut() = timer;
    }

    fn timer(&self) -> Rc<dyn OneShotTimer> {
        self.0.timer.borrow().clone()
    }

    /// `ImportantFileWriter::HasPendingWrite()`: whether the timer is running.
    pub fn has_pending_write(&self) -> bool {
        self.timer().is_running()
    }

    /// `ScheduleWriteWithBackgroundDataSerializer()`. Keeps `serializer` for the
    /// next write and starts the timer when it is not running. Writes that are
    /// already scheduled use the new serializer.
    pub fn schedule_write_with_background_data_serializer(
        &self,
        serializer: Weak<dyn SeedDataSerializer>,
    ) {
        *self.0.serializer.borrow_mut() = Some(serializer);
        let timer = self.timer();
        if !timer.is_running() {
            let weak = Rc::downgrade(&self.0);
            timer.start(
                self.0.commit_interval,
                Box::new(move || {
                    if let Some(inner) = weak.upgrade() {
                        SeedFileWriter(inner).do_scheduled_write();
                    }
                }),
            );
        }
    }

    /// `DoScheduledWrite()`: asks the serializer for the data, and writes it now.
    /// Does nothing if no serializer is kept.
    ///
    /// The serializer is asked with no borrow of this writer held, so that it
    /// can call [`SeedFileWriter::register_on_next_write_callbacks`].
    pub fn do_scheduled_write(&self) {
        let serializer = self.0.serializer.borrow().as_ref().and_then(Weak::upgrade);
        let Some(serializer) = serializer else {
            self.clear_pending_write();
            return;
        };
        let serialization_start = Instant::now();
        let producer = serializer.get_serialized_data_producer_for_background_sequence(self);
        record_duration(
            &self.0.histograms,
            "ImportantFile.SerializationDuration",
            &self.0.histogram_suffix,
            serialization_start,
        );
        // `WriteNowWithBackgroundDataProducer`: the callbacks of this write are
        // taken and the pending write is cleared now, and the write runs on the
        // file queue.
        let before = self.0.before_next_write.borrow_mut().take();
        let after = self.0.after_next_write.borrow_mut().take();
        self.clear_pending_write();
        let writer = self.clone();
        self.0
            .queue
            .post(move || writer.write_produced_data(producer, before, after));
    }

    /// `RegisterOnNextWriteCallbacks()`: `before` runs before the next write,
    /// and `after` runs with whether the write succeeded. Each call replaces
    /// the callbacks.
    pub fn register_on_next_write_callbacks(
        &self,
        before: Option<BeforeWrite>,
        after: Option<AfterWrite>,
    ) {
        *self.0.before_next_write.borrow_mut() = before;
        *self.0.after_next_write.borrow_mut() = after;
    }

    /// `WriteNow()`: writes `data` now.
    pub fn write_now(&self, data: Vec<u8>) {
        self.write_now_with_producer(Box::new(move || Some(data)));
    }

    /// `WriteNowWithBackgroundDataProducer()`. Clears the pending write, then
    /// takes the callbacks of this write, runs `before`, makes the data, and
    /// writes it atomically. `after` runs with the result unless the producer
    /// gave no data.
    pub fn write_now_with_producer(&self, producer: DataProducer) {
        let before = self.0.before_next_write.borrow_mut().take();
        let after = self.0.after_next_write.borrow_mut().take();
        self.clear_pending_write();
        self.write_produced_data(producer, before, after);
    }

    /// `ProduceAndWriteStringToFileAtomically()`: runs `producer` and, if it
    /// gives data, runs `before`, writes the data atomically, and runs `after`
    /// with whether the write succeeded. Nothing runs after `producer` gives no
    /// data, so `before` and `after` are dropped.
    fn write_produced_data(
        &self,
        producer: DataProducer,
        before: Option<BeforeWrite>,
        after: Option<AfterWrite>,
    ) {
        let Some(data) = producer() else {
            return;
        };
        if let Some(before) = before {
            before();
        }
        let success = write_atomically(
            &self.0.path,
            &data,
            &self.0.histograms,
            &self.0.histogram_suffix,
        );
        if let Some(after) = after {
            after(success);
        }
    }

    /// `ClearPendingWrite()`: stops the timer and forgets the serializer.
    pub fn clear_pending_write(&self) {
        self.timer().stop();
        *self.0.serializer.borrow_mut() = None;
    }
}

/// `ImportantFileWriter::WriteFileAtomically()`: writes `data` to a temporary
/// file with a unique name, created with mode 0600, and renames it over
/// `path`. Returns whether that worked. The temporary file is removed on
/// failure.
pub fn write_file_atomically(path: &Path, data: &[u8]) -> bool {
    write_atomically(path, data, &Histograms::default(), "")
}

/// `ImportantFileWriter::WriteFileAtomicallyImpl()` for Linux. The temporary
/// file is synced and closed before the rename, as in C++. A failure before the
/// rename removes it and records nothing. After the rename, the result is
/// recorded to `ImportantFile.FileReplaceResult` and the time to
/// `ImportantFile.WriteDuration`. If the rename fails and the target is missing,
/// the temporary file is kept as a recovery candidate, as in C++.
fn write_atomically(path: &Path, data: &[u8], histograms: &Histograms, suffix: &str) -> bool {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let write_start = Instant::now();
    let file_name = match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => return false,
    };
    let temporary = path.with_file_name(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&temporary).and_then(|mut file| {
        file.write_all(data)?;
        file.sync_all()
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
        return false;
    }
    let replaced = std::fs::rename(&temporary, path).is_ok();
    let result = if replaced {
        REPLACE_RESULT_SUCCESS_WITHOUT_RETRY
    } else {
        REPLACE_RESULT_FAILURE
    };
    record_with_suffix(
        histograms,
        "ImportantFile.FileReplaceResult",
        suffix,
        result,
    );
    if !replaced && path.exists() {
        let _ = std::fs::remove_file(&temporary);
    }
    record_duration(
        histograms,
        "ImportantFile.WriteDuration",
        suffix,
        write_start,
    );
    replaced
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_now_writes_the_file_and_reports_success() {
        let dir = std::env::temp_dir().join(format!("seed-writer-now-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f");
        let writer =
            SeedFileWriter::new(path.clone(), TaskQueue::default(), TimeDelta::from_secs(1));
        let result = Rc::new(Cell::new(None));
        let sink = result.clone();
        writer.register_on_next_write_callbacks(None, Some(Box::new(move |ok| sink.set(Some(ok)))));
        writer.write_now(b"abc".to_vec());
        assert_eq!(result.get(), Some(true));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "abc");
        // The background serializer path of C++ never sets the previous size.
        assert_eq!(writer.previous_data_size(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn write_records_replace_result_and_duration_with_suffix() {
        let dir = std::env::temp_dir().join(format!("seed-writer-hist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f");
        let histograms = Histograms::default();
        let writer = SeedFileWriter::with_histograms(
            path.clone(),
            TaskQueue::default(),
            TimeDelta::from_secs(1),
            histograms.clone(),
            SEED_WRITER_HISTOGRAM_SUFFIX,
        );
        writer.write_now(b"abc".to_vec());
        let suffixed = "ImportantFile.FileReplaceResult.VariationsSeedsV2";
        assert_eq!(histograms.samples(suffixed), vec![0]);
        assert_eq!(
            histograms.samples("ImportantFile.FileReplaceResult.All"),
            vec![0]
        );
        assert_eq!(
            histograms.total("ImportantFile.WriteDuration.VariationsSeedsV2"),
            1
        );
        assert_eq!(histograms.total("ImportantFile.WriteDuration.All"), 1);
        // No serialization histogram: the producer path of C++ records only
        // in DoScheduledWrite.
        assert_eq!(
            histograms.total("ImportantFile.SerializationDuration.All"),
            0
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failed_replace_records_failure_and_keeps_no_temporary_file_when_target_exists() {
        let dir = std::env::temp_dir().join(format!("seed-writer-fail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A directory at the target makes the rename fail.
        let path = dir.join("f");
        std::fs::create_dir_all(&path).unwrap();
        let histograms = Histograms::default();
        let writer = SeedFileWriter::with_histograms(
            path.clone(),
            TaskQueue::default(),
            TimeDelta::from_secs(1),
            histograms.clone(),
            SEED_WRITER_HISTOGRAM_SUFFIX,
        );
        writer.write_now(b"abc".to_vec());
        assert_eq!(
            histograms.samples("ImportantFile.FileReplaceResult.VariationsSeedsV2"),
            vec![2]
        );
        assert_eq!(histograms.total("ImportantFile.WriteDuration.All"), 1);
        let leftovers = std::fs::read_dir(&dir)
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .is_ok_and(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            })
            .count();
        assert_eq!(leftovers, 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn producer_without_data_skips_the_write_and_the_callback() {
        let dir = std::env::temp_dir().join(format!("seed-writer-skip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f");
        let writer =
            SeedFileWriter::new(path.clone(), TaskQueue::default(), TimeDelta::from_secs(1));
        let called = Rc::new(Cell::new(false));
        let sink = called.clone();
        writer.register_on_next_write_callbacks(None, Some(Box::new(move |_| sink.set(true))));
        writer.write_now_with_producer(Box::new(|| None));
        assert!(!called.get());
        assert!(!path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
