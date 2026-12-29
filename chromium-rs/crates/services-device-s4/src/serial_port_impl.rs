// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/serial/serial_port_impl.{h,cc}`: the mojo
//! `SerialPort` that a client gets for one open serial port.
//!
//! The port is reference counted. The C++ class deletes itself when its
//! receiver, its watcher or its close callback says so; here it holds a strong
//! reference to itself (`self_ref`), and that reference is cleared in the same
//! places. Everything else refers to the port with a `Weak`, as the C++
//! `WeakPtr`s do.
//!
//! The mojo parts that are not in `chromium-mojom` are traits, which the caller
//! supplies through [`PortRuntime`]:
//! - the watcher, `mojo::SimpleWatcher`, is [`SimpleWatcher`]. A watcher calls
//!   back through an `Rc<dyn Fn(MojoResult)>`, and the port passes it the
//!   result that the C++ callback gets.
//! - the two ends of a data pipe have the two-phase reads and writes of the
//!   C++ code: [`DataPipeReader`] and [`DataPipeWriter`]. The pipes of
//!   `chromium-mojom` are adapted to them by [`ConsumerPipe`] and
//!   [`ProducerPipe`].
//!
//! The serial handler is `SerialIoHandler` from `services-on-device-model-s2`,
//! which is reference counted and runs on one thread.
//!
//! Differences from the C++:
//! - `Open` takes the two optional remotes as `Option`, where the C++ takes a
//!   `mojo::NullRemote()` for the client and a null `PendingRemote` for the
//!   watcher. `None` is that null remote.
//! - The `OpenCallback` gets `None` for the invalid remote of a failed open.
//! - `ReportBadMessage` closes the receiver and releases the port at once. The
//!   C++ closes the pipe as well, and the message is not logged here.
//! - `GetPortInfo` cannot send a null `SerialConnectionInfo`, since the mojom
//!   type is not nullable. If the handler gives none, the port reports a bad
//!   message, and the callback is not run.
//! - The data pipes are read and written in chunks of [`CHUNK_SIZE`] bytes.
//!   `ProducerPipe` keeps what the pipe does not take yet, and writes it on
//!   the next call, so no byte that the serial port read is lost.
//! - `DCHECK`s are `debug_assert!`s. The Windows part of the destructor
//!   (`KeepAliveUntilReadCompletes` and `KeepAliveUntilWriteCompletes`) is not
//!   ported.
//! - `TRACE_EVENT` and `DCHECK_CALLED_ON_VALID_SEQUENCE` are left out.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{
    self, DataPipeConsumer, DataPipeError, DataPipeProducer, PendingRemote, Receiver, Remote,
};
use chromium_mojom::services::device::public::mojom::serial::{
    SerialConnectionInfo, SerialConnectionOptions, SerialHostControlSignals, SerialPort,
    SerialPortClient, SerialPortConnectionWatcher, SerialPortControlSignals, SerialPortFlushMode,
    SerialReceiveError, SerialSendError,
};
use services_on_device_model_s2::serial_io_handler::SerialIoHandler;

/// The size of the chunks that are read from the serial port and written to
/// it. It is also the size of the buffer that a write to the pipe asks for.
pub const CHUNK_SIZE: usize = 4096;

/// `MojoResult`, as the callback of a watcher gets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MojoResult {
    /// `MOJO_RESULT_OK`: the handle is ready.
    Ok,
    /// `MOJO_RESULT_SHOULD_WAIT`: the handle is not ready yet.
    ShouldWait,
    /// `MOJO_RESULT_FAILED_PRECONDITION`: the other end is closed.
    FailedPrecondition,
    /// `MOJO_RESULT_CANCELLED`: the handle is closed.
    Cancelled,
}

impl From<DataPipeError> for MojoResult {
    fn from(error: DataPipeError) -> Self {
        match error {
            DataPipeError::ShouldWait => MojoResult::ShouldWait,
            DataPipeError::Closed => MojoResult::FailedPrecondition,
        }
    }
}

/// The consumer end of a data pipe, with the two-phase reads of
/// `BeginReadData` and `EndReadData`.
pub trait DataPipeReader {
    /// `BeginReadData`: the bytes that can be read now. They stay in the pipe
    /// until `end_read`. `ShouldWait` if there are none, and `Closed` if the
    /// producer is gone and none are left.
    fn begin_read(&self) -> Result<Vec<u8>, DataPipeError>;

    /// `EndReadData(num_bytes_consumed)`: takes the first bytes of the last
    /// `begin_read` out of the pipe.
    fn end_read(&self, num_bytes_consumed: usize);
}

/// The producer end of a data pipe, with the two-phase writes of
/// `BeginWriteData` and `EndWriteData`.
pub trait DataPipeWriter {
    /// `BeginWriteData`: a buffer to write into. `ShouldWait` if the pipe
    /// cannot take more now, and `Closed` if the consumer is gone.
    fn begin_write(&self) -> Result<Vec<u8>, DataPipeError>;

    /// `EndWriteData`: writes `data`, the first bytes of the buffer of the last
    /// `begin_write`.
    fn end_write(&self, data: &[u8]);
}

/// The end of a data pipe that a watcher watches.
pub enum WatchTarget {
    /// The consumer end.
    Reader(Rc<dyn DataPipeReader>),
    /// The producer end.
    Writer(Rc<dyn DataPipeWriter>),
}

/// `mojo::SimpleWatcher` with `ArmingPolicy::MANUAL`.
pub trait SimpleWatcher {
    /// `Watch(handle, SIGNALS_SATISFIED, callback)`. The watcher holds the
    /// target until `cancel`, as the C++ watcher holds the handle.
    fn watch(&self, target: WatchTarget, callback: Rc<dyn Fn(MojoResult)>);

    /// `ArmOrNotify()`. The callback runs once the handle is ready, or at once
    /// if it is. Either way it is not run from within this call.
    fn arm_or_notify(&self);

    /// `Cancel()`. The watcher lets go of its target, and the callback does
    /// not run until the next `watch`.
    fn cancel(&self);
}

/// What the port needs from the mojo runtime.
pub trait PortRuntime {
    /// `mojo::SimpleWatcher(FROM_HERE, MANUAL)`: a watcher that watches
    /// nothing yet.
    fn new_watcher(&self) -> Box<dyn SimpleWatcher>;

    /// The task queue of the thread. The pipes of the receiver and of the
    /// watcher are made on it, and the calls of the receiver run on it.
    fn task_queue(&self) -> TaskQueue;
}

/// The consumer end of a `chromium-mojom` data pipe. It keeps the bytes that
/// were read but not yet ended, so that `begin_read` can return them again.
pub struct ConsumerPipe {
    consumer: DataPipeConsumer,
    staged: RefCell<Vec<u8>>,
}

impl ConsumerPipe {
    /// Wraps `consumer`.
    pub fn new(consumer: DataPipeConsumer) -> Self {
        Self {
            consumer,
            staged: RefCell::new(Vec::new()),
        }
    }
}

impl DataPipeReader for ConsumerPipe {
    fn begin_read(&self) -> Result<Vec<u8>, DataPipeError> {
        let mut staged = self.staged.borrow_mut();
        if staged.is_empty() {
            *staged = self.consumer.read(CHUNK_SIZE)?;
        }
        Ok(staged.clone())
    }

    fn end_read(&self, num_bytes_consumed: usize) {
        let mut staged = self.staged.borrow_mut();
        let consumed = num_bytes_consumed.min(staged.len());
        staged.drain(..consumed);
    }
}

/// The producer end of a `chromium-mojom` data pipe. A write that the pipe
/// does not take in full is kept, and it is written again before the next
/// buffer is given out.
pub struct ProducerPipe {
    producer: DataPipeProducer,
    pending: RefCell<Vec<u8>>,
}

impl ProducerPipe {
    /// Wraps `producer`.
    pub fn new(producer: DataPipeProducer) -> Self {
        Self {
            producer,
            pending: RefCell::new(Vec::new()),
        }
    }

    /// Writes the pending bytes, as far as the pipe takes them.
    fn flush_pending(&self) -> Result<(), DataPipeError> {
        let mut pending = self.pending.borrow_mut();
        while !pending.is_empty() {
            let written = self.producer.write(&pending[..])?;
            if written == 0 {
                break;
            }
            let written = written.min(pending.len());
            pending.drain(..written);
        }
        Ok(())
    }
}

impl DataPipeWriter for ProducerPipe {
    fn begin_write(&self) -> Result<Vec<u8>, DataPipeError> {
        self.flush_pending()?;
        if !self.pending.borrow().is_empty() {
            return Err(DataPipeError::ShouldWait);
        }
        Ok(vec![0; CHUNK_SIZE])
    }

    fn end_write(&self, data: &[u8]) {
        self.pending.borrow_mut().extend_from_slice(data);
        // A failure here is the consumer going away. The data then has
        // nowhere to go, as in the C++ code, and the watcher reports it.
        let _ = self.flush_pending();
    }
}

/// `SerialPortImpl::OpenCallback`. It gets the remote of the new port, or
/// `None` if the port did not open.
pub type OpenCallback = Box<dyn FnOnce(Option<PendingRemote<dyn SerialPort>>)>;

/// A callback that runs once, with no arguments.
type VoidCallback = Box<dyn FnOnce()>;

/// `services/device/serial/serial_port_impl.h`: `SerialPortImpl`.
pub struct SerialPortImpl {
    queue: TaskQueue,
    /// `io_handler_`: the connection to the serial port.
    io_handler: Rc<SerialIoHandler>,
    /// The strong reference of the port to itself. It stands for the C++
    /// `delete this` of the port: it is cleared on close, on a failed open,
    /// and when the receiver or the watcher disconnects.
    self_ref: RefCell<Option<Rc<SerialPortImpl>>>,
    /// `receiver_`. It is `None` until the port has opened.
    receiver: RefCell<Option<Receiver<dyn SerialPort>>>,
    /// `client_`.
    client: Option<Remote<dyn SerialPortClient>>,
    /// `watcher_`: its disconnect ends the port. The port only keeps it: when
    /// the port is dropped, the remote closes the pipe.
    _watcher: Option<Remote<dyn SerialPortConnectionWatcher>>,
    /// `in_stream_`: the pipe that the client writes to the port.
    in_stream: RefCell<Option<Rc<dyn DataPipeReader>>>,
    in_stream_watcher: Box<dyn SimpleWatcher>,
    /// `out_stream_`: the pipe that the client reads from the port.
    out_stream: RefCell<Option<Rc<dyn DataPipeWriter>>>,
    out_stream_watcher: Box<dyn SimpleWatcher>,
    /// `read_flush_callback_`.
    read_flush_callback: RefCell<Option<VoidCallback>>,
    /// `write_flush_callback_`.
    write_flush_callback: RefCell<Option<VoidCallback>>,
    /// `drain_callback_`.
    drain_callback: RefCell<Option<VoidCallback>>,
}

impl SerialPortImpl {
    /// `SerialPortImpl::Open`. The port is kept alive until it closes, or
    /// until its opening fails. `callback` gets the remote of the port.
    pub fn open(
        runtime: Rc<dyn PortRuntime>,
        io_handler: Rc<SerialIoHandler>,
        options: SerialConnectionOptions,
        client: Option<PendingRemote<dyn SerialPortClient>>,
        watcher: Option<PendingRemote<dyn SerialPortConnectionWatcher>>,
        callback: OpenCallback,
    ) {
        let port = Self::create(runtime, io_handler, client, watcher);
        *port.self_ref.borrow_mut() = Some(port.clone());
        port.open_port(&options, callback);
    }

    /// The constructor. The watcher's disconnect ends the port.
    fn create(
        runtime: Rc<dyn PortRuntime>,
        io_handler: Rc<SerialIoHandler>,
        client: Option<PendingRemote<dyn SerialPortClient>>,
        watcher: Option<PendingRemote<dyn SerialPortConnectionWatcher>>,
    ) -> Rc<Self> {
        let queue = runtime.task_queue();
        let in_stream_watcher = runtime.new_watcher();
        let out_stream_watcher = runtime.new_watcher();
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let watcher = watcher.map(|pending| {
                let remote = pending.bind();
                let port = weak.clone();
                remote.set_disconnect_handler(move || release_port(&port));
                remote
            });
            Self {
                queue,
                io_handler,
                self_ref: RefCell::new(None),
                receiver: RefCell::new(None),
                client: client.map(PendingRemote::bind),
                _watcher: watcher,
                in_stream: RefCell::new(None),
                in_stream_watcher,
                out_stream: RefCell::new(None),
                out_stream_watcher,
                read_flush_callback: RefCell::new(None),
                write_flush_callback: RefCell::new(None),
                drain_callback: RefCell::new(None),
            }
        })
    }

    /// `delete this`: drops the strong reference to the port, so that it is
    /// destroyed unless the caller still holds one.
    fn release_self_ref(&self) {
        let taken = self.self_ref.borrow_mut().take();
        drop(taken);
    }

    /// `ReportBadMessage`: closes the receiver, and releases the port as the
    /// disconnect handler of the receiver does.
    fn report_bad_message(&self) {
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);
        self.release_self_ref();
    }

    /// `OpenPort`.
    fn open_port(self: &Rc<Self>, options: &SerialConnectionOptions, callback: OpenCallback) {
        let port = Rc::downgrade(self);
        self.io_handler.open(
            options,
            Box::new(move |success| {
                if let Some(port) = port.upgrade() {
                    port.port_opened(callback, success);
                }
            }),
        );
    }

    /// `PortOpened`: binds the receiver when the open succeeded. The port is
    /// released when it failed.
    fn port_opened(self: &Rc<Self>, callback: OpenCallback, success: bool) {
        let remote = if success {
            let (remote, pending_receiver) = bindings::pipe::<dyn SerialPort>(&self.queue);
            let receiver = pending_receiver.bind(Rc::new(PortTarget(Rc::downgrade(self))));
            let port = Rc::downgrade(self);
            receiver.set_disconnect_handler(move || release_port(&port));
            *self.receiver.borrow_mut() = Some(receiver);
            Some(remote)
        } else {
            None
        };
        callback(remote);
        if !success {
            self.release_self_ref();
        }
    }

    /// `StartWriting`: the client gives the pipe that the port writes from.
    fn start_writing(self: &Rc<Self>, consumer: DataPipeConsumer) {
        if self.in_stream.borrow().is_some() {
            self.report_bad_message();
            return;
        }
        self.in_stream_watcher.cancel();
        let reader: Rc<dyn DataPipeReader> = Rc::new(ConsumerPipe::new(consumer));
        *self.in_stream.borrow_mut() = Some(reader.clone());
        let port = Rc::downgrade(self);
        self.in_stream_watcher.watch(
            WatchTarget::Reader(reader),
            Rc::new(move |result| {
                if let Some(port) = port.upgrade() {
                    port.write_to_port(result);
                }
            }),
        );
        self.in_stream_watcher.arm_or_notify();
    }

    /// `StartReading`: the client gives the pipe that the port reads into.
    fn start_reading(self: &Rc<Self>, producer: DataPipeProducer) {
        if self.out_stream.borrow().is_some() {
            self.report_bad_message();
            return;
        }
        self.out_stream_watcher.cancel();
        let writer: Rc<dyn DataPipeWriter> = Rc::new(ProducerPipe::new(producer));
        *self.out_stream.borrow_mut() = Some(writer.clone());
        let port = Rc::downgrade(self);
        self.out_stream_watcher.watch(
            WatchTarget::Writer(writer),
            Rc::new(move |result| {
                if let Some(port) = port.upgrade() {
                    port.read_from_port_and_write_out(result);
                }
            }),
        );
        self.out_stream_watcher.arm_or_notify();
    }

    /// `Flush`. A receive or transmit flush that has a pending operation waits
    /// for it, because the handler still points into the pipe.
    fn flush(self: &Rc<Self>, mode: SerialPortFlushMode, callback: VoidCallback) {
        match mode {
            SerialPortFlushMode::kReceiveAndTransmit => {}
            SerialPortFlushMode::kReceive => self.io_handler.cancel_read(SerialReceiveError::NONE),
            SerialPortFlushMode::kTransmit => self.io_handler.cancel_write(SerialSendError::NONE),
        }

        self.io_handler.flush(mode);

        match mode {
            SerialPortFlushMode::kReceiveAndTransmit => {}
            SerialPortFlushMode::kReceive => {
                if self.io_handler.is_read_pending() {
                    *self.read_flush_callback.borrow_mut() = Some(callback);
                    return;
                }
                self.out_stream_watcher.cancel();
                let writer = self.out_stream.borrow_mut().take();
                drop(writer);
            }
            SerialPortFlushMode::kTransmit => {
                if self.io_handler.is_write_pending() {
                    *self.write_flush_callback.borrow_mut() = Some(callback);
                    return;
                }
                self.in_stream_watcher.cancel();
                let reader = self.in_stream.borrow_mut().take();
                drop(reader);
            }
        }

        callback();
    }

    /// `Drain`: runs `callback` now if there is no input pipe, or once the
    /// input pipe is closed.
    fn drain(self: &Rc<Self>, callback: VoidCallback) {
        if self.in_stream.borrow().is_none() {
            callback();
            return;
        }
        *self.drain_callback.borrow_mut() = Some(callback);
    }

    /// `GetControlSignals`. `None` is the null signals of a failure.
    fn get_control_signals(&self, callback: Box<dyn FnOnce(Option<SerialPortControlSignals>)>) {
        callback(self.io_handler.get_control_signals());
    }

    /// `SetControlSignals`.
    fn set_control_signals(
        &self,
        signals: SerialHostControlSignals,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        callback(self.io_handler.set_control_signals(&signals));
    }

    /// `ConfigurePort`. The pending read is cancelled, since the options that
    /// it used have changed.
    fn configure_port(&self, options: SerialConnectionOptions, callback: Box<dyn FnOnce(bool)>) {
        callback(self.io_handler.configure_port(&options));
        self.io_handler.cancel_read(SerialReceiveError::NONE);
    }

    /// `GetPortInfo`. The handler gave no info, which the mojom reply cannot
    /// carry: the port reports a bad message, and the callback is dropped.
    fn get_port_info(&self, callback: Box<dyn FnOnce(SerialConnectionInfo)>) {
        match self.io_handler.get_port_info() {
            Some(info) => callback(info),
            None => self.report_bad_message(),
        }
    }

    /// `Close`. With `flush`, the pending data is flushed first. `callback`
    /// runs when the handler has closed the port.
    fn close(self: &Rc<Self>, flush: bool, callback: VoidCallback) {
        if flush {
            self.io_handler
                .flush(SerialPortFlushMode::kReceiveAndTransmit);
        }
        let port = Rc::downgrade(self);
        self.io_handler.close(Box::new(move || {
            if let Some(port) = port.upgrade() {
                port.port_closed(callback);
            }
        }));
    }

    /// `WriteToPort`: a chunk of the input pipe is ready, so it is written to
    /// the serial port.
    fn write_to_port(self: &Rc<Self>, result: MojoResult) {
        let begun = match result {
            MojoResult::Ok => {
                let reader = self.in_stream.borrow().clone();
                let Some(reader) = reader else {
                    debug_assert!(false, "DCHECK(in_stream_)");
                    return;
                };
                reader.begin_read().map_err(MojoResult::from)
            }
            other => Err(other),
        };

        match begun {
            Ok(buffer) => {
                let port = Rc::downgrade(self);
                self.io_handler.write(
                    buffer,
                    Box::new(move |bytes_sent, error, _buffer| {
                        if let Some(port) = port.upgrade() {
                            port.on_write_to_port_completed(bytes_sent, error);
                        }
                    }),
                );
            }
            Err(MojoResult::ShouldWait) => {
                // If there is no data to write, wait for more.
                self.in_stream_watcher.arm_or_notify();
            }
            Err(_) => {
                // The input pipe has been closed.
                self.in_stream_watcher.cancel();
                let reader = self.in_stream.borrow_mut().take();
                drop(reader);
                let drain = self.drain_callback.borrow_mut().take();
                if let Some(drain) = drain {
                    self.io_handler.drain();
                    drain();
                }
            }
        }
    }

    /// `OnWriteToPortCompleted`.
    fn on_write_to_port_completed(self: &Rc<Self>, bytes_sent: u32, error: SerialSendError) {
        let reader = self.in_stream.borrow().clone();
        debug_assert!(reader.is_some(), "DCHECK(in_stream_)");
        if let Some(reader) = reader {
            reader.end_read(bytes_sent as usize);
        }

        if error != SerialSendError::NONE {
            self.in_stream_watcher.cancel();
            let reader = self.in_stream.borrow_mut().take();
            drop(reader);
            if let Some(client) = &self.client {
                client.call(move |client| client.on_send_error(error));
            }
            return;
        }

        self.in_stream_watcher.arm_or_notify();
    }

    /// `ReadFromPortAndWriteOut`: the output pipe has room, so the serial port
    /// is read into it.
    fn read_from_port_and_write_out(self: &Rc<Self>, result: MojoResult) {
        let begun = match result {
            MojoResult::Ok => {
                let writer = self.out_stream.borrow().clone();
                let Some(writer) = writer else {
                    debug_assert!(false, "DCHECK(out_stream_)");
                    return;
                };
                writer.begin_write().map_err(MojoResult::from)
            }
            other => Err(other),
        };

        match begun {
            Ok(buffer) => {
                let port = Rc::downgrade(self);
                self.io_handler.read(
                    buffer,
                    Box::new(move |bytes_read, error, buffer| {
                        if let Some(port) = port.upgrade() {
                            port.write_to_out_stream(bytes_read, error, buffer);
                        }
                    }),
                );
            }
            Err(MojoResult::ShouldWait) => {
                // If there is no space to write, wait for more space.
                self.out_stream_watcher.arm_or_notify();
            }
            Err(_) => {
                // The output pipe has been closed.
                self.out_stream_watcher.cancel();
                let writer = self.out_stream.borrow_mut().take();
                drop(writer);
            }
        }
    }

    /// `WriteToOutStream`: the serial port gave `buffer`, with `bytes_read`
    /// bytes at its start, which go into the output pipe.
    fn write_to_out_stream(
        self: &Rc<Self>,
        bytes_read: u32,
        error: SerialReceiveError,
        buffer: Vec<u8>,
    ) {
        let written = (bytes_read as usize).min(buffer.len());
        let writer = self.out_stream.borrow().clone();
        debug_assert!(writer.is_some(), "DCHECK(out_stream_)");
        if let Some(writer) = writer {
            writer.end_write(&buffer[..written]);
        }

        if error != SerialReceiveError::NONE {
            self.out_stream_watcher.cancel();
            let writer = self.out_stream.borrow_mut().take();
            drop(writer);
            if let Some(client) = &self.client {
                client.call(move |client| client.on_read_error(error));
            }
            let flush = self.read_flush_callback.borrow_mut().take();
            if let Some(flush) = flush {
                flush();
            }
            return;
        }

        let flush = self.read_flush_callback.borrow_mut().take();
        if let Some(flush) = flush {
            flush();
            self.out_stream_watcher.cancel();
            let writer = self.out_stream.borrow_mut().take();
            drop(writer);
            return;
        }

        self.out_stream_watcher.arm_or_notify();
    }

    /// `PortClosed`: runs the callback of `Close`, and releases the port.
    fn port_closed(self: &Rc<Self>, callback: VoidCallback) {
        callback();
        self.release_self_ref();
    }
}

/// Releases the port that `port` refers to, if it still exists.
fn release_port(port: &Weak<SerialPortImpl>) {
    if let Some(port) = port.upgrade() {
        port.release_self_ref();
    }
}

impl Drop for SerialPortImpl {
    /// Cancels the I/O, so that the handler drops its own reference to itself.
    /// The Windows part of the C++ destructor is not ported.
    fn drop(&mut self) {
        self.io_handler.close(Box::new(|| {}));
    }
}

/// The target of the receiver. It holds the port weakly: the receiver is
/// held by the port, so a strong reference here would be a cycle.
struct PortTarget(Weak<SerialPortImpl>);

impl SerialPort for PortTarget {
    fn start_writing(&self, consumer: DataPipeConsumer) {
        if let Some(port) = self.0.upgrade() {
            port.start_writing(consumer);
        }
    }

    fn start_reading(&self, producer: DataPipeProducer) {
        if let Some(port) = self.0.upgrade() {
            port.start_reading(producer);
        }
    }

    fn flush(&self, mode: SerialPortFlushMode, callback: Box<dyn FnOnce()>) {
        if let Some(port) = self.0.upgrade() {
            port.flush(mode, callback);
        }
    }

    fn drain(&self, callback: Box<dyn FnOnce()>) {
        if let Some(port) = self.0.upgrade() {
            port.drain(callback);
        }
    }

    fn get_control_signals(&self, callback: Box<dyn FnOnce(Option<SerialPortControlSignals>)>) {
        if let Some(port) = self.0.upgrade() {
            port.get_control_signals(callback);
        }
    }

    fn set_control_signals(
        &self,
        signals: SerialHostControlSignals,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        if let Some(port) = self.0.upgrade() {
            port.set_control_signals(signals, callback);
        }
    }

    fn configure_port(&self, options: SerialConnectionOptions, callback: Box<dyn FnOnce(bool)>) {
        if let Some(port) = self.0.upgrade() {
            port.configure_port(options, callback);
        }
    }

    fn get_port_info(&self, callback: Box<dyn FnOnce(SerialConnectionInfo)>) {
        if let Some(port) = self.0.upgrade() {
            port.get_port_info(callback);
        }
    }

    fn close(&self, flush: bool, callback: Box<dyn FnOnce()>) {
        if let Some(port) = self.0.upgrade() {
            port.close(flush, callback);
        }
    }
}

#[cfg(test)]
mod fakes;
#[cfg(test)]
mod tests;
