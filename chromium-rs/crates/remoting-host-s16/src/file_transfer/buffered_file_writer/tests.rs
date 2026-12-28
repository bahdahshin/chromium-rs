// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `remoting/host/file_transfer/buffered_file_writer_unittest.cc`,
//! with a fake of `FakeFileOperations` (`fake_file_operations.cc`) that
//! supports only the writer. The fake posts its callbacks to a `Scheduler`,
//! as the C++ fake posts them to the task runner, and the tests run the
//! scheduler until it is idle.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::file_transfer::{FileTransfer_Error, FileTransfer_Error_Type};
use remoting_base_s2::protocol::file_transfer_helpers::{
    make_file_transfer_error, FileTransferResult,
};
use remoting_base_s2::source_location_here;
use remoting_host_s2::file_transfer::file_operations::{
    FileOperations, Reader, State as WriterState, Writer, WriterCallback,
};

use super::BufferedFileWriter;

/// The posted tasks of the fake, run by `run_until_idle`.
#[derive(Default)]
struct Scheduler {
    tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
}

impl Scheduler {
    fn post(&self, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push_back(task);
    }

    /// Runs posted tasks, including the ones they post, until none is left.
    fn run_until_idle(&self) {
        loop {
            // The borrow ends with this statement, before the task runs.
            let task = self.tasks.borrow_mut().pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }
}

/// `FakeFileOperations::OutputFile`.
#[derive(Debug, PartialEq)]
struct OutputFile {
    filename: PathBuf,
    failed: bool,
    chunks: Vec<Vec<u8>>,
}

/// `FakeFileOperations::TestIo`.
#[derive(Default)]
struct TestIo {
    /// If set, file operations return this error.
    io_error: Option<FileTransfer_Error>,
    /// One element for each file written in full or in part.
    files_written: Vec<OutputFile>,
}

/// The state of one fake writer. Its posted tasks hold a `Weak` pointer to it,
/// so they do nothing once the writer is destroyed.
struct WriterInner {
    state: WriterState,
    filename: PathBuf,
    chunks: Vec<Vec<u8>>,
    test_io: Rc<RefCell<TestIo>>,
    scheduler: Rc<Scheduler>,
}

/// `FakeFileOperations::FakeFileWriter`.
struct FakeFileWriter {
    inner: Rc<RefCell<WriterInner>>,
}

/// Posts `task` to the scheduler. The task runs only while the writer lives.
fn post_to_writer(
    inner: &Rc<RefCell<WriterInner>>,
    task: impl FnOnce(&Rc<RefCell<WriterInner>>) + 'static,
) {
    let weak: Weak<RefCell<WriterInner>> = Rc::downgrade(inner);
    let scheduler = Rc::clone(&inner.borrow().scheduler);
    scheduler.post(Box::new(move || {
        if let Some(inner) = weak.upgrade() {
            task(&inner);
        }
    }));
}

fn do_open(inner: &Rc<RefCell<WriterInner>>, callback: WriterCallback) {
    let result = {
        let mut state = inner.borrow_mut();
        let io_error = state.test_io.borrow().io_error.clone();
        match io_error {
            None => {
                state.state = WriterState::Ready;
                FileTransferResult::from_success(())
            }
            Some(error) => {
                state.state = WriterState::Failed;
                FileTransferResult::from_error(error)
            }
        }
    };
    callback(result);
}

fn do_write(inner: &Rc<RefCell<WriterInner>>, data: Vec<u8>, callback: WriterCallback) {
    let result: FileTransferResult<()> = {
        let mut state = inner.borrow_mut();
        let io_error = state.test_io.borrow().io_error.clone();
        match io_error {
            None => {
                state.chunks.push(data);
                state.state = WriterState::Ready;
                FileTransferResult::from_success(())
            }
            Some(error) => {
                state.state = WriterState::Failed;
                let file = OutputFile {
                    filename: state.filename.clone(),
                    failed: true,
                    chunks: std::mem::take(&mut state.chunks),
                };
                state.test_io.borrow_mut().files_written.push(file);
                FileTransferResult::from_error(error)
            }
        }
    };
    callback(result);
}

fn do_close(inner: &Rc<RefCell<WriterInner>>, callback: WriterCallback) {
    let result: FileTransferResult<()> = {
        let mut state = inner.borrow_mut();
        let io_error = state.test_io.borrow().io_error.clone();
        let failed = io_error.is_some();
        let file = OutputFile {
            filename: state.filename.clone(),
            failed,
            chunks: std::mem::take(&mut state.chunks),
        };
        state.test_io.borrow_mut().files_written.push(file);
        match io_error {
            None => {
                state.state = WriterState::Complete;
                FileTransferResult::from_success(())
            }
            Some(error) => {
                state.state = WriterState::Failed;
                FileTransferResult::from_error(error)
            }
        }
    };
    callback(result);
}

impl Writer for FakeFileWriter {
    fn open(&mut self, filename: &Path, callback: WriterCallback) {
        {
            let mut state = self.inner.borrow_mut();
            assert_eq!(state.state, WriterState::Created, "Open called twice");
            state.state = WriterState::Busy;
            state.filename = filename.to_path_buf();
        }
        post_to_writer(&self.inner, move |inner| do_open(inner, callback));
    }

    fn write_chunk(&mut self, data: Vec<u8>, callback: WriterCallback) {
        {
            let mut state = self.inner.borrow_mut();
            assert_eq!(
                state.state,
                WriterState::Ready,
                "WriteChunk called when writer not ready"
            );
            state.state = WriterState::Busy;
        }
        post_to_writer(&self.inner, move |inner| do_write(inner, data, callback));
    }

    fn close(&mut self, callback: WriterCallback) {
        {
            let mut state = self.inner.borrow_mut();
            assert_eq!(
                state.state,
                WriterState::Ready,
                "Close called when writer not ready"
            );
            state.state = WriterState::Busy;
        }
        post_to_writer(&self.inner, move |inner| do_close(inner, callback));
    }

    fn state(&self) -> WriterState {
        self.inner.borrow().state
    }
}

impl Drop for FakeFileWriter {
    fn drop(&mut self) {
        let state = self.inner.borrow();
        if matches!(
            state.state,
            WriterState::Created | WriterState::Complete | WriterState::Failed
        ) {
            return;
        }
        // An unfinished file is reported as failed, as in the C++ fake.
        let file = OutputFile {
            filename: state.filename.clone(),
            failed: true,
            chunks: state.chunks.clone(),
        };
        state.test_io.borrow_mut().files_written.push(file);
    }
}

/// `FakeFileOperations`. Only its writer is ported: no test reads a file.
struct FakeFileOperations {
    test_io: Rc<RefCell<TestIo>>,
    scheduler: Rc<Scheduler>,
}

impl FileOperations for FakeFileOperations {
    fn create_reader(&mut self) -> Option<Box<dyn Reader>> {
        None
    }

    fn create_writer(&mut self) -> Option<Box<dyn Writer>> {
        Some(Box::new(FakeFileWriter {
            inner: Rc::new(RefCell::new(WriterInner {
                state: WriterState::Created,
                filename: PathBuf::new(),
                chunks: Vec::new(),
                test_io: Rc::clone(&self.test_io),
                scheduler: Rc::clone(&self.scheduler),
            })),
        }))
    }
}

/// The results that the completion and error callbacks record. They check
/// that each is called at most once, as the C++ fixture does.
#[derive(Default)]
struct Outcome {
    complete_called: bool,
    error: Option<FileTransfer_Error>,
}

struct Harness {
    test_io: Rc<RefCell<TestIo>>,
    scheduler: Rc<Scheduler>,
    outcome: Rc<RefCell<Outcome>>,
}

impl Harness {
    fn new() -> Self {
        Self {
            test_io: Rc::new(RefCell::new(TestIo::default())),
            scheduler: Rc::new(Scheduler::default()),
            outcome: Rc::new(RefCell::new(Outcome::default())),
        }
    }

    fn create_writer(&self) -> BufferedFileWriter {
        let mut file_operations = FakeFileOperations {
            test_io: Rc::clone(&self.test_io),
            scheduler: Rc::clone(&self.scheduler),
        };
        let Some(file_writer) = file_operations.create_writer() else {
            panic!("the fake creates a writer");
        };
        let on_complete_outcome = Rc::clone(&self.outcome);
        let on_error_outcome = Rc::clone(&self.outcome);
        BufferedFileWriter::new(
            file_writer,
            Box::new(move || {
                let mut outcome = on_complete_outcome.borrow_mut();
                assert!(!outcome.complete_called && outcome.error.is_none());
                outcome.complete_called = true;
            }),
            Box::new(move |error| {
                let mut outcome = on_error_outcome.borrow_mut();
                assert!(!outcome.complete_called && outcome.error.is_none());
                outcome.error = Some(error);
            }),
        )
    }

    fn run_until_idle(&self) {
        self.scheduler.run_until_idle();
    }

    fn complete_called(&self) -> bool {
        self.outcome.borrow().complete_called
    }

    fn error(&self) -> Option<FileTransfer_Error> {
        self.outcome.borrow().error.clone()
    }

    fn files_written(&self) -> Vec<OutputFile> {
        self.test_io
            .borrow()
            .files_written
            .iter()
            .map(|file| OutputFile {
                filename: file.filename.clone(),
                failed: file.failed,
                chunks: file.chunks.clone(),
            })
            .collect()
    }
}

fn test_filename() -> PathBuf {
    PathBuf::from("test-file.txt")
}

fn test_data_one() -> Vec<u8> {
    b"this is the first test string".to_vec()
}

fn test_data_two() -> Vec<u8> {
    b"this is the second test string".to_vec()
}

fn test_data_three() -> Vec<u8> {
    b"this is the third test string".to_vec()
}

fn io_error() -> FileTransfer_Error {
    make_file_transfer_error(
        source_location_here!(),
        FileTransfer_Error_Type::IO_ERROR,
        None,
    )
}

// Verifies BufferedFileWriter creates, writes to, and closes a Writer
// without errors.
#[test]
fn writes_three_chunks() {
    let harness = Harness::new();
    let mut writer = harness.create_writer();

    writer.start(&test_filename());
    harness.run_until_idle();
    writer.write(test_data_one());
    harness.run_until_idle();
    writer.write(test_data_two());
    harness.run_until_idle();
    writer.write(test_data_three());
    harness.run_until_idle();
    writer.close();
    assert!(!harness.complete_called());
    harness.run_until_idle();
    assert!(harness.complete_called());

    let files = harness.files_written();
    assert_eq!(files.len(), 1);
    assert!(!files[0].failed);
    assert_eq!(
        files[0].chunks,
        vec![test_data_one(), test_data_two(), test_data_three()]
    );
}

// Verifies BufferedFileWriter properly queues up file operations.
#[test]
fn queues_operations() {
    let harness = Harness::new();
    let mut writer = harness.create_writer();

    // The fake writer checks that BufferedFileWriter serializes file
    // operations: it panics on a call while it is busy.
    writer.start(&test_filename());
    writer.write(test_data_one());
    writer.write(test_data_two());
    writer.write(test_data_three());
    writer.close();
    assert!(!harness.complete_called());
    harness.run_until_idle();
    assert!(harness.complete_called());

    let files = harness.files_written();
    assert_eq!(files.len(), 1);
    assert!(!files[0].failed);
    assert_eq!(
        files[0].chunks,
        vec![test_data_one(), test_data_two(), test_data_three()]
    );
}

// Verifies BufferedFileWriter calls the error callback in the event of an
// error.
#[test]
fn handles_write_error() {
    let harness = Harness::new();
    let mut writer = harness.create_writer();
    let fake_error = io_error();

    writer.start(&test_filename());
    writer.write(test_data_one());
    writer.write(test_data_two());
    harness.run_until_idle();
    harness.test_io.borrow_mut().io_error = Some(fake_error.clone());
    writer.write(test_data_three());
    writer.close();
    harness.run_until_idle();
    assert_eq!(harness.error(), Some(fake_error));
    assert!(!harness.complete_called());

    let files = harness.files_written();
    assert_eq!(files.len(), 1);
    assert!(files[0].failed);
    assert_eq!(files[0].chunks, vec![test_data_one(), test_data_two()]);
}

// Verifies canceling BufferedFileWriter cancels the underlying writer.
#[test]
fn cancels_writer() {
    let harness = Harness::new();
    {
        let mut writer = harness.create_writer();
        writer.start(&test_filename());
        writer.write(test_data_one());
        writer.write(test_data_two());
        harness.run_until_idle();
        writer.write(test_data_three());
    }
    harness.run_until_idle();
    assert!(!harness.complete_called() && harness.error().is_none());

    let files = harness.files_written();
    assert_eq!(files.len(), 1);
    assert!(files[0].failed);
    assert_eq!(files[0].chunks, vec![test_data_one(), test_data_two()]);
}

/// A file writer that keeps the callback of `open` and never runs it, as a
/// buggy writer does: it runs the callback after the buffer is destroyed.
struct StaleCallbackWriter {
    captured_callback: Rc<RefCell<Option<WriterCallback>>>,
    state: WriterState,
}

impl Writer for StaleCallbackWriter {
    fn open(&mut self, _filename: &Path, callback: WriterCallback) {
        self.state = WriterState::Busy;
        *self.captured_callback.borrow_mut() = Some(callback);
    }

    fn write_chunk(&mut self, _data: Vec<u8>, _callback: WriterCallback) {}

    fn close(&mut self, _callback: WriterCallback) {}

    fn state(&self) -> WriterState {
        self.state
    }
}

// Verifies that if a Writer implementation invokes a callback after
// BufferedFileWriter is destroyed, the weak pointer prevents a use after the
// buffer is gone.
#[test]
fn stale_callback_after_destruction_is_ignored() {
    let harness = Harness::new();
    let captured_callback: Rc<RefCell<Option<WriterCallback>>> = Rc::new(RefCell::new(None));
    {
        let underlying_writer = Box::new(StaleCallbackWriter {
            captured_callback: Rc::clone(&captured_callback),
            state: WriterState::Created,
        });
        let on_complete_outcome = Rc::clone(&harness.outcome);
        let on_error_outcome = Rc::clone(&harness.outcome);
        let mut writer = BufferedFileWriter::new(
            underlying_writer,
            Box::new(move || on_complete_outcome.borrow_mut().complete_called = true),
            Box::new(move |error| on_error_outcome.borrow_mut().error = Some(error)),
        );
        writer.start(&test_filename());
        assert!(captured_callback.borrow().is_some());
    }

    // Invoking the captured callback after BufferedFileWriter is destroyed
    // does nothing.
    let callback = captured_callback.borrow_mut().take();
    let Some(callback) = callback else {
        panic!("the writer captured its open callback");
    };
    callback(FileTransferResult::from_error(io_error()));
    assert!(!harness.complete_called());
    assert!(harness.error().is_none());
}
