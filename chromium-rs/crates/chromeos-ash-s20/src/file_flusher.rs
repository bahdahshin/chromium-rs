// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/browser_context_helper/file_flusher`: flushes the
//! files under a directory to disk.
//!
//! The C++ flushes on a thread pool and runs the callbacks on the sequence of
//! the flusher. Here the flush runs on the thread of the [`TaskQueue`], during
//! the task that starts the job, and the callbacks run as later tasks of the
//! same queue. The order of the callbacks and the cancellation rules are the
//! same.

use std::cell::{Cell, RefCell};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

/// `FileFlusher::OnFlushCallback`: called with each file that was flushed.
pub type OnFlushCallback = Rc<dyn Fn(&Path)>;

/// `base::FilePath::IsParent`: `child` is inside `parent`, at any depth.
fn is_parent(parent: &Path, child: &Path) -> bool {
    child != parent && child.starts_with(parent)
}

/// `FileFlusher::Job`. A job is shared between the flusher and the tasks that
/// finish it.
struct Job {
    queue: TaskQueue,
    path: PathBuf,
    recursive: bool,
    on_flush_callback: Option<OnFlushCallback>,
    /// `flusher_`: empty once the flusher is gone.
    flusher: Weak<RefCell<Inner>>,
    /// Taken out before it runs, so that no borrow is held while it runs.
    callback: RefCell<Option<Box<dyn FnOnce()>>>,
    started: Cell<bool>,
    finish_scheduled: Cell<bool>,
    /// `cancel_flag_`. Only the thread of the queue reads it.
    cancel_flag: Cell<bool>,
}

impl Job {
    /// `Job::Start`.
    fn start(self: &Rc<Self>) {
        debug_assert!(!self.started.get());
        self.started.set(true);
        if self.cancel_flag.get() {
            self.schedule_finish();
            return;
        }
        self.flush_async();
        let job = Rc::clone(self);
        self.queue.post(move || job.finish_on_ui_thread());
    }

    /// `Job::Cancel`. A job that has not started finishes as a later task.
    fn cancel(self: &Rc<Self>) {
        self.cancel_flag.set(true);
        // Cancel() can be called from a loop over the jobs of the flusher, so
        // the job is not finished in place.
        if !self.started.get() {
            self.schedule_finish();
        }
    }

    /// `Job::FlushAsync`. Files are opened for writing, synced, and reported
    /// to the callback. A file that cannot be opened is skipped.
    fn flush_async(&self) {
        let mut dirs = vec![self.path.clone()];
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if self.cancel_flag.get() {
                    return;
                }
                let path = entry.path();
                let Ok(file_type) = entry.file_type() else {
                    continue;
                };
                if file_type.is_dir() {
                    if self.recursive {
                        dirs.push(path);
                    }
                } else if file_type.is_file() {
                    self.flush_file(&path);
                }
            }
        }
    }

    fn flush_file(&self, path: &Path) {
        let Ok(file) = OpenOptions::new().write(true).open(path) else {
            return;
        };
        // The C++ ignores the result of Flush().
        let _ = file.sync_all();
        drop(file);
        if let Some(callback) = &self.on_flush_callback {
            callback(path);
        }
    }

    /// `Job::ScheduleFinish`.
    fn schedule_finish(self: &Rc<Self>) {
        if self.finish_scheduled.get() {
            return;
        }
        self.finish_scheduled.set(true);
        let job = Rc::clone(self);
        self.queue.post(move || job.finish_on_ui_thread());
    }

    /// `Job::FinishOnUIThread`: runs the callback, then tells the flusher.
    fn finish_on_ui_thread(self: Rc<Self>) {
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
        if let Some(inner) = self.flusher.upgrade() {
            FileFlusher::on_job_done(&inner, &self);
        }
    }
}

/// The state that the jobs use through a weak pointer.
struct Inner {
    jobs: Vec<Rc<Job>>,
    on_flush_callback_for_test: Option<OnFlushCallback>,
    paused_for_test: bool,
}

/// `FileFlusher`. Flushes the files under the requested directories. If the
/// same directory is requested more than once, the last request cancels the
/// earlier ones that are inside it, and starts a new flush.
///
/// Requests are run in the order they were made. The flusher must be used on
/// the thread of its queue. The C++ constructor takes no queue; this one takes
/// the queue that the callbacks run on.
pub struct FileFlusher {
    queue: TaskQueue,
    inner: Rc<RefCell<Inner>>,
}

impl FileFlusher {
    /// `FileFlusher::FileFlusher`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            inner: Rc::new(RefCell::new(Inner {
                jobs: Vec::new(),
                on_flush_callback_for_test: None,
                paused_for_test: false,
            })),
        }
    }

    /// `FileFlusher::RequestFlush`. Flushes the files under `path`, and runs
    /// `callback` when the request is finished or canceled. With `recursive`,
    /// the subdirectories are flushed too.
    pub fn request_flush(&mut self, path: &Path, recursive: bool, callback: Box<dyn FnOnce()>) {
        let earlier: Vec<Rc<Job>> = self.inner.borrow().jobs.clone();
        for job in &earlier {
            if path == job.path || is_parent(path, &job.path) {
                job.cancel();
            }
        }
        let on_flush_callback = self.inner.borrow().on_flush_callback_for_test.clone();
        let job = Rc::new(Job {
            queue: self.queue.clone(),
            path: path.to_path_buf(),
            recursive,
            on_flush_callback,
            flusher: Rc::downgrade(&self.inner),
            callback: RefCell::new(Some(callback)),
            started: Cell::new(false),
            finish_scheduled: Cell::new(false),
            cancel_flag: Cell::new(false),
        });
        self.inner.borrow_mut().jobs.push(job);
        Self::schedule_job(&self.inner);
    }

    /// `FileFlusher::set_on_flush_callback_for_test`. The callback is called
    /// for every file that is flushed, by the requests made after this call.
    pub fn set_on_flush_callback_for_test(&mut self, on_flush_callback: OnFlushCallback) {
        self.inner.borrow_mut().on_flush_callback_for_test = Some(on_flush_callback);
    }

    /// `FileFlusher::PauseForTest`. No job may have started yet.
    pub fn pause_for_test(&mut self) {
        debug_assert!(self
            .inner
            .borrow()
            .jobs
            .iter()
            .all(|job| !job.started.get()));
        self.inner.borrow_mut().paused_for_test = true;
    }

    /// `FileFlusher::ResumeForTest`.
    pub fn resume_for_test(&mut self) {
        self.inner.borrow_mut().paused_for_test = false;
        Self::schedule_job(&self.inner);
    }

    /// `FileFlusher::ScheduleJob`: starts the first job, if it has not started.
    fn schedule_job(inner: &Rc<RefCell<Inner>>) {
        let first = {
            let state = inner.borrow();
            if state.jobs.is_empty() || state.paused_for_test {
                return;
            }
            Rc::clone(&state.jobs[0])
        };
        if !first.started.get() {
            first.start();
        }
    }

    /// `FileFlusher::OnJobDone`: removes the job, then starts the next one.
    fn on_job_done(inner: &Rc<RefCell<Inner>>, job: &Rc<Job>) {
        {
            let mut state = inner.borrow_mut();
            if let Some(index) = state.jobs.iter().position(|j| Rc::ptr_eq(j, job)) {
                state.jobs.remove(index);
            }
        }
        Self::schedule_job(inner);
    }
}

impl Drop for FileFlusher {
    /// `FileFlusher::~FileFlusher`: cancels the jobs. Their callbacks still run,
    /// as later tasks of the queue.
    fn drop(&mut self) {
        let jobs: Vec<Rc<Job>> = self.inner.borrow().jobs.clone();
        for job in &jobs {
            job.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

    /// A directory under the system temp directory, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "chromeos-ash-s20-file-flusher-{}-{n}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn write(&self, relative: &str, content: &str) {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().expect("has parent")).expect("create dir");
            std::fs::write(path, content).expect("write file");
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The fixture of the C++ test: two directories with three files each.
    struct Fixture {
        dir: TempDir,
        queue: TaskQueue,
        flush_counts: Rc<RefCell<BTreeMap<PathBuf, usize>>>,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = TempDir::new();
            for i in 1..=2 {
                for j in 1..=3 {
                    dir.write(&format!("dir{i}/file{j}"), &format!("content {i} {j}"));
                }
            }
            Self {
                dir,
                queue: TaskQueue::default(),
                flush_counts: Rc::new(RefCell::new(BTreeMap::new())),
            }
        }

        fn create_file_flusher(&self) -> FileFlusher {
            let mut flusher = FileFlusher::new(self.queue.clone());
            let counts = Rc::clone(&self.flush_counts);
            flusher.set_on_flush_callback_for_test(Rc::new(move |path: &Path| {
                *counts.borrow_mut().entry(path.to_path_buf()).or_default() += 1;
            }));
            flusher
        }

        fn test_file_path(&self, relative: &str) -> PathBuf {
            self.dir.0.join(relative)
        }

        fn get_flush_count(&self, relative: &str) -> usize {
            self.flush_counts
                .borrow()
                .get(&self.test_file_path(relative))
                .copied()
                .unwrap_or(0)
        }
    }

    /// A callback that counts its calls.
    fn counting_callback(counter: &Rc<Cell<usize>>) -> Box<dyn FnOnce()> {
        let counter = Rc::clone(counter);
        Box::new(move || counter.set(counter.get() + 1))
    }

    #[test]
    fn flush() {
        let fixture = Fixture::new();
        let mut flusher = fixture.create_file_flusher();
        let done = Rc::new(Cell::new(0));
        flusher.request_flush(
            &fixture.test_file_path("dir1"),
            false,
            counting_callback(&done),
        );
        flusher.request_flush(
            &fixture.test_file_path("dir2"),
            false,
            counting_callback(&done),
        );
        fixture.queue.run_until_idle();
        assert_eq!(2, done.get());

        assert_eq!(1, fixture.get_flush_count("dir1/file1"));
        assert_eq!(1, fixture.get_flush_count("dir1/file2"));
        assert_eq!(1, fixture.get_flush_count("dir1/file3"));
        assert_eq!(1, fixture.get_flush_count("dir2/file1"));
        assert_eq!(1, fixture.get_flush_count("dir2/file2"));
        assert_eq!(1, fixture.get_flush_count("dir2/file3"));
    }

    #[test]
    fn duplicate_requests() {
        let fixture = Fixture::new();
        let mut flusher = fixture.create_file_flusher();
        let done = Rc::new(Cell::new(0));
        flusher.pause_for_test();
        flusher.request_flush(
            &fixture.test_file_path("dir1"),
            false,
            counting_callback(&done),
        );
        flusher.request_flush(
            &fixture.test_file_path("dir1"),
            false,
            counting_callback(&done),
        );
        flusher.resume_for_test();
        fixture.queue.run_until_idle();
        // Both requests finish, the first one as canceled.
        assert_eq!(2, done.get());

        assert_eq!(1, fixture.get_flush_count("dir1/file1"));
        assert_eq!(1, fixture.get_flush_count("dir1/file2"));
        assert_eq!(1, fixture.get_flush_count("dir1/file3"));
    }

    #[test]
    fn recursive_request_flushes_subdirectories() {
        let fixture = Fixture::new();
        fixture.dir.write("dir1/sub/deep", "deep");
        let mut flusher = fixture.create_file_flusher();
        let done = Rc::new(Cell::new(0));
        flusher.request_flush(
            &fixture.test_file_path("dir1"),
            true,
            counting_callback(&done),
        );
        fixture.queue.run_until_idle();
        assert_eq!(1, done.get());
        assert_eq!(1, fixture.get_flush_count("dir1/sub/deep"));
        assert_eq!(0, fixture.get_flush_count("dir2/file1"));
    }

    #[test]
    fn non_recursive_request_skips_subdirectories() {
        let fixture = Fixture::new();
        fixture.dir.write("dir1/sub/deep", "deep");
        let mut flusher = fixture.create_file_flusher();
        let done = Rc::new(Cell::new(0));
        flusher.request_flush(
            &fixture.test_file_path("dir1"),
            false,
            counting_callback(&done),
        );
        fixture.queue.run_until_idle();
        assert_eq!(1, done.get());
        assert_eq!(0, fixture.get_flush_count("dir1/sub/deep"));
    }

    #[test]
    fn request_for_parent_cancels_requests_inside_it() {
        let fixture = Fixture::new();
        let mut flusher = fixture.create_file_flusher();
        let done = Rc::new(Cell::new(0));
        flusher.pause_for_test();
        flusher.request_flush(
            &fixture.test_file_path("dir1"),
            false,
            counting_callback(&done),
        );
        flusher.request_flush(&fixture.dir.0, true, counting_callback(&done));
        flusher.resume_for_test();
        fixture.queue.run_until_idle();
        assert_eq!(2, done.get());
        // The canceled request flushed nothing, the second one flushed dir1.
        assert_eq!(1, fixture.get_flush_count("dir1/file1"));
        assert_eq!(1, fixture.get_flush_count("dir2/file3"));
    }

    #[test]
    fn missing_directory_still_finishes() {
        let fixture = Fixture::new();
        let mut flusher = fixture.create_file_flusher();
        let done = Rc::new(Cell::new(0));
        flusher.request_flush(
            &fixture.test_file_path("missing"),
            true,
            counting_callback(&done),
        );
        fixture.queue.run_until_idle();
        assert_eq!(1, done.get());
        assert!(fixture.flush_counts.borrow().is_empty());
    }

    #[test]
    fn dropping_flusher_still_runs_callbacks() {
        let fixture = Fixture::new();
        let done = Rc::new(Cell::new(0));
        {
            let mut flusher = fixture.create_file_flusher();
            flusher.pause_for_test();
            flusher.request_flush(
                &fixture.test_file_path("dir1"),
                false,
                counting_callback(&done),
            );
        }
        fixture.queue.run_until_idle();
        assert_eq!(1, done.get());
        assert!(fixture.flush_counts.borrow().is_empty());
    }

    #[test]
    fn is_parent_is_component_wise() {
        assert!(is_parent(Path::new("/a"), Path::new("/a/b/c")));
        assert!(!is_parent(Path::new("/a"), Path::new("/a")));
        assert!(!is_parent(Path::new("/a/b"), Path::new("/a/bc")));
    }
}
