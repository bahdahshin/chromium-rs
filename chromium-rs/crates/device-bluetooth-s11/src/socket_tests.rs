// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `device/bluetooth/socket_unittest.cc`. The fixture replaces the
//! Mojo watchers with a fake that runs a callback when the test calls `pump`,
//! where the C++ test runs a `RunLoop`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_mojom::bindings::{data_pipe, DataPipeConsumer, DataPipeError, DataPipeProducer};
use device_bluetooth_s1::bluetooth_socket::{
    AcceptCompletionCallback, BluetoothSocket, ErrorCompletionCallback, ErrorReason,
    ReceiveCompletionCallback, ReceiveErrorCompletionCallback, SendCompletionCallback,
};
use net_base_s4::io_buffer::{IOBuffer, StringIOBuffer};

use crate::socket::{PipeResult, ReceiveStream, SendStream, Socket};

/// The capacity of each test pipe, and the size that `begin_write_data` offers.
const PIPE_SIZE: usize = 4096;

/// The arguments of one `Receive()` call.
type ReceiveArgs = (
    i32,
    ReceiveCompletionCallback,
    ReceiveErrorCompletionCallback,
);
/// The arguments of one `Send()` call.
type SendArgs = (
    Rc<dyn IOBuffer>,
    i32,
    SendCompletionCallback,
    ErrorCompletionCallback,
);
/// A watcher callback, shared so that it can run without a borrow of its cell.
type WatchCallback = Rc<dyn Fn(PipeResult)>;

/// `device::FakeBluetoothSocket`: keeps one outstanding call of each kind.
#[derive(Default)]
struct FakeBluetoothSocket {
    called_disconnect: Cell<bool>,
    receive_args: RefCell<Option<ReceiveArgs>>,
    send_args: RefCell<Option<SendArgs>>,
    accept_args: RefCell<Option<(AcceptCompletionCallback, ErrorCompletionCallback)>>,
}

impl BluetoothSocket for FakeBluetoothSocket {
    fn disconnect(&self, success_callback: Box<dyn FnOnce()>) {
        self.called_disconnect.set(true);
        success_callback();
    }

    fn receive(
        &self,
        buffer_size: i32,
        success_callback: ReceiveCompletionCallback,
        error_callback: ReceiveErrorCompletionCallback,
    ) {
        assert!(self.receive_args.borrow().is_none());
        *self.receive_args.borrow_mut() = Some((buffer_size, success_callback, error_callback));
    }

    fn send(
        &self,
        buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        success_callback: SendCompletionCallback,
        error_callback: ErrorCompletionCallback,
    ) {
        assert!(self.send_args.borrow().is_none());
        *self.send_args.borrow_mut() =
            Some((buffer, buffer_size, success_callback, error_callback));
    }

    fn accept(
        &self,
        success_callback: AcceptCompletionCallback,
        error_callback: ErrorCompletionCallback,
    ) {
        assert!(self.accept_args.borrow().is_none());
        *self.accept_args.borrow_mut() = Some((success_callback, error_callback));
    }
}

/// A watcher: the callback and whether it is armed.
#[derive(Default)]
struct Watch {
    callback: RefCell<Option<WatchCallback>>,
    armed: Cell<bool>,
}

/// The producer end of the receive pipe. It is released by `release`, as
/// `ScopedDataPipeProducerHandle::reset` does.
struct ReceiveEnd {
    producer: RefCell<Option<DataPipeProducer>>,
    watch: Watch,
}

impl ReceiveEnd {
    /// Runs the callback if it is armed and the pipe is writable or closed.
    fn pump(&self) {
        if !self.watch.armed.get() {
            return;
        }
        let result = match self.producer.borrow().as_ref() {
            Some(producer) if !producer.peer_closed() => PipeResult::Ok,
            _ => PipeResult::Failed,
        };
        self.watch.armed.set(false);
        let callback = self.watch.callback.borrow().clone();
        if let Some(callback) = callback {
            callback(result);
        }
    }
}

impl ReceiveStream for Rc<ReceiveEnd> {
    fn watch_writable(&self, callback: Box<dyn Fn(PipeResult)>) {
        *self.watch.callback.borrow_mut() = Some(Rc::from(callback));
    }

    fn arm_or_notify(&self) {
        self.watch.armed.set(true);
    }

    fn release(&self) {
        self.watch.armed.set(false);
        *self.watch.callback.borrow_mut() = None;
        let producer = self.producer.borrow_mut().take();
        drop(producer);
    }

    fn begin_write_data(&self) -> Result<usize, PipeResult> {
        match self.producer.borrow().as_ref() {
            Some(producer) if !producer.peer_closed() => Ok(PIPE_SIZE),
            _ => Err(PipeResult::Failed),
        }
    }

    fn end_write_data(&self, data: &[u8]) {
        if let Some(producer) = self.producer.borrow().as_ref() {
            if !data.is_empty() {
                let _ = producer.write(data);
            }
        }
    }
}

/// The consumer end of the send pipe. Bytes are read into `pending` when they
/// are first seen, so that `end_read_data` can consume only what was sent.
struct SendEnd {
    consumer: RefCell<Option<DataPipeConsumer>>,
    pending: RefCell<Vec<u8>>,
    watch: Watch,
}

impl SendEnd {
    /// Reads from the pipe into `pending`, if it is empty.
    fn read_into_pending(&self) -> PipeResult {
        if !self.pending.borrow().is_empty() {
            return PipeResult::Ok;
        }
        let read = match self.consumer.borrow().as_ref() {
            Some(consumer) => consumer.read(PIPE_SIZE),
            None => return PipeResult::Failed,
        };
        match read {
            Ok(bytes) => {
                self.pending.borrow_mut().extend(bytes);
                PipeResult::Ok
            }
            Err(DataPipeError::ShouldWait) => PipeResult::ShouldWait,
            Err(DataPipeError::Closed) => PipeResult::Failed,
        }
    }

    /// Runs the callback if it is armed and the pipe has data or is closed.
    fn pump(&self) {
        if !self.watch.armed.get() {
            return;
        }
        let result = self.read_into_pending();
        if result == PipeResult::ShouldWait {
            return;
        }
        self.watch.armed.set(false);
        let callback = self.watch.callback.borrow().clone();
        if let Some(callback) = callback {
            callback(result);
        }
    }
}

impl SendStream for Rc<SendEnd> {
    fn watch_readable(&self, callback: Box<dyn Fn(PipeResult)>) {
        *self.watch.callback.borrow_mut() = Some(Rc::from(callback));
    }

    fn arm_or_notify(&self) {
        self.watch.armed.set(true);
    }

    fn release(&self) {
        self.watch.armed.set(false);
        *self.watch.callback.borrow_mut() = None;
        self.pending.borrow_mut().clear();
        let consumer = self.consumer.borrow_mut().take();
        drop(consumer);
    }

    fn begin_read_data(&self) -> Result<Vec<u8>, PipeResult> {
        match self.read_into_pending() {
            PipeResult::Ok => Ok(self.pending.borrow().clone()),
            other => Err(other),
        }
    }

    fn end_read_data(&self, num_bytes: u32) {
        let count = usize::try_from(num_bytes).unwrap_or(usize::MAX);
        let mut pending = self.pending.borrow_mut();
        let count = count.min(pending.len());
        pending.drain(..count);
    }
}

/// The test fixture, `SocketTest`. The test holds the other ends of both
/// pipes.
struct Fixture {
    fake: Rc<FakeBluetoothSocket>,
    /// The consumer of the receive pipe: the bytes the socket received.
    receive_stream: DataPipeConsumer,
    /// The producer of the send pipe: the bytes to send. Taken by the test
    /// that closes it.
    send_stream: Option<DataPipeProducer>,
    receive_end: Rc<ReceiveEnd>,
    send_end: Rc<SendEnd>,
    socket: Option<Rc<Socket>>,
}

impl Fixture {
    fn new() -> Self {
        let (receive_producer, receive_consumer) = data_pipe(PIPE_SIZE);
        let (send_producer, send_consumer) = data_pipe(PIPE_SIZE);
        let receive_end = Rc::new(ReceiveEnd {
            producer: RefCell::new(Some(receive_producer)),
            watch: Watch::default(),
        });
        let send_end = Rc::new(SendEnd {
            consumer: RefCell::new(Some(send_consumer)),
            pending: RefCell::new(Vec::new()),
            watch: Watch::default(),
        });
        let fake = Rc::new(FakeBluetoothSocket::default());
        let socket = Socket::new(
            fake.clone(),
            Box::new(receive_end.clone()),
            Box::new(send_end.clone()),
        );
        Self {
            fake,
            receive_stream: receive_consumer,
            send_stream: Some(send_producer),
            receive_end,
            send_end,
            socket: Some(socket),
        }
    }

    /// The C++ `RunLoop().RunUntilIdle()`: runs the armed watchers.
    fn pump(&self) {
        for _ in 0..4 {
            self.receive_end.pump();
            self.send_end.pump();
        }
    }

    fn send_stream(&self) -> &DataPipeProducer {
        self.send_stream.as_ref().expect("send pipe is open")
    }

    fn verify_receive_and_read(&self, message: &str, success: bool) {
        assert!(!self.receive_stream.peer_closed());

        // The socket has one outstanding Receive() call.
        let receive_args = self.fake.receive_args.borrow_mut().take();
        let (max_buffer_size, success_callback, error_callback) =
            receive_args.expect("Receive() should be pending");
        assert!(max_buffer_size > 0);
        let buffer_size = usize::try_from(max_buffer_size).unwrap_or(0);

        // Nothing has been received yet.
        assert_eq!(
            self.receive_stream.read(buffer_size),
            Err(DataPipeError::ShouldWait)
        );

        if success {
            let io_buffer: Rc<dyn IOBuffer> =
                Rc::new(StringIOBuffer::new(message.as_bytes().to_vec()));
            success_callback(i32::try_from(message.len()).unwrap_or(i32::MAX), io_buffer);
            assert_eq!(
                self.receive_stream.read(buffer_size),
                Ok(message.as_bytes().to_vec())
            );
        } else {
            error_callback(ErrorReason::SystemError, "Error");
        }
        self.pump();

        // Receive() is called again only after a success.
        assert_eq!(success, self.fake.receive_args.borrow().is_some());
        assert_eq!(success, !self.receive_stream.peer_closed());
    }

    fn write_and_verify_send(&self, message: &str, success: bool) {
        assert!(!self.send_stream().peer_closed());

        // Nothing has been sent yet.
        assert!(self.fake.send_args.borrow().is_none());

        assert_eq!(
            self.send_stream().write(message.as_bytes()),
            Ok(message.len())
        );
        self.pump();

        let send_args = self.fake.send_args.borrow_mut().take();
        let (buffer, buffer_size, success_callback, error_callback) =
            send_args.expect("Send() should be pending");
        assert_eq!(usize::try_from(buffer_size).ok(), Some(message.len()));
        assert_eq!(buffer.span(), message.as_bytes());

        if success {
            success_callback(i32::try_from(message.len()).unwrap_or(i32::MAX));
        } else {
            error_callback("Error");
        }

        assert!(self.fake.send_args.borrow().is_none());
        assert_eq!(success, !self.send_stream().peer_closed());
    }
}

#[test]
fn test_on_destroy_calls_close() {
    let mut fixture = Fixture::new();
    // Dropping the socket disconnects its BluetoothSocket.
    fixture.socket.take();
    assert!(fixture.fake.called_disconnect.get());
}

#[test]
fn test_disconnect() {
    let fixture = Fixture::new();
    let socket = fixture.socket.as_ref().expect("socket");
    socket.disconnect(Box::new(|| {}));
    assert!(fixture.fake.called_disconnect.get());
}

#[test]
fn test_receive_success() {
    let fixture = Fixture::new();
    fixture.verify_receive_and_read("received_message", true);
}

#[test]
fn test_receive_error() {
    let fixture = Fixture::new();
    fixture.verify_receive_and_read("received_message", false);
}

#[test]
fn test_send_success() {
    let fixture = Fixture::new();
    fixture.write_and_verify_send("sent_message", true);
}

#[test]
fn test_send_error() {
    let fixture = Fixture::new();
    fixture.write_and_verify_send("sent_message", false);
}

#[test]
fn test_receive_and_send_multiple() {
    let fixture = Fixture::new();
    fixture.verify_receive_and_read("message_1", true);
    fixture.verify_receive_and_read("message_2", true);
    fixture.write_and_verify_send("message_3", true);
    fixture.write_and_verify_send("message_4", true);
    fixture.verify_receive_and_read("message_5", true);
    fixture.write_and_verify_send("message_6", true);
}

#[test]
fn test_send_closed_during_send() {
    let mut fixture = Fixture::new();
    assert!(!fixture.send_stream().peer_closed());
    assert!(fixture.fake.send_args.borrow().is_none());

    let message = "test_message";
    assert_eq!(
        fixture.send_stream().write(message.as_bytes()),
        Ok(message.len())
    );
    fixture.pump();
    let send_args = fixture.fake.send_args.borrow_mut().take();
    let (_, _, success_callback, _) = send_args.expect("Send() should be pending");

    // The test end of the send pipe closes while the send is in flight.
    fixture.send_stream.take();
    fixture.pump();

    // The send completes. The socket sees that the pipe is closed and stops.
    success_callback(i32::try_from(message.len()).unwrap_or(i32::MAX));
    fixture.pump();
    assert!(fixture.send_end.consumer.borrow().is_none());
}

/// A `BluetoothSocket` whose `Receive()` fails before it returns. The C++
/// callbacks are bound to a `WeakPtr` that is valid at once, so the error
/// still reaches the socket while it is being constructed.
struct SynchronousErrorSocket;

impl BluetoothSocket for SynchronousErrorSocket {
    fn disconnect(&self, success_callback: Box<dyn FnOnce()>) {
        success_callback();
    }

    fn receive(
        &self,
        _buffer_size: i32,
        _success_callback: ReceiveCompletionCallback,
        error_callback: ReceiveErrorCompletionCallback,
    ) {
        error_callback(ErrorReason::SystemError, "Error");
    }

    fn send(
        &self,
        _buffer: Rc<dyn IOBuffer>,
        _buffer_size: i32,
        _success_callback: SendCompletionCallback,
        _error_callback: ErrorCompletionCallback,
    ) {
    }

    fn accept(
        &self,
        _success_callback: AcceptCompletionCallback,
        _error_callback: ErrorCompletionCallback,
    ) {
    }
}

#[test]
fn test_receive_error_during_construction_shuts_down_receive() {
    let (receive_producer, receive_consumer) = data_pipe(PIPE_SIZE);
    let (_send_producer, send_consumer) = data_pipe(PIPE_SIZE);
    let receive_end = Rc::new(ReceiveEnd {
        producer: RefCell::new(Some(receive_producer)),
        watch: Watch::default(),
    });
    let send_end = Rc::new(SendEnd {
        consumer: RefCell::new(Some(send_consumer)),
        pending: RefCell::new(Vec::new()),
        watch: Watch::default(),
    });
    let socket = Socket::new(
        Rc::new(SynchronousErrorSocket),
        Box::new(receive_end.clone()),
        Box::new(send_end.clone()),
    );
    // The error callback closed the receive pipe during construction.
    assert!(receive_consumer.peer_closed());
    assert!(receive_end.producer.borrow().is_none());
    drop(socket);
}
