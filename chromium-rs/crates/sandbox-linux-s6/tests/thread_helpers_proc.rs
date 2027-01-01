// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The checks of `sandbox/linux/services/thread_helpers_unittest.cc` that read
//! the real `/proc`: `IsSingleThreadedBasic`, `AssertSingleThreaded`,
//! `IsSingleThreadedIterated`, `IsSingleThreadedStartAndStop` and
//! `AssertSingleThreadedAfterThreadStopped`.
//!
//! These checks need a process that has one thread when they start. The Rust
//! test harness runs every test on its own thread, so this test has
//! `harness = false`: `main` runs on the main thread, and it runs each check in
//! a child process of this binary (`--case <name>`), as the C++ `SANDBOX_TEST`
//! does with a fork. A check that fails makes its child exit with a panic, and
//! `main` then fails.

use std::fs;
use std::os::fd::AsRawFd;
use std::process::{Command, ExitCode};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use sandbox_linux_s6::thread_helpers::{ThreadControl, ThreadHelpers};

/// `kRaceTestIterations` of the C++ test.
const RACE_TEST_ITERATIONS: usize = 1000;

/// The message of `GetAssertSingleThreadedErrorMessageForTests`, which the
/// child process of `AssertSingleThreadedDies` must print.
const DEATH_MESSAGE: &str = "Current process is not mono-threaded!";

/// The checks that must pass, by the names that `--case` takes.
const CASES: &[(&str, fn())] = &[
    ("is_single_threaded_basic", is_single_threaded_basic),
    ("assert_single_threaded", assert_single_threaded),
    ("is_single_threaded_iterated", is_single_threaded_iterated),
    (
        "is_single_threaded_start_and_stop",
        is_single_threaded_start_and_stop,
    ),
    (
        "assert_single_threaded_after_thread_stopped",
        assert_single_threaded_after_thread_stopped,
    ),
];

/// The check that must die, `AssertSingleThreadedDies`. The C++ test is
/// compiled only in debug builds, so this one is run only in debug builds.
const DEATH_CASES: &[(&str, fn())] =
    &[("assert_single_threaded_dies", assert_single_threaded_dies)];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, name] = args.as_slice() {
        if flag == "--case" {
            return run_child(name);
        }
    }
    run_parent()
}

/// Runs one check in this process. The process has one thread, because
/// `main` has not started any.
fn run_child(name: &str) -> ExitCode {
    let cases = CASES.iter().chain(DEATH_CASES.iter());
    match cases.clone().find(|(case, _)| *case == name) {
        Some((_, check)) => {
            check();
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("unknown case: {name}");
            ExitCode::from(2)
        }
    }
}

/// Runs every check in its own child process, and reports the results.
fn run_parent() -> ExitCode {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            eprintln!("cannot find this test binary: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut all_passed = true;
    for (name, _) in CASES {
        match Command::new(&exe).arg("--case").arg(name).status() {
            Ok(status) if status.success() => println!("ok: {name}"),
            Ok(status) => {
                println!("FAILED: {name} ({status})");
                all_passed = false;
            }
            Err(error) => {
                println!("FAILED: {name} could not start: {error}");
                all_passed = false;
            }
        }
    }
    // `AssertSingleThreadedDies` is compiled only in debug builds in C++.
    if cfg!(debug_assertions) {
        for (name, _) in DEATH_CASES {
            match Command::new(&exe).arg("--case").arg(name).output() {
                Ok(output) => {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    if !output.status.success() && stderr.contains(DEATH_MESSAGE) {
                        println!("ok: {name}");
                    } else {
                        println!("FAILED: {name} ({})", output.status);
                        all_passed = false;
                    }
                }
                Err(error) => {
                    println!("FAILED: {name} could not start: {error}");
                    all_passed = false;
                }
            }
        }
    }
    if all_passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// A thread that `start` starts and `stop` joins. It reports its kernel thread
/// id, read through `/proc/thread-self`, when it starts.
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

/// The kernel thread id of the calling thread: `/proc/thread-self` reads as
/// `<pid>/task/<tid>`.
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

/// The number of threads of this process, from `/proc/self/task/`.
fn number_of_threads() -> usize {
    fs::read_dir("/proc/self/task")
        .expect("read /proc/self/task")
        .count()
}

/// `IsSingleThreadedBasic`.
fn is_single_threaded_basic() {
    let proc_dir = fs::File::open("/proc/").expect("open /proc/");
    let fd = proc_dir.as_raw_fd();
    assert!(ThreadHelpers::is_single_threaded_with_fd(fd));
    assert!(ThreadHelpers::is_single_threaded());

    let mut thread = TestThread::new();
    assert!(ThreadHelpers::start_thread_and_watch_proc_fs(
        fd,
        &mut thread
    ));
    assert!(!ThreadHelpers::is_single_threaded_with_fd(fd));
    assert!(!ThreadHelpers::is_single_threaded());
    // Stop the thread here, so that the next check starts from one thread.
    assert!(ThreadHelpers::stop_thread_and_watch_proc_fs(
        fd,
        &mut thread
    ));
}

/// `AssertSingleThreaded`.
fn assert_single_threaded() {
    let proc_dir = fs::File::open("/proc/").expect("open /proc/");
    let fd = proc_dir.as_raw_fd();
    assert!(ThreadHelpers::is_single_threaded_with_fd(fd));
    assert!(ThreadHelpers::is_single_threaded());

    ThreadHelpers::assert_single_threaded_with_fd(fd);
    ThreadHelpers::assert_single_threaded();
}

/// `IsSingleThreadedIterated`.
fn is_single_threaded_iterated() {
    let proc_dir = fs::File::open("/proc/").expect("open /proc/");
    let fd = proc_dir.as_raw_fd();
    assert!(ThreadHelpers::is_single_threaded_with_fd(fd));

    for _ in 0..RACE_TEST_ITERATIONS {
        let mut thread = TestThread::new();
        assert!(ThreadHelpers::start_thread_and_watch_proc_fs(
            fd,
            &mut thread
        ));
        assert!(!ThreadHelpers::is_single_threaded_with_fd(fd));
        assert!(ThreadHelpers::stop_thread_and_watch_proc_fs(
            fd,
            &mut thread
        ));
    }
}

/// `IsSingleThreadedStartAndStop`.
fn is_single_threaded_start_and_stop() {
    let proc_dir = fs::File::open("/proc/").expect("open /proc/");
    let fd = proc_dir.as_raw_fd();
    assert!(ThreadHelpers::is_single_threaded_with_fd(fd));

    for _ in 0..RACE_TEST_ITERATIONS {
        let mut thread = TestThread::new();
        assert!(ThreadHelpers::start_thread_and_watch_proc_fs(
            fd,
            &mut thread
        ));
        assert!(!ThreadHelpers::is_single_threaded_with_fd(fd));

        assert!(ThreadHelpers::stop_thread_and_watch_proc_fs(
            fd,
            &mut thread
        ));
        assert!(ThreadHelpers::is_single_threaded_with_fd(fd));
        assert_eq!(number_of_threads(), 1);
    }
}

/// `AssertSingleThreadedAfterThreadStopped`.
fn assert_single_threaded_after_thread_stopped() {
    let proc_dir = fs::File::open("/proc/").expect("open /proc/");
    let fd = proc_dir.as_raw_fd();
    assert!(ThreadHelpers::is_single_threaded());

    for _ in 0..RACE_TEST_ITERATIONS {
        let mut first = TestThread::new();
        let mut second = TestThread::new();
        assert!(ThreadHelpers::start_thread_and_watch_proc_fs(
            fd, &mut first
        ));
        assert!(ThreadHelpers::start_thread_and_watch_proc_fs(
            fd,
            &mut second
        ));
        assert!(!ThreadHelpers::is_single_threaded());

        first.stop();
        second.stop();
        // This waits on /proc/ to reflect the state of the threads.
        ThreadHelpers::assert_single_threaded();
        assert!(ThreadHelpers::is_single_threaded());
    }
}

/// `AssertSingleThreadedDies`: with a second thread running, the wait of
/// `AssertSingleThreaded` fails with the message of the C++ code. This check
/// must end the process, and the parent checks the message.
fn assert_single_threaded_dies() {
    let mut thread = TestThread::new();
    assert!(thread.start());
    ThreadHelpers::assert_single_threaded();
}
