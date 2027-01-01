// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/diagnostics/async_log.{h,cc}`.
//!
//! `AsyncLog::Append` posts the write to a sequenced task runner. By default
//! that is a background thread. Tests replace it with a [`TaskQueue`].

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;

use chromium_base::task::TaskQueue;

/// `base::SequencedTaskRunner`: runs the posted tasks one after another, in
/// the order they were posted.
pub trait SequencedTaskRunner {
    /// Posts `task`. Tasks posted to a runner run in order.
    fn post_task(&self, task: Box<dyn FnOnce() + Send>);
}

impl SequencedTaskRunner for TaskQueue {
    fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
        self.post(task);
    }
}

/// A sequenced runner whose tasks run on one background thread.
struct BackgroundSequencedRunner {
    /// `None` if the thread could not be started. Tasks then run on the
    /// calling thread.
    sender: Option<mpsc::Sender<Box<dyn FnOnce() + Send>>>,
}

impl BackgroundSequencedRunner {
    fn new() -> Self {
        let (sender, receiver) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
        let spawned = std::thread::Builder::new()
            .name("diagnostics-async-log".to_string())
            .spawn(move || {
                // Runs until every sender is dropped, after the queued tasks.
                for task in receiver {
                    task();
                }
            });
        Self {
            sender: spawned.is_ok().then_some(sender),
        }
    }
}

impl SequencedTaskRunner for BackgroundSequencedRunner {
    fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
        match &self.sender {
            Some(sender) => {
                if let Err(mpsc::SendError(task)) = sender.send(task) {
                    task();
                }
            }
            None => task(),
        }
    }
}

/// Creates the file, and its directory, if they do not exist.
fn create_file(file_path: &Path) {
    debug_assert!(!file_path.exists());
    if let Some(dir) = file_path.parent() {
        if !dir.as_os_str().is_empty() && !dir.exists() && fs::create_dir_all(dir).is_err() {
            // LOG(ERROR) is not ported.
            return;
        }
    }
    // LOG(ERROR) for a failure is not ported.
    let _ = fs::write(file_path, b"");
}

fn append_impl(file_path: &Path, text: &[u8]) {
    // Ensure file exists.
    if !file_path.exists() {
        create_file(file_path);
    }
    // Append text to file. Errors are ignored, as in C++.
    if let Ok(mut file) = OpenOptions::new().append(true).create(true).open(file_path) {
        let _ = file.write_all(text);
    }
}

/// Appends text to a log file in the background.
pub struct AsyncLog {
    /// Path of the log file.
    file_path: PathBuf,
    /// Runner of the writes. Tests can replace it.
    sequenced_task_runner: Rc<dyn SequencedTaskRunner>,
}

impl AsyncLog {
    /// Creates a log for `file_path`. Writes run on a background thread.
    pub fn new(file_path: PathBuf) -> Self {
        Self {
            file_path,
            sequenced_task_runner: Rc::new(BackgroundSequencedRunner::new()),
        }
    }

    /// Appends `text` to the file by posting to the task runner.
    pub fn append(&self, text: &[u8]) {
        let file_path = self.file_path.clone();
        let text = text.to_vec();
        self.sequenced_task_runner
            .post_task(Box::new(move || append_impl(&file_path, &text)));
    }

    /// Creates a log for `file_path` whose writes run on `task_runner`.
    pub fn with_task_runner(file_path: PathBuf, task_runner: Rc<dyn SequencedTaskRunner>) -> Self {
        Self {
            file_path,
            sequenced_task_runner: task_runner,
        }
    }

    /// Returns the current contents. The file is empty if it does not exist or
    /// cannot be read.
    pub fn get_contents(&self) -> Vec<u8> {
        if !self.file_path.exists() {
            return Vec::new();
        }
        fs::read(&self.file_path).unwrap_or_default()
    }

    /// Replaces the task runner of the writes.
    pub fn set_task_runner_for_testing(&mut self, task_runner: Rc<dyn SequencedTaskRunner>) {
        self.sequenced_task_runner = task_runner;
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::diagnostics::log_test_helpers::{get_log_lines, TempDir};

    const LOG_FILE_NAME: &str = "test_async_log";

    fn queue_log(temp_dir: &TempDir) -> (AsyncLog, Rc<TaskQueue>, PathBuf) {
        let log_path = temp_dir.0.join(LOG_FILE_NAME);
        let queue = Rc::new(TaskQueue::default());
        let mut log = AsyncLog::new(log_path.clone());
        log.set_task_runner_for_testing(queue.clone());
        (log, queue, log_path)
    }

    #[test]
    fn no_write_empty() {
        let temp_dir = TempDir::create();
        let (log, _queue, log_path) = queue_log(&temp_dir);
        // The file won't exist until it is written to.
        assert!(!log_path.exists());
        // The log is empty.
        assert!(log.get_contents().is_empty());
    }

    #[test]
    fn write_empty() {
        let temp_dir = TempDir::create();
        let (log, queue, log_path) = queue_log(&temp_dir);
        // Append empty string to the log.
        log.append(b"");
        assert!(queue.pending_count() > 0);
        // Ensure pending tasks complete.
        queue.run_until_idle();
        assert_eq!(queue.pending_count(), 0);
        // The file exists.
        assert!(log_path.exists());
        // But log is still empty.
        assert!(log.get_contents().is_empty());
    }

    #[test]
    fn write_one_line() {
        let temp_dir = TempDir::create();
        let (log, queue, _log_path) = queue_log(&temp_dir);
        let line = "Hello";
        // Append `line` to the log.
        log.append(line.as_bytes());
        // Ensure pending tasks complete.
        queue.run_until_idle();
        // Log contains `line`.
        assert_eq!(line.as_bytes(), log.get_contents());
    }

    #[test]
    fn write_multiple_lines() {
        let temp_dir = TempDir::create();
        let (log, queue, _log_path) = queue_log(&temp_dir);
        let lines = ["Line 1", "Line 2", "Line 3"];
        // Append all the `lines` with a new line to the log.
        for line in lines {
            log.append(format!("{line}\n").as_bytes());
        }
        // Ensure pending tasks complete.
        queue.run_until_idle();
        // Read back the log and split the lines.
        let contents = String::from_utf8(log.get_contents()).expect("UTF-8 log");
        assert_eq!(lines.to_vec(), get_log_lines(&contents));
    }

    #[test]
    fn no_use_after_free_crash() {
        let temp_dir = TempDir::create();
        let new_line = "Line\n";
        // The logs are destroyed while their writes may still be pending.
        let mut paths = Vec::new();
        for i in 0..10 {
            let unique_file_path = temp_dir.0.join(format!("{LOG_FILE_NAME}_{i}"));
            let log = AsyncLog::new(unique_file_path.clone());
            log.append(new_line.as_bytes());
            paths.push(unique_file_path);
        }
        // Wait in real time until every write has happened.
        for path in &paths {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while fs::read(path).map(|c| c.is_empty()).unwrap_or(true)
                && std::time::Instant::now() < deadline
            {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert_eq!(
                fs::read(path).expect("log file exists"),
                new_line.as_bytes()
            );
        }
    }
}
