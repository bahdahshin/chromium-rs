// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/local/syncable_file_operation_runner.{h,cc}`.
//!
//! The runner queues operation tasks, and starts a task when none of its target
//! paths is being synced and each of them is writable. At most
//! `max_inflight_tasks` tasks run at the same time. The C++ class is an observer
//! of `LocalFileSyncStatus`; the status keeps only a weak reference to it, so the
//! runner is an `Rc` and registers a clone of itself.
//!
//! The C++ `CHECK`s with `base::NotFatalUntil::M162` are `assert!`s here.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chrome_browser_s27::local_file_sync_status::{LocalFileSyncStatus, Observer};
use storage_browser_s1::file_system_url::FileSystemURL;

/// `SyncableFileOperationRunner::Task`: one operation, which usually wraps one
/// file system operation.
///
/// Only one of `run` or `cancel` is called.
pub trait Task {
    /// `Run()`.
    fn run(&mut self);

    /// `Cancel()`.
    fn cancel(&mut self);

    /// `target_paths()`: the URLs that the task writes. It is not called after
    /// `run` or `cancel`.
    fn target_paths(&self) -> &[FileSystemURL];
}

/// The mutable state of the runner.
#[derive(Default)]
struct RunnerState {
    /// `pending_tasks_`: the tasks that have not started, the oldest first.
    pending_tasks: VecDeque<Box<dyn Task>>,
    /// `num_inflight_tasks_`.
    num_inflight_tasks: i64,
}

/// `SyncableFileOperationRunner`: runs the operation tasks on the paths that are
/// writable.
pub struct SyncableFileOperationRunner {
    /// The runner's own weak reference, which `as_weak_ptr` returns.
    weak_self: Weak<Self>,
    /// `sync_status_`: kept by the runner, and not owned by it in C++.
    sync_status: Rc<LocalFileSyncStatus>,
    /// `max_inflight_tasks_`.
    max_inflight_tasks: i64,
    state: RefCell<RunnerState>,
}

impl SyncableFileOperationRunner {
    /// `SyncableFileOperationRunner(max_inflight_tasks, sync_status)`: also adds
    /// the runner as an observer of `sync_status`.
    pub fn new(max_inflight_tasks: i64, sync_status: Rc<LocalFileSyncStatus>) -> Rc<Self> {
        let runner = Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            sync_status,
            max_inflight_tasks,
            state: RefCell::new(RunnerState::default()),
        });
        let observer: Rc<dyn Observer> = Rc::clone(&runner) as Rc<dyn Observer>;
        runner.sync_status.add_observer(&observer);
        runner
    }

    /// `sync_status()`: the status that the runner checks.
    pub fn sync_status(&self) -> &LocalFileSyncStatus {
        &self.sync_status
    }

    /// `num_pending_tasks()`.
    pub fn num_pending_tasks(&self) -> i64 {
        i64::try_from(self.state.borrow().pending_tasks.len()).unwrap_or(i64::MAX)
    }

    /// `num_inflight_tasks()`.
    pub fn num_inflight_tasks(&self) -> i64 {
        self.state.borrow().num_inflight_tasks
    }

    /// `AsWeakPtr()`.
    pub fn as_weak_ptr(&self) -> Weak<Self> {
        self.weak_self.clone()
    }

    /// `PostOperationTask(task)`: queues `task`, then runs the tasks that can run.
    pub fn post_operation_task(&self, task: Box<dyn Task>) {
        self.state.borrow_mut().pending_tasks.push_back(task);
        self.run_next_runnable_task();
    }

    /// `RunNextRunnableTask()`: starts the pending tasks that can run, in order,
    /// as long as fewer than `max_inflight_tasks` are running.
    pub fn run_next_runnable_task(&self) {
        let mut index = 0;
        loop {
            // The state is borrowed only to pick the task. A task runs without a
            // borrow, since its `run` may call back into the runner.
            let next = {
                let mut state = self.state.borrow_mut();
                if index >= state.pending_tasks.len() || !self.should_start_more_tasks(&state) {
                    break;
                }
                let runnable = state
                    .pending_tasks
                    .get(index)
                    .is_some_and(|task| is_runnable(task.as_ref(), &self.sync_status));
                if runnable {
                    state.num_inflight_tasks += 1;
                    assert!(state.num_inflight_tasks >= 1, "no task is in flight");
                    state.pending_tasks.remove(index)
                } else {
                    None
                }
            };
            match next {
                // The next task has moved to `index`, as after `erase` in C++.
                Some(mut task) => start(task.as_mut(), &self.sync_status),
                None => index += 1,
            }
        }
    }

    /// `OnOperationCompleted(target_paths)`: makes `target_paths` writable again,
    /// then runs the next runnable tasks.
    pub fn on_operation_completed(&self, target_paths: &[FileSystemURL]) {
        {
            let mut state = self.state.borrow_mut();
            state.num_inflight_tasks -= 1;
            assert!(
                state.num_inflight_tasks >= 0,
                "more tasks completed than started"
            );
        }
        for url in target_paths {
            assert!(
                self.sync_status.is_writing(url),
                "the path is not being written"
            );
            self.sync_status.end_writing(url);
        }
        self.run_next_runnable_task();
    }

    /// `ShouldStartMoreTasks()`.
    fn should_start_more_tasks(&self, state: &RunnerState) -> bool {
        state.num_inflight_tasks < self.max_inflight_tasks
    }
}

/// `Task::IsRunnable(status)`: true if every target path is writable.
fn is_runnable(task: &dyn Task, status: &LocalFileSyncStatus) -> bool {
    task.target_paths()
        .iter()
        .all(|url| status.is_writable(url))
}

/// `Task::Start(status)`: starts writing on every target path, then runs the task.
fn start(task: &mut dyn Task, status: &LocalFileSyncStatus) {
    let paths = task.target_paths().to_vec();
    for url in &paths {
        assert!(status.is_writable(url), "the path is not writable");
        status.start_writing(url);
    }
    task.run();
}

impl Observer for SyncableFileOperationRunner {
    /// `OnSyncEnabled(url)`: nothing to do.
    fn on_sync_enabled(&self, _url: &FileSystemURL) {}

    /// `OnWriteEnabled(url)`: runs the tasks that were waiting for writes.
    fn on_write_enabled(&self, _url: &FileSystemURL) {
        self.run_next_runnable_task();
    }
}

impl Drop for SyncableFileOperationRunner {
    /// Cancels the pending tasks, in order.
    fn drop(&mut self) {
        let pending = std::mem::take(&mut self.state.get_mut().pending_tasks);
        for mut task in pending {
            task.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::Cell;
    use std::collections::{BTreeMap, BTreeSet};

    use url_parse_s1::gurl;

    const PARENT: &str = "foo";
    const FILE: &str = "foo/file";
    const DIR: &str = "foo/dir";
    const CHILD: &str = "foo/dir/bar";

    /// The `File::Error` values that the tests expect.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FileStatus {
        Ok,
        NotFound,
        Abort,
        InvalidOperation,
    }

    /// `FileSystemURL` of a path of the test file system.
    fn url(path: &str) -> FileSystemURL {
        FileSystemURL::create_for_test(&gurl(&format!("filesystem:http://foo.com/test/{path}")))
    }

    /// The files and directories of the fake file system, by path.
    #[derive(Default)]
    struct FakeFs {
        files: BTreeMap<String, Vec<u8>>,
        dirs: BTreeSet<String>,
    }

    /// `true` if `path` is `root` or lies under it.
    fn is_under(path: &str, root: &str) -> bool {
        path == root
            || path
                .strip_prefix(root)
                .is_some_and(|rest| rest.starts_with('/'))
    }

    /// Copies the tree under `src` to `dst`, as a copy of a directory does.
    fn copy_tree(fs: &mut FakeFs, src: &str, dst: &str) {
        let dirs: Vec<String> = fs
            .dirs
            .iter()
            .filter(|p| is_under(p, src))
            .cloned()
            .collect();
        for dir in dirs {
            let suffix = dir.strip_prefix(src).unwrap_or_default();
            fs.dirs.insert(format!("{dst}{suffix}"));
        }
        let files: Vec<(String, Vec<u8>)> = fs
            .files
            .iter()
            .filter(|(p, _)| is_under(p, src))
            .map(|(p, data)| (p.clone(), data.clone()))
            .collect();
        for (path, data) in files {
            let suffix = path.strip_prefix(src).unwrap_or_default();
            fs.files.insert(format!("{dst}{suffix}"), data);
        }
    }

    /// Removes the tree under `src`.
    fn remove_tree(fs: &mut FakeFs, src: &str) {
        fs.dirs.retain(|p| !is_under(p, src));
        fs.files.retain(|p, _| !is_under(p, src));
    }

    /// An operation of the fake file system. Its effect is applied when the
    /// runner starts it.
    enum Op {
        CreateFile { path: String },
        Truncate { path: String, length: usize },
        Copy { src: String, dst: String },
        Move { src: String, dst: String },
        Write { path: String, data: Vec<u8> },
        CopyInForeignFile { path: String, data: Vec<u8> },
    }

    impl Op {
        /// Applies the operation. Returns the status, and the bytes written.
        fn apply(&self, fs: &mut FakeFs) -> (FileStatus, i64) {
            match self {
                Op::CreateFile { path } => {
                    fs.files.entry(path.clone()).or_default();
                    (FileStatus::Ok, 0)
                }
                Op::Truncate { path, length } => match fs.files.get_mut(path) {
                    Some(data) => {
                        data.resize(*length, 0);
                        (FileStatus::Ok, 0)
                    }
                    None => (FileStatus::NotFound, 0),
                },
                Op::Copy { src, dst } => {
                    copy_tree(fs, src, dst);
                    (FileStatus::Ok, 0)
                }
                Op::Move { src, dst } => {
                    copy_tree(fs, src, dst);
                    remove_tree(fs, src);
                    (FileStatus::Ok, 0)
                }
                Op::Write { path, data } => {
                    let written = i64::try_from(data.len()).unwrap_or(i64::MAX);
                    fs.files.insert(path.clone(), data.clone());
                    (FileStatus::Ok, written)
                }
                Op::CopyInForeignFile { path, data } => {
                    fs.files.insert(path.clone(), data.clone());
                    (FileStatus::Ok, 0)
                }
            }
        }
    }

    /// What the test callbacks record, as the fixture's `callback_count_` and
    /// `write_*` fields do.
    #[derive(Default)]
    struct Counters {
        callback_count: Cell<u32>,
        write_status: Cell<Option<FileStatus>>,
        write_bytes: Cell<i64>,
        write_complete: Cell<bool>,
    }

    /// A completion callback: it receives the status and the bytes written.
    type Done = Box<dyn FnOnce(FileStatus, i64)>;

    /// An operation that has started and completes when the test runs the loop.
    struct Started {
        id: u64,
        targets: Vec<FileSystemURL>,
        status: FileStatus,
        bytes: i64,
        done: Done,
    }

    /// The state that the tasks of the fake file system share.
    #[derive(Default)]
    struct Shared {
        fs: RefCell<FakeFs>,
        started: RefCell<VecDeque<Started>>,
        next_id: Cell<u64>,
    }

    /// The task of one operation: it applies the operation when it is run, and
    /// the result completes later, as an asynchronous file operation does.
    struct FsTask {
        shared: Rc<Shared>,
        id: u64,
        op: Op,
        targets: Vec<FileSystemURL>,
        done: Option<Done>,
    }

    impl Task for FsTask {
        fn run(&mut self) {
            let (status, bytes) = self.op.apply(&mut self.shared.fs.borrow_mut());
            if let Some(done) = self.done.take() {
                self.shared.started.borrow_mut().push_back(Started {
                    id: self.id,
                    targets: self.targets.clone(),
                    status,
                    bytes,
                    done,
                });
            }
        }

        fn cancel(&mut self) {
            if let Some(done) = self.done.take() {
                done(FileStatus::Abort, 0);
            }
        }

        fn target_paths(&self) -> &[FileSystemURL] {
            &self.targets
        }
    }

    /// The fixture, `SyncableFileOperationRunnerTest`. The file operations go
    /// through the runner as they do in C++, and the file system is in memory.
    struct Fixture {
        shared: Rc<Shared>,
        counters: Rc<Counters>,
        status: Rc<LocalFileSyncStatus>,
        runner: Option<Rc<SyncableFileOperationRunner>>,
    }

    impl Fixture {
        /// `SetUp()`: the file system has the parent directory, and the runner
        /// allows three operations at a time, as `LocalFileSyncContext` does.
        fn new() -> Self {
            let shared = Rc::new(Shared::default());
            shared.fs.borrow_mut().dirs.insert(PARENT.to_owned());
            let status = Rc::new(LocalFileSyncStatus::new());
            let runner = SyncableFileOperationRunner::new(3, Rc::clone(&status));
            Self {
                shared,
                counters: Rc::new(Counters::default()),
                status,
                runner: Some(runner),
            }
        }

        fn runner(&self) -> &SyncableFileOperationRunner {
            match self.runner.as_deref() {
                Some(runner) => runner,
                None => panic!("the runner is alive"),
            }
        }

        /// `ResetCallbackStatus()`.
        fn reset_callback_status(&self) {
            self.counters.callback_count.set(0);
            self.counters.write_status.set(None);
            self.counters.write_bytes.set(0);
            self.counters.write_complete.set(false);
        }

        fn callback_count(&self) -> u32 {
            self.counters.callback_count.get()
        }

        /// `ExpectStatus(FROM_HERE, expect)`: counts the callback and checks its status.
        fn expect_status(&self, expect: FileStatus) -> Done {
            let counters = Rc::clone(&self.counters);
            Box::new(move |status, _bytes| {
                counters
                    .callback_count
                    .set(counters.callback_count.get() + 1);
                assert_eq!(expect, status);
            })
        }

        /// `GetWriteCallback(FROM_HERE)`: records each write.
        fn write_callback(&self) -> Done {
            let counters = Rc::clone(&self.counters);
            Box::new(move |status, bytes| {
                counters
                    .callback_count
                    .set(counters.callback_count.get() + 1);
                counters.write_status.set(Some(status));
                counters.write_bytes.set(counters.write_bytes.get() + bytes);
                counters.write_complete.set(true);
            })
        }

        /// Posts an operation on `targets` to the runner, and returns its id.
        fn post(&self, op: Op, targets: Vec<&str>, done: Done) -> u64 {
            let id = self.shared.next_id.get();
            self.shared.next_id.set(id + 1);
            let task = FsTask {
                shared: Rc::clone(&self.shared),
                id,
                op,
                targets: targets.into_iter().map(url).collect(),
                done: Some(done),
            };
            self.runner().post_operation_task(Box::new(task));
            id
        }

        /// `Cancel(id)` of an operation that has started. The file system refuses
        /// it with `INVALID_OPERATION`, and the operation completes as usual.
        fn cancel_started(&self, id: u64, expect: FileStatus) {
            let started = self.shared.started.borrow().iter().any(|op| op.id == id);
            assert!(
                started,
                "the fake file system cancels only started operations"
            );
            self.expect_status(expect)(FileStatus::InvalidOperation, 0);
        }

        fn create_file(&self, path: &str, expect: FileStatus) {
            self.post(
                Op::CreateFile {
                    path: path.to_owned(),
                },
                vec![path],
                self.expect_status(expect),
            );
        }

        fn truncate(&self, path: &str, length: usize, expect: FileStatus) -> u64 {
            self.post(
                Op::Truncate {
                    path: path.to_owned(),
                    length,
                },
                vec![path],
                self.expect_status(expect),
            )
        }

        /// `FileExists`: a read, which is not queued.
        fn file_exists(&self, path: &str, expect: FileStatus) {
            let found = self.shared.fs.borrow().files.contains_key(path);
            let status = if found {
                FileStatus::Ok
            } else {
                FileStatus::NotFound
            };
            self.expect_status(expect)(status, 0);
        }

        /// `DirectoryExists` as a direct call, which returns the status.
        fn directory_status(&self, path: &str) -> FileStatus {
            if self.shared.fs.borrow().dirs.contains(path) {
                FileStatus::Ok
            } else {
                FileStatus::NotFound
            }
        }

        /// `RunAllTasksUntilIdle()`: completes the started operations, in order,
        /// until none is left. A completion may start more operations.
        fn run_all_tasks_until_idle(&self) {
            loop {
                let next = self.shared.started.borrow_mut().pop_front();
                let Some(started) = next else {
                    break;
                };
                (started.done)(started.status, started.bytes);
                self.runner().on_operation_completed(&started.targets);
            }
        }

        /// Runs the fixture's `DoVerifyFile`: the content of `path` must be `data`.
        fn verify_file(&self, path: &str, data: &[u8], expect: FileStatus) {
            let matches = self
                .shared
                .fs
                .borrow()
                .files
                .get(path)
                .is_some_and(|content| content == data);
            let status = if matches {
                FileStatus::Ok
            } else {
                FileStatus::Abort
            };
            self.expect_status(expect)(status, 0);
        }
    }

    #[test]
    fn simple_queue() {
        let fixture = Fixture::new();
        fixture.status.start_syncing(&url(FILE));
        assert!(!fixture.status.is_writable(&url(FILE)));

        // The URL is in syncing so the write operations won't run.
        fixture.reset_callback_status();
        fixture.create_file(FILE, FileStatus::Ok);
        fixture.truncate(FILE, 1, FileStatus::Ok);
        fixture.run_all_tasks_until_idle();
        assert_eq!(0, fixture.callback_count());

        // Read operations are not blocked (and are executed before queued ones).
        fixture.file_exists(FILE, FileStatus::NotFound);
        fixture.run_all_tasks_until_idle();
        assert_eq!(1, fixture.callback_count());

        // End syncing (to enable write).
        fixture.status.end_syncing(&url(FILE));
        assert!(fixture.status.is_writable(&url(FILE)));

        fixture.reset_callback_status();
        fixture.run_all_tasks_until_idle();
        assert_eq!(2, fixture.callback_count());

        // Now the file must have been created and updated.
        fixture.reset_callback_status();
        fixture.file_exists(FILE, FileStatus::Ok);
        fixture.run_all_tasks_until_idle();
        assert_eq!(1, fixture.callback_count());
    }

    #[test]
    fn copy_and_move() {
        let fixture = Fixture::new();
        // First create the kDir directory and kChild in the dir.
        fixture.shared.fs.borrow_mut().dirs.insert(DIR.to_owned());
        fixture
            .shared
            .fs
            .borrow_mut()
            .files
            .insert(CHILD.to_owned(), Vec::new());

        // Start syncing the kParent directory.
        fixture.status.start_syncing(&url(PARENT));

        // Copying kDir to other directory should succeed, while moving would fail
        // (since the source directory is in syncing).
        fixture.reset_callback_status();
        fixture.post(
            Op::Copy {
                src: DIR.to_owned(),
                dst: "dest-copy".to_owned(),
            },
            vec!["dest-copy"],
            fixture.expect_status(FileStatus::Ok),
        );
        fixture.post(
            Op::Move {
                src: DIR.to_owned(),
                dst: "dest-move".to_owned(),
            },
            vec![DIR, "dest-move"],
            fixture.expect_status(FileStatus::Ok),
        );
        fixture.run_all_tasks_until_idle();
        assert_eq!(1, fixture.callback_count());

        // Only "dest-copy" should exist.
        assert_eq!(FileStatus::Ok, fixture.directory_status("dest-copy"));
        assert_eq!(FileStatus::NotFound, fixture.directory_status("dest-move"));

        // Start syncing the "dest-copy2" directory.
        fixture.status.start_syncing(&url("dest-copy2"));

        // Now the destination is also locked copying kDir should be queued.
        fixture.reset_callback_status();
        fixture.post(
            Op::Copy {
                src: DIR.to_owned(),
                dst: "dest-copy2".to_owned(),
            },
            vec!["dest-copy2"],
            fixture.expect_status(FileStatus::Ok),
        );
        fixture.run_all_tasks_until_idle();
        assert_eq!(0, fixture.callback_count());

        // Finish syncing the "dest-copy2" directory to unlock Copy.
        fixture.status.end_syncing(&url("dest-copy2"));
        fixture.reset_callback_status();
        fixture.run_all_tasks_until_idle();
        assert_eq!(1, fixture.callback_count());

        // Now we should have "dest-copy2".
        assert_eq!(FileStatus::Ok, fixture.directory_status("dest-copy2"));

        // Finish syncing the kParent to unlock Move.
        fixture.status.end_syncing(&url(PARENT));
        fixture.reset_callback_status();
        fixture.run_all_tasks_until_idle();
        assert_eq!(1, fixture.callback_count());

        // Now we should have "dest-move".
        assert_eq!(FileStatus::Ok, fixture.directory_status("dest-move"));
    }

    #[test]
    fn write() {
        let fixture = Fixture::new();
        fixture
            .shared
            .fs
            .borrow_mut()
            .files
            .insert(FILE.to_owned(), Vec::new());
        let data = b"Lorem ipsum.".to_vec();

        fixture.status.start_syncing(&url(FILE));

        fixture.reset_callback_status();
        fixture.post(
            Op::Write {
                path: FILE.to_owned(),
                data: data.clone(),
            },
            vec![FILE],
            fixture.write_callback(),
        );
        fixture.run_all_tasks_until_idle();
        assert_eq!(0, fixture.callback_count());

        fixture.status.end_syncing(&url(FILE));
        fixture.reset_callback_status();

        while !fixture.counters.write_complete.get() {
            fixture.run_all_tasks_until_idle();
        }

        assert_eq!(Some(FileStatus::Ok), fixture.counters.write_status.get());
        assert_eq!(
            i64::try_from(data.len()).unwrap_or(-1),
            fixture.counters.write_bytes.get()
        );
        assert!(fixture.counters.write_complete.get());
    }

    #[test]
    fn queue_and_cancel() {
        let mut fixture = Fixture::new();
        fixture.status.start_syncing(&url(FILE));
        assert!(!fixture.status.is_writable(&url(FILE)));

        fixture.reset_callback_status();
        fixture.create_file(FILE, FileStatus::Abort);
        fixture.truncate(FILE, 1, FileStatus::Abort);
        fixture.run_all_tasks_until_idle();
        assert_eq!(0, fixture.callback_count());

        fixture.reset_callback_status();

        // This shouldn't crash nor leak memory. The runner cancels its pending
        // tasks when it is released.
        fixture.runner = None;
        fixture.run_all_tasks_until_idle();
        assert_eq!(2, fixture.callback_count());
    }

    /// Test if CopyInForeignFile runs cooperatively with other Sync operations.
    /// The foreign file is kept in memory here.
    #[test]
    fn copy_in_foreign_file() {
        let test_data = b"test data".to_vec();

        let fixture = Fixture::new();
        fixture.status.start_syncing(&url(FILE));
        assert!(!fixture.status.is_writable(&url(FILE)));

        // The URL is in syncing so CopyIn (which is a write operation) won't run.
        fixture.reset_callback_status();
        fixture.post(
            Op::CopyInForeignFile {
                path: FILE.to_owned(),
                data: test_data.clone(),
            },
            vec![FILE],
            fixture.expect_status(FileStatus::Ok),
        );
        fixture.run_all_tasks_until_idle();
        assert_eq!(0, fixture.callback_count());

        // End syncing (to enable write).
        fixture.status.end_syncing(&url(FILE));
        assert!(fixture.status.is_writable(&url(FILE)));

        fixture.reset_callback_status();
        fixture.run_all_tasks_until_idle();
        assert_eq!(1, fixture.callback_count());

        // Now the file must have been created and have the same content as the
        // foreign file.
        fixture.reset_callback_status();
        fixture.verify_file(FILE, &test_data, FileStatus::Ok);
        fixture.run_all_tasks_until_idle();
        assert_eq!(1, fixture.callback_count());
    }

    #[test]
    fn cancel() {
        let fixture = Fixture::new();
        // Prepare a file.
        fixture.create_file(FILE, FileStatus::Ok);
        fixture.run_all_tasks_until_idle();
        assert_eq!(1, fixture.callback_count());

        // Run Truncate and immediately cancel. This shouldn't crash. The
        // operation has started, so the cancel is refused.
        fixture.reset_callback_status();
        let id = fixture.truncate(FILE, 10, FileStatus::Ok);
        fixture.cancel_started(id, FileStatus::InvalidOperation);
        fixture.run_all_tasks_until_idle();
        assert_eq!(2, fixture.callback_count());
    }
}
