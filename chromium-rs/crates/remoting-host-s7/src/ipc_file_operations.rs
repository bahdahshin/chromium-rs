// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/file_transfer/ipc_file_operations.{h,cc}`.
//!
//! `IpcFileOperations` forwards each file read or write to the desktop session,
//! through a [`RequestHandler`]. The C++ `WeakPtr<RequestHandler>` is a
//! `std::rc::Weak`. The C++ `WeakPtr` of the reader and writer is a `Weak` of a
//! shared state, which the reader or writer owns.
//!
//! The C++ `SEQUENCE_CHECKER` is not ported. The callbacks run on the thread of
//! the pipe, as the `chromium-mojom` pipes do.
//!
//! The C++ nested types `IpcFileOperations::RequestHandler` and the callback
//! aliases are at module level here, since Rust has no nested traits.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::Remote;
use chromium_mojom::remoting::host::mojom::desktop_session::{
    BeginFileReadResult, BeginFileWriteResult, FileReader, FileTransferError, FileWriter,
    ReadChunkResult,
};
use chromium_proto::remoting::proto::file_transfer::FileTransfer_Error_Type;
use remoting_base_s1::from_here;
use remoting_base_s2::protocol::file_transfer_helpers::{
    make_file_transfer_error, FileTransferResult,
};
use remoting_host_s2::file_transfer::file_operations::{
    FileOperations, OpenCallback, ReadCallback, Reader, State, Writer, WriterCallback,
};

use crate::file_transfer_mojom::from_mojom_error;

/// `IpcFileOperations::BeginFileReadCallback`.
pub type BeginFileReadCallback = Box<dyn FnOnce(BeginFileReadResult)>;

/// `IpcFileOperations::BeginFileWriteCallback`.
pub type BeginFileWriteCallback = Box<dyn FnOnce(BeginFileWriteResult)>;

/// `IpcFileOperations::RequestHandler`: handles the requests of an
/// [`IpcFileOperations`] by forwarding them to another process.
pub trait RequestHandler {
    /// Starts a file read. `callback` gets the result, and `on_disconnect` runs
    /// if the channel is disconnected first.
    fn begin_file_read(&self, callback: BeginFileReadCallback, on_disconnect: Box<dyn FnOnce()>);

    /// Starts a file write to `file_path`.
    fn begin_file_write(
        &self,
        file_path: &Path,
        callback: BeginFileWriteCallback,
        on_disconnect: Box<dyn FnOnce()>,
    );
}

/// The error of a request that cannot be sent: the C++ code uses
/// `FileTransfer_Error_Type_UNEXPECTED_ERROR`.
fn unexpected_error() -> chromium_proto::remoting::proto::file_transfer::FileTransfer_Error {
    make_file_transfer_error(
        from_here!(),
        FileTransfer_Error_Type::UNEXPECTED_ERROR,
        None,
    )
}

/// The link from an [`IpcFileOperations`] to its request handler. It is valid
/// while the handler is alive and the factory that made the link has not been
/// dropped. The C++ `WeakPtr` from `IpcFileOperationsFactory` is invalidated
/// when the factory is destroyed, and this link does the same.
#[derive(Clone)]
struct RequestLink {
    handler: Weak<dyn RequestHandler>,
    factory_alive: Weak<()>,
}

impl RequestLink {
    /// The request handler, or `None` if it is gone or the factory is.
    fn upgrade(&self) -> Option<Rc<dyn RequestHandler>> {
        self.factory_alive.upgrade()?;
        self.handler.upgrade()
    }
}

/// `FileOperations` that forwards each file read or write over a channel.
pub struct IpcFileOperations {
    request_handler: RequestLink,
}

impl FileOperations for IpcFileOperations {
    fn create_reader(&mut self) -> Option<Box<dyn Reader>> {
        Some(Box::new(IpcReader {
            shared: Rc::new(ReaderShared {
                state: Cell::new(State::Created),
                filename: OnceCell::new(),
                size: Cell::new(0),
                pending_open: RefCell::new(None),
                pending_read: RefCell::new(None),
                request_handler: self.request_handler.clone(),
                remote_file_reader: RefCell::new(None),
            }),
        }))
    }

    fn create_writer(&mut self) -> Option<Box<dyn Writer>> {
        Some(Box::new(IpcWriter {
            shared: Rc::new(WriterShared {
                state: Cell::new(State::Created),
                pending_callback: RefCell::new(None),
                request_handler: self.request_handler.clone(),
                remote_file_writer: RefCell::new(None),
            }),
        }))
    }
}

/// `IpcFileOperationsFactory`: creates [`IpcFileOperations`] for one request
/// handler.
pub struct IpcFileOperationsFactory {
    request_handler: Weak<dyn RequestHandler>,
    // Dropped with the factory, which invalidates the links it has given out.
    alive: Rc<()>,
}

impl IpcFileOperationsFactory {
    /// `request_handler` must outlive the factory. The factory holds it weakly.
    pub fn new(request_handler: &Rc<dyn RequestHandler>) -> Self {
        Self {
            request_handler: Rc::downgrade(request_handler),
            alive: Rc::new(()),
        }
    }

    /// `IpcFileOperationsFactory::CreateFileOperations`.
    pub fn create_file_operations(&self) -> Box<dyn FileOperations> {
        Box::new(IpcFileOperations {
            request_handler: RequestLink {
                handler: self.request_handler.clone(),
                factory_alive: Rc::downgrade(&self.alive),
            },
        })
    }
}

/// `IpcFileOperations::IpcReader`.
struct IpcReader {
    shared: Rc<ReaderShared>,
}

/// The state of an [`IpcReader`]. Callbacks from the channel hold it weakly.
struct ReaderShared {
    state: Cell<State>,
    // Set once, when the open succeeds. Until then the name is empty.
    filename: OnceCell<PathBuf>,
    size: Cell<u64>,
    pending_open: RefCell<Option<OpenCallback>>,
    pending_read: RefCell<Option<ReadCallback>>,
    request_handler: RequestLink,
    remote_file_reader: RefCell<Option<Remote<dyn FileReader>>>,
}

impl ReaderShared {
    /// `IpcReader::GetWeakPtr`.
    fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `IpcReader::OnOpenResult`.
    fn on_open_result(self: &Rc<Self>, result: BeginFileReadResult) {
        match result {
            BeginFileReadResult::Error(error) => {
                self.state.set(State::Failed);
                let callback = self.pending_open.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(FileTransferResult::from_error(from_mojom_error(error)));
                }
            }
            BeginFileReadResult::Success(success) => {
                self.state.set(State::Ready);
                let _ = self.filename.set(PathBuf::from(success.filename.path));
                self.size.set(success.size);
                let remote = success.file_reader.bind();
                let weak = Rc::downgrade(self);
                remote.set_disconnect_handler(move || {
                    if let Some(shared) = weak.upgrade() {
                        shared.on_channel_disconnected();
                    }
                });
                *self.remote_file_reader.borrow_mut() = Some(remote);
                let callback = self.pending_open.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(FileTransferResult::from_success(()));
                }
            }
        }
    }

    /// `IpcReader::OnReadResult`.
    fn on_read_result(&self, result: ReadChunkResult) {
        let result: FileTransferResult<Vec<u8>> = match result {
            ReadChunkResult::Data(data) => FileTransferResult::from_success(data),
            ReadChunkResult::Error(error) => {
                FileTransferResult::from_error(from_mojom_error(error))
            }
        };
        let state = if result.is_error() {
            State::Failed
        } else if result.success().is_empty() {
            State::Complete
        } else {
            State::Ready
        };
        self.state.set(state);
        if state != State::Ready {
            // The remote is not needed once the read is done or has failed.
            let remote = self.remote_file_reader.borrow_mut().take();
            drop(remote);
        }
        let callback = self.pending_read.borrow_mut().take();
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// `IpcReader::OnChannelDisconnected`.
    fn on_channel_disconnected(&self) {
        self.state.set(State::Failed);
        let open = self.pending_open.borrow_mut().take();
        if let Some(callback) = open {
            callback(FileTransferResult::from_error(unexpected_error()));
            return;
        }
        let read = self.pending_read.borrow_mut().take();
        if let Some(callback) = read {
            callback(FileTransferResult::from_error(unexpected_error()));
        }
    }
}

impl Reader for IpcReader {
    fn open(&mut self, callback: OpenCallback) {
        debug_assert_eq!(self.shared.state.get(), State::Created);
        let Some(handler) = self.shared.request_handler.upgrade() else {
            self.shared.state.set(State::Failed);
            callback(FileTransferResult::from_error(unexpected_error()));
            return;
        };
        self.shared.state.set(State::Busy);
        *self.shared.pending_open.borrow_mut() = Some(callback);
        let result_shared = self.shared.get_weak_ptr();
        let disconnect_shared = result_shared.clone();
        handler.begin_file_read(
            Box::new(move |result| {
                if let Some(shared) = result_shared.upgrade() {
                    shared.on_open_result(result);
                }
            }),
            Box::new(move || {
                if let Some(shared) = disconnect_shared.upgrade() {
                    shared.on_channel_disconnected();
                }
            }),
        );
    }

    fn read_chunk(&mut self, size: usize, callback: ReadCallback) {
        let connected = self
            .shared
            .remote_file_reader
            .borrow()
            .as_ref()
            .is_some_and(Remote::is_connected);
        if self.shared.state.get() != State::Ready || !connected {
            self.shared.state.set(State::Failed);
            callback(FileTransferResult::from_error(unexpected_error()));
            return;
        }
        self.shared.state.set(State::Busy);
        *self.shared.pending_read.borrow_mut() = Some(callback);
        let weak = self.shared.get_weak_ptr();
        if let Some(remote) = self.shared.remote_file_reader.borrow().as_ref() {
            let size = u64::try_from(size).unwrap_or(u64::MAX);
            remote.call(move |reader| {
                reader.read_chunk(
                    size,
                    Box::new(move |result| {
                        if let Some(shared) = weak.upgrade() {
                            shared.on_read_result(result);
                        }
                    }),
                );
            });
        }
    }

    fn filename(&self) -> &Path {
        self.shared
            .filename
            .get()
            .map_or(Path::new(""), PathBuf::as_path)
    }

    fn size(&self) -> u64 {
        self.shared.size.get()
    }

    fn state(&self) -> State {
        self.shared.state.get()
    }
}

/// `IpcFileOperations::IpcWriter`.
struct IpcWriter {
    shared: Rc<WriterShared>,
}

/// The state of an [`IpcWriter`]. Callbacks from the channel hold it weakly.
struct WriterShared {
    state: Cell<State>,
    pending_callback: RefCell<Option<WriterCallback>>,
    request_handler: RequestLink,
    remote_file_writer: RefCell<Option<Remote<dyn FileWriter>>>,
}

impl WriterShared {
    /// `IpcWriter::GetWeakPtr`.
    fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `IpcWriter::OnOpenResult`.
    fn on_open_result(self: &Rc<Self>, result: BeginFileWriteResult) {
        match result {
            BeginFileWriteResult::Error(error) => {
                self.state.set(State::Failed);
                let callback = self.pending_callback.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(FileTransferResult::from_error(from_mojom_error(error)));
                }
            }
            BeginFileWriteResult::Success(success) => {
                self.state.set(State::Ready);
                let remote = success.file_writer.bind();
                let weak = Rc::downgrade(self);
                remote.set_disconnect_handler(move || {
                    if let Some(shared) = weak.upgrade() {
                        shared.on_channel_disconnected();
                    }
                });
                *self.remote_file_writer.borrow_mut() = Some(remote);
                let callback = self.pending_callback.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(FileTransferResult::from_success(()));
                }
            }
        }
    }

    /// `IpcWriter::OnOperationResult`: the result of a `WriteChunk`.
    fn on_operation_result(&self, error: Option<FileTransferError>) {
        match error {
            Some(error) => {
                self.state.set(State::Failed);
                let callback = self.pending_callback.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(FileTransferResult::from_error(from_mojom_error(error)));
                }
                let remote = self.remote_file_writer.borrow_mut().take();
                drop(remote);
            }
            None => {
                self.state.set(State::Ready);
                let callback = self.pending_callback.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(FileTransferResult::from_success(()));
                }
            }
        }
    }

    /// `IpcWriter::OnCloseResult`.
    fn on_close_result(&self, error: Option<FileTransferError>) {
        // The remote is done with, whatever the result.
        let remote = self.remote_file_writer.borrow_mut().take();
        drop(remote);
        let result = match error {
            Some(error) => {
                self.state.set(State::Failed);
                FileTransferResult::from_error(from_mojom_error(error))
            }
            None => {
                self.state.set(State::Complete);
                FileTransferResult::from_success(())
            }
        };
        let callback = self.pending_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// `IpcWriter::OnChannelDisconnected`.
    fn on_channel_disconnected(&self) {
        self.state.set(State::Failed);
        let callback = self.pending_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(FileTransferResult::from_error(unexpected_error()));
        }
    }

    /// Runs `callback` with the error of a request that cannot be sent.
    fn fail(&self, callback: WriterCallback) {
        self.state.set(State::Failed);
        callback(FileTransferResult::from_error(unexpected_error()));
    }
}

impl Writer for IpcWriter {
    fn open(&mut self, filename: &Path, callback: WriterCallback) {
        debug_assert_eq!(self.shared.state.get(), State::Created);
        let Some(handler) = self.shared.request_handler.upgrade() else {
            self.shared.fail(callback);
            return;
        };
        self.shared.state.set(State::Busy);
        *self.shared.pending_callback.borrow_mut() = Some(callback);
        let result_shared = self.shared.get_weak_ptr();
        let disconnect_shared = result_shared.clone();
        handler.begin_file_write(
            filename,
            Box::new(move |result| {
                if let Some(shared) = result_shared.upgrade() {
                    shared.on_open_result(result);
                }
            }),
            Box::new(move || {
                if let Some(shared) = disconnect_shared.upgrade() {
                    shared.on_channel_disconnected();
                }
            }),
        );
    }

    fn write_chunk(&mut self, data: Vec<u8>, callback: WriterCallback) {
        let shared = &self.shared;
        let connected = shared.remote_file_writer.borrow().is_some();
        if shared.state.get() != State::Ready || !connected {
            shared.fail(callback);
            return;
        }
        shared.state.set(State::Busy);
        *shared.pending_callback.borrow_mut() = Some(callback);
        let weak = shared.get_weak_ptr();
        if let Some(remote) = shared.remote_file_writer.borrow().as_ref() {
            remote.call(move |writer| {
                writer.write_chunk(
                    data,
                    Box::new(move |error| {
                        if let Some(shared) = weak.upgrade() {
                            shared.on_operation_result(error);
                        }
                    }),
                );
            });
        }
    }

    fn close(&mut self, callback: WriterCallback) {
        let shared = &self.shared;
        let connected = shared.remote_file_writer.borrow().is_some();
        if shared.state.get() != State::Ready || !connected {
            shared.fail(callback);
            return;
        }
        shared.state.set(State::Busy);
        *shared.pending_callback.borrow_mut() = Some(callback);
        let weak = shared.get_weak_ptr();
        if let Some(remote) = shared.remote_file_writer.borrow().as_ref() {
            remote.call(move |writer| {
                writer.close_file(Box::new(move |error| {
                    if let Some(shared) = weak.upgrade() {
                        shared.on_close_result(error);
                    }
                }));
            });
        }
    }

    fn state(&self) -> State {
        self.shared.state.get()
    }
}

#[cfg(test)]
mod end_to_end_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_transfer_mojom::to_mojom_error;
    use std::cell::Cell;

    /// A request handler that fails the next request with `error`, if one is
    /// set. It counts the requests, so that a test can check that none was sent.
    #[derive(Default)]
    struct FakeHandler {
        error: RefCell<Option<FileTransferError>>,
        reads: Cell<usize>,
        writes: Cell<usize>,
    }

    impl RequestHandler for FakeHandler {
        fn begin_file_read(
            &self,
            callback: BeginFileReadCallback,
            _on_disconnect: Box<dyn FnOnce()>,
        ) {
            self.reads.set(self.reads.get() + 1);
            let error = self.error.borrow_mut().take();
            if let Some(error) = error {
                callback(BeginFileReadResult::Error(error));
            }
        }

        fn begin_file_write(
            &self,
            _file_path: &Path,
            callback: BeginFileWriteCallback,
            _on_disconnect: Box<dyn FnOnce()>,
        ) {
            self.writes.set(self.writes.get() + 1);
            let error = self.error.borrow_mut().take();
            if let Some(error) = error {
                callback(BeginFileWriteResult::Error(error));
            }
        }
    }

    fn unexpected_mojom_error() -> FileTransferError {
        to_mojom_error(&unexpected_error())
    }

    /// Returns a handler, its fake, and a factory for it.
    fn setup() -> (
        Rc<FakeHandler>,
        Rc<dyn RequestHandler>,
        IpcFileOperationsFactory,
    ) {
        let fake = Rc::new(FakeHandler::default());
        let handler: Rc<dyn RequestHandler> = fake.clone();
        let factory = IpcFileOperationsFactory::new(&handler);
        (fake, handler, factory)
    }

    #[test]
    fn read_chunk_before_open_fails_without_a_request() {
        let (fake, _handler, factory) = setup();
        let mut file_operations = factory.create_file_operations();
        let mut reader = file_operations.create_reader().expect("reader");
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        reader.read_chunk(5, Box::new(move |value| *sink.borrow_mut() = Some(value)));

        assert!(reader.state() == State::Failed);
        let result = result.borrow_mut().take().expect("callback ran");
        assert!(result.is_error());
        assert_eq!(fake.reads.get(), 0);
    }

    #[test]
    fn write_chunk_before_open_fails_without_a_request() {
        let (fake, _handler, factory) = setup();
        let mut file_operations = factory.create_file_operations();
        let mut writer = file_operations.create_writer().expect("writer");
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        writer.write_chunk(
            vec![16; 5],
            Box::new(move |value| *sink.borrow_mut() = Some(value)),
        );

        assert!(writer.state() == State::Failed);
        let result = result.borrow_mut().take().expect("callback ran");
        assert!(result.is_error());
        assert_eq!(fake.writes.get(), 0);
    }

    #[test]
    fn close_before_open_fails_without_a_request() {
        let (fake, _handler, factory) = setup();
        let mut file_operations = factory.create_file_operations();
        let mut writer = file_operations.create_writer().expect("writer");
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        writer.close(Box::new(move |value| *sink.borrow_mut() = Some(value)));

        assert!(writer.state() == State::Failed);
        let result = result.borrow_mut().take().expect("callback ran");
        assert!(result.is_error());
        assert_eq!(fake.writes.get(), 0);
    }

    #[test]
    fn error_returned_by_read_request_handler_fails_the_open() {
        let (fake, _handler, factory) = setup();
        *fake.error.borrow_mut() = Some(unexpected_mojom_error());
        let mut file_operations = factory.create_file_operations();
        let mut reader = file_operations.create_reader().expect("reader");
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        reader.open(Box::new(move |value| *sink.borrow_mut() = Some(value)));

        assert!(reader.state() == State::Failed);
        let result = result.borrow_mut().take().expect("callback ran");
        assert!(result.is_error());
        assert_eq!(fake.reads.get(), 1);
    }

    #[test]
    fn error_returned_by_write_request_handler_fails_the_open() {
        let (fake, _handler, factory) = setup();
        *fake.error.borrow_mut() = Some(unexpected_mojom_error());
        let mut file_operations = factory.create_file_operations();
        let mut writer = file_operations.create_writer().expect("writer");
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        writer.open(
            Path::new("file.txt"),
            Box::new(move |value| *sink.borrow_mut() = Some(value)),
        );

        assert!(writer.state() == State::Failed);
        let result = result.borrow_mut().take().expect("callback ran");
        assert!(result.is_error());
        assert_eq!(fake.writes.get(), 1);
    }

    #[test]
    fn existing_file_operations_fail_once_the_factory_is_dropped() {
        let (fake, _handler, factory) = setup();
        let mut file_operations = factory.create_file_operations();
        let mut writer = file_operations.create_writer().expect("writer");
        let mut reader = file_operations.create_reader().expect("reader");
        drop(factory);

        let writer_result = Rc::new(RefCell::new(None));
        let writer_sink = writer_result.clone();
        writer.open(
            Path::new("file.txt"),
            Box::new(move |value| *writer_sink.borrow_mut() = Some(value)),
        );
        assert!(writer.state() == State::Failed);
        assert!(writer_result
            .borrow_mut()
            .take()
            .expect("callback ran")
            .is_error());

        let reader_result = Rc::new(RefCell::new(None));
        let reader_sink = reader_result.clone();
        reader.open(Box::new(move |value| {
            *reader_sink.borrow_mut() = Some(value)
        }));
        assert!(reader.state() == State::Failed);
        assert!(reader_result
            .borrow_mut()
            .take()
            .expect("callback ran")
            .is_error());
        assert_eq!(fake.reads.get() + fake.writes.get(), 0);
    }

    #[test]
    fn new_file_operations_fail_once_the_factory_is_dropped() {
        let (fake, _handler, factory) = setup();
        let mut file_operations = factory.create_file_operations();
        drop(factory);
        let mut writer = file_operations.create_writer().expect("writer");
        let mut reader = file_operations.create_reader().expect("reader");

        let writer_result = Rc::new(RefCell::new(None));
        let writer_sink = writer_result.clone();
        writer.open(
            Path::new("file.txt"),
            Box::new(move |value| *writer_sink.borrow_mut() = Some(value)),
        );
        assert!(writer.state() == State::Failed);
        assert!(writer_result
            .borrow_mut()
            .take()
            .expect("callback ran")
            .is_error());

        let reader_result = Rc::new(RefCell::new(None));
        let reader_sink = reader_result.clone();
        reader.open(Box::new(move |value| {
            *reader_sink.borrow_mut() = Some(value)
        }));
        assert!(reader.state() == State::Failed);
        assert!(reader_result
            .borrow_mut()
            .take()
            .expect("callback ran")
            .is_error());
        assert_eq!(fake.reads.get() + fake.writes.get(), 0);
    }
}
