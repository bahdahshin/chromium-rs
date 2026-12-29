// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/server_socket.{h,cc}`: the Mojo `ServerSocket`
//! that accepts incoming connections from remote devices, and returns a Mojo
//! `Socket` for each of them.
//!
//! The C++ class is an implementation of the `bluetooth.mojom.ServerSocket`
//! interface, which the Adapter creates. Here the interface is the trait of
//! `chromium-mojom`, and [`ServerSocket`] implements it. The object is shared
//! with `Rc`, so that the callbacks of the platform socket hold a `Weak` to it,
//! as the C++ callbacks hold a `WeakPtr`.
//!
//! What the C++ takes from other classes is in [`ServerSocketEnv`]:
//!
//! - `mojo::CreateDataPipe()` and the watchers of the two pipes. The Socket
//!   copies bytes through them, and `device-bluetooth-s11` takes them as the
//!   traits `ReceiveStream` and `SendStream`.
//! - `Device::ConstructDeviceInfoStruct(device)`. The `device` that the platform
//!   socket passes to its accept callback is a marker trait in
//!   `device-bluetooth-s1`, which has no methods. So the environment builds the
//!   device info of that device.
//!
//! The Socket is returned through a Mojo pipe, whose receiving end is kept alive
//! until the pipe closes. That is `MakeSelfOwnedReceiver()`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, DataPipeConsumer, DataPipeProducer, PendingRemote, Receiver};
use chromium_mojom::device::bluetooth::public::mojom::adapter::{
    AcceptConnectionResult, ServerSocket as MojomServerSocket, Socket as MojomSocket,
};
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
use device_bluetooth_s1::bluetooth_socket::BluetoothSocket;
use device_bluetooth_s1::not_in_slice::BluetoothDevice;
use device_bluetooth_s11::socket::{ReceiveStream, SendStream, Socket};

/// The Mojo `Socket` of an accepted connection. The C++ interface is
/// implemented by `bluetooth::Socket`, which the Adapter creates for each one.
type AcceptedSocket = Rc<dyn MojomSocket>;

/// The calls that [`ServerSocket`] makes outside of its own logic.
pub trait ServerSocketEnv {
    /// `mojo::CreateDataPipe()` for the receive pipe. The Socket writes into the
    /// returned stream, and the client reads the returned consumer. `None` if
    /// the pipe cannot be created.
    fn create_receive_pipe(&self) -> Option<(Box<dyn ReceiveStream>, DataPipeConsumer)>;

    /// `mojo::CreateDataPipe()` for the send pipe. The Socket reads the returned
    /// stream, and the client writes the returned producer. `None` if the pipe
    /// cannot be created.
    fn create_send_pipe(&self) -> Option<(Box<dyn SendStream>, DataPipeProducer)>;

    /// `Device::ConstructDeviceInfoStruct(device)`, for the device of an
    /// accepted connection.
    fn construct_device_info(&self, device: &dyn BluetoothDevice) -> DeviceInfo;
}

/// `bluetooth::ServerSocket`: accepts incoming connections on a
/// [`BluetoothSocket`] and returns a Mojo socket for each one.
pub struct ServerSocket {
    /// The platform socket that listens for the connections.
    server_socket: Rc<dyn BluetoothSocket>,
    env: Rc<dyn ServerSocketEnv>,
    queue: TaskQueue,
    weak: Weak<ServerSocket>,
}

/// The callback of `ServerSocket::Accept`, which is either run with the result
/// of an accepted connection or with `None`.
type AcceptCallback = Box<dyn FnOnce(Option<AcceptConnectionResult>)>;

/// `base::SplitOnceCallback`: the two callbacks of the platform socket share
/// one callback, which runs once, whichever of them is called first.
type SharedAcceptCallback = Rc<RefCell<Option<AcceptCallback>>>;

impl ServerSocket {
    /// `ServerSocket::ServerSocket(bluetooth_socket)`. `queue` is the task queue
    /// of the Mojo pipes that the returned sockets use.
    pub fn new(
        bluetooth_socket: Rc<dyn BluetoothSocket>,
        env: Rc<dyn ServerSocketEnv>,
        queue: TaskQueue,
    ) -> Rc<ServerSocket> {
        Rc::new_cyclic(|weak| ServerSocket {
            server_socket: bluetooth_socket,
            env,
            queue,
            weak: weak.clone(),
        })
    }

    /// `OnAccept(callback, device, bluetooth_socket)`.
    fn on_accept(
        weak: &Weak<ServerSocket>,
        callback: SharedAcceptCallback,
        device: &dyn BluetoothDevice,
        bluetooth_socket: Rc<dyn BluetoothSocket>,
    ) {
        let Some(this) = weak.upgrade() else {
            return;
        };

        let Some((receive_stream, receive_consumer)) = this.env.create_receive_pipe() else {
            let weak = weak.clone();
            bluetooth_socket.disconnect(Box::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_accept_error(&callback, "Failed to create receiving DataPipe.");
                }
            }));
            return;
        };

        let Some((send_stream, send_producer)) = this.env.create_send_pipe() else {
            let weak = weak.clone();
            bluetooth_socket.disconnect(Box::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_accept_error(&callback, "Failed to create sending DataPipe.");
                }
            }));
            return;
        };

        let socket = Socket::new(bluetooth_socket, receive_stream, send_stream);
        let accepted_socket: AcceptedSocket = socket_as_mojom(socket);
        let (pending_socket, pending_receiver): (
            PendingRemote<dyn MojomSocket>,
            bindings::PendingReceiver<dyn MojomSocket>,
        ) = bindings::pipe(&this.queue);
        // The receiving end is kept alive by its own disconnect handler, so
        // that it is released when its pipe closes, as MakeSelfOwnedReceiver()
        // does. The handler holds the cell until then.
        let receiver = pending_receiver.bind(accepted_socket);
        let receiver_cell: Rc<RefCell<Option<Receiver<dyn MojomSocket>>>> =
            Rc::new(RefCell::new(Some(receiver)));
        let closed_cell = Rc::clone(&receiver_cell);
        if let Some(receiver) = receiver_cell.borrow().as_ref() {
            receiver.set_disconnect_handler(move || {
                let receiver = closed_cell.borrow_mut().take();
                drop(receiver);
            });
        }

        let result = AcceptConnectionResult {
            device: this.env.construct_device_info(device),
            socket: pending_socket,
            receive_stream: receive_consumer,
            send_stream: send_producer,
        };

        let accept_callback = callback.borrow_mut().take();
        if let Some(accept_callback) = accept_callback {
            accept_callback(Some(result));
        }
    }

    /// `OnAcceptError(callback, error_message)`. The C++ logs the message; this
    /// port does not write a log line.
    fn on_accept_error(&self, callback: &SharedAcceptCallback, _error_message: &str) {
        let accept_callback = callback.borrow_mut().take();
        if let Some(accept_callback) = accept_callback {
            accept_callback(None);
        }
    }
}

/// The socket of the platform, as the Mojo `Socket` interface.
fn socket_as_mojom(socket: Rc<Socket>) -> AcceptedSocket {
    Rc::new(MojomSocketAdapter { socket })
}

/// Implements the Mojo `Socket` interface for a [`Socket`].
struct MojomSocketAdapter {
    socket: Rc<Socket>,
}

impl MojomSocket for MojomSocketAdapter {
    fn disconnect(&self, callback: Box<dyn FnOnce()>) {
        self.socket.disconnect(callback);
    }
}

impl MojomServerSocket for ServerSocket {
    /// `Accept(callback)`: waits for the next connection. The callback gets the
    /// connection, or `None` if the platform socket fails.
    fn accept(&self, callback: Box<dyn FnOnce(Option<AcceptConnectionResult>)>) {
        let shared: SharedAcceptCallback = Rc::new(RefCell::new(Some(callback)));
        let ok_weak = self.weak.clone();
        let ok_shared = Rc::clone(&shared);
        let error_weak = self.weak.clone();
        let error_shared = shared;
        self.server_socket.accept(
            Box::new(move |device, bluetooth_socket| {
                ServerSocket::on_accept(&ok_weak, ok_shared, device, bluetooth_socket);
            }),
            Box::new(move |error_message| {
                if let Some(this) = error_weak.upgrade() {
                    this.on_accept_error(&error_shared, error_message);
                }
            }),
        );
    }

    /// `Disconnect(callback)`: stops listening. The callback runs when the
    /// platform socket has disconnected.
    fn disconnect(&self, callback: Box<dyn FnOnce()>) {
        let held = Rc::clone(&self.server_socket);
        self.server_socket.disconnect(Box::new(move || {
            callback();
            drop(held);
        }));
    }
}

impl Drop for ServerSocket {
    /// Tears down the platform socket. The reference to it is kept until the
    /// disconnect completes, so that the socket is not destroyed in the wrong
    /// thread.
    fn drop(&mut self) {
        let held = Rc::clone(&self.server_socket);
        self.server_socket.disconnect(Box::new(move || {
            drop(held);
        }));
    }
}

#[cfg(test)]
#[path = "server_socket_tests.rs"]
mod tests;
