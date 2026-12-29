// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/file_transfer/session_file_operations_handler.{h,cc}`.
//!
//! A `SessionFileOperationsHandler` answers the `BeginFileRead` and
//! `BeginFileWrite` requests of the desktop session. For each request it makes
//! a new reader or writer, and serves it over a new Mojo pipe. The pipe is
//! owned by a [`ReceiverSet`], which drops the reader or writer when the other
//! end of the pipe closes.
//!
//! The C++ `base::FilePath` is `std::path::Path`. The Mojo `FilePath` holds a
//! string, so a path that is not UTF-8 is converted with replacement characters.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote, ReceiverSet};
use chromium_mojom::mojo::public::mojom::base::file_path::FilePath as MojoFilePath;
use chromium_mojom::remoting::host::mojom::desktop_session::{
    BeginFileReadResult, BeginFileReadSuccess, BeginFileWriteResult, BeginFileWriteSuccess,
    FileReader, FileTransferError, FileWriter, ReadChunkResult,
};
use chromium_proto::remoting::proto::file_transfer::{FileTransfer_Error, FileTransfer_Error_Type};
use remoting_base_s1::from_here;
use remoting_base_s2::protocol::file_transfer_helpers::{
    make_file_transfer_error, FileTransferResult,
};
use remoting_host_s2::file_transfer::file_operations::{
    FileOperations, Reader, Writer, WriterCallback,
};

use crate::file_transfer_mojom::to_mojom_error;

/// `MojoFileReader`: one file read, served over a Mojo pipe.
struct MojoFileReader {
    // `const std::unique_ptr<Reader> file_reader_` in C++. It is mutable here,
    // because the Mojo calls take `&self`.
    file_reader: RefCell<Box<dyn Reader>>,
}

impl MojoFileReader {
    /// `MojoFileReader::GetWeakPtr`.
    fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    fn new(file_reader: Box<dyn Reader>) -> Self {
        Self {
            file_reader: RefCell::new(file_reader),
        }
    }

    /// `MojoFileReader::Open`: asks the reader to open its file, then runs
    /// `finish` with the result. The reader may report the result before `open`
    /// returns, while it is still borrowed. Then `finish` runs once the borrow
    /// has ended, so that `finish` can read the file name and size.
    fn open(self: &Rc<Self>, finish: OpenFinish) {
        let completion = Rc::new(OpenCompletion {
            finish: RefCell::new(Some(finish)),
            early_result: RefCell::new(None),
            in_open: Cell::new(true),
        });
        let weak = self.get_weak_ptr();
        let shared = completion.clone();
        self.file_reader.borrow_mut().open(Box::new(move |result| {
            if shared.in_open.get() {
                *shared.early_result.borrow_mut() = Some(result);
                return;
            }
            if let Some(reader) = weak.upgrade() {
                shared.run(&reader, result);
            }
        }));
        completion.in_open.set(false);
        let early_result = completion.early_result.borrow_mut().take();
        if let Some(result) = early_result {
            completion.run(self, result);
        }
    }

    /// `MojoFileReader::filename`.
    fn filename(&self) -> PathBuf {
        self.file_reader.borrow().filename().to_path_buf()
    }

    /// `MojoFileReader::size`.
    fn size(&self) -> u64 {
        self.file_reader.borrow().size()
    }
}

impl FileReader for MojoFileReader {
    fn read_chunk(&self, bytes_to_read: u64, callback: Box<dyn FnOnce(ReadChunkResult)>) {
        // A size that does not fit in `usize` is clamped, rather than panicking.
        let size = usize::try_from(bytes_to_read).unwrap_or(usize::MAX);
        self.file_reader.borrow_mut().read_chunk(
            size,
            Box::new(move |result| callback(read_chunk_result(result))),
        );
    }
}

/// What to do with the result of opening a reader, once the reader is free.
type OpenFinish = Box<dyn FnOnce(&MojoFileReader, FileTransferResult<()>)>;

/// The pending open of a reader. See [`MojoFileReader::open`].
struct OpenCompletion {
    finish: RefCell<Option<OpenFinish>>,
    // A result given while `open` still runs. It is kept until `open` returns.
    early_result: RefCell<Option<FileTransferResult<()>>>,
    in_open: Cell<bool>,
}

impl OpenCompletion {
    fn run(&self, reader: &MojoFileReader, result: FileTransferResult<()>) {
        let finish = self.finish.borrow_mut().take();
        if let Some(finish) = finish {
            finish(reader, result);
        }
    }
}

/// `MojoFileWriter`: one file write, served over a Mojo pipe.
struct MojoFileWriter {
    file_writer: RefCell<Box<dyn Writer>>,
}

impl MojoFileWriter {
    /// `MojoFileWriter::GetWeakPtr`.
    fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    fn new(file_writer: Box<dyn Writer>) -> Self {
        Self {
            file_writer: RefCell::new(file_writer),
        }
    }

    /// `MojoFileWriter::Open`: asks the writer to open a new file.
    fn open(&self, filename: &Path, callback: WriterCallback) {
        self.file_writer.borrow_mut().open(filename, callback);
    }
}

impl FileWriter for MojoFileWriter {
    fn write_chunk(&self, data: Vec<u8>, callback: Box<dyn FnOnce(Option<FileTransferError>)>) {
        self.file_writer
            .borrow_mut()
            .write_chunk(data, Box::new(move |result| callback(writer_error(result))));
    }

    fn close_file(&self, callback: Box<dyn FnOnce(Option<FileTransferError>)>) {
        self.file_writer
            .borrow_mut()
            .close(Box::new(move |result| callback(writer_error(result))));
    }
}

/// `ReadChunkCallbackWrapper`: the Mojo result of a read.
fn read_chunk_result(result: FileTransferResult<Vec<u8>>) -> ReadChunkResult {
    result.visit(ReadChunkResult::Data, |error| {
        ReadChunkResult::Error(to_mojom_error(&error))
    })
}

/// `FileWriterCallbackWrapper`: the error of a write, or none.
fn writer_error(result: FileTransferResult<()>) -> Option<FileTransferError> {
    if result.is_error() {
        Some(to_mojom_error(result.error()))
    } else {
        None
    }
}

/// `SessionFileOperationsHandler`: serves file reads and writes over Mojo pipes.
/// It can handle concurrent requests, because each one gets its own reader or
/// writer, which is released when its pipe closes.
pub struct SessionFileOperationsHandler {
    file_operations: RefCell<Box<dyn FileOperations>>,
    // Runs the Mojo calls, in place of the C++ current sequence.
    queue: TaskQueue,
    file_readers: ReceiverSet<dyn FileReader>,
    file_writers: ReceiverSet<dyn FileWriter>,
}

impl SessionFileOperationsHandler {
    /// `SessionFileOperationsHandler::SessionFileOperationsHandler`.
    pub fn new(file_operations: Box<dyn FileOperations>, queue: TaskQueue) -> Self {
        Self {
            file_operations: RefCell::new(file_operations),
            queue,
            file_readers: ReceiverSet::default(),
            file_writers: ReceiverSet::default(),
        }
    }

    /// `SessionFileOperationsHandler::BeginFileRead`. The callback gets the
    /// remote end of a new reader pipe, with the file name and size, or an error.
    pub fn begin_file_read(&self, callback: Box<dyn FnOnce(BeginFileReadResult)>) {
        let Some(file_reader) = self.file_operations.borrow_mut().create_reader() else {
            callback(BeginFileReadResult::Error(to_mojom_error(
                &unexpected_error(),
            )));
            return;
        };
        let reader = Rc::new(MojoFileReader::new(file_reader));
        let (remote, receiver) = pipe::<dyn FileReader>(&self.queue);
        let target: Rc<dyn FileReader> = reader.clone();
        // The set now manages the lifetime of the reader, and drops it when the
        // remote end is dropped.
        self.file_readers.add(target, receiver);

        // The callback is dropped without running if the reader is gone.
        reader.open(Box::new(move |reader, result| {
            file_read_opened(reader, callback, remote, result);
        }));
    }

    /// `SessionFileOperationsHandler::BeginFileWrite`. The callback gets the
    /// remote end of a new writer pipe, or an error.
    pub fn begin_file_write(
        &self,
        file_path: &Path,
        callback: Box<dyn FnOnce(BeginFileWriteResult)>,
    ) {
        let Some(file_writer) = self.file_operations.borrow_mut().create_writer() else {
            callback(BeginFileWriteResult::Error(to_mojom_error(
                &unexpected_error(),
            )));
            return;
        };
        let writer = Rc::new(MojoFileWriter::new(file_writer));
        let (remote, receiver) = pipe::<dyn FileWriter>(&self.queue);
        let target: Rc<dyn FileWriter> = writer.clone();
        self.file_writers.add(target, receiver);

        let weak = writer.get_weak_ptr();
        writer.open(
            file_path,
            Box::new(move |result| {
                if weak.upgrade().is_some() {
                    file_write_opened(callback, remote, result);
                }
            }),
        );
    }
}

/// `MojoFileReader::OnFileOpened`.
fn file_read_opened(
    reader: &MojoFileReader,
    callback: Box<dyn FnOnce(BeginFileReadResult)>,
    remote: PendingRemote<dyn FileReader>,
    result: FileTransferResult<()>,
) {
    if result.is_error() {
        callback(BeginFileReadResult::Error(to_mojom_error(result.error())));
        // This starts the destruction of the reader, once the pipe is closed.
        drop(remote);
    } else {
        callback(BeginFileReadResult::Success(BeginFileReadSuccess {
            file_reader: remote,
            filename: MojoFilePath {
                path: reader.filename().to_string_lossy().into_owned(),
            },
            size: reader.size(),
        }));
    }
}

/// `MojoFileWriter::OnFileOpened`.
fn file_write_opened(
    callback: Box<dyn FnOnce(BeginFileWriteResult)>,
    remote: PendingRemote<dyn FileWriter>,
    result: FileTransferResult<()>,
) {
    if result.is_error() {
        callback(BeginFileWriteResult::Error(to_mojom_error(result.error())));
        drop(remote);
    } else {
        callback(BeginFileWriteResult::Success(BeginFileWriteSuccess {
            file_writer: remote,
        }));
    }
}

/// `protocol::MakeFileTransferError(FROM_HERE, UNEXPECTED_ERROR)`.
fn unexpected_error() -> FileTransfer_Error {
    make_file_transfer_error(
        from_here!(),
        FileTransfer_Error_Type::UNEXPECTED_ERROR,
        None,
    )
}

#[cfg(test)]
impl SessionFileOperationsHandler {
    /// `file_readers_.size()` in the C++ test fixture.
    pub(crate) fn reader_count(&self) -> usize {
        self.file_readers.len()
    }

    /// `file_writers_.size()` in the C++ test fixture.
    pub(crate) fn writer_count(&self) -> usize {
        self.file_writers.len()
    }

    /// `file_readers_.Clear()` and `file_writers_.Clear()` in the C++ test
    /// fixture. Closing the pipes runs the disconnect handlers of the remotes.
    pub(crate) fn clear_receivers(&self) {
        self.file_readers.clear();
        self.file_writers.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remoting_host_s2::file_transfer::file_operations::{OpenCallback, ReadCallback, State};

    /// A reader that reports its open result before `open` returns, while the
    /// handler still holds the reader.
    struct ImmediateReader {
        filename: PathBuf,
        state: State,
    }

    impl Reader for ImmediateReader {
        fn open(&mut self, callback: OpenCallback) {
            self.state = State::Ready;
            callback(FileTransferResult::from_success(()));
        }

        fn read_chunk(&mut self, _size: usize, callback: ReadCallback) {
            callback(FileTransferResult::from_success(Vec::new()));
        }

        fn filename(&self) -> &Path {
            &self.filename
        }

        fn size(&self) -> u64 {
            7
        }

        fn state(&self) -> State {
            self.state
        }
    }

    struct ImmediateFileOperations;

    impl FileOperations for ImmediateFileOperations {
        fn create_reader(&mut self) -> Option<Box<dyn Reader>> {
            Some(Box::new(ImmediateReader {
                filename: PathBuf::from("immediate.txt"),
                state: State::Created,
            }))
        }

        fn create_writer(&mut self) -> Option<Box<dyn Writer>> {
            None
        }
    }

    #[test]
    fn begin_file_read_reports_a_result_given_during_open() {
        let handler = SessionFileOperationsHandler::new(
            Box::new(ImmediateFileOperations),
            TaskQueue::default(),
        );
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        handler.begin_file_read(Box::new(move |value| *sink.borrow_mut() = Some(value)));

        let value = result.borrow_mut().take().expect("callback ran");
        match value {
            BeginFileReadResult::Success(success) => {
                assert_eq!(success.filename.path, "immediate.txt");
                assert_eq!(success.size, 7);
            }
            BeginFileReadResult::Error(_) => panic!("expected a successful open"),
        }
    }

    #[test]
    fn begin_file_write_without_a_writer_reports_an_error() {
        let handler = SessionFileOperationsHandler::new(
            Box::new(ImmediateFileOperations),
            TaskQueue::default(),
        );
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        handler.begin_file_write(
            Path::new("file.txt"),
            Box::new(move |value| *sink.borrow_mut() = Some(value)),
        );

        let value = result.borrow_mut().take().expect("callback ran");
        assert!(matches!(value, BeginFileWriteResult::Error(_)));
    }
}
