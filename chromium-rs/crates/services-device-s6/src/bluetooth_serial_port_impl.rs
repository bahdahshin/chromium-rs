// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/serial/bluetooth_serial_port_impl.{h,cc}`: the mojo
//! `SerialPort` that a client gets for a serial port over a Bluetooth SPP
//! socket.
//!
//! The port is reference counted. The C++ class deletes itself when its
//! receiver, its watcher, its close callback or a failed open says so; here it
//! holds a strong reference to itself (`self_ref`), and that reference is
//! cleared in the same places. Everything else refers to the port with a
//! `Weak`, as the C++ `WeakPtr`s do.
//!
//! The data pipes and the watchers are the traits of
//! `services_device_s4::serial_port_impl`: [`DataPipeReader`],
//! [`DataPipeWriter`], [`SimpleWatcher`] and [`PortRuntime`]. The
//! `chromium-mojom` pipes are adapted to them by [`ConsumerPipe`] and
//! [`ProducerPipe`].
//!
//! The Bluetooth adapter, device and socket are traits. The socket is
//! `device_bluetooth_s1::bluetooth_socket::BluetoothSocket`. The adapter and
//! the device have only the calls that this class makes: [`BluetoothAdapter`]
//! and [`BluetoothDevice`].
//!
//! Differences from the C++:
//! - The port is always reference counted, so the constructor [`new`] returns
//!   an `Rc`. The C++ constructor is public and returns an object.
//! - `Open` takes the histogram sink as an argument, since the C++ records to
//!   the global UMA histograms. `OpenSocketResult` is recorded as 1 or 0.
//! - `Open` takes its arguments in [`OpenParams`]. The optional remotes are
//!   `Option`: `None` is the `mojo::NullRemote()` of the C++ tests.
//! - `ReportBadMessage` closes the receiver and releases the port at once, as
//!   the C++ disconnect handler does. The message is not logged.
//! - `ReadMore` asks the pipe for [`CHUNK_SIZE`] bytes, not for the space
//!   that the pipe has. The pipe's free space is not visible through
//!   `chromium-mojom`, and [`ProducerPipe`] keeps the bytes that the pipe does
//!   not take yet, so the bytes arrive in order and none is lost. A receive
//!   therefore starts when the pipe has taken everything of the previous one,
//!   even if the pipe is now full: one receive more than the C++ starts. The
//!   tests model the free space with a writer of their own.
//! - A receive that reports more bytes than its buffer holds is clamped to the
//!   buffer's length. A negative count counts as zero.
//! - A `NOTREACHED` error reason (`kIOPending`) is a `debug_assert!`, and it
//!   calls no client method. The C++ stops the process.
//! - `DCHECK`s are `debug_assert!`s. Logging, `DCHECK_CALLED_ON_VALID_SEQUENCE`
//!   and the histogram of the C++ `Open` error are the same as above.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{
    self, DataPipeConsumer, DataPipeError, DataPipeProducer, PendingRemote, Receiver, Remote,
};
use chromium_mojom::services::device::public::mojom::serial::{
    SerialConnectionInfo, SerialConnectionOptions, SerialHostControlSignals, SerialPort,
    SerialPortClient, SerialPortConnectionWatcher, SerialPortControlSignals, SerialPortFlushMode,
    SerialReceiveError, SerialSendError,
};
use device_bluetooth_s1::bluetooth_socket::{BluetoothSocket, ErrorReason};
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use net_base_s4::io_buffer::{IOBuffer, VectorIOBuffer};
use services_device_s4::serial_port_impl::{
    ConsumerPipe, DataPipeReader, DataPipeWriter, MojoResult, PortRuntime, ProducerPipe,
    SimpleWatcher, WatchTarget,
};

/// The size of the chunks that are read from the socket and written to the
/// pipe. It is also the size of the buffer that a write to the pipe asks for.
pub const CHUNK_SIZE: usize = 4096;

/// The name of the histogram of the result of opening the socket.
pub const OPEN_SOCKET_RESULT_HISTOGRAM: &str = "Bluetooth.Serial.OpenSocketResult";

/// The callback of `Open`. It gets the remote of the new port, or `None` if the
/// socket did not connect.
pub type OpenCallback = Box<dyn FnOnce(Option<PendingRemote<dyn SerialPort>>)>;

/// A callback that runs once, with no arguments.
type VoidCallback = Box<dyn FnOnce()>;

/// `device::BluetoothAdapter`, with the one call of this class.
pub trait BluetoothAdapter {
    /// `GetDevice(address)`: the device, or `None` if the adapter has none
    /// with that address.
    fn get_device(&self, address: &str) -> Option<Rc<dyn BluetoothDevice>>;
}

/// `device::BluetoothDevice`, with the one call of this class.
pub trait BluetoothDevice {
    /// `ConnectToService(service_class_id, callback, error_callback)`. The
    /// callback gets the socket, and the error callback the message.
    fn connect_to_service(
        &self,
        service_class_id: &BluetoothUuid,
        callback: Box<dyn FnOnce(Rc<dyn BluetoothSocket>)>,
        error_callback: Box<dyn FnOnce(&str)>,
    );
}

/// The arguments of `BluetoothSerialPortImpl::Open`.
pub struct OpenParams {
    /// `adapter`.
    pub adapter: Rc<dyn BluetoothAdapter>,
    /// `address`: the Bluetooth address of the device.
    pub address: String,
    /// `service_class_id`: the service that the socket connects to.
    pub service_class_id: BluetoothUuid,
    /// `options`.
    pub options: SerialConnectionOptions,
    /// `client`. `None` is the null remote.
    pub client: Option<PendingRemote<dyn SerialPortClient>>,
    /// `watcher`. `None` is the null remote.
    pub watcher: Option<PendingRemote<dyn SerialPortConnectionWatcher>>,
}

/// `device::BluetoothSerialPortImpl`.
pub struct BluetoothSerialPortImpl {
    queue: TaskQueue,
    histograms: Histograms,
    /// `bluetooth_adapter_`.
    bluetooth_adapter: Rc<dyn BluetoothAdapter>,
    /// `address_`.
    address: String,
    /// `receiver_`. It is bound when the socket has connected.
    receiver: RefCell<Option<Receiver<dyn SerialPort>>>,
    /// `watcher_`: its disconnect ends the port. The port only keeps it.
    _watcher: Option<Remote<dyn SerialPortConnectionWatcher>>,
    /// `client_`.
    client: Option<Remote<dyn SerialPortClient>>,
    /// `in_stream_`: the pipe that the client writes to the port.
    in_stream: RefCell<Option<Rc<dyn DataPipeReader>>>,
    in_stream_watcher: Box<dyn SimpleWatcher>,
    /// `out_stream_`: the pipe that the client reads from the port.
    out_stream: RefCell<Option<Rc<dyn DataPipeWriter>>>,
    out_stream_watcher: Box<dyn SimpleWatcher>,
    /// `drain_callback_`.
    drain_callback: RefCell<Option<VoidCallback>>,
    /// `bluetooth_socket_`.
    bluetooth_socket: RefCell<Option<Rc<dyn BluetoothSocket>>>,
    /// `read_pending_`.
    read_pending: Cell<bool>,
    /// `write_pending_`.
    write_pending: Cell<bool>,
    /// `flush_next_write_`.
    flush_next_write: Cell<bool>,
    /// `receive_buffer_size_`.
    receive_buffer_size: Cell<usize>,
    /// `receive_buffer_next_byte_pos_`.
    receive_buffer_next_byte_pos: Cell<usize>,
    /// `receive_buffer_`.
    receive_buffer: RefCell<Option<Rc<dyn IOBuffer>>>,
    /// `options_`.
    options: RefCell<SerialConnectionOptions>,
    /// `open_callback_`: the callback of the connect request in progress.
    open_callback: RefCell<Option<OpenCallback>>,
    /// The strong reference of the port to itself. It stands for the C++
    /// `delete this` of the port: it is cleared on a failed open, when the
    /// socket disconnects, and when the receiver or the watcher disconnects.
    self_ref: RefCell<Option<Rc<BluetoothSerialPortImpl>>>,
}

impl BluetoothSerialPortImpl {
    /// `BluetoothSerialPortImpl::Open`. The port is kept alive until it closes,
    /// or until its opening fails. `callback` gets the remote of the port.
    pub fn open(
        runtime: Rc<dyn PortRuntime>,
        histograms: Histograms,
        params: OpenParams,
        callback: OpenCallback,
    ) {
        let OpenParams {
            adapter,
            address,
            service_class_id,
            options,
            client,
            watcher,
        } = params;
        let port = Self::new(
            runtime, histograms, adapter, &address, options, client, watcher,
        );
        *port.self_ref.borrow_mut() = Some(port.clone());
        port.open_socket(&service_class_id, callback);
    }

    /// The constructor. The watcher's disconnect ends the port.
    pub fn new(
        runtime: Rc<dyn PortRuntime>,
        histograms: Histograms,
        adapter: Rc<dyn BluetoothAdapter>,
        address: &str,
        options: SerialConnectionOptions,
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
                histograms,
                bluetooth_adapter: adapter,
                address: address.to_owned(),
                receiver: RefCell::new(None),
                _watcher: watcher,
                client: client.map(PendingRemote::bind),
                in_stream: RefCell::new(None),
                in_stream_watcher,
                out_stream: RefCell::new(None),
                out_stream_watcher,
                drain_callback: RefCell::new(None),
                bluetooth_socket: RefCell::new(None),
                read_pending: Cell::new(false),
                write_pending: Cell::new(false),
                flush_next_write: Cell::new(false),
                receive_buffer_size: Cell::new(0),
                receive_buffer_next_byte_pos: Cell::new(0),
                receive_buffer: RefCell::new(None),
                options: RefCell::new(options),
                open_callback: RefCell::new(None),
                self_ref: RefCell::new(None),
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

    /// `OpenSocket`: connects to the service of the device.
    fn open_socket(self: &Rc<Self>, service_class_id: &BluetoothUuid, callback: OpenCallback) {
        let device = self.bluetooth_adapter.get_device(&self.address);
        let Some(device) = device else {
            callback(None);
            self.release_self_ref();
            return;
        };

        *self.open_callback.borrow_mut() = Some(callback);
        let connected = Rc::downgrade(self);
        let failed = Rc::downgrade(self);
        device.connect_to_service(
            service_class_id,
            Box::new(move |socket| {
                if let Some(port) = connected.upgrade() {
                    port.on_socket_connected(socket);
                }
            }),
            Box::new(move |message| {
                if let Some(port) = failed.upgrade() {
                    port.on_socket_connected_error(message);
                }
            }),
        );
    }

    /// `OnSocketConnected`: the socket is connected, so the client gets the
    /// remote of the port.
    fn on_socket_connected(self: &Rc<Self>, socket: Rc<dyn BluetoothSocket>) {
        *self.bluetooth_socket.borrow_mut() = Some(socket);
        let (remote, pending_receiver) = bindings::pipe::<dyn SerialPort>(&self.queue);
        let receiver = pending_receiver.bind(Rc::new(PortTarget(Rc::downgrade(self))));
        let port = Rc::downgrade(self);
        receiver.set_disconnect_handler(move || release_port(&port));
        *self.receiver.borrow_mut() = Some(receiver);

        let callback = self.open_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(Some(remote));
        }
        self.histograms.record(OPEN_SOCKET_RESULT_HISTOGRAM, 1);
    }

    /// `OnSocketConnectedError`: the client gets no remote, and the port is
    /// released.
    fn on_socket_connected_error(self: &Rc<Self>, _message: &str) {
        let callback = self.open_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(None);
        }
        self.histograms.record(OPEN_SOCKET_RESULT_HISTOGRAM, 0);
        self.release_self_ref();
    }

    /// `StartWriting`: the client gives the pipe that the port writes to the
    /// socket from.
    fn start_writing(self: &Rc<Self>, consumer: DataPipeConsumer) {
        if self.in_stream.borrow().is_some() {
            self.report_bad_message();
            return;
        }
        if self.bluetooth_socket.borrow().is_none() {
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
                    port.write_to_socket(result);
                }
            }),
        );
        if !self.write_pending.get() {
            self.in_stream_watcher.arm_or_notify();
        }
    }

    /// `StartReading`: the client gives the pipe that the port reads from the
    /// socket into.
    fn start_reading(self: &Rc<Self>, producer: DataPipeProducer) {
        if self.out_stream.borrow().is_some() {
            self.report_bad_message();
            return;
        }
        if self.bluetooth_socket.borrow().is_none() {
            self.report_bad_message();
            return;
        }

        self.out_stream_watcher.cancel();
        let writer: Rc<dyn DataPipeWriter> = output_writer(producer);
        *self.out_stream.borrow_mut() = Some(writer.clone());
        let port = Rc::downgrade(self);
        self.out_stream_watcher.watch(
            WatchTarget::Writer(writer),
            Rc::new(move |result| {
                if let Some(port) = port.upgrade() {
                    port.read_from_socket_and_write_out(result);
                }
            }),
        );
        if !self.read_pending.get() {
            self.out_stream_watcher.arm_or_notify();
        }
    }

    /// `ReadFromSocketAndWriteOut`: the output pipe is ready, so a receive
    /// starts if none is in flight.
    fn read_from_socket_and_write_out(self: &Rc<Self>, result: MojoResult) {
        match result {
            MojoResult::Ok => {
                // Ignore duplicate ready notifications while a socket receive
                // is already in flight.
                if self.read_pending.get() {
                    return;
                }
                self.read_more();
            }
            MojoResult::ShouldWait => {
                // If there is no space to write, wait for more space.
                self.out_stream_watcher.arm_or_notify();
            }
            MojoResult::FailedPrecondition | MojoResult::Cancelled => {
                // The output pipe has been closed.
                self.out_stream_watcher.cancel();
                let writer = self.out_stream.borrow_mut().take();
                drop(writer);
            }
        }
    }

    /// `ResetReceiveBuffer`.
    fn reset_receive_buffer(&self) {
        self.receive_buffer_size.set(0);
        self.receive_buffer_next_byte_pos.set(0);
        let buffer = self.receive_buffer.borrow_mut().take();
        drop(buffer);
    }

    /// `ReadMore`: copies what the socket received into the output pipe, or
    /// starts the next receive.
    fn read_more(self: &Rc<Self>) {
        let writer = self.out_stream.borrow().clone();
        let Some(writer) = writer else {
            debug_assert!(false, "DCHECK(out_stream_)");
            return;
        };
        let buffer_len = match writer.begin_write() {
            Ok(buffer) => buffer.len(),
            Err(DataPipeError::ShouldWait) => {
                self.out_stream_watcher.arm_or_notify();
                return;
            }
            Err(DataPipeError::Closed) => {
                drop(writer);
                self.out_stream_watcher.cancel();
                let writer = self.out_stream.borrow_mut().take();
                drop(writer);
                self.reset_receive_buffer();
                return;
            }
        };

        let socket = self.bluetooth_socket.borrow().clone();
        let Some(socket) = socket else {
            drop(writer);
            self.report_bad_message();
            return;
        };

        let staged = self.receive_buffer.borrow().clone();
        if let Some(staged) = staged {
            // Copy what the pipe takes of the received bytes. The rest stays
            // in the receive buffer, or in the pipe's staging.
            let next = self.receive_buffer_next_byte_pos.get();
            let remaining = self.receive_buffer_size.get().saturating_sub(next);
            let bytes_to_copy = remaining.min(buffer_len);
            let data = staged
                .span()
                .get(next..next.saturating_add(bytes_to_copy))
                .unwrap_or(&[]);
            writer.end_write(data);
            if bytes_to_copy == remaining {
                // Copied the last byte.
                self.reset_receive_buffer();
            } else {
                self.receive_buffer_next_byte_pos
                    .set(next.saturating_add(bytes_to_copy));
            }
            drop(writer);
            self.out_stream_watcher.arm_or_notify();
            return;
        }

        // End the two-phase write before the asynchronous receive starts.
        writer.end_write(&[]);
        drop(writer);

        self.read_pending.set(true);
        let size = i32::try_from(buffer_len).unwrap_or(i32::MAX);
        let received = Rc::downgrade(self);
        let failed = Rc::downgrade(self);
        socket.receive(
            size,
            Box::new(move |num_bytes_received, receive_buffer| {
                if let Some(port) = received.upgrade() {
                    port.on_bluetooth_socket_receive(num_bytes_received, receive_buffer);
                }
            }),
            Box::new(move |error_reason, error_message| {
                if let Some(port) = failed.upgrade() {
                    port.on_bluetooth_socket_receive_error(error_reason, error_message);
                }
            }),
        );
    }

    /// `OnBluetoothSocketReceive`: the socket has data. It is kept in the
    /// receive buffer, and `ReadMore` writes it to the output pipe.
    fn on_bluetooth_socket_receive(
        self: &Rc<Self>,
        num_bytes_received: i32,
        receive_buffer: Rc<dyn IOBuffer>,
    ) {
        self.read_pending.set(false);
        if self.out_stream.borrow().is_none() {
            return;
        }

        debug_assert!(num_bytes_received > 0, "DCHECK_GT(num_bytes_received, 0)");
        debug_assert!(self.receive_buffer.borrow().is_none());
        // A buffer shorter than the count it reports is clamped to its length.
        let size = usize::try_from(num_bytes_received)
            .unwrap_or(0)
            .min(receive_buffer.span().len());
        self.receive_buffer_size.set(size);
        self.receive_buffer_next_byte_pos.set(0);
        *self.receive_buffer.borrow_mut() = Some(receive_buffer);
        self.read_more();
    }

    /// `OnBluetoothSocketReceiveError`: the receive failed, so the output pipe
    /// is closed, and the client hears why.
    fn on_bluetooth_socket_receive_error(&self, error_reason: ErrorReason, _error_message: &str) {
        self.read_pending.set(false);
        if self.out_stream.borrow().is_none() {
            return;
        }

        debug_assert!(error_reason != ErrorReason::IoPending, "NOTREACHED");
        let error = match error_reason {
            ErrorReason::Disconnected => Some(SerialReceiveError::DISCONNECTED),
            ErrorReason::SystemError => Some(SerialReceiveError::SYSTEM_ERROR),
            ErrorReason::IoPending => None,
        };
        if let (Some(client), Some(error)) = (&self.client, error) {
            client.call(move |client| client.on_read_error(error));
        }

        self.out_stream_watcher.cancel();
        let writer = self.out_stream.borrow_mut().take();
        drop(writer);
        self.reset_receive_buffer();
    }

    /// `WriteToSocket`: the input pipe is ready, so a send starts if none is in
    /// flight.
    fn write_to_socket(self: &Rc<Self>, result: MojoResult) {
        match result {
            MojoResult::Ok => {
                // Ignore duplicate ready notifications while a socket send is
                // already in flight.
                if self.write_pending.get() {
                    return;
                }
                self.write_more();
            }
            MojoResult::ShouldWait => {
                // If there is no data to write, wait for more.
                self.in_stream_watcher.arm_or_notify();
            }
            MojoResult::FailedPrecondition | MojoResult::Cancelled => {
                // The input pipe has been closed.
                self.in_stream_watcher.cancel();
                let reader = self.in_stream.borrow_mut().take();
                drop(reader);
                self.run_drain();
            }
        }
    }

    /// Runs the callback of `Drain`, if there is one.
    fn run_drain(&self) {
        let drain = self.drain_callback.borrow_mut().take();
        if let Some(drain) = drain {
            drain();
        }
    }

    /// `WriteMore`: the next chunk of the input pipe goes to the socket. The
    /// pipe's read ends when the send completes.
    fn write_more(self: &Rc<Self>) {
        let reader = self.in_stream.borrow().clone();
        let Some(reader) = reader else {
            debug_assert!(false, "DCHECK(in_stream_)");
            return;
        };
        let buffer = match reader.begin_read() {
            Ok(buffer) => buffer,
            Err(DataPipeError::ShouldWait) => {
                self.in_stream_watcher.arm_or_notify();
                return;
            }
            Err(DataPipeError::Closed) => {
                drop(reader);
                self.in_stream_watcher.cancel();
                let reader = self.in_stream.borrow_mut().take();
                drop(reader);
                self.run_drain();
                return;
            }
        };

        let socket = self.bluetooth_socket.borrow().clone();
        let Some(socket) = socket else {
            drop(reader);
            self.report_bad_message();
            return;
        };

        self.write_pending.set(true);
        // The bytes are copied, since the pipe may be closed before the send
        // completes.
        let size = i32::try_from(buffer.len()).unwrap_or(i32::MAX);
        let io_buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(buffer));
        drop(reader);
        let sent = Rc::downgrade(self);
        let failed = Rc::downgrade(self);
        socket.send(
            io_buffer,
            size,
            Box::new(move |num_bytes_sent| {
                if let Some(port) = sent.upgrade() {
                    port.on_bluetooth_socket_send(num_bytes_sent);
                }
            }),
            Box::new(move |error_message| {
                if let Some(port) = failed.upgrade() {
                    port.on_bluetooth_socket_send_error(error_message);
                }
            }),
        );
    }

    /// `OnBluetoothSocketSend`: the socket sent `num_bytes_sent` bytes, which
    /// are taken out of the input pipe, and the next chunk is written.
    fn on_bluetooth_socket_send(self: &Rc<Self>, num_bytes_sent: i32) {
        debug_assert!(num_bytes_sent >= 0, "DCHECK_GE(num_bytes_sent, 0)");
        self.write_pending.set(false);

        if !self.flush_next_write.get() {
            let reader = self.in_stream.borrow().clone();
            debug_assert!(reader.is_some(), "DCHECK(in_stream_)");
            if let Some(reader) = reader {
                reader.end_read(usize::try_from(num_bytes_sent).unwrap_or(0));
            }
        }
        self.flush_next_write.set(false);

        // If the input pipe is valid, StartWriting has been called.
        if self.in_stream.borrow().is_some() {
            self.write_more();
        }
    }

    /// `OnBluetoothSocketSendError`: the send failed, so the input pipe is
    /// closed, and the client hears about it.
    fn on_bluetooth_socket_send_error(&self, _error_message: &str) {
        self.write_pending.set(false);
        self.flush_next_write.set(false);

        if self.in_stream.borrow().is_some() {
            if let Some(client) = &self.client {
                client.call(|client| client.on_send_error(SerialSendError::SYSTEM_ERROR));
            }

            let reader = self.in_stream.borrow().clone();
            if let Some(reader) = reader {
                reader.end_read(0);
            }
            self.in_stream_watcher.cancel();
            let reader = self.in_stream.borrow_mut().take();
            drop(reader);
        }
    }

    /// `OnSocketDisconnected`: the close callback runs, and the port is
    /// released.
    fn on_socket_disconnected(self: &Rc<Self>, callback: VoidCallback) {
        callback();
        // Avoid calling Disconnect() twice.
        let socket = self.bluetooth_socket.borrow_mut().take();
        drop(socket);
        self.release_self_ref();
    }

    /// `Flush`. A transmit flush with a send in flight leaves the send to end
    /// the read, and the pipe is closed.
    fn flush(&self, mode: SerialPortFlushMode, callback: VoidCallback) {
        match mode {
            SerialPortFlushMode::kReceiveAndTransmit => {
                // Do nothing. This case exists to support the chrome.serial.flush()
                // method and is not used by the Web Serial API.
            }
            SerialPortFlushMode::kReceive => {
                self.out_stream_watcher.cancel();
                let writer = self.out_stream.borrow_mut().take();
                drop(writer);
                self.reset_receive_buffer();
            }
            SerialPortFlushMode::kTransmit => {
                if self.write_pending.get() {
                    self.flush_next_write.set(true);
                    let reader = self.in_stream.borrow().clone();
                    if let Some(reader) = reader {
                        reader.end_read(0);
                    }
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
    fn drain(&self, callback: VoidCallback) {
        if self.in_stream.borrow().is_none() {
            callback();
            return;
        }
        // A callback that is replaced is dropped after the borrow ends.
        let replaced = self.drain_callback.borrow_mut().replace(callback);
        drop(replaced);
    }

    /// `GetControlSignals`. The port has no control signals, so they are all
    /// clear.
    fn get_control_signals(&self, callback: Box<dyn FnOnce(SerialPortControlSignals)>) {
        callback(SerialPortControlSignals::default());
    }

    /// `SetControlSignals`. It always succeeds, as the C++ port does.
    fn set_control_signals(
        &self,
        _signals: SerialHostControlSignals,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        callback(true);
    }

    /// `ConfigurePort`: the new options are kept, and it succeeds.
    fn configure_port(&self, options: SerialConnectionOptions, callback: Box<dyn FnOnce(bool)>) {
        *self.options.borrow_mut() = options;
        callback(true);
    }

    /// `GetPortInfo`: the connection info is the options.
    fn get_port_info(&self, callback: Box<dyn FnOnce(SerialConnectionInfo)>) {
        let info = {
            let options = self.options.borrow();
            SerialConnectionInfo {
                bitrate: options.bitrate,
                data_bits: options.data_bits,
                parity_bit: options.parity_bit,
                stop_bits: options.stop_bits,
                cts_flow_control: options.cts_flow_control,
            }
        };
        callback(info);
    }

    /// `Close`. The flush is not needed: disconnecting the socket is the flush,
    /// since there are no hardware buffers. `callback` runs once the socket has
    /// disconnected.
    fn close(self: &Rc<Self>, _flush: bool, callback: VoidCallback) {
        let socket = self.bluetooth_socket.borrow().clone();
        let Some(socket) = socket else {
            debug_assert!(false, "DCHECK(bluetooth_socket_)");
            self.report_bad_message();
            return;
        };
        let port = Rc::downgrade(self);
        socket.disconnect(Box::new(move || {
            if let Some(port) = port.upgrade() {
                port.on_socket_disconnected(callback);
            }
        }));
    }
}

/// The writer of an output pipe: the adapter of the `chromium-mojom` producer.
#[cfg(not(test))]
fn output_writer(producer: DataPipeProducer) -> Rc<dyn DataPipeWriter> {
    Rc::new(ProducerPipe::new(producer))
}

/// A function that makes the writer of an output pipe, for a test.
#[cfg(test)]
type OutputWriterHook = Rc<dyn Fn(DataPipeProducer) -> Rc<dyn DataPipeWriter>>;

#[cfg(test)]
thread_local! {
    /// The test hook of [`output_writer`]. The tests set it to model the free
    /// space of a pipe, which `chromium-mojom` does not report. `None` is the
    /// adapter of the port.
    static OUTPUT_WRITER_HOOK: RefCell<Option<OutputWriterHook>> = const { RefCell::new(None) };
}

/// The writer of an output pipe: the test hook if there is one, else the
/// adapter of the `chromium-mojom` producer.
#[cfg(test)]
fn output_writer(producer: DataPipeProducer) -> Rc<dyn DataPipeWriter> {
    let hook = OUTPUT_WRITER_HOOK.with(|hook| hook.borrow().clone());
    match hook {
        Some(make) => make(producer),
        None => Rc::new(ProducerPipe::new(producer)),
    }
}

/// Releases the port that `port` refers to, if it still exists.
fn release_port(port: &Weak<BluetoothSerialPortImpl>) {
    if let Some(port) = port.upgrade() {
        port.release_self_ref();
    }
}

impl Drop for BluetoothSerialPortImpl {
    /// The C++ destructor: a pending open callback gets the null remote, and the
    /// socket is disconnected.
    fn drop(&mut self) {
        if let Some(callback) = self.open_callback.get_mut().take() {
            callback(None);
        }
        if let Some(socket) = self.bluetooth_socket.get_mut().take() {
            socket.disconnect(Box::new(|| {}));
        }
    }
}

/// The target of the receiver. It holds the port weakly: the receiver is held
/// by the port, so a strong reference here would be a cycle.
struct PortTarget(Weak<BluetoothSerialPortImpl>);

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
            port.get_control_signals(Box::new(move |signals| callback(Some(signals))));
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
