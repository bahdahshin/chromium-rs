// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `stack_sampling_recorder_unittest.cc`.
//!
//! The C++ tests decode the `StackSampledMetricsStatus` protobuf. Here
//! [`TextEncoder`] writes one line per count, so the tests check what the
//! C++ tests check, which is the content of the file after each write.

use super::{default_effective_uid, StackSamplingRecorder, StatusEncoder, SuccessfulCountsSource};
use crate::call_stacks::call_stack_profile_metrics_provider::ProcessThreadCount;
use crate::test_support::TempDir;
use chromium_proto::third_party::metrics_proto::execution_context::{Process, Thread};
use std::collections::BTreeMap;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Returns a test-provided set of counts, as the C++ test subclass does.
#[derive(Default)]
struct FakeCounts {
    counts: Mutex<ProcessThreadCount>,
}

impl FakeCounts {
    fn set(&self, counts: ProcessThreadCount) {
        *self.counts.lock().unwrap_or_else(|e| e.into_inner()) = counts;
    }
}

impl SuccessfulCountsSource for FakeCounts {
    fn successfully_collected_counts(&self) -> ProcessThreadCount {
        self.counts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Writes one line per count: `process thread count`, in key order.
struct TextEncoder;

impl StatusEncoder for TextEncoder {
    fn encode(&self, counts: &ProcessThreadCount) -> Vec<u8> {
        let mut out = String::new();
        for (process, threads) in counts {
            for (thread, count) in threads {
                out.push_str(&format!("{process:?} {thread:?} {count}\n"));
            }
        }
        out.into_bytes()
    }
}

struct Fixture {
    tmp_dir: TempDir,
    output_path: std::path::PathBuf,
    counts: Arc<FakeCounts>,
    recorder: StackSamplingRecorder,
}

impl Fixture {
    fn new() -> Self {
        let tmp_dir = TempDir::new();
        let output_path = tmp_dir.path().join("stack-sampling-data");
        let counts = Arc::new(FakeCounts::default());
        let recorder = StackSamplingRecorder::new(
            output_path.clone(),
            counts.clone(),
            Arc::new(TextEncoder),
            default_effective_uid(),
        );
        Self {
            tmp_dir,
            output_path,
            counts,
            recorder,
        }
    }

    fn read_output(&self) -> String {
        fs::read_to_string(&self.output_path).expect("output file is readable")
    }
}

fn counts_with(entries: &[(Process, Thread, i32)]) -> ProcessThreadCount {
    let mut counts: ProcessThreadCount = BTreeMap::new();
    for (process, thread, count) in entries {
        counts.entry(*process).or_default().insert(*thread, *count);
    }
    counts
}

fn sample_counts() -> ProcessThreadCount {
    counts_with(&[
        (Process::BROWSER_PROCESS, Thread::MAIN_THREAD, 5),
        (Process::BROWSER_PROCESS, Thread::FILE_THREAD, 7),
        (Process::BROWSER_PROCESS, Thread::IO_THREAD, 9),
        (Process::RENDERER_PROCESS, Thread::MAIN_THREAD, 11),
        (Process::UTILITY_PROCESS, Thread::IO_THREAD, 13),
    ])
}

#[test]
fn produces_valid_file() {
    let fixture = Fixture::new();
    fixture.counts.set(sample_counts());
    fixture.recorder.write_file_helper();

    let content = fixture.read_output();
    let lines: Vec<&str> = content.lines().collect();
    assert_eq!(5, lines.len());
    assert!(lines
        .contains(&format!("{:?} {:?} 5", Process::BROWSER_PROCESS, Thread::MAIN_THREAD).as_str()));
    assert!(lines
        .contains(&format!("{:?} {:?} 7", Process::BROWSER_PROCESS, Thread::FILE_THREAD).as_str()));
    assert!(lines
        .contains(&format!("{:?} {:?} 9", Process::BROWSER_PROCESS, Thread::IO_THREAD).as_str()));
    assert!(lines.contains(
        &format!(
            "{:?} {:?} 11",
            Process::RENDERER_PROCESS,
            Thread::MAIN_THREAD
        )
        .as_str()
    ));
    assert!(lines
        .contains(&format!("{:?} {:?} 13", Process::UTILITY_PROCESS, Thread::IO_THREAD).as_str()));
}

#[test]
fn produces_valid_empty_file_if_no_counts() {
    let fixture = Fixture::new();
    fixture.recorder.write_file_helper();
    assert_eq!("", fixture.read_output());
}

#[test]
fn truncates_existing_file_to_empty() {
    let fixture = Fixture::new();
    fixture.counts.set(sample_counts());
    fixture.recorder.write_file_helper();
    fixture.counts.set(BTreeMap::new());
    fixture.recorder.write_file_helper();
    let metadata = fs::metadata(&fixture.output_path).expect("output file exists");
    assert_eq!(0, metadata.len());
}

#[test]
fn truncates_existing_file_with_less_data() {
    let fixture = Fixture::new();
    fixture.counts.set(sample_counts());
    fixture.recorder.write_file_helper();
    fixture.counts.set(counts_with(&[
        (Process::GPU_PROCESS, Thread::FILE_THREAD, 15),
        (Process::UTILITY_PROCESS, Thread::MAIN_THREAD, 17),
    ]));
    fixture.recorder.write_file_helper();

    // Only the new counts remain, not the old ones.
    let content = fixture.read_output();
    assert_eq!(2, content.lines().count());
    assert!(content.contains(&format!(
        "{:?} {:?} 15",
        Process::GPU_PROCESS,
        Thread::FILE_THREAD
    )));
    assert!(content.contains(&format!(
        "{:?} {:?} 17",
        Process::UTILITY_PROCESS,
        Thread::MAIN_THREAD
    )));
}

#[test]
fn does_not_crash_on_unwritable_file() {
    let fixture = Fixture::new();
    // A directory at the output path prevents the file from being opened.
    fs::create_dir(&fixture.output_path).expect("directory is created");
    fixture.counts.set(counts_with(&[
        (Process::GPU_PROCESS, Thread::FILE_THREAD, 15),
        (Process::UTILITY_PROCESS, Thread::MAIN_THREAD, 17),
    ]));
    fixture.recorder.write_file_helper();
    assert!(fixture.output_path.is_dir());
}

#[cfg(unix)]
#[test]
fn does_not_follow_symlink() {
    let fixture = Fixture::new();
    let target_path = fixture.tmp_dir.path().join("target-file");
    let original_content = "do not overwrite";
    fs::write(&target_path, original_content).expect("target is written");
    std::os::unix::fs::symlink(&target_path, &fixture.output_path).expect("symlink is created");
    fixture.counts.set(counts_with(&[(
        Process::BROWSER_PROCESS,
        Thread::MAIN_THREAD,
        5,
    )]));
    fixture.recorder.write_file_helper();
    assert_eq!(
        original_content,
        fs::read_to_string(&target_path).expect("target is readable")
    );
}

#[cfg(unix)]
#[test]
fn does_not_follow_dangling_symlink() {
    let fixture = Fixture::new();
    let target_path = fixture.tmp_dir.path().join("nonexistent-target");
    std::os::unix::fs::symlink(&target_path, &fixture.output_path).expect("symlink is created");
    fixture.counts.set(counts_with(&[(
        Process::BROWSER_PROCESS,
        Thread::MAIN_THREAD,
        5,
    )]));
    fixture.recorder.write_file_helper();
    assert!(!target_path.exists());
}

#[cfg(unix)]
#[test]
fn does_not_write_to_group_or_world_writable_file() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let original_content = "do not overwrite";
    fs::write(&fixture.output_path, original_content).expect("output is written");
    fs::set_permissions(&fixture.output_path, fs::Permissions::from_mode(0o666))
        .expect("permissions are set");
    fixture.counts.set(counts_with(&[(
        Process::BROWSER_PROCESS,
        Thread::MAIN_THREAD,
        5,
    )]));
    fixture.recorder.write_file_helper();
    assert_eq!(original_content, fixture.read_output());
}

#[test]
fn does_not_write_to_file_not_owned_by_effective_user() {
    let fixture = Fixture::new();
    let original_content = "do not overwrite";
    fs::write(&fixture.output_path, original_content).expect("output is written");
    fixture.counts.set(counts_with(&[(
        Process::BROWSER_PROCESS,
        Thread::MAIN_THREAD,
        5,
    )]));
    // The effective user is one that does not own the file.
    let recorder = StackSamplingRecorder::new(
        fixture.output_path.clone(),
        fixture.counts.clone(),
        Arc::new(TextEncoder),
        default_effective_uid().map(|uid| uid.wrapping_add(1)),
    );
    recorder.write_file_helper();
    assert_eq!(original_content, fixture.read_output());
}

#[test]
fn does_not_write_when_effective_user_is_unknown() {
    let fixture = Fixture::new();
    let original_content = "do not overwrite";
    fs::write(&fixture.output_path, original_content).expect("output is written");
    fixture.counts.set(counts_with(&[(
        Process::BROWSER_PROCESS,
        Thread::MAIN_THREAD,
        5,
    )]));
    let recorder = StackSamplingRecorder::new(
        fixture.output_path.clone(),
        fixture.counts.clone(),
        Arc::new(TextEncoder),
        None,
    );
    recorder.write_file_helper();
    assert_eq!(original_content, fixture.read_output());
}

/// Holds the lock on the file for a while, to make sure that the writer waits
/// for it. Writes a known pattern, locks the file, and then checks that the
/// pattern is unchanged after the wait.
#[test]
fn does_not_write_to_locked_file() {
    let fixture = Fixture::new();
    let pattern = "Not a valid proto";
    let path = fixture.output_path.clone();
    let (locked_tx, locked_rx) = std::sync::mpsc::channel();

    let locker = std::thread::spawn(move || {
        let file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&path)
            .expect("locker opens file");
        std::io::Write::write_all(&mut &file, pattern.as_bytes()).expect("pattern is written");
        file.lock().expect("locker takes the lock");
        locked_tx.send(()).expect("main thread is waiting");
        std::thread::sleep(Duration::from_millis(500));
        let content = fs::read_to_string(&path).expect("locker reads file");
        assert_eq!(pattern, content);
        // The lock is released when `file` is dropped here.
    });

    locked_rx.recv().expect("locker has locked the file");
    fixture.counts.set(counts_with(&[
        (Process::GPU_PROCESS, Thread::FILE_THREAD, 15),
        (Process::UTILITY_PROCESS, Thread::MAIN_THREAD, 17),
    ]));
    // Blocks until the locker releases the lock.
    fixture.recorder.write_file_helper();
    locker.join().expect("locker thread finished");

    let content = fixture.read_output();
    assert_eq!(2, content.lines().count());
    assert!(content.contains(&format!(
        "{:?} {:?} 15",
        Process::GPU_PROCESS,
        Thread::FILE_THREAD
    )));
}
