// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/language_detection/core/background_file.{h,cc}`.
//!
//! [`BackgroundFile`] holds a [`File`], and pushes the opening and closing of
//! files onto a background sequence. The file is replaced on that sequence,
//! and the replacement is handed back to the owner through its
//! [`RemotePoster`], where the replaced callback runs. The owner is the task
//! queue that created the object, which `base::SequencedTaskRunner::
//! GetCurrentDefault()` stands for in C++.
//!
//! The objects that go to the background sequence are `Send`, so the
//! callbacks are `Send` too: see [`ReplacedCallback`] and [`FileOpener`].

use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use chromium_base::task::RemotePoster;

use crate::base_file::File;
use crate::download_task_runner::SequencedTaskRunner;

/// `BackgroundFile::ReplacedCallback`: runs on the owner after the file has
/// been replaced.
pub type ReplacedCallback = Box<dyn FnOnce() + Send + 'static>;

/// `BackgroundFile::FileOpener`: runs on the background sequence and returns
/// the new file.
pub type FileOpener = Box<dyn FnOnce() -> File + Send + 'static>;

/// `BackgroundFile::TaskRunnerBoundFile`: a file that is closed on the
/// background sequence. Dropping it, or replacing it, posts the close to that
/// sequence, so the file is never closed on the owner.
struct TaskRunnerBoundFile {
    file: File,
    background_task_runner: Arc<dyn SequencedTaskRunner>,
}

impl TaskRunnerBoundFile {
    fn new(file: File, background_task_runner: Arc<dyn SequencedTaskRunner>) -> Self {
        Self {
            file,
            background_task_runner,
        }
    }

    /// `Create()`: runs `file_opener` and binds the result. The C++ runs this on
    /// the background sequence.
    fn create(
        file_opener: FileOpener,
        background_task_runner: Arc<dyn SequencedTaskRunner>,
    ) -> Self {
        Self::new(file_opener(), background_task_runner)
    }

    /// `Invalidate()`: closes the file on the background sequence.
    fn invalidate(&mut self) {
        if self.file.is_valid() {
            let file = mem::take(&mut self.file);
            // If the runner has stopped, the closure is dropped here, and the
            // file is closed on this thread.
            let _ = self
                .background_task_runner
                .post_task(Box::new(move || drop(file)));
        }
    }
}

impl Drop for TaskRunnerBoundFile {
    fn drop(&mut self) {
        self.invalidate();
    }
}

/// The state of a [`BackgroundFile`], which the replies of the background
/// sequence change.
struct Shared {
    file: TaskRunnerBoundFile,
}

/// The shared part of a [`BackgroundFile`]. The replies hold it weakly.
struct Inner {
    shared: Mutex<Shared>,
    background_task_runner: Arc<dyn SequencedTaskRunner>,
    owner: RemotePoster,
}

/// Holds a file, and opens and closes it on a background sequence.
pub struct BackgroundFile {
    inner: Arc<Inner>,
}

/// The file of a [`BackgroundFile`], borrowed while the lock is held. It
/// dereferences to the [`File`].
pub struct FileGuard<'a> {
    guard: MutexGuard<'a, Shared>,
}

impl std::ops::Deref for FileGuard<'_> {
    type Target = File;

    fn deref(&self) -> &File {
        &self.guard.file.file
    }
}

/// A handle to a [`BackgroundFile`] that does not keep it alive.
#[derive(Clone)]
pub struct WeakBackgroundFile {
    inner: Weak<Inner>,
}

impl WeakBackgroundFile {
    /// The file, if it still exists.
    pub fn upgrade(&self) -> Option<BackgroundFile> {
        self.inner.upgrade().map(|inner| BackgroundFile { inner })
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The reply that makes a replaced file current. It runs on the owner. If the
/// [`BackgroundFile`] is gone, nothing happens: the callback and the new file
/// are dropped, as the C++ weak pointer cancels the reply.
fn swap_file(inner: Weak<Inner>, callback: ReplacedCallback, mut new_file: TaskRunnerBoundFile) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    // The old file is kept in `new_file`, and closed after the callback runs,
    // as in C++. The lock is released before the callback runs.
    {
        let mut shared = lock(&inner.shared);
        mem::swap(&mut shared.file, &mut new_file);
    }
    callback();
    drop(new_file);
}

impl BackgroundFile {
    /// Creates an invalid file. `background_task_runner` is the sequence for
    /// the blocking calls, and `owner` is the queue where the replaced callbacks
    /// run.
    pub fn new(background_task_runner: Arc<dyn SequencedTaskRunner>, owner: RemotePoster) -> Self {
        let file = TaskRunnerBoundFile::new(File::new(), Arc::clone(&background_task_runner));
        Self {
            inner: Arc::new(Inner {
                shared: Mutex::new(Shared { file }),
                background_task_runner,
                owner,
            }),
        }
    }

    /// A handle that does not keep the file alive.
    pub fn downgrade(&self) -> WeakBackgroundFile {
        WeakBackgroundFile {
            inner: Arc::downgrade(&self.inner),
        }
    }

    /// `GetFile()`: the file, which can be read while the guard lives. The
    /// guard holds the lock of the file, so it must not be kept across a call
    /// that changes the file.
    pub fn get_file(&self) -> FileGuard<'_> {
        FileGuard {
            guard: lock(&self.inner.shared),
        }
    }

    /// `GetFile().IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.get_file().is_valid()
    }

    /// `GetFile().Duplicate()`.
    pub fn duplicate(&self) -> File {
        self.get_file().duplicate()
    }

    /// `InvalidateFile()`: replaces the file with an invalid one. The previous
    /// file is closed on the background sequence, and the new one is current
    /// at once.
    pub fn invalidate_file(&self) {
        let replaced = {
            let mut shared = lock(&self.inner.shared);
            let invalid = TaskRunnerBoundFile::new(
                File::new(),
                Arc::clone(&self.inner.background_task_runner),
            );
            mem::replace(&mut shared.file, invalid)
        };
        // Closing the old file posts to the background sequence, outside the
        // lock.
        drop(replaced);
    }

    /// `ReplaceFile()`: runs `file_opener` on the background sequence, then
    /// makes its file current on the owner and calls `replaced_callback` there.
    /// The previous file is closed on the background sequence.
    pub fn replace_file(&self, file_opener: FileOpener, replaced_callback: ReplacedCallback) {
        let weak = Arc::downgrade(&self.inner);
        let background = Arc::clone(&self.inner.background_task_runner);
        let owner = self.inner.owner.clone();
        // The file is bound to the background sequence before the reply
        // leaves it, so that it is closed there if the reply never runs.
        let bound_runner = Arc::clone(&background);
        let open_and_reply = move || {
            let new_file = TaskRunnerBoundFile::create(file_opener, bound_runner);
            let _ = owner.post(move || swap_file(weak, replaced_callback, new_file));
        };
        let _ = background.post_task(Box::new(open_and_reply));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use chromium_base::task::TaskQueue;

    use super::*;
    use crate::download_task_runner::WorkerSequence;

    const WAIT: Duration = Duration::from_secs(10);

    /// Runs the owner queue until `done` holds, and fails after a long wait.
    fn run_until(queue: &TaskQueue, done: impl Fn() -> bool) {
        for _ in 0..100 {
            if done() {
                return;
            }
            queue.run_until_remote_task(Duration::from_millis(100));
        }
        assert!(done(), "the condition did not hold in time");
    }

    /// Opens the model file at `path`, which is valid.
    fn valid_file(path: &std::path::Path) -> File {
        File::open_read(path)
    }

    /// A model file of the tests. The C++ tests use `valid_model.tflite` from
    /// the test data, which is not in the source tree. The file here only has
    /// to open, so a file with some bytes stands in for it.
    struct Fixture {
        dir: std::path::PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "background-file-{}-{}",
                std::process::id(),
                name
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("temp dir");
            Self { dir }
        }

        fn valid_model_path(&self) -> std::path::PathBuf {
            let path = self.dir.join("valid_model.tflite");
            std::fs::write(&path, b"valid model").expect("write model");
            path
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// `BackgroundFileTest::ReplaceFile`: replaces the file with a valid or an
    /// invalid one, and returns when the replaced callback has run.
    fn replace_file_and_wait(
        queue: &TaskQueue,
        background_file: &BackgroundFile,
        valid_path: Option<std::path::PathBuf>,
    ) {
        let replaced = Arc::new(AtomicBool::new(false));
        let replaced_in_callback = Arc::clone(&replaced);
        background_file.replace_file(
            Box::new(move || match valid_path {
                Some(path) => valid_file(&path),
                None => File::new(),
            }),
            Box::new(move || replaced_in_callback.store(true, Ordering::SeqCst)),
        );
        run_until(queue, || replaced.load(Ordering::SeqCst));
    }

    #[test]
    fn starts_invalid() {
        let queue = TaskQueue::default();
        let background: Arc<dyn SequencedTaskRunner> = WorkerSequence::new();
        let file = BackgroundFile::new(background, queue.remote_poster());
        assert!(!file.is_valid());
    }

    // Tests that replacing the file with an valid or invalid file results in a
    // the expected file being available.
    #[test]
    fn replace_file() {
        let fixture = Fixture::new("replace_file");
        let queue = TaskQueue::default();
        let background: Arc<dyn SequencedTaskRunner> = WorkerSequence::new();
        let file = BackgroundFile::new(background, queue.remote_poster());

        replace_file_and_wait(&queue, &file, Some(fixture.valid_model_path()));
        assert!(file.is_valid());
        replace_file_and_wait(&queue, &file, None);
        assert!(!file.is_valid());
    }

    // Test that `InvalidateFile` does so immediately.
    #[test]
    fn invalidate_file_is_immediate() {
        let fixture = Fixture::new("invalidate_file_is_immediate");
        let queue = TaskQueue::default();
        let background: Arc<dyn SequencedTaskRunner> = WorkerSequence::new();
        let file = BackgroundFile::new(background, queue.remote_poster());

        replace_file_and_wait(&queue, &file, Some(fixture.valid_model_path()));
        assert!(file.is_valid());
        // No need to wait, the file should be immediately invalid even though the
        // previous file is being closed in the background.
        file.invalidate_file();
        assert!(!file.is_valid());
    }

    // Test that if the `BackgroundFile` is destroyed mid-replace, that the
    // replaced callback does not run.
    #[test]
    fn destroy_while_replacing() {
        let fixture = Fixture::new("destroy_while_replacing");
        let queue = TaskQueue::default();
        let background = WorkerSequence::new();
        let background_runner: Arc<dyn SequencedTaskRunner> = background.clone();
        let replaced = Arc::new(AtomicBool::new(false));
        let valid_path = fixture.valid_model_path();
        {
            let file = BackgroundFile::new(Arc::clone(&background_runner), queue.remote_poster());
            let replaced_in_callback = Arc::clone(&replaced);
            file.replace_file(
                Box::new(move || valid_file(&valid_path)),
                Box::new(move || replaced_in_callback.store(true, Ordering::SeqCst)),
            );
        }

        // The replaced callback must not run, so it cannot be waited for. The
        // background sequence runs the replace first, so a task posted after it
        // is the flush: its reply means the replace has run there.
        let (flushed_sender, flushed) = channel();
        assert!(background_runner.post_task(Box::new(move || {
            let _ = flushed_sender.send(());
        })));
        flushed
            .recv_timeout(WAIT)
            .expect("the background sequence ran");

        // The reply of the replace is waiting on the owner queue. It finds the
        // file gone, and does not call the callback.
        queue.run_until_idle();
        assert!(!replaced.load(Ordering::SeqCst));
    }
}
