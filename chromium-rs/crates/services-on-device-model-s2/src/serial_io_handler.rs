// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device::SerialIoHandler` (`services/device/serial/serial_io_handler.{h,cc}`):
//! the base class of the platform serial port handlers. It opens the port,
//! merges the connection options, keeps the pending read and write, and closes
//! the port. The platform subclass supplies the virtual methods as the trait
//! [`SerialIoPlatform`].
//!
//! The operating system calls are the trait [`SerialOs`]: opening the file on a
//! worker thread, closing it there, and the ChromeOS permission broker. The
//! task runners are the trait [`TaskRunner`]. The file descriptor watcher and
//! termios are used only by the platform subclass, which is not in this crate.
//!
//! The C++ class is reference counted and runs on one sequence. Here it is an
//! `Rc<SerialIoHandler>`, and every method that can hold on to it takes
//! `self: &Rc<Self>`. A pending read or write keeps the handler alive, as in
//! C++, until its callback has run. A read or write that never completes keeps
//! the handler alive as well.
//!
//! Differences from the C++:
//! - The read and write buffers are owned `Vec<u8>` values. They move into the
//!   handler when the operation starts, and they are given back to the callback
//!   with the byte count and the error. In C++ the caller keeps the buffer.
//! - `FinishOpen` gets an `io::Result<File>`. The C++ invalid `base::File` is
//!   `Err`, and the error details are not logged.
//! - `Create`, the platform factory, is not here: it returns the platform
//!   subclass, which is in no slice.
//! - Logging (`SERIAL_LOG`), `DCHECK_CALLED_ON_VALID_SEQUENCE` and
//!   `DETACH_FROM_SEQUENCE` are left out. The DCHECK conditions are kept as
//!   `debug_assert!`.
//! - The Windows parts (`KeepAliveUntilReadCompletes`, `KeepAliveUntilWriteCompletes`,
//!   and the cleanup closures run on completion) are not in this file.

use std::cell::{Cell, Ref, RefCell, RefMut};
use std::io;
use std::os::fd::OwnedFd;
use std::rc::Rc;

use chromium_mojom::services::device::public::mojom::serial::{
    SerialConnectionInfo, SerialConnectionOptions, SerialDataBits, SerialHostControlSignals,
    SerialParityBit, SerialPortControlSignals, SerialPortFlushMode, SerialReceiveError,
    SerialSendError, SerialStopBits,
};
use storage_browser_s1::file_path::FilePath;

/// `base::File`: an open file. A `File` value is valid, and the C++ invalid
/// `base::File` is `None` where it is stored.
pub type File = std::fs::File;

/// `base::SingleThreadTaskRunner`: runs a task later, on the thread it belongs
/// to. The UI thread runner and the sequence runner of the handler are both of
/// this type.
pub trait TaskRunner {
    /// `PostTask`.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// `SerialIoHandler::Open`'s callback: `OpenCompleteCallback`.
pub type OpenCompleteCallback = Box<dyn FnOnce(bool)>;

/// The `on_error` callback of `permission_broker_open_path`: the error name and
/// message.
pub type PathOpenErrorCallback = Rc<dyn Fn(&str, &str)>;

/// `SerialIoHandler::ReadCompleteCallback`. The buffer comes back to the caller
/// with the result.
pub type ReadCompleteCallback = Box<dyn FnOnce(u32, SerialReceiveError, Vec<u8>)>;

/// `SerialIoHandler::WriteCompleteCallback`. The buffer comes back to the
/// caller with the result.
pub type WriteCompleteCallback = Box<dyn FnOnce(u32, SerialSendError, Vec<u8>)>;

/// The `base::File::Flags` that `OpenFileOnThreadPool` passes to the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpenFlags {
    pub open: bool,
    pub read: bool,
    pub write: bool,
    pub win_exclusive_read: bool,
    pub win_exclusive_write: bool,
    pub async_io: bool,
    pub terminal_device: bool,
}

/// The flags of `OpenFileOnThreadPool`: `FLAG_OPEN | FLAG_READ |
/// FLAG_WIN_EXCLUSIVE_READ | FLAG_WRITE | FLAG_WIN_EXCLUSIVE_WRITE | FLAG_ASYNC
/// | FLAG_TERMINAL_DEVICE`.
pub const OPEN_FILE_FLAGS: OpenFlags = OpenFlags {
    open: true,
    read: true,
    write: true,
    win_exclusive_read: true,
    win_exclusive_write: true,
    async_io: true,
    terminal_device: true,
};

/// The operating system calls that the handler makes. They are not ported.
pub trait SerialOs {
    /// `base::File(port, flags)`: the open system call that
    /// `OpenFileOnThreadPool` makes. It runs on a worker thread.
    fn open_file(&self, port: &FilePath, flags: OpenFlags) -> io::Result<File>;

    /// `ThreadPool::PostTaskAndReplyWithResult(OpenFileOnThreadPool(port),
    /// reply)`: opens the file on a worker thread, then runs `reply` on the
    /// sequence of the caller with the result.
    fn post_open_and_reply(&self, port: FilePath, reply: Box<dyn FnOnce(io::Result<File>)>);

    /// `ThreadPool::PostTaskAndReply(DoClose(file), reply)`: drops the file on a
    /// worker thread, then runs `reply` on the sequence of the caller. Without a
    /// reply, the file is only dropped.
    fn post_close_and_reply(&self, file: File, reply: Option<Box<dyn FnOnce()>>);

    /// `chromeos::PermissionBrokerClient::OpenPath`, for ChromeOS. It must be
    /// called on the UI thread. `on_opened` gets the file descriptor, and
    /// `on_error` gets the error name and message.
    fn permission_broker_open_path(
        &self,
        path: &[u8],
        on_opened: Rc<dyn Fn(OwnedFd)>,
        on_error: PathOpenErrorCallback,
    );
}

/// `OpenFileOnThreadPool`: opens the port with the flags of the C++ code.
pub fn open_file_on_thread_pool(os: &dyn SerialOs, port: &FilePath) -> io::Result<File> {
    os.open_file(port, OPEN_FILE_FLAGS)
}

/// `DoClose`: the file is closed by its destructor.
pub fn do_close(port: File) {
    drop(port);
}

/// Which build the handler is for. The C++ code has one `#if` for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavour {
    /// Linux: the file is opened on the thread pool.
    Linux,
    /// ChromeOS: the file is opened through the permission broker, on the UI
    /// thread.
    ChromeOs,
}

/// The virtual methods that the platform subclass implements.
///
/// The methods that the C++ base class declares as pure virtual have no
/// default. `open_impl`, `post_open`, and `pre_close` have the base class
/// behaviour as their default.
pub trait SerialIoPlatform {
    /// `Flush`.
    fn flush(&self, handler: &Rc<SerialIoHandler>, mode: SerialPortFlushMode);
    /// `Drain`.
    fn drain(&self, handler: &Rc<SerialIoHandler>);
    /// `GetControlSignals`. `None` is the null pointer.
    fn get_control_signals(
        &self,
        handler: &Rc<SerialIoHandler>,
    ) -> Option<SerialPortControlSignals>;
    /// `SetControlSignals`. Returns true if the signals were set.
    fn set_control_signals(
        &self,
        handler: &Rc<SerialIoHandler>,
        control_signals: &SerialHostControlSignals,
    ) -> bool;
    /// `GetPortInfo`. `None` is the null pointer.
    fn get_port_info(&self, handler: &Rc<SerialIoHandler>) -> Option<SerialConnectionInfo>;
    /// `OpenImpl`: the base class behaviour unless the platform overrides it.
    fn open_impl(&self, handler: &Rc<SerialIoHandler>) {
        handler.open_impl_default();
    }
    /// `ReadImpl`. It must call `read_completed` when the read ends.
    fn read_impl(&self, handler: &Rc<SerialIoHandler>);
    /// `WriteImpl`. It must call `write_completed` when the write ends.
    fn write_impl(&self, handler: &Rc<SerialIoHandler>);
    /// `CancelReadImpl`.
    fn cancel_read_impl(&self, handler: &Rc<SerialIoHandler>);
    /// `CancelWriteImpl`.
    fn cancel_write_impl(&self, handler: &Rc<SerialIoHandler>);
    /// `ConfigurePortImpl`: applies the options to the device.
    fn configure_port_impl(&self, handler: &Rc<SerialIoHandler>) -> bool;
    /// `PostOpen`: one-time setup after the file is open. The base class returns
    /// true.
    fn post_open(&self, handler: &Rc<SerialIoHandler>) -> bool {
        let _ = handler;
        true
    }
    /// `PreClose`: runs before the file is closed. The base class does nothing.
    fn pre_close(&self, handler: &Rc<SerialIoHandler>) {
        let _ = handler;
    }
}

/// `SerialIoHandler`.
pub struct SerialIoHandler {
    os: Rc<dyn SerialOs>,
    platform: Box<dyn SerialIoPlatform>,
    flavour: Flavour,
    ui_thread_task_runner: Rc<dyn TaskRunner>,
    sequence_task_runner: Rc<dyn TaskRunner>,
    port: FilePath,

    /// `file_`: `None` is the invalid file.
    file: RefCell<Option<File>>,
    /// `options_`: the connection options that are applied.
    options: RefCell<SerialConnectionOptions>,

    pending_read_buffer: RefCell<Vec<u8>>,
    pending_read_callback: RefCell<Option<ReadCompleteCallback>>,
    read_cancel_reason: Cell<SerialReceiveError>,
    read_canceled: Cell<bool>,
    /// The `AddRef` of a pending read, released when the read completes.
    read_keepalive: RefCell<Option<Rc<SerialIoHandler>>>,

    pending_write_buffer: RefCell<Vec<u8>>,
    pending_write_callback: RefCell<Option<WriteCompleteCallback>>,
    write_cancel_reason: Cell<SerialSendError>,
    write_canceled: Cell<bool>,
    /// The `AddRef` of a pending write, released when the write completes.
    write_keepalive: RefCell<Option<Rc<SerialIoHandler>>>,

    /// `open_complete_`: the callback of the pending `Open`.
    open_complete: RefCell<Option<OpenCompleteCallback>>,
}

impl SerialIoHandler {
    /// `SerialIoHandler::SerialIoHandler`. The options start as 9600 bit/s,
    /// eight data bits, no parity, one stop bit, and no CTS flow control.
    pub fn new(
        port: FilePath,
        flavour: Flavour,
        ui_thread_task_runner: Rc<dyn TaskRunner>,
        sequence_task_runner: Rc<dyn TaskRunner>,
        os: Rc<dyn SerialOs>,
        platform: Box<dyn SerialIoPlatform>,
    ) -> Rc<Self> {
        let options = SerialConnectionOptions {
            bitrate: 9600,
            data_bits: SerialDataBits::EIGHT,
            parity_bit: SerialParityBit::NO_PARITY,
            stop_bits: SerialStopBits::ONE,
            cts_flow_control: false,
            has_cts_flow_control: true,
        };
        Rc::new(Self {
            os,
            platform,
            flavour,
            ui_thread_task_runner,
            sequence_task_runner,
            port,
            file: RefCell::new(None),
            options: RefCell::new(options),
            pending_read_buffer: RefCell::new(Vec::new()),
            pending_read_callback: RefCell::new(None),
            read_cancel_reason: Cell::new(SerialReceiveError::NONE),
            read_canceled: Cell::new(false),
            read_keepalive: RefCell::new(None),
            pending_write_buffer: RefCell::new(Vec::new()),
            pending_write_callback: RefCell::new(None),
            write_cancel_reason: Cell::new(SerialSendError::NONE),
            write_canceled: Cell::new(false),
            write_keepalive: RefCell::new(None),
            open_complete: RefCell::new(None),
        })
    }

    /// `Open`: starts opening the device with `options`. `callback` runs with
    /// the result, possibly later.
    pub fn open(
        self: &Rc<Self>,
        options: &SerialConnectionOptions,
        callback: OpenCompleteCallback,
    ) {
        debug_assert!(self.open_complete.borrow().is_none());
        debug_assert!(!self.port.is_empty());
        *self.open_complete.borrow_mut() = Some(callback);
        self.merge_connection_options(options);
        self.platform.open_impl(self);
    }

    /// `SerialIoHandler::OpenImpl` of the base class. On Linux the file is
    /// opened on the thread pool. On ChromeOS the permission broker opens it on
    /// the UI thread.
    pub fn open_impl_default(self: &Rc<Self>) {
        debug_assert!(self.open_complete.borrow().is_some());
        match self.flavour {
            Flavour::ChromeOs => {
                let handler = self.clone();
                let sequence = self.sequence_task_runner.clone();
                let os = self.os.clone();
                let port = self.port.clone();
                self.ui_thread_task_runner.post_task(Box::new(move || {
                    let opened_handler = handler.clone();
                    let opened_sequence = sequence.clone();
                    let on_opened: Rc<dyn Fn(OwnedFd)> = Rc::new(move |fd| {
                        opened_handler.on_path_opened(opened_sequence.clone(), fd);
                    });
                    let error_handler = handler.clone();
                    let error_sequence = sequence.clone();
                    let on_error: PathOpenErrorCallback = Rc::new(move |name, message| {
                        error_handler.on_path_open_error(error_sequence.clone(), name, message);
                    });
                    os.permission_broker_open_path(port.value(), on_opened, on_error);
                }));
            }
            Flavour::Linux => {
                debug_assert!(self.file.borrow().is_none());
                let handler = self.clone();
                self.os.post_open_and_reply(
                    self.port.clone(),
                    Box::new(move |result| handler.finish_open(result)),
                );
            }
        }
    }

    /// `OnPathOpened` (ChromeOS): the permission broker opened the file. The
    /// `FinishOpen` runs on the sequence `io_thread_task_runner`.
    pub fn on_path_opened(self: &Rc<Self>, io_thread_task_runner: Rc<dyn TaskRunner>, fd: OwnedFd) {
        let file = File::from(fd);
        let handler = self.clone();
        io_thread_task_runner.post_task(Box::new(move || handler.finish_open(Ok(file))));
    }

    /// `OnPathOpenError` (ChromeOS): the permission broker failed.
    /// `ReportPathOpenError` runs on the sequence `io_thread_task_runner`.
    pub fn on_path_open_error(
        self: &Rc<Self>,
        io_thread_task_runner: Rc<dyn TaskRunner>,
        error_name: &str,
        error_message: &str,
    ) {
        let handler = self.clone();
        let error_name = error_name.to_owned();
        let error_message = error_message.to_owned();
        io_thread_task_runner.post_task(Box::new(move || {
            handler.report_path_open_error(&error_name, &error_message);
        }));
    }

    /// `SerialIoHandler::ReportPathOpenError`: reports an error of the
    /// permission broker, and fails the open. The name and message are not
    /// logged here (`SERIAL_LOG` is left out).
    pub fn report_path_open_error(self: &Rc<Self>, _error_name: &str, _error_message: &str) {
        debug_assert!(self.open_complete.borrow().is_some());
        let callback = self.open_complete.borrow_mut().take();
        if let Some(callback) = callback {
            callback(false);
        }
    }

    /// `MergeConnectionOptions`: a zero bit rate, or `NONE` for an enum, keeps
    /// the current value.
    fn merge_connection_options(&self, options: &SerialConnectionOptions) {
        let mut current = self.options.borrow_mut();
        if options.bitrate != 0 {
            current.bitrate = options.bitrate;
        }
        if options.data_bits != SerialDataBits::NONE {
            current.data_bits = options.data_bits;
        }
        if options.parity_bit != SerialParityBit::NONE {
            current.parity_bit = options.parity_bit;
        }
        if options.stop_bits != SerialStopBits::NONE {
            current.stop_bits = options.stop_bits;
        }
        if options.has_cts_flow_control {
            debug_assert!(current.has_cts_flow_control);
            current.cts_flow_control = options.cts_flow_control;
        }
    }

    /// `FinishOpen`: stores the file, runs the post-open and configuration
    /// steps, and reports the result to the caller of `open`.
    fn finish_open(self: &Rc<Self>, file: io::Result<File>) {
        debug_assert!(self.open_complete.borrow().is_some());
        let file = match file {
            Ok(file) => file,
            Err(_) => {
                let callback = self.open_complete.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(false);
                }
                return;
            }
        };
        *self.file.borrow_mut() = Some(file);

        let success = self.platform.post_open(self) && self.platform.configure_port_impl(self);
        if !success {
            self.close(Box::new(|| {}));
        }

        let callback = self.open_complete.borrow_mut().take();
        if let Some(callback) = callback {
            callback(success);
        }
    }

    /// `Close`: cancels the pending operations, runs `PreClose`, and then
    /// closes the file on a worker thread. `callback` runs afterwards. Without
    /// an open file, `callback` runs at once.
    pub fn close(self: &Rc<Self>, callback: Box<dyn FnOnce()>) {
        if self.file.borrow().is_some() {
            self.cancel_read(SerialReceiveError::DISCONNECTED);
            self.cancel_write(SerialSendError::DISCONNECTED);
            self.platform.pre_close(self);
            let file = self.file.borrow_mut().take();
            if let Some(file) = file {
                self.os.post_close_and_reply(file, Some(callback));
                return;
            }
        }
        callback();
    }

    /// `Read`: starts a read into `buffer`. `callback` runs when it ends, with
    /// the buffer. A read is not allowed while another is pending.
    pub fn read(self: &Rc<Self>, buffer: Vec<u8>, callback: ReadCompleteCallback) {
        debug_assert!(!self.is_read_pending());
        *self.pending_read_buffer.borrow_mut() = buffer;
        *self.pending_read_callback.borrow_mut() = Some(callback);
        self.read_canceled.set(false);
        *self.read_keepalive.borrow_mut() = Some(self.clone());

        if self.file.borrow().is_none() {
            self.read_completed(0, SerialReceiveError::DISCONNECTED);
            return;
        }
        self.platform.read_impl(self);
    }

    /// `Write`: starts a write of `buffer`. `callback` runs when it ends, with
    /// the buffer. A write is not allowed while another is pending.
    pub fn write(self: &Rc<Self>, buffer: Vec<u8>, callback: WriteCompleteCallback) {
        debug_assert!(!self.is_write_pending());
        *self.pending_write_buffer.borrow_mut() = buffer;
        *self.pending_write_callback.borrow_mut() = Some(callback);
        self.write_canceled.set(false);
        *self.write_keepalive.borrow_mut() = Some(self.clone());

        if self.file.borrow().is_none() {
            self.write_completed(0, SerialSendError::DISCONNECTED);
            return;
        }
        self.platform.write_impl(self);
    }

    /// `ReadCompleted`: the platform reports the end of the pending read. The
    /// callback runs first, then the keepalive of the read is released.
    pub fn read_completed(self: &Rc<Self>, bytes_read: i32, error: SerialReceiveError) {
        debug_assert!(self.is_read_pending());
        let buffer = std::mem::take(&mut *self.pending_read_buffer.borrow_mut());
        let callback = self.pending_read_callback.borrow_mut().take();
        let keepalive = self.read_keepalive.borrow_mut().take();
        if let Some(callback) = callback {
            // The C++ `int` is converted to `uint32_t` by the same bit pattern.
            callback(bytes_read as u32, error, buffer);
        }
        drop(keepalive);
    }

    /// `WriteCompleted`: the platform reports the end of the pending write.
    pub fn write_completed(self: &Rc<Self>, bytes_written: i32, error: SerialSendError) {
        debug_assert!(self.is_write_pending());
        let buffer = std::mem::take(&mut *self.pending_write_buffer.borrow_mut());
        let callback = self.pending_write_callback.borrow_mut().take();
        let keepalive = self.write_keepalive.borrow_mut().take();
        if let Some(callback) = callback {
            // The C++ `int` is converted to `uint32_t` by the same bit pattern.
            callback(bytes_written as u32, error, buffer);
        }
        drop(keepalive);
    }

    /// `IsReadPending`.
    pub fn is_read_pending(&self) -> bool {
        self.pending_read_callback.borrow().is_some()
    }

    /// `IsWritePending`.
    pub fn is_write_pending(&self) -> bool {
        self.pending_write_callback.borrow().is_some()
    }

    /// `CancelRead`: asks the platform to cancel the pending read, once.
    pub fn cancel_read(self: &Rc<Self>, reason: SerialReceiveError) {
        if self.is_read_pending() && !self.read_canceled.get() {
            self.read_canceled.set(true);
            self.read_cancel_reason.set(reason);
            self.platform.cancel_read_impl(self);
        }
    }

    /// `CancelWrite`: asks the platform to cancel the pending write, once.
    pub fn cancel_write(self: &Rc<Self>, reason: SerialSendError) {
        if self.is_write_pending() && !self.write_canceled.get() {
            self.write_canceled.set(true);
            self.write_cancel_reason.set(reason);
            self.platform.cancel_write_impl(self);
        }
    }

    /// `ConfigurePort`: merges the options, and applies them to the device.
    pub fn configure_port(self: &Rc<Self>, options: &SerialConnectionOptions) -> bool {
        self.merge_connection_options(options);
        self.platform.configure_port_impl(self)
    }

    /// `Flush`, forwarded to the platform.
    pub fn flush(self: &Rc<Self>, mode: SerialPortFlushMode) {
        self.platform.flush(self, mode);
    }

    /// `Drain`, forwarded to the platform.
    pub fn drain(self: &Rc<Self>) {
        self.platform.drain(self);
    }

    /// `GetControlSignals`, forwarded to the platform.
    pub fn get_control_signals(self: &Rc<Self>) -> Option<SerialPortControlSignals> {
        self.platform.get_control_signals(self)
    }

    /// `SetControlSignals`, forwarded to the platform.
    pub fn set_control_signals(
        self: &Rc<Self>,
        control_signals: &SerialHostControlSignals,
    ) -> bool {
        self.platform.set_control_signals(self, control_signals)
    }

    /// `GetPortInfo`, forwarded to the platform.
    pub fn get_port_info(self: &Rc<Self>) -> Option<SerialConnectionInfo> {
        self.platform.get_port_info(self)
    }

    /// `SetFileForTesting`: replaces the open file. `None` is the invalid file.
    pub fn set_file_for_testing(&self, file: Option<File>) {
        *self.file.borrow_mut() = file;
    }

    /// `file()`: the open file, if any.
    pub fn file(&self) -> Ref<'_, Option<File>> {
        self.file.borrow()
    }

    /// `pending_read_buffer()`: the buffer of the pending read.
    pub fn pending_read_buffer(&self) -> RefMut<'_, Vec<u8>> {
        self.pending_read_buffer.borrow_mut()
    }

    /// `pending_write_buffer()`: the buffer of the pending write.
    pub fn pending_write_buffer(&self) -> Ref<'_, Vec<u8>> {
        self.pending_write_buffer.borrow()
    }

    /// `read_cancel_reason()`.
    pub fn read_cancel_reason(&self) -> SerialReceiveError {
        self.read_cancel_reason.get()
    }

    /// `read_canceled()`.
    pub fn read_canceled(&self) -> bool {
        self.read_canceled.get()
    }

    /// `write_cancel_reason()`.
    pub fn write_cancel_reason(&self) -> SerialSendError {
        self.write_cancel_reason.get()
    }

    /// `write_canceled()`.
    pub fn write_canceled(&self) -> bool {
        self.write_canceled.get()
    }

    /// `options()`: the connection options that are applied.
    pub fn options(&self) -> Ref<'_, SerialConnectionOptions> {
        self.options.borrow()
    }

    /// `ui_thread_task_runner()`.
    pub fn ui_thread_task_runner(&self) -> Rc<dyn TaskRunner> {
        self.ui_thread_task_runner.clone()
    }

    /// `port()`: the path of the device.
    pub fn port(&self) -> &FilePath {
        &self.port
    }
}

impl Drop for SerialIoHandler {
    /// The destructor closes the file on a worker thread. It does not call
    /// `Close`, because that needs a sequence to reply to. No read or write can
    /// be pending here, since each one holds a reference to the handler.
    fn drop(&mut self) {
        let file = self.file.get_mut().take();
        if let Some(file) = file {
            self.os.post_close_and_reply(file, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A task runner that runs its tasks when the test says so.
    #[derive(Default)]
    struct QueueRunner {
        tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl TaskRunner for QueueRunner {
        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push(task);
        }
    }

    impl QueueRunner {
        fn run_all(&self) {
            loop {
                let tasks = std::mem::take(&mut *self.tasks.borrow_mut());
                if tasks.is_empty() {
                    break;
                }
                for task in tasks {
                    task();
                }
            }
        }
    }

    /// The operating system calls. Opening and closing run at once, and the
    /// file is `/dev/null`.
    /// The `on_opened` callback that the fake broker keeps.
    type BrokerOpened = Rc<dyn Fn(OwnedFd)>;

    #[derive(Default)]
    struct FakeOs {
        fail_open: bool,
        opened_flags: RefCell<Vec<OpenFlags>>,
        opened_paths: RefCell<Vec<Vec<u8>>>,
        closed: Cell<u32>,
        broker_on_opened: RefCell<Option<BrokerOpened>>,
        broker_on_error: RefCell<Option<PathOpenErrorCallback>>,
    }

    fn dev_null() -> File {
        File::open("/dev/null").expect("/dev/null exists on Linux")
    }

    impl SerialOs for FakeOs {
        fn open_file(&self, port: &FilePath, flags: OpenFlags) -> io::Result<File> {
            self.opened_flags.borrow_mut().push(flags);
            self.opened_paths.borrow_mut().push(port.value().to_vec());
            if self.fail_open {
                return Err(io::Error::from(io::ErrorKind::NotFound));
            }
            Ok(dev_null())
        }

        fn post_open_and_reply(&self, port: FilePath, reply: Box<dyn FnOnce(io::Result<File>)>) {
            reply(open_file_on_thread_pool(self, &port));
        }

        fn post_close_and_reply(&self, file: File, reply: Option<Box<dyn FnOnce()>>) {
            self.closed.set(self.closed.get() + 1);
            do_close(file);
            if let Some(reply) = reply {
                reply();
            }
        }

        fn permission_broker_open_path(
            &self,
            path: &[u8],
            on_opened: Rc<dyn Fn(OwnedFd)>,
            on_error: PathOpenErrorCallback,
        ) {
            self.opened_paths.borrow_mut().push(path.to_vec());
            *self.broker_on_opened.borrow_mut() = Some(on_opened);
            *self.broker_on_error.borrow_mut() = Some(on_error);
        }
    }

    /// The platform subclass. It records the calls, and completes reads and
    /// writes at once unless `stall_io` is set.
    struct FakePlatform {
        calls: Rc<RefCell<Vec<&'static str>>>,
        post_open_result: bool,
        configure_result: bool,
        stall_io: bool,
    }

    impl FakePlatform {
        fn record(&self, call: &'static str) {
            self.calls.borrow_mut().push(call);
        }
    }

    impl SerialIoPlatform for FakePlatform {
        fn flush(&self, _handler: &Rc<SerialIoHandler>, _mode: SerialPortFlushMode) {
            self.record("flush");
        }

        fn drain(&self, _handler: &Rc<SerialIoHandler>) {
            self.record("drain");
        }

        fn get_control_signals(
            &self,
            _handler: &Rc<SerialIoHandler>,
        ) -> Option<SerialPortControlSignals> {
            self.record("get_control_signals");
            None
        }

        fn set_control_signals(
            &self,
            _handler: &Rc<SerialIoHandler>,
            _control_signals: &SerialHostControlSignals,
        ) -> bool {
            self.record("set_control_signals");
            true
        }

        fn get_port_info(&self, _handler: &Rc<SerialIoHandler>) -> Option<SerialConnectionInfo> {
            self.record("get_port_info");
            None
        }

        fn read_impl(&self, handler: &Rc<SerialIoHandler>) {
            self.record("read");
            if !self.stall_io {
                {
                    let mut buffer = handler.pending_read_buffer();
                    for (slot, byte) in buffer.iter_mut().zip([1u8, 2, 3]) {
                        *slot = byte;
                    }
                }
                handler.read_completed(3, SerialReceiveError::NONE);
            }
        }

        fn write_impl(&self, handler: &Rc<SerialIoHandler>) {
            self.record("write");
            if !self.stall_io {
                let length = handler.pending_write_buffer().len();
                handler.write_completed(length as i32, SerialSendError::NONE);
            }
        }

        fn cancel_read_impl(&self, handler: &Rc<SerialIoHandler>) {
            self.record("cancel_read");
            handler.read_completed(0, handler.read_cancel_reason());
        }

        fn cancel_write_impl(&self, handler: &Rc<SerialIoHandler>) {
            self.record("cancel_write");
            handler.write_completed(0, handler.write_cancel_reason());
        }

        fn configure_port_impl(&self, _handler: &Rc<SerialIoHandler>) -> bool {
            self.record("configure");
            self.configure_result
        }

        fn post_open(&self, _handler: &Rc<SerialIoHandler>) -> bool {
            self.record("post_open");
            self.post_open_result
        }

        fn pre_close(&self, _handler: &Rc<SerialIoHandler>) {
            self.record("pre_close");
        }
    }

    struct Harness {
        handler: Rc<SerialIoHandler>,
        calls: Rc<RefCell<Vec<&'static str>>>,
        os: Rc<FakeOs>,
        ui: Rc<QueueRunner>,
        sequence: Rc<QueueRunner>,
    }

    fn harness(flavour: Flavour, os: FakeOs, platform: FakePlatform) -> Harness {
        let calls = platform.calls.clone();
        let os = Rc::new(os);
        let ui = Rc::new(QueueRunner::default());
        let sequence = Rc::new(QueueRunner::default());
        let handler = SerialIoHandler::new(
            FilePath::from_utf8_unsafe("/dev/ttyS0"),
            flavour,
            ui.clone(),
            sequence.clone(),
            os.clone(),
            Box::new(platform),
        );
        Harness {
            handler,
            calls,
            os,
            ui,
            sequence,
        }
    }

    fn platform(post_open_result: bool, configure_result: bool, stall_io: bool) -> FakePlatform {
        FakePlatform {
            calls: Rc::new(RefCell::new(Vec::new())),
            post_open_result,
            configure_result,
            stall_io,
        }
    }

    type ReadResult = Rc<RefCell<Option<(u32, SerialReceiveError, Vec<u8>)>>>;
    type WriteResult = Rc<RefCell<Option<(u32, SerialSendError, Vec<u8>)>>>;

    fn read_slot() -> (ReadResult, ReadCompleteCallback) {
        let slot: ReadResult = Rc::new(RefCell::new(None));
        let writer = slot.clone();
        (
            slot,
            Box::new(move |bytes, error, buffer| {
                *writer.borrow_mut() = Some((bytes, error, buffer));
            }),
        )
    }

    fn write_slot() -> (WriteResult, WriteCompleteCallback) {
        let slot: WriteResult = Rc::new(RefCell::new(None));
        let writer = slot.clone();
        (
            slot,
            Box::new(move |bytes, error, buffer| {
                *writer.borrow_mut() = Some((bytes, error, buffer));
            }),
        )
    }

    fn open_options() -> SerialConnectionOptions {
        SerialConnectionOptions {
            bitrate: 115_200,
            data_bits: SerialDataBits::NONE,
            parity_bit: SerialParityBit::NONE,
            stop_bits: SerialStopBits::NONE,
            cts_flow_control: false,
            has_cts_flow_control: false,
        }
    }

    fn open_slot() -> (Rc<RefCell<Option<bool>>>, OpenCompleteCallback) {
        let slot = Rc::new(RefCell::new(None));
        let writer = slot.clone();
        (
            slot,
            Box::new(move |success| {
                *writer.borrow_mut() = Some(success);
            }),
        )
    }

    #[test]
    fn new_handler_has_the_default_options() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, false),
        );
        let options = h.handler.options();
        assert_eq!(options.bitrate, 9600);
        assert_eq!(options.data_bits, SerialDataBits::EIGHT);
        assert_eq!(options.parity_bit, SerialParityBit::NO_PARITY);
        assert_eq!(options.stop_bits, SerialStopBits::ONE);
        assert!(!options.cts_flow_control);
        assert!(options.has_cts_flow_control);
    }

    #[test]
    fn read_without_an_open_file_completes_as_disconnected() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, false),
        );
        let (slot, callback) = read_slot();
        h.handler.read(vec![0; 4], callback);
        let (bytes, error, buffer) = slot.borrow_mut().take().expect("completed at once");
        assert_eq!((bytes, error), (0, SerialReceiveError::DISCONNECTED));
        assert_eq!(buffer, vec![0; 4]);
        assert!(!h.handler.is_read_pending());
        assert!(h.calls.borrow().is_empty());
        // The pending read held a reference, released on completion.
        assert_eq!(Rc::strong_count(&h.handler), 1);
    }

    #[test]
    fn write_without_an_open_file_completes_as_disconnected() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, false),
        );
        let (slot, callback) = write_slot();
        h.handler.write(vec![7, 8], callback);
        let (bytes, error, buffer) = slot.borrow_mut().take().expect("completed at once");
        assert_eq!((bytes, error), (0, SerialSendError::DISCONNECTED));
        assert_eq!(buffer, vec![7, 8]);
        assert!(!h.handler.is_write_pending());
        assert_eq!(Rc::strong_count(&h.handler), 1);
    }

    #[test]
    fn linux_open_opens_the_file_and_configures_the_port() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, false),
        );
        let (slot, callback) = open_slot();
        h.handler.open(&open_options(), callback);
        assert_eq!(*slot.borrow(), Some(true));
        assert!(h.handler.file().is_some());
        assert_eq!(*h.calls.borrow(), vec!["post_open", "configure"]);
        assert_eq!(*h.os.opened_flags.borrow(), vec![OPEN_FILE_FLAGS]);
        assert_eq!(*h.os.opened_paths.borrow(), vec![b"/dev/ttyS0".to_vec()]);
        // The bit rate is applied, and the unset enums keep their values.
        let options = h.handler.options();
        assert_eq!(options.bitrate, 115_200);
        assert_eq!(options.data_bits, SerialDataBits::EIGHT);
        assert_eq!(options.stop_bits, SerialStopBits::ONE);
    }

    #[test]
    fn failed_open_reports_false_and_keeps_no_file() {
        let os = FakeOs {
            fail_open: true,
            ..FakeOs::default()
        };
        let h = harness(Flavour::Linux, os, platform(true, true, false));
        let (slot, callback) = open_slot();
        h.handler.open(&open_options(), callback);
        assert_eq!(*slot.borrow(), Some(false));
        assert!(h.handler.file().is_none());
        assert!(h.calls.borrow().is_empty());
    }

    #[test]
    fn failed_post_open_closes_the_file_and_reports_false() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(false, true, false),
        );
        let (slot, callback) = open_slot();
        h.handler.open(&open_options(), callback);
        assert_eq!(*slot.borrow(), Some(false));
        // ConfigurePortImpl is not run after a failed PostOpen.
        assert_eq!(*h.calls.borrow(), vec!["post_open", "pre_close"]);
        assert!(h.handler.file().is_none());
        assert_eq!(h.os.closed.get(), 1);
    }

    #[test]
    fn failed_configure_closes_the_file_and_reports_false() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, false, false),
        );
        let (slot, callback) = open_slot();
        h.handler.open(&open_options(), callback);
        assert_eq!(*slot.borrow(), Some(false));
        assert_eq!(
            *h.calls.borrow(),
            vec!["post_open", "configure", "pre_close"]
        );
        assert!(h.handler.file().is_none());
        assert_eq!(h.os.closed.get(), 1);
    }

    #[test]
    fn configure_port_keeps_the_values_that_are_unset() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, false),
        );
        let update = SerialConnectionOptions {
            bitrate: 0,
            data_bits: SerialDataBits::NONE,
            parity_bit: SerialParityBit::ODD,
            stop_bits: SerialStopBits::NONE,
            cts_flow_control: true,
            has_cts_flow_control: true,
        };
        assert!(h.handler.configure_port(&update));
        let options = h.handler.options();
        assert_eq!(options.bitrate, 9600);
        assert_eq!(options.data_bits, SerialDataBits::EIGHT);
        assert_eq!(options.parity_bit, SerialParityBit::ODD);
        assert_eq!(options.stop_bits, SerialStopBits::ONE);
        assert!(options.cts_flow_control);
    }

    #[test]
    fn cancel_read_runs_once_and_keeps_the_first_reason() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, true),
        );
        h.handler.set_file_for_testing(Some(dev_null()));
        let (slot, callback) = read_slot();
        h.handler.read(vec![0; 2], callback);
        assert!(h.handler.is_read_pending());
        assert!(slot.borrow().is_none());

        h.handler.cancel_read(SerialReceiveError::DEVICE_LOST);
        h.handler.cancel_read(SerialReceiveError::BREAK);
        assert_eq!(*h.calls.borrow(), vec!["read", "cancel_read"]);
        assert!(h.handler.read_canceled());
        assert_eq!(
            h.handler.read_cancel_reason(),
            SerialReceiveError::DEVICE_LOST
        );
        let (bytes, error, _) = slot.borrow_mut().take().expect("completed by the cancel");
        assert_eq!((bytes, error), (0, SerialReceiveError::DEVICE_LOST));
    }

    #[test]
    fn close_without_a_file_runs_the_callback_at_once() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, false),
        );
        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        h.handler.close(Box::new(move || flag.set(true)));
        assert!(ran.get());
        assert!(h.calls.borrow().is_empty());
        assert_eq!(h.os.closed.get(), 0);
    }

    #[test]
    fn close_cancels_pending_operations_and_closes_the_file() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, true),
        );
        h.handler.set_file_for_testing(Some(dev_null()));
        let (read, read_callback) = read_slot();
        let (write, write_callback) = write_slot();
        h.handler.read(vec![0; 2], read_callback);
        h.handler.write(vec![5], write_callback);

        let closed = Rc::new(Cell::new(false));
        let flag = closed.clone();
        h.handler.close(Box::new(move || flag.set(true)));

        let (bytes, error, _) = read.borrow_mut().take().expect("read cancelled");
        assert_eq!((bytes, error), (0, SerialReceiveError::DISCONNECTED));
        let (bytes, error, _) = write.borrow_mut().take().expect("write cancelled");
        assert_eq!((bytes, error), (0, SerialSendError::DISCONNECTED));
        assert!(closed.get());
        assert!(h.handler.file().is_none());
        assert_eq!(h.os.closed.get(), 1);
        assert_eq!(h.calls.borrow().last(), Some(&"pre_close"));
    }

    #[test]
    fn negative_byte_count_is_converted_like_the_c_int_to_uint32() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, true),
        );
        h.handler.set_file_for_testing(Some(dev_null()));
        let (slot, callback) = read_slot();
        h.handler.read(vec![0; 1], callback);
        h.handler
            .read_completed(-1, SerialReceiveError::PARITY_ERROR);
        let (bytes, error, _) = slot.borrow_mut().take().expect("completed");
        assert_eq!(bytes, u32::MAX);
        assert_eq!(error, SerialReceiveError::PARITY_ERROR);
    }

    #[test]
    fn read_fills_the_buffer_that_it_is_given_back_with() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, false),
        );
        h.handler.set_file_for_testing(Some(dev_null()));
        let (slot, callback) = read_slot();
        h.handler.read(vec![0; 5], callback);
        let (bytes, error, buffer) = slot.borrow_mut().take().expect("completed");
        assert_eq!((bytes, error), (3, SerialReceiveError::NONE));
        assert_eq!(buffer, vec![1, 2, 3, 0, 0]);
    }

    #[test]
    fn dropping_an_open_handler_closes_the_file_without_pre_close() {
        let h = harness(
            Flavour::Linux,
            FakeOs::default(),
            platform(true, true, false),
        );
        h.handler.set_file_for_testing(Some(dev_null()));
        let os = h.os.clone();
        let calls = h.calls.clone();
        drop(h);
        assert_eq!(os.closed.get(), 1);
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn chromeos_open_asks_the_permission_broker_on_the_ui_thread() {
        let h = harness(
            Flavour::ChromeOs,
            FakeOs::default(),
            platform(true, true, false),
        );
        let (slot, callback) = open_slot();
        h.handler.open(&open_options(), callback);
        // Nothing happens until the UI thread runs its task.
        assert!(h.os.opened_paths.borrow().is_empty());
        h.ui.run_all();
        assert_eq!(*h.os.opened_paths.borrow(), vec![b"/dev/ttyS0".to_vec()]);
        assert!(slot.borrow().is_none());

        let on_opened =
            h.os.broker_on_opened
                .borrow()
                .clone()
                .expect("broker got the callback");
        let fd = OwnedFd::from(dev_null());
        on_opened(fd);
        h.sequence.run_all();
        assert_eq!(*slot.borrow(), Some(true));
        assert!(h.handler.file().is_some());
        assert_eq!(*h.calls.borrow(), vec!["post_open", "configure"]);
    }

    #[test]
    fn chromeos_permission_error_fails_the_open_on_the_sequence() {
        let h = harness(
            Flavour::ChromeOs,
            FakeOs::default(),
            platform(true, true, false),
        );
        let (slot, callback) = open_slot();
        h.handler.open(&open_options(), callback);
        h.ui.run_all();
        let on_error =
            h.os.broker_on_error
                .borrow()
                .clone()
                .expect("broker got the callback");
        on_error("PERMISSION_DENIED", "denied");
        assert!(slot.borrow().is_none());
        h.sequence.run_all();
        assert_eq!(*slot.borrow(), Some(false));
        assert!(h.handler.file().is_none());
        assert!(h.calls.borrow().is_empty());
    }
}
