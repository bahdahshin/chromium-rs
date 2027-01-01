// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/services/thread_helpers.{h,cc}`.
//!
//! The C++ code calls `fstatat` on a descriptor of `/proc/`. Safe std has no
//! `fstatat`, so the same entries are reached through
//! `/proc/self/fd/<proc_fd>/<path>`, which the kernel resolves to the
//! directory that the descriptor holds. The link count of `self/task/` is
//! read with `MetadataExt::nlink`.
//!
//! The C++ `base::Thread` is not in any crate. The trait [`ThreadControl`]
//! has the three calls that the C++ code makes on it: `Start`, `Stop` and
//! `GetThreadId`.

use std::fs;
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::time::Duration;

use sandbox_linux_s5::proc_util::ProcUtil;

const ASSERT_SINGLE_THREADED_ERROR: &str = "Current process is not mono-threaded!";
const ASSERT_THREAD_DOES_NOT_APPEAR_IN_PROC_FS: &str = "Started thread does not appear in /proc";
const ASSERT_THREAD_DOES_NOT_DISAPPEAR_IN_PROC_FS: &str =
    "Stopped thread does not disappear in /proc";

/// The operations of `base::Thread` that the functions of this module use.
pub trait ThreadControl {
    /// `base::Thread::Start`. Returns `false` when the thread does not start.
    fn start(&mut self) -> bool;

    /// `base::Thread::Stop`. The thread has ended when this returns.
    fn stop(&mut self);

    /// `base::Thread::GetThreadId().raw()`: the kernel thread id. The thread
    /// must have been started.
    fn thread_id(&self) -> i32;
}

/// `ThreadHelpers`: functions to check whether the process is single
/// threaded, and to start and stop threads while watching `/proc`. The C++
/// class cannot be constructed, so the port has functions on this unit type.
pub struct ThreadHelpers;

/// The path `path` below the directory that `proc_fd` holds.
fn proc_path(proc_fd: RawFd, path: &str) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{proc_fd}/{path}"))
}

/// `IsSingleThreadedImpl`: the process is single threaded when `self/task/`
/// has a link count of 3: `..`, `.` and the current thread.
///
/// # Panics
///
/// Panics when `proc_fd` is negative (`CHECK`), when `self/task/` cannot be
/// examined (`PCHECK`), or when its link count is below 3 (`CHECK`).
fn is_single_threaded_impl(proc_fd: RawFd) -> bool {
    assert!(proc_fd >= 0, "CHECK_LE(0, proc_fd) failed");
    let task = match fs::metadata(proc_path(proc_fd, "self/task/")) {
        Ok(metadata) => metadata,
        Err(error) => panic!("PCHECK: fstatat(self/task/) failed: {error}"),
    };
    // At least "..", "." and the current thread should be present.
    let nlink = task.nlink();
    assert!(3 <= nlink, "CHECK_LE(3UL, task_stat.st_nlink) failed");
    // Counting threads via /proc/self/task could be racy. For the purpose of
    // determining if the current process is monothreaded it works: if at any
    // time it becomes monothreaded, it will stay so.
    nlink == 3
}

/// `IsThreadPresentInProcFS`: whether the entry `thread_id_dir` exists below
/// `proc_fd`.
///
/// # Panics
///
/// Panics when the entry cannot be examined for a reason other than that it
/// does not exist (`PCHECK(ENOENT == errno)`).
fn is_thread_present_in_proc_fs(proc_fd: RawFd, thread_id_dir: &str) -> bool {
    match fs::metadata(proc_path(proc_fd, thread_id_dir)) {
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => panic!("PCHECK(ENOENT == errno) failed: {error}"),
    }
}

fn is_not_thread_present_in_proc_fs(proc_fd: RawFd, thread_id_dir: &str) -> bool {
    !is_thread_present_in_proc_fs(proc_fd, thread_id_dir)
}

/// `RunWhileTrue`: runs `cb` until it returns `false`. After each run of `cb`
/// that returns `true`, sleeps for an exponentially increasing time, `2^i`
/// nanoseconds. The number of runs is 25 in debug builds and 30 in release
/// builds, as `NDEBUG` selects in the C++ code.
///
/// # Panics
///
/// Panics with `message` when `cb` still returns `true` after the last
/// iteration (`LOG(FATAL)`).
fn run_while_true(mut cb: impl FnMut() -> bool, message: &str) {
    // In release builds, crash after 30 iterations, which means having spent
    // roughly 2s in nanosleep. In debug builds, crash after 25 iterations.
    let max_iterations: u32 = if cfg!(debug_assertions) { 25 } else { 30 };
    for i in 0..max_iterations {
        if !cb() {
            return;
        }
        std::thread::sleep(Duration::from_nanos(1u64 << i));
    }
    panic!("{message} (iterations: {max_iterations})");
}

fn is_multi_threaded(proc_fd: RawFd) -> bool {
    !ThreadHelpers::is_single_threaded_with_fd(proc_fd)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThreadAction {
    Start,
    Stop,
}

/// `ChangeThreadStateAndWatchProcFS`: starts or stops `thread`, and waits
/// until `/proc` shows the change for its thread id. Returns `false` only
/// when the thread does not start.
fn change_thread_state_and_watch_proc_fs(
    proc_fd: RawFd,
    thread: &mut dyn ThreadControl,
    action: ThreadAction,
) -> bool {
    debug_assert!(proc_fd >= 0, "DCHECK_LE(0, proc_fd) failed");
    if action == ThreadAction::Start {
        // Should start the thread before calling thread_id().
        if !thread.start() {
            return false;
        }
    }
    let thread_id_dir = format!("self/task/{}/", thread.thread_id());
    if action == ThreadAction::Stop {
        // The target thread should exist in /proc.
        debug_assert!(is_thread_present_in_proc_fs(proc_fd, &thread_id_dir));
        thread.stop();
    }
    // The kernel is at liberty to wake the thread id futex before updating
    // /proc. Start() above or following Stop(), the thread is started or
    // joined, but entries in /proc may not have been updated.
    if action == ThreadAction::Start {
        run_while_true(
            || is_not_thread_present_in_proc_fs(proc_fd, &thread_id_dir),
            ASSERT_THREAD_DOES_NOT_APPEAR_IN_PROC_FS,
        );
    } else {
        run_while_true(
            || is_thread_present_in_proc_fs(proc_fd, &thread_id_dir),
            ASSERT_THREAD_DOES_NOT_DISAPPEAR_IN_PROC_FS,
        );
    }
    debug_assert_eq!(
        action == ThreadAction::Start,
        is_thread_present_in_proc_fs(proc_fd, &thread_id_dir)
    );
    true
}

impl ThreadHelpers {
    /// `ThreadHelpers::IsSingleThreaded(int proc_fd)`: whether the current
    /// process is single threaded. `proc_fd` is a descriptor of `/proc/` that
    /// the caller keeps.
    ///
    /// # Panics
    ///
    /// See `is_single_threaded_impl`.
    #[must_use]
    pub fn is_single_threaded_with_fd(proc_fd: RawFd) -> bool {
        debug_assert!(proc_fd >= 0, "DCHECK_LE(0, proc_fd) failed");
        is_single_threaded_impl(proc_fd)
    }

    /// `ThreadHelpers::IsSingleThreaded()`: as
    /// [`Self::is_single_threaded_with_fd`], with a descriptor of `/proc/`
    /// that this function opens and closes.
    ///
    /// # Panics
    ///
    /// Panics when `/proc/` cannot be opened.
    #[must_use]
    pub fn is_single_threaded() -> bool {
        let task_fd = ProcUtil::open_proc();
        Self::is_single_threaded_with_fd(task_fd.as_raw_fd())
    }

    /// `ThreadHelpers::AssertSingleThreaded(int proc_fd)`: waits on `/proc`
    /// until the process is single threaded.
    ///
    /// # Panics
    ///
    /// Panics with the message of the C++ code when the process is still
    /// multi-threaded after the last iteration of the wait (`LOG(FATAL)`).
    pub fn assert_single_threaded_with_fd(proc_fd: RawFd) {
        debug_assert!(proc_fd >= 0, "DCHECK_LE(0, proc_fd) failed");
        run_while_true(|| is_multi_threaded(proc_fd), ASSERT_SINGLE_THREADED_ERROR);
    }

    /// `ThreadHelpers::AssertSingleThreaded()`: as
    /// [`Self::assert_single_threaded_with_fd`], with a descriptor of `/proc/`
    /// that this function opens and closes.
    ///
    /// # Panics
    ///
    /// See [`Self::assert_single_threaded_with_fd`]. Also panics when `/proc/`
    /// cannot be opened.
    pub fn assert_single_threaded() {
        let task_fd = ProcUtil::open_proc();
        Self::assert_single_threaded_with_fd(task_fd.as_raw_fd());
    }

    /// `ThreadHelpers::StartThreadAndWatchProcFS`: starts `thread` and waits
    /// until its entry appears in `/proc/self/task/` as seen from this
    /// thread. Returns `false` when the thread does not start.
    pub fn start_thread_and_watch_proc_fs(proc_fd: RawFd, thread: &mut dyn ThreadControl) -> bool {
        change_thread_state_and_watch_proc_fs(proc_fd, thread, ThreadAction::Start)
    }

    /// `ThreadHelpers::StopThreadAndWatchProcFS`: stops `thread` and waits
    /// until its entry is gone from `/proc/self/task/` as seen from this
    /// thread. Returns `true` once the thread is stopped.
    pub fn stop_thread_and_watch_proc_fs(proc_fd: RawFd, thread: &mut dyn ThreadControl) -> bool {
        change_thread_state_and_watch_proc_fs(proc_fd, thread, ThreadAction::Stop)
    }

    /// `ThreadHelpers::GetAssertSingleThreadedErrorMessageForTests`.
    #[must_use]
    pub fn get_assert_single_threaded_error_message_for_tests() -> &'static str {
        ASSERT_SINGLE_THREADED_ERROR
    }
}

/// Opens `/proc/` as a directory descriptor. The C++ tests do this with
/// `O_DIRECTORY`.
///
/// # Panics
///
/// Panics when `/proc/` cannot be opened.
#[cfg(test)]
fn open_proc_dir() -> std::fs::File {
    match std::fs::File::open("/proc/") {
        Ok(file) => file,
        Err(error) => panic!("CHECK_LE(0, fd) failed: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::thread::JoinHandle;

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// A folder that imitates `/proc/`, with a `self/task/` that has
    /// `subdirs` subdirectories. The link count of `self/task/` is then
    /// `2 + subdirs`, which is what `fstatat` reports for the real one. The
    /// folder is removed when the guard is dropped, also when a test panics.
    struct FakeProc {
        root: PathBuf,
        fd: std::fs::File,
    }

    impl Drop for FakeProc {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn fake_proc(subdirs: &[&str]) -> FakeProc {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "sandbox-linux-s6-thread-helpers-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let task = root.join("self").join("task");
        fs::create_dir_all(&task).expect("create the fake /proc/self/task");
        for subdir in subdirs {
            fs::create_dir(task.join(subdir)).expect("create a fake thread entry");
        }
        let fd = std::fs::File::open(&root).expect("open the fake /proc");
        FakeProc { root, fd }
    }

    /// A thread that `start` starts and `stop` joins. It reports its kernel
    /// thread id, as read through `/proc/thread-self`, when it starts.
    struct TestThread {
        handle: Option<JoinHandle<()>>,
        stop_tx: Option<Sender<()>>,
        tid: i32,
    }

    impl TestThread {
        fn new() -> Self {
            TestThread {
                handle: None,
                stop_tx: None,
                tid: -1,
            }
        }
    }

    /// The kernel thread id of the calling thread, from the link
    /// `/proc/thread-self`, which reads as `<pid>/task/<tid>`.
    fn current_tid() -> i32 {
        let link = fs::read_link("/proc/thread-self").expect("read /proc/thread-self");
        let text = link.to_string_lossy().into_owned();
        let tid = text.rsplit('/').next().unwrap_or_default();
        tid.parse().expect("a numeric thread id")
    }

    impl ThreadControl for TestThread {
        fn start(&mut self) -> bool {
            let (stop_tx, stop_rx): (Sender<()>, Receiver<()>) = mpsc::channel();
            let (tid_tx, tid_rx) = mpsc::channel();
            let handle = std::thread::spawn(move || {
                let _ = tid_tx.send(current_tid());
                let _ = stop_rx.recv();
            });
            self.tid = match tid_rx.recv() {
                Ok(tid) => tid,
                Err(_) => return false,
            };
            self.handle = Some(handle);
            self.stop_tx = Some(stop_tx);
            true
        }

        fn stop(&mut self) {
            if let Some(stop_tx) = self.stop_tx.take() {
                let _ = stop_tx.send(());
            }
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }

        fn thread_id(&self) -> i32 {
            self.tid
        }
    }

    #[test]
    fn single_threaded_when_task_has_one_entry() {
        let proc = fake_proc(&["100"]);
        assert!(ThreadHelpers::is_single_threaded_with_fd(
            proc.fd.as_raw_fd()
        ));
    }

    #[test]
    fn multi_threaded_when_task_has_two_entries() {
        let proc = fake_proc(&["100", "101"]);
        assert!(!ThreadHelpers::is_single_threaded_with_fd(
            proc.fd.as_raw_fd()
        ));
    }

    #[test]
    #[should_panic(expected = "CHECK_LE(3UL, task_stat.st_nlink) failed")]
    fn task_without_entries_fails_the_check() {
        let proc = fake_proc(&[]);
        let _ = ThreadHelpers::is_single_threaded_with_fd(proc.fd.as_raw_fd());
    }

    #[test]
    fn assert_single_threaded_returns_for_single_threaded_fake() {
        let proc = fake_proc(&["100"]);
        ThreadHelpers::assert_single_threaded_with_fd(proc.fd.as_raw_fd());
    }

    #[test]
    #[should_panic(expected = "Current process is not mono-threaded! (iterations: ")]
    fn assert_single_threaded_dies_for_multi_threaded_fake() {
        let proc = fake_proc(&["100", "101"]);
        ThreadHelpers::assert_single_threaded_with_fd(proc.fd.as_raw_fd());
    }

    #[test]
    fn error_message_for_tests_is_the_assert_message() {
        assert_eq!(
            ThreadHelpers::get_assert_single_threaded_error_message_for_tests(),
            "Current process is not mono-threaded!"
        );
    }

    #[test]
    fn started_thread_appears_and_stopped_thread_disappears() {
        let proc_dir = open_proc_dir();
        let mut thread = TestThread::new();
        assert!(ThreadHelpers::start_thread_and_watch_proc_fs(
            proc_dir.as_raw_fd(),
            &mut thread
        ));
        let dir = format!("self/task/{}/", thread.thread_id());
        assert!(is_thread_present_in_proc_fs(proc_dir.as_raw_fd(), &dir));
        assert!(ThreadHelpers::stop_thread_and_watch_proc_fs(
            proc_dir.as_raw_fd(),
            &mut thread
        ));
        assert!(!is_thread_present_in_proc_fs(proc_dir.as_raw_fd(), &dir));
    }

    #[test]
    fn two_threads_can_be_started_and_stopped_in_turn() {
        let proc_dir = open_proc_dir();
        for _ in 0..10 {
            let mut first = TestThread::new();
            let mut second = TestThread::new();
            assert!(ThreadHelpers::start_thread_and_watch_proc_fs(
                proc_dir.as_raw_fd(),
                &mut first
            ));
            assert!(ThreadHelpers::start_thread_and_watch_proc_fs(
                proc_dir.as_raw_fd(),
                &mut second
            ));
            assert!(ThreadHelpers::stop_thread_and_watch_proc_fs(
                proc_dir.as_raw_fd(),
                &mut first
            ));
            assert!(ThreadHelpers::stop_thread_and_watch_proc_fs(
                proc_dir.as_raw_fd(),
                &mut second
            ));
            let first_dir = format!("self/task/{}/", first.thread_id());
            let second_dir = format!("self/task/{}/", second.thread_id());
            assert!(!is_thread_present_in_proc_fs(
                proc_dir.as_raw_fd(),
                &first_dir
            ));
            assert!(!is_thread_present_in_proc_fs(
                proc_dir.as_raw_fd(),
                &second_dir
            ));
        }
    }

    #[test]
    fn thread_entry_is_absent_for_unknown_id() {
        let proc_dir = open_proc_dir();
        assert!(!is_thread_present_in_proc_fs(
            proc_dir.as_raw_fd(),
            "self/task/2147483646/"
        ));
    }
}
