// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `server_socket`, the four C++ tests of `server_socket_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, DataPipeConsumer, DataPipeProducer};
use chromium_mojom::device::bluetooth::public::mojom::adapter::{
    AcceptConnectionResult, ServerSocket as MojomServerSocket,
};
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
use device_bluetooth_s1::bluetooth_socket::{
    AcceptCompletionCallback, BluetoothSocket, ErrorCompletionCallback, ReceiveCompletionCallback,
    ReceiveErrorCompletionCallback, SendCompletionCallback,
};
use device_bluetooth_s1::not_in_slice::BluetoothDevice;
use device_bluetooth_s11::socket::{PipeResult, ReceiveStream, SendStream};
use net_base_s4::io_buffer::IOBuffer;

use super::{ServerSocket, ServerSocketEnv};

/// The platform socket. It records the calls, and keeps the callbacks of
/// `accept()` for the test to run.
#[derive(Default)]
struct FakeBluetoothSocket {
    called_disconnect: Cell<bool>,
    accept_args: RefCell<Option<(AcceptCompletionCallback, ErrorCompletionCallback)>>,
}

impl BluetoothSocket for FakeBluetoothSocket {
    fn disconnect(&self, success_callback: Box<dyn FnOnce()>) {
        self.called_disconnect.set(true);
        success_callback();
    }

    fn receive(
        &self,
        _buffer_size: i32,
        _success_callback: ReceiveCompletionCallback,
        _error_callback: ReceiveErrorCompletionCallback,
    ) {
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
        success_callback: AcceptCompletionCallback,
        error_callback: ErrorCompletionCallback,
    ) {
        *self.accept_args.borrow_mut() = Some((success_callback, error_callback));
    }
}

/// The device of an accepted connection. It has no methods, as the marker
/// trait of the platform does.
struct FakeDevice;

impl BluetoothDevice for FakeDevice {}

/// A stream that the Socket writes into. The test does no watching, so the
/// Socket never sees the pipe become writable.
struct FakeReceiveStream(RefCell<Option<DataPipeProducer>>);

impl ReceiveStream for FakeReceiveStream {
    fn watch_writable(&self, _callback: Box<dyn Fn(PipeResult)>) {}

    fn arm_or_notify(&self) {}

    fn release(&self) {
        drop(self.0.borrow_mut().take());
    }

    fn begin_write_data(&self) -> Result<usize, PipeResult> {
        Err(PipeResult::ShouldWait)
    }

    fn end_write_data(&self, _data: &[u8]) {}
}

/// A stream that the Socket reads from.
struct FakeSendStream(RefCell<Option<DataPipeConsumer>>);

impl SendStream for FakeSendStream {
    fn watch_readable(&self, _callback: Box<dyn Fn(PipeResult)>) {}

    fn arm_or_notify(&self) {}

    fn release(&self) {
        drop(self.0.borrow_mut().take());
    }

    fn begin_read_data(&self) -> Result<Vec<u8>, PipeResult> {
        Err(PipeResult::ShouldWait)
    }

    fn end_read_data(&self, _num_bytes: u32) {}
}

/// The environment of the server socket: its pipes are real, and its device
/// info is the name of the device of the test.
struct FakeEnv;

impl ServerSocketEnv for FakeEnv {
    fn create_receive_pipe(&self) -> Option<(Box<dyn ReceiveStream>, DataPipeConsumer)> {
        let (producer, consumer) = bindings::data_pipe(4096);
        Some((
            Box::new(FakeReceiveStream(RefCell::new(Some(producer)))),
            consumer,
        ))
    }

    fn create_send_pipe(&self) -> Option<(Box<dyn SendStream>, DataPipeProducer)> {
        let (producer, consumer) = bindings::data_pipe(4096);
        Some((
            Box::new(FakeSendStream(RefCell::new(Some(consumer)))),
            producer,
        ))
    }

    fn construct_device_info(&self, _device: &dyn BluetoothDevice) -> DeviceInfo {
        DeviceInfo {
            name: Some("DeviceName".to_owned()),
            ..DeviceInfo::default()
        }
    }
}

/// The result of an `Accept()`: `None` for an error, the connection otherwise.
type AcceptResult = Rc<RefCell<Option<Option<AcceptConnectionResult>>>>;

fn accept_callback(result: &AcceptResult) -> Box<dyn FnOnce(Option<AcceptConnectionResult>)> {
    let result = Rc::clone(result);
    Box::new(move |connection| {
        *result.borrow_mut() = Some(connection);
    })
}

fn new_server_socket(fake: &Rc<FakeBluetoothSocket>, queue: &TaskQueue) -> Rc<ServerSocket> {
    let socket: Rc<dyn BluetoothSocket> = Rc::clone(fake) as _;
    ServerSocket::new(socket, Rc::new(FakeEnv), queue.clone())
}

/// `TestOnDestroyCallsClose`: destroying the server socket tears down its
/// platform socket.
#[test]
fn test_on_destroy_calls_close() {
    let queue = TaskQueue::default();
    let fake = Rc::new(FakeBluetoothSocket::default());
    let server_socket = new_server_socket(&fake, &queue);
    drop(server_socket);
    assert!(fake.called_disconnect.get());
}

/// `TestAccept_Success`: an accepted connection is returned with its device,
/// and its Mojo socket disconnects the platform socket of the connection.
#[test]
fn test_accept_success() {
    let queue = TaskQueue::default();
    let fake = Rc::new(FakeBluetoothSocket::default());
    let server_socket = new_server_socket(&fake, &queue);

    let result: AcceptResult = Rc::new(RefCell::new(None));
    server_socket.accept(accept_callback(&result));
    let (success, _error) = match fake.accept_args.borrow_mut().take() {
        Some(args) => args,
        None => panic!("accept() was not forwarded to the platform socket"),
    };

    let client = Rc::new(FakeBluetoothSocket::default());
    let client_socket: Rc<dyn BluetoothSocket> = Rc::clone(&client) as _;
    success(&FakeDevice, client_socket);

    let connection = match result.borrow_mut().take() {
        Some(Some(connection)) => connection,
        _ => panic!("the accept callback did not get a connection"),
    };
    assert_eq!(Some("DeviceName"), connection.device.name.as_deref());
    // The pending socket is valid while its receiver is bound.
    let remote = connection.socket.bind();
    assert!(remote.is_connected());
    // The receive and send streams are the open ends of two pipes: the other
    // end of each is held by the Socket, so neither pipe is closed.
    assert!(!connection.receive_stream.peer_closed());
    assert!(!connection.send_stream.peer_closed());

    let done = Rc::new(Cell::new(false));
    let done_in_call = Rc::clone(&done);
    remote.call(move |socket| {
        socket.disconnect(Box::new(move || done_in_call.set(true)));
    });
    queue.run_until_idle();

    assert!(client.called_disconnect.get());
    assert!(done.get());
    assert!(fake.accept_args.borrow().is_none());
}

/// `TestAccept_Error`: an error of the platform socket gives no connection.
#[test]
fn test_accept_error() {
    let queue = TaskQueue::default();
    let fake = Rc::new(FakeBluetoothSocket::default());
    let server_socket = new_server_socket(&fake, &queue);

    let result: AcceptResult = Rc::new(RefCell::new(None));
    server_socket.accept(accept_callback(&result));
    let (_success, error) = match fake.accept_args.borrow_mut().take() {
        Some(args) => args,
        None => panic!("accept() was not forwarded to the platform socket"),
    };

    error("ErrorMessage");

    // The callback ran, with no connection.
    assert!(matches!(result.borrow().as_ref(), Some(None)));
    assert!(fake.accept_args.borrow().is_none());
}

/// `TestDisconnect`: the disconnect of the server socket reaches the platform
/// socket.
#[test]
fn test_disconnect() {
    let queue = TaskQueue::default();
    let fake = Rc::new(FakeBluetoothSocket::default());
    let server_socket = new_server_socket(&fake, &queue);

    server_socket.disconnect(Box::new(|| {}));
    assert!(fake.called_disconnect.get());
}
