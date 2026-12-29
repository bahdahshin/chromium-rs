// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `remoting/host/file_transfer/ipc_file_operations_unittest.cc`
//! that run a complete file transfer.
//!
//! As in the C++ fixture, an [`IpcFileOperations`] talks through a Mojo channel
//! to a fake desktop session. The session is a [`FakeAgent`], which serves the
//! requests with a `SessionFileOperationsHandler`. The C++ `LocalFileOperations`
//! is in no slice, so the agent uses [`TestLocalFileOperations`]: a stand-in
//! that does the same file operations with `std::fs`. Its temporary `.part` file
//! and its final move follow the C++. The file chooser of the C++ tests is
//! [`set_file_chooser_result`].
//!
//! The tests use the same inputs and expected values as the C++ ones. Each
//! callback stores its result in a slot, as the C++ lambdas do, and the task
//! queue is run until it is idle, as `task_environment_.RunUntilIdle()` does.

use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, Receiver, Remote};
use chromium_mojom::mojo::public::mojom::base::file_path::FilePath as MojoFilePath;
use chromium_mojom::remoting::host::mojom::desktop_session::{
    AudioSampleInfo, BeginFileReadResult, BeginFileWriteResult, ClipboardEvent,
    CreateVideoCapturerResult, DesktopSessionControl, IpcFifoBufferReader, KeyEvent, MouseEvent,
    ScreenResolution, TextEvent, TouchEvent, VideoLayout,
};
use chromium_proto::remoting::proto::file_transfer::{FileTransfer_Error, FileTransfer_Error_Type};
use remoting_base_s1::from_here;
use remoting_base_s2::protocol::file_transfer_helpers::{
    make_file_transfer_error, FileTransferResult,
};
use remoting_host_s2::file_transfer::file_operations::{
    FileOperations, OpenCallback, ReadCallback, Reader, State, Writer, WriterCallback,
};

use super::{
    unexpected_error, BeginFileReadCallback, BeginFileWriteCallback, IpcFileOperationsFactory,
    RequestHandler,
};
use crate::file_transfer_mojom::to_mojom_error;
use crate::session_file_operations_handler::SessionFileOperationsHandler;

const TEST_FILENAME: &str = "test-file.txt";
const TEST_DATA_ONE: &[u8] = b"this is the first test string";
const TEST_DATA_TWO: &[u8] = b"this is the second test string";
const TEST_DATA_THREE: &[u8] = b"this is the third test string";
const TEST_CHUNKS: [&[u8]; 3] = [TEST_DATA_ONE, TEST_DATA_TWO, TEST_DATA_THREE];

/// `kMaxUniqueFiles` of `base::GetUniquePath`.
const MAX_UNIQUE_FILES: usize = 100;

thread_local! {
    /// The result that `FakeFileChooser` gives. Unset, it is a cancel error, as
    /// in the C++ `StaticResult()`.
    static FILE_CHOOSER_RESULT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// `FakeFileChooser::SetResult`.
fn set_file_chooser_result(path: &Path) {
    FILE_CHOOSER_RESULT.with(|result| *result.borrow_mut() = Some(path.to_path_buf()));
}

/// A result that a callback stores, for the test to check.
type Slot<T> = Rc<RefCell<Option<T>>>;

/// A callback that stores its result in a slot, like the C++ lambdas.
fn pair<T: 'static>() -> (Slot<T>, Box<dyn FnOnce(T)>) {
    let slot = Rc::new(RefCell::new(None));
    let sink = slot.clone();
    (
        slot,
        Box::new(move |value: T| *sink.borrow_mut() = Some(value)),
    )
}

/// Takes the value of a slot. The callback must have run.
fn taken<T>(slot: &Slot<T>) -> T {
    slot.borrow_mut().take().expect("the callback ran")
}

/// Whether the callback of a slot has run.
fn ran<T>(slot: &Slot<T>) -> bool {
    slot.borrow().is_some()
}

/// `base::IsDirectoryEmpty`: false if the path is not a directory.
fn is_directory_empty(path: &Path) -> bool {
    fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
}

/// `base::FilePath::InsertBeforeExtension`.
fn insert_before_extension(path: &Path, text: &str) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut name = format!("{stem}{text}");
    if let Some(extension) = path.extension() {
        name.push('.');
        name.push_str(&extension.to_string_lossy());
    }
    path.with_file_name(name)
}

/// `base::GetUniquePath`: `path` if nothing is there, else `path` with a number
/// before its extension, or `None` if no such name is free.
fn unique_path(path: &Path) -> Option<PathBuf> {
    if !path.exists() {
        return Some(path.to_path_buf());
    }
    (1..=MAX_UNIQUE_FILES)
        .map(|number| insert_before_extension(path, &format!(" ({number})")))
        .find(|candidate| !candidate.exists())
}

/// The error of a file that cannot be used: `IO_ERROR`, for every file error.
fn io_error() -> FileTransfer_Error {
    make_file_transfer_error(from_here!(), FileTransfer_Error_Type::IO_ERROR, None)
}

/// The error of a file that is not chosen: `CANCELED`.
fn canceled_error() -> FileTransfer_Error {
    make_file_transfer_error(from_here!(), FileTransfer_Error_Type::CANCELED, None)
}

/// A directory that is removed when the test ends. It is the file upload
/// directory, in place of `DIR_USER_DESKTOP`.
struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "remoting-host-s7-ipc-{}-{number}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create the test directory");
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The file operations of the session, with `std::fs`. See the module
/// documentation for what it does not share with the C++ class.
struct TestLocalFileOperations {
    upload_dir: PathBuf,
}

impl FileOperations for TestLocalFileOperations {
    fn create_reader(&mut self) -> Option<Box<dyn Reader>> {
        Some(Box::new(TestReader {
            state: State::Created,
            name: PathBuf::new(),
            size: 0,
            offset: 0,
            file: None,
        }))
    }

    fn create_writer(&mut self) -> Option<Box<dyn Writer>> {
        Some(Box::new(TestWriter {
            upload_dir: self.upload_dir.clone(),
            state: State::Created,
            destination: PathBuf::new(),
            temp: None,
            file: None,
        }))
    }
}

/// A reader of the chosen file. A read past the end gives no data, and the
/// reader is complete, as in the C++ `LocalFileReader`.
struct TestReader {
    state: State,
    name: PathBuf,
    size: u64,
    offset: u64,
    file: Option<File>,
}

impl Reader for TestReader {
    fn open(&mut self, callback: OpenCallback) {
        self.state = State::Busy;
        let chosen = FILE_CHOOSER_RESULT.with(|result| result.borrow().clone());
        let Some(path) = chosen else {
            self.state = State::Failed;
            callback(FileTransferResult::from_error(canceled_error()));
            return;
        };
        self.name = PathBuf::from(path.file_name().unwrap_or_default());
        match File::open(&path).and_then(|file| file.metadata().map(|info| (file, info.len()))) {
            Ok((file, size)) => {
                self.file = Some(file);
                self.size = size;
                self.state = State::Ready;
                callback(FileTransferResult::from_success(()));
            }
            Err(_) => {
                self.state = State::Failed;
                callback(FileTransferResult::from_error(io_error()));
            }
        }
    }

    fn read_chunk(&mut self, size: usize, callback: ReadCallback) {
        self.state = State::Busy;
        // The read never goes past the end of the file, so a large request does
        // not allocate more than the file holds.
        let remaining = self.size.saturating_sub(self.offset);
        let wanted = u64::try_from(size).unwrap_or(u64::MAX).min(remaining);
        let result = match self.file.as_mut() {
            Some(file) => {
                let mut data = Vec::new();
                (&mut *file)
                    .take(wanted)
                    .read_to_end(&mut data)
                    .map(|read| (data, read))
            }
            None => Err(std::io::ErrorKind::NotFound.into()),
        };
        match result {
            Ok((data, read)) => {
                self.offset += u64::try_from(read).unwrap_or(0);
                self.state = if data.is_empty() {
                    State::Complete
                } else {
                    State::Ready
                };
                callback(FileTransferResult::from_success(data));
            }
            Err(_) => {
                self.state = State::Failed;
                callback(FileTransferResult::from_error(io_error()));
            }
        }
    }

    fn filename(&self) -> &Path {
        self.name.as_path()
    }

    fn size(&self) -> u64 {
        self.size
    }

    fn state(&self) -> State {
        self.state
    }
}

/// A writer that writes a `.part` file, and moves it to its destination on
/// close. Cancelling, or dropping before close, deletes the file.
struct TestWriter {
    upload_dir: PathBuf,
    state: State,
    destination: PathBuf,
    temp: Option<PathBuf>,
    file: Option<File>,
}

impl TestWriter {
    /// Creates the `.part` file, as the C++ `CreateTempFile` does.
    fn create_temp_file(&mut self, filename: &Path) -> Result<(), std::io::Error> {
        self.destination = self
            .upload_dir
            .join(filename.file_name().unwrap_or_default());
        let mut temp_name = self
            .destination
            .file_name()
            .unwrap_or_default()
            .to_os_string();
        temp_name.push(".part");
        let temp = self.destination.with_file_name(temp_name);
        let temp = unique_path(&temp).ok_or(std::io::ErrorKind::AlreadyExists)?;
        let file = File::options().write(true).create_new(true).open(&temp)?;
        self.temp = Some(temp);
        self.file = Some(file);
        Ok(())
    }

    /// Moves the `.part` file to a free name for the destination.
    fn move_to_destination(&self) -> Result<(), std::io::Error> {
        let temp = self.temp.as_ref().ok_or(std::io::ErrorKind::NotFound)?;
        let destination =
            unique_path(&self.destination).ok_or(std::io::ErrorKind::AlreadyExists)?;
        fs::rename(temp, destination)
    }

    /// `LocalFileWriter::Cancel`: stops the writer and deletes its file. Does
    /// nothing if the writer has not started, is complete, or has failed.
    fn cancel(&mut self) {
        if matches!(self.state, State::Created | State::Complete | State::Failed) {
            return;
        }
        self.file = None;
        if let Some(temp) = self.temp.take() {
            let _ = fs::remove_file(temp);
        }
        self.state = State::Failed;
    }
}

impl Drop for TestWriter {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Writer for TestWriter {
    fn open(&mut self, filename: &Path, callback: WriterCallback) {
        self.state = State::Busy;
        match self.create_temp_file(filename) {
            Ok(()) => {
                self.state = State::Ready;
                callback(FileTransferResult::from_success(()));
            }
            Err(_) => {
                self.state = State::Failed;
                callback(FileTransferResult::from_error(io_error()));
            }
        }
    }

    fn write_chunk(&mut self, data: Vec<u8>, callback: WriterCallback) {
        self.state = State::Busy;
        let written = match self.file.as_mut() {
            Some(file) => file.write_all(&data),
            None => Err(std::io::ErrorKind::NotFound.into()),
        };
        match written {
            Ok(()) => {
                self.state = State::Ready;
                callback(FileTransferResult::from_success(()));
            }
            Err(_) => {
                self.cancel();
                callback(FileTransferResult::from_error(io_error()));
            }
        }
    }

    fn close(&mut self, callback: WriterCallback) {
        self.state = State::Busy;
        // Closing the file first, as the C++ FileProxy does. Its close cannot
        // fail here, since the file is dropped.
        self.file = None;
        match self.move_to_destination() {
            Ok(()) => {
                self.temp = None;
                self.state = State::Complete;
                callback(FileTransferResult::from_success(()));
            }
            Err(_) => {
                self.cancel();
                callback(FileTransferResult::from_error(io_error()));
            }
        }
    }

    fn state(&self) -> State {
        self.state
    }
}

/// The request handler of the C++ `FakeDesktopSessionProxy`. Its requests go
/// over the Mojo channel to the [`FakeAgent`].
#[derive(Default)]
struct FakeProxy {
    // Runs when the channel is disconnected, as the C++ `OnceClosureList`.
    disconnect_handlers: RefCell<Vec<Box<dyn FnOnce()>>>,
    // The remote end of the channel to the agent.
    remote: RefCell<Option<Remote<dyn DesktopSessionControl>>>,
}

impl FakeProxy {
    /// `FakeDesktopSessionProxy::TriggerDisconnectHandlers`.
    fn trigger_disconnect_handlers(&self) {
        let handlers = std::mem::take(&mut *self.disconnect_handlers.borrow_mut());
        for handler in handlers {
            handler();
        }
    }

    /// Makes a call to the agent, if the channel is bound.
    fn call_agent(&self, call: impl FnOnce(&(dyn DesktopSessionControl + 'static)) + 'static) {
        if let Some(remote) = self.remote.borrow().as_ref() {
            remote.call(call);
        }
    }
}

impl RequestHandler for FakeProxy {
    fn begin_file_read(&self, callback: BeginFileReadCallback, on_disconnect: Box<dyn FnOnce()>) {
        self.disconnect_handlers.borrow_mut().push(on_disconnect);
        self.call_agent(move |agent| agent.begin_file_read(callback));
    }

    fn begin_file_write(
        &self,
        file_path: &Path,
        callback: BeginFileWriteCallback,
        on_disconnect: Box<dyn FnOnce()>,
    ) {
        self.disconnect_handlers.borrow_mut().push(on_disconnect);
        let path = MojoFilePath {
            path: file_path.to_string_lossy().into_owned(),
        };
        self.call_agent(move |agent| agent.begin_file_write(path, callback));
    }
}

/// The desktop session of the C++ `FakeDesktopSessionAgent`. Only the file
/// transfer calls do anything. The others are empty, as in the C++.
struct FakeAgent {
    // If set, the next request closes the channel, instead of being answered.
    disconnect_on_next_request: Cell<bool>,
    // If set, every response is this error, as in the C++ `response_error_`.
    response_error: RefCell<Option<FileTransfer_Error>>,
    handler: SessionFileOperationsHandler,
    // The receiver end of the channel. The channel is closed when this is
    // dropped, and the receiver is what holds the agent.
    receiver: RefCell<Option<Receiver<dyn DesktopSessionControl>>>,
}

impl FakeAgent {
    /// `FakeDesktopSessionAgent::SetErrorForNextResponse`.
    fn set_error_for_next_response(&self, error: FileTransfer_Error) {
        *self.response_error.borrow_mut() = Some(error);
    }

    /// `FakeDesktopSessionAgent::DisconnectReceiverOnNextRequest`.
    fn disconnect_on_next_request(&self) {
        self.disconnect_on_next_request.set(true);
    }

    /// Closes the channel from the agent's end.
    fn disconnect_receiver(&self) {
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);
    }

    /// The error that answers a request, if one is set.
    fn response_error(&self) -> Option<FileTransfer_Error> {
        self.response_error.borrow().clone()
    }

    /// Takes the disconnect flag of the next request.
    fn take_disconnect_flag(&self) -> bool {
        self.disconnect_on_next_request.replace(false)
    }
}

impl DesktopSessionControl for FakeAgent {
    fn create_video_capturer(
        &self,
        _desktop_display_id: i64,
        _callback: Box<dyn FnOnce(CreateVideoCapturerResult)>,
    ) {
    }

    fn set_screen_resolution(&self, _new_resolution: ScreenResolution, _screen_id: Option<i64>) {}

    fn set_video_layout(&self, _video_layout: VideoLayout) {}

    fn lock_workstation(&self) {}

    fn inject_send_attention_sequence(&self) {}

    fn inject_clipboard_event(&self, _event: ClipboardEvent) {}

    fn inject_key_event(&self, _event: KeyEvent) {}

    fn inject_mouse_event(&self, _event: MouseEvent) {}

    fn inject_text_event(&self, _event: TextEvent) {}

    fn inject_touch_event(&self, _event: TouchEvent) {}

    fn set_up_url_forwarder(&self) {}

    fn signal_web_authn_extension(&self) {}

    fn begin_file_read(&self, callback: Box<dyn FnOnce(BeginFileReadResult)>) {
        if self.take_disconnect_flag() {
            // The callback is dropped without an answer.
            self.disconnect_receiver();
            return;
        }
        if let Some(error) = self.response_error() {
            callback(BeginFileReadResult::Error(to_mojom_error(&error)));
            return;
        }
        self.handler.begin_file_read(callback);
    }

    fn begin_file_write(
        &self,
        file_path: MojoFilePath,
        callback: Box<dyn FnOnce(BeginFileWriteResult)>,
    ) {
        if self.take_disconnect_flag() {
            self.disconnect_receiver();
            return;
        }
        if let Some(error) = self.response_error() {
            callback(BeginFileWriteResult::Error(to_mojom_error(&error)));
            return;
        }
        self.handler
            .begin_file_write(Path::new(&file_path.path), callback);
    }

    fn start_audio_injector(&self, _audio_reader: IpcFifoBufferReader) {}

    fn set_audio_injector_sample_info(
        &self,
        _info: AudioSampleInfo,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        callback(true);
    }

    fn set_audio_capture_enabled(&self, _enabled: bool) {}
}

/// The fixture of `IpcFileOperationsTest`.
struct Fixture {
    queue: TaskQueue,
    test_dir: TestDir,
    proxy: Rc<FakeProxy>,
    agent: Rc<FakeAgent>,
    // Keeps the request handler alive for the factory, which holds it weakly.
    _handler: Rc<dyn RequestHandler>,
    // The file operations are invalid once the factory is dropped.
    _factory: IpcFileOperationsFactory,
    file_operations: Box<dyn FileOperations>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let test_dir = TestDir::new();
        let proxy = Rc::new(FakeProxy::default());
        let handler: Rc<dyn RequestHandler> = proxy.clone();
        let agent = Rc::new(FakeAgent {
            disconnect_on_next_request: Cell::new(false),
            response_error: RefCell::new(None),
            handler: SessionFileOperationsHandler::new(
                Box::new(TestLocalFileOperations {
                    upload_dir: test_dir.0.clone(),
                }),
                queue.clone(),
            ),
            receiver: RefCell::new(None),
        });

        // Connects the proxy and the agent with a pipe, as SetUp does with
        // associated endpoints.
        let (pending_remote, pending_receiver) = pipe::<dyn DesktopSessionControl>(&queue);
        let target: Rc<dyn DesktopSessionControl> = agent.clone();
        *agent.receiver.borrow_mut() = Some(pending_receiver.bind(target));
        let remote = pending_remote.bind();
        let weak_proxy = Rc::downgrade(&proxy);
        remote.set_disconnect_handler(move || {
            if let Some(proxy) = weak_proxy.upgrade() {
                proxy.trigger_disconnect_handlers();
            }
        });
        *proxy.remote.borrow_mut() = Some(remote);

        let factory = IpcFileOperationsFactory::new(&handler);
        let file_operations = factory.create_file_operations();
        Self {
            queue,
            test_dir,
            proxy,
            agent,
            _handler: handler,
            _factory: factory,
            file_operations,
        }
    }

    /// `task_environment_.RunUntilIdle()`.
    fn run(&self) {
        self.queue.run_until_idle();
    }

    /// The upload directory, and the directory of the test.
    fn dir(&self) -> &Path {
        &self.test_dir.0
    }

    /// `session_file_reader_count()`.
    fn reader_count(&self) -> usize {
        self.agent.handler.reader_count()
    }

    /// `session_file_writer_count()`.
    fn writer_count(&self) -> usize {
        self.agent.handler.writer_count()
    }

    /// `clear_session_file_receivers()`.
    fn clear_session_file_receivers(&self) {
        self.agent.handler.clear_receivers();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // The receiver holds the agent, and the agent holds the receiver. Closing
        // the channel breaks that cycle.
        self.agent.disconnect_receiver();
    }
}

/// Verifies that a file consisting of three chunks can be written successfully.
#[test]
fn writes_three_chunks() {
    let mut fx = Fixture::new();
    let mut writer = fx.file_operations.create_writer().expect("writer");
    assert_eq!(writer.state(), State::Created);

    let (open_result, open) = pair::<FileTransferResult<()>>();
    writer.open(Path::new(TEST_FILENAME), open);
    assert_eq!(writer.state(), State::Busy);
    fx.run();
    assert_eq!(writer.state(), State::Ready);
    assert!(taken(&open_result).is_success());
    assert_eq!(fx.writer_count(), 1);

    for chunk in TEST_CHUNKS {
        let (write_result, write) = pair::<FileTransferResult<()>>();
        writer.write_chunk(chunk.to_vec(), write);
        assert_eq!(writer.state(), State::Busy);
        fx.run();
        assert_eq!(writer.state(), State::Ready);
        assert!(taken(&write_result).is_success());
    }

    let (_, close) = pair::<FileTransferResult<()>>();
    writer.close(close);
    assert_eq!(writer.state(), State::Busy);
    fx.run();
    assert_eq!(writer.state(), State::Complete);
    // The writer of the channel was released.
    assert_eq!(fx.writer_count(), 0);

    let actual = fs::read(fx.dir().join(TEST_FILENAME)).expect("read the written file");
    assert_eq!(actual, TEST_CHUNKS.concat());
}

/// Verifies that dropping early cancels the remote writer.
#[test]
fn dropping_cancels_remote_writer() {
    let mut fx = Fixture::new();
    let mut writer = fx.file_operations.create_writer().expect("writer");

    let (open_result, open) = pair::<FileTransferResult<()>>();
    writer.open(Path::new(TEST_FILENAME), open);
    fx.run();
    assert!(taken(&open_result).is_success());
    assert_eq!(fx.writer_count(), 1);

    for chunk in TEST_CHUNKS {
        let (write_result, write) = pair::<FileTransferResult<()>>();
        writer.write_chunk(chunk.to_vec(), write);
        fx.run();
        assert!(taken(&write_result).is_success());
    }

    drop(writer);
    fx.run();

    assert!(is_directory_empty(fx.dir()));
    // The writer of the channel was released.
    assert_eq!(fx.writer_count(), 0);
}

/// Verifies that dropping works while an operation is pending.
#[test]
fn cancels_while_operation_pending() {
    let mut fx = Fixture::new();
    let mut writer = fx.file_operations.create_writer().expect("writer");

    let (open_result, open) = pair::<FileTransferResult<()>>();
    writer.open(Path::new(TEST_FILENAME), open);
    fx.run();
    assert!(taken(&open_result).is_success());
    assert_eq!(fx.writer_count(), 1);

    let (write_result, write) = pair::<FileTransferResult<()>>();
    writer.write_chunk(TEST_DATA_ONE.to_vec(), write);
    assert_eq!(writer.state(), State::Busy);
    drop(writer);
    fx.run();

    assert!(!ran(&write_result));
    assert!(is_directory_empty(fx.dir()));
    // The writer of the channel was released.
    assert_eq!(fx.writer_count(), 0);
}

/// Verifies that a file can be successfully read in three chunks.
#[test]
fn reads_three_chunks() {
    let mut fx = Fixture::new();
    let path = fx.dir().join(TEST_FILENAME);
    fs::write(&path, TEST_CHUNKS.concat()).expect("write the file");

    let mut reader = fx.file_operations.create_reader().expect("reader");
    assert_eq!(reader.state(), State::Created);

    set_file_chooser_result(&path);
    let (open_result, open) = pair::<FileTransferResult<()>>();
    reader.open(open);
    assert_eq!(reader.state(), State::Busy);
    fx.run();
    assert_eq!(reader.state(), State::Ready);
    assert!(taken(&open_result).is_success());
    assert_eq!(fx.reader_count(), 1);

    for chunk in TEST_CHUNKS {
        let (read_result, read) = pair::<FileTransferResult<Vec<u8>>>();
        reader.read_chunk(chunk.len(), read);
        assert_eq!(reader.state(), State::Busy);
        fx.run();
        assert_eq!(reader.state(), State::Ready);
        let data = taken(&read_result);
        assert!(data.is_success());
        assert_eq!(data.success().as_slice(), chunk);
    }
    assert_eq!(fx.reader_count(), 1);

    drop(reader);
    fx.run();

    // The reader of the channel was released.
    assert_eq!(fx.reader_count(), 0);
}

/// Verifies proper EOF handling.
#[test]
fn reader_handles_eof() {
    const OVERREAD_AMOUNT: usize = 5;
    let mut fx = Fixture::new();
    let path = fx.dir().join(TEST_FILENAME);
    let contents = TEST_CHUNKS.concat();
    fs::write(&path, &contents).expect("write the file");

    let mut reader = fx.file_operations.create_reader().expect("reader");

    set_file_chooser_result(&path);
    let (open_result, open) = pair::<FileTransferResult<()>>();
    reader.open(open);
    fx.run();
    assert!(taken(&open_result).is_success());
    assert_eq!(fx.reader_count(), 1);

    // Attempt to read more than is in the file.
    let (read_result, read) = pair::<FileTransferResult<Vec<u8>>>();
    reader.read_chunk(contents.len() + OVERREAD_AMOUNT, read);
    fx.run();
    assert_eq!(reader.state(), State::Ready);
    let data = taken(&read_result);
    assert!(data.is_success());
    assert_eq!(data.success().as_slice(), contents.as_slice());
    assert_eq!(fx.reader_count(), 1);

    // Simulate EOF by reading past the end.
    let (read_result, read) = pair::<FileTransferResult<Vec<u8>>>();
    reader.read_chunk(OVERREAD_AMOUNT, read);
    fx.run();
    assert_eq!(reader.state(), State::Complete);
    let data = taken(&read_result);
    assert!(data.is_success());
    assert!(data.success().is_empty());

    // The reader of the channel was released.
    assert_eq!(fx.reader_count(), 0);
}

/// Verifies proper handling of zero-size file.
#[test]
fn reader_handles_zero_size() {
    const CHUNK_SIZE: usize = 5;
    let mut fx = Fixture::new();
    let path = fx.dir().join(TEST_FILENAME);
    fs::write(&path, b"").expect("write the file");

    let mut reader = fx.file_operations.create_reader().expect("reader");

    set_file_chooser_result(&path);
    let (open_result, open) = pair::<FileTransferResult<()>>();
    reader.open(open);
    fx.run();
    assert!(taken(&open_result).is_success());
    assert_eq!(fx.reader_count(), 1);

    let (read_result, read) = pair::<FileTransferResult<Vec<u8>>>();
    reader.read_chunk(CHUNK_SIZE, read);
    fx.run();
    assert_eq!(reader.state(), State::Complete);
    let data = taken(&read_result);
    assert!(data.is_success());
    assert!(data.success().is_empty());

    // The reader of the channel was released.
    assert_eq!(fx.reader_count(), 0);
}

/// Concurrent Read operations are handled and valid data is returned.
#[test]
fn concurrent_read_operations_supported() {
    let mut fx = Fixture::new();
    let base_path = fx.dir().join(TEST_FILENAME);
    let paths: Vec<PathBuf> = (0..5)
        .map(|index| insert_before_extension(&base_path, &format!("({index})")))
        .collect();

    let contents = TEST_CHUNKS.concat();
    for path in &paths {
        fs::write(path, &contents).expect("write the file");
    }

    let mut readers: Vec<Box<dyn Reader>> = Vec::new();
    for _ in 0..paths.len() {
        readers.push(fx.file_operations.create_reader().expect("reader"));
    }

    let reader_count = readers.len();
    for (index, path) in paths.iter().enumerate() {
        set_file_chooser_result(path);
        let (open_result, open) = pair::<FileTransferResult<()>>();
        readers[index].open(open);
        fx.run();
        assert!(taken(&open_result).is_success());
        assert_eq!(fx.reader_count(), index + 1);
    }
    assert_eq!(fx.reader_count(), reader_count);

    for reader in readers.iter_mut() {
        for chunk in TEST_CHUNKS {
            let (read_result, read) = pair::<FileTransferResult<Vec<u8>>>();
            reader.read_chunk(chunk.len(), read);
            assert_eq!(reader.state(), State::Busy);
            fx.run();
            assert_eq!(reader.state(), State::Ready);
            let data = taken(&read_result);
            assert!(data.is_success());
            assert_eq!(data.success().as_slice(), chunk);
        }
    }
    assert_eq!(fx.reader_count(), reader_count);

    for index in (0..reader_count).rev() {
        // Simulate EOF by reading 1 additional byte.
        let (read_result, read) = pair::<FileTransferResult<Vec<u8>>>();
        readers[index].read_chunk(1, read);
        assert_eq!(readers[index].state(), State::Busy);
        fx.run();
        assert_eq!(readers[index].state(), State::Complete);
        assert!(ran(&read_result));
        // Each reader of the channel is released as it completes, and the others
        // are kept.
        assert_eq!(fx.reader_count(), index);
    }
    assert_eq!(fx.reader_count(), 0);
}

/// Concurrent Write operations handled.
#[test]
fn concurrent_write_operations_supported() {
    let mut fx = Fixture::new();
    let base_path = fx.dir().join(TEST_FILENAME);
    let paths: Vec<PathBuf> = (0..5)
        .map(|index| insert_before_extension(&base_path, &format!("({index})")))
        .collect();

    let mut writers: Vec<Box<dyn Writer>> = Vec::new();
    for _ in 0..paths.len() {
        writers.push(fx.file_operations.create_writer().expect("writer"));
    }

    let writer_count = writers.len();
    for (index, path) in paths.iter().enumerate() {
        let (open_result, open) = pair::<FileTransferResult<()>>();
        writers[index].open(path, open);
        fx.run();
        assert!(taken(&open_result).is_success());
        assert_eq!(fx.writer_count(), index + 1);
    }
    assert_eq!(fx.writer_count(), writer_count);

    for chunk in TEST_CHUNKS {
        for writer in writers.iter_mut() {
            let (write_result, write) = pair::<FileTransferResult<()>>();
            writer.write_chunk(chunk.to_vec(), write);
            assert_eq!(writer.state(), State::Busy);
            fx.run();
            assert_eq!(writer.state(), State::Ready);
            let result = taken(&write_result);
            assert!(!result.is_error());
            assert!(result.is_success());
        }
    }
    assert_eq!(fx.writer_count(), writer_count);

    for index in (0..writer_count).rev() {
        let (close_result, close) = pair::<FileTransferResult<()>>();
        writers[index].close(close);
        assert_eq!(writers[index].state(), State::Busy);
        fx.run();
        assert_eq!(writers[index].state(), State::Complete);
        let result = taken(&close_result);
        assert!(!result.is_error());
        assert!(result.is_success());
        // Each writer of the channel is released as it completes, and the
        // others are kept.
        assert_eq!(fx.writer_count(), index);
    }
    assert_eq!(fx.writer_count(), 0);
    assert!(!is_directory_empty(fx.dir()));
}

/// Concurrent Read and Write operations handled.
#[test]
fn concurrent_read_and_write_operations_supported() {
    let mut fx = Fixture::new();
    let contents = TEST_CHUNKS.concat();
    let base_path = fx.dir().join(TEST_FILENAME);

    let mut reader = fx.file_operations.create_reader().expect("reader");
    let mut writer = fx.file_operations.create_writer().expect("writer");

    // The file to read is written first, as in the C++ test.
    let read_path = insert_before_extension(&base_path, "(read)");
    fs::write(&read_path, &contents).expect("write the file to read");

    // Pending open file operations.
    let (open_for_write_result, open_for_write) = pair::<FileTransferResult<()>>();
    writer.open(
        &insert_before_extension(&base_path, "(write)"),
        open_for_write,
    );
    set_file_chooser_result(&read_path);
    let (open_for_read_result, open_for_read) = pair::<FileTransferResult<()>>();
    reader.open(open_for_read);
    assert_eq!(writer.state(), State::Busy);
    assert_eq!(reader.state(), State::Busy);
    fx.run();
    assert_eq!(writer.state(), State::Ready);
    assert_eq!(reader.state(), State::Ready);
    assert!(taken(&open_for_write_result).is_success());
    assert!(taken(&open_for_read_result).is_success());
    assert_eq!(fx.writer_count(), 1);
    assert_eq!(fx.reader_count(), 1);

    // Pending write and read operations.
    let (write_result, write) = pair::<FileTransferResult<()>>();
    writer.write_chunk(contents.clone(), write);
    let (read_result, read) = pair::<FileTransferResult<Vec<u8>>>();
    reader.read_chunk(contents.len(), read);
    assert_eq!(writer.state(), State::Busy);
    assert_eq!(reader.state(), State::Busy);
    fx.run();
    assert_eq!(writer.state(), State::Ready);
    assert_eq!(reader.state(), State::Ready);
    assert!(taken(&write_result).is_success());
    assert!(taken(&read_result).is_success());
    assert_eq!(fx.writer_count(), 1);
    assert_eq!(fx.reader_count(), 1);

    // Close the writer.
    let (close_result, close) = pair::<FileTransferResult<()>>();
    writer.close(close);
    assert_eq!(writer.state(), State::Busy);
    fx.run();
    assert_eq!(writer.state(), State::Complete);
    assert!(taken(&close_result).is_success());
    assert_eq!(fx.writer_count(), 0);
    assert_eq!(fx.reader_count(), 1);

    // Close the reader by reading 1 additional byte to simulate EOF.
    let (read_result, read) = pair::<FileTransferResult<Vec<u8>>>();
    reader.read_chunk(1, read);
    assert_eq!(reader.state(), State::Busy);
    fx.run();
    assert_eq!(reader.state(), State::Complete);
    assert!(ran(&read_result));
    assert_eq!(fx.writer_count(), 0);
    assert_eq!(fx.reader_count(), 0);

    assert!(!is_directory_empty(fx.dir()));

    // Reset the handlers, then trigger a 'disconnect' to verify it is a no-op.
    drop(reader);
    drop(writer);
    fx.proxy.trigger_disconnect_handlers();
}

/// Verify a file chooser error is propagated.
#[test]
fn reader_propagates_error_from_file_chooser() {
    let mut fx = Fixture::new();
    let mut reader = fx.file_operations.create_reader().expect("reader");

    // A file that does not exist.
    set_file_chooser_result(&fx.dir().join(TEST_FILENAME));
    let (open_result, open) = pair::<FileTransferResult<()>>();
    reader.open(open);
    fx.run();
    assert_eq!(reader.state(), State::Failed);
    assert!(taken(&open_result).is_error());
    // The reader of the channel was not retained.
    assert_eq!(fx.reader_count(), 0);
}

/// Verify IpcFileReader handles an error returned from the mojo receiver.
#[test]
fn error_returned_by_mojo_receiver_for_file_read() {
    let mut fx = Fixture::new();
    let mut reader = fx.file_operations.create_reader().expect("reader");
    fx.agent.set_error_for_next_response(unexpected_error());

    let (open_result, open) = pair::<FileTransferResult<()>>();
    reader.open(open);
    fx.run();
    assert!(taken(&open_result).is_error());
    assert_eq!(reader.state(), State::Failed);
    // The reader of the channel was not created.
    assert_eq!(fx.reader_count(), 0);
}

/// Verify IpcFileWriter handles an error returned from the mojo receiver.
#[test]
fn error_returned_by_mojo_receiver_for_file_write() {
    let mut fx = Fixture::new();
    let mut writer = fx.file_operations.create_writer().expect("writer");
    fx.agent.set_error_for_next_response(unexpected_error());

    let (open_result, open) = pair::<FileTransferResult<()>>();
    writer.open(&fx.dir().join(TEST_FILENAME), open);
    fx.run();
    assert!(taken(&open_result).is_error());
    assert_eq!(writer.state(), State::Failed);
    // The writer of the channel was not retained.
    assert_eq!(fx.writer_count(), 0);
    assert!(is_directory_empty(fx.dir()));
}

#[test]
fn reader_notified_of_ipc_channel_disconnect() {
    let mut fx = Fixture::new();
    let mut reader = fx.file_operations.create_reader().expect("reader");
    // This closes the channel, which runs the disconnect handler of the proxy.
    fx.agent.disconnect_on_next_request();

    let (open_result, open) = pair::<FileTransferResult<()>>();
    reader.open(open);
    fx.run();
    // The reader of the channel was not created.
    assert_eq!(fx.reader_count(), 0);
    assert_eq!(reader.state(), State::Failed);
    assert!(taken(&open_result).is_error());
}

#[test]
fn writer_notified_of_ipc_channel_disconnect() {
    let mut fx = Fixture::new();
    let mut writer = fx.file_operations.create_writer().expect("writer");
    // This closes the channel, which runs the disconnect handler of the proxy.
    fx.agent.disconnect_on_next_request();

    let (open_result, open) = pair::<FileTransferResult<()>>();
    writer.open(&fx.dir().join(TEST_FILENAME), open);
    fx.run();
    // The writer of the channel was not created.
    assert_eq!(fx.writer_count(), 0);
    assert_eq!(writer.state(), State::Failed);
    assert!(taken(&open_result).is_error());
    assert!(is_directory_empty(fx.dir()));
}

#[test]
fn error_when_read_chunk_called_after_receiver_disconnect() {
    const CHUNK_SIZE: usize = 5;
    let mut fx = Fixture::new();
    let path = fx.dir().join(TEST_FILENAME);
    fs::write(&path, b"").expect("write the file");

    let mut reader = fx.file_operations.create_reader().expect("reader");

    set_file_chooser_result(&path);
    let (open_result, open) = pair::<FileTransferResult<()>>();
    reader.open(open);
    fx.run();
    assert!(taken(&open_result).is_success());
    assert_eq!(fx.reader_count(), 1);

    fx.clear_session_file_receivers();
    // The reader of the channel was released.
    assert_eq!(fx.reader_count(), 0);
    fx.run();

    let (read_result, read) = pair::<FileTransferResult<Vec<u8>>>();
    reader.read_chunk(CHUNK_SIZE, read);
    fx.run();
    assert_eq!(reader.state(), State::Failed);
    assert!(taken(&read_result).is_error());
}

#[test]
fn error_when_write_chunk_called_after_receiver_disconnect() {
    let mut fx = Fixture::new();
    let mut writer = fx.file_operations.create_writer().expect("writer");

    let (open_result, open) = pair::<FileTransferResult<()>>();
    writer.open(Path::new(TEST_FILENAME), open);
    fx.run();
    assert_eq!(writer.state(), State::Ready);
    assert_eq!(fx.writer_count(), 1);
    assert!(taken(&open_result).is_success());

    fx.clear_session_file_receivers();
    // The writer of the channel was released.
    assert_eq!(fx.writer_count(), 0);
    fx.run();

    let (write_result, write) = pair::<FileTransferResult<()>>();
    writer.write_chunk(vec![16; 5], write);
    fx.run();
    assert_eq!(writer.state(), State::Failed);
    assert!(taken(&write_result).is_error());
    assert!(is_directory_empty(fx.dir()));
}

#[test]
fn error_when_close_called_after_receiver_disconnect() {
    let mut fx = Fixture::new();
    let mut writer = fx.file_operations.create_writer().expect("writer");

    let (open_result, open) = pair::<FileTransferResult<()>>();
    writer.open(Path::new(TEST_FILENAME), open);
    fx.run();
    assert_eq!(writer.state(), State::Ready);
    assert_eq!(fx.writer_count(), 1);
    assert!(taken(&open_result).is_success());

    fx.clear_session_file_receivers();
    // The writer of the channel was released.
    assert_eq!(fx.writer_count(), 0);
    fx.run();

    let (close_result, close) = pair::<FileTransferResult<()>>();
    writer.close(close);
    fx.run();
    assert_eq!(writer.state(), State::Failed);
    assert!(taken(&close_result).is_error());
    assert!(is_directory_empty(fx.dir()));
}
