// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/bluetooth_server_socket.{h,cc}`.
//!
//! The `bluetooth::mojom::ServerSocket` remote is the [`ServerSocketRemote`]
//! trait, which the caller supplies. The C++ `mojo::SharedRemote` on a
//! sequence is not ported: this port makes its calls on the calling thread.
//!
//! `LOG` and `VLOG` are not ported. The C++ `Close()` logs whether the
//! disconnect worked; here the result is only returned by the trait.

use std::cell::RefCell;
use std::rc::Rc;

use chrome_services_s1::sharing::nearby::platform::Exception;
use chrome_services_s2::sharing::nearby::platform::bluetooth_socket::{
    BluetoothSocket, BluetoothSocketRemote,
};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;

/// `bluetooth::mojom::AcceptConnectionResult`: the parts of an accepted
/// connection.
pub struct AcceptConnectionResult {
    /// `device`.
    pub device: DeviceInfo,
    /// `socket`: the `bluetooth::mojom::Socket` remote.
    pub socket: Box<dyn BluetoothSocketRemote>,
    /// `receive_stream`.
    pub receive_stream: DataPipeConsumer,
    /// `send_stream`.
    pub send_stream: DataPipeProducer,
}

/// The `bluetooth::mojom::ServerSocket` calls that this class makes.
pub trait ServerSocketRemote {
    /// `Accept(&result)`, which waits for a connection. The first value is
    /// the success of the call. The second is the result, which is `None` when
    /// the call returned no result. The C++ code uses the result only when both
    /// are set.
    fn accept(&self) -> (bool, Option<AcceptConnectionResult>);

    /// `Disconnect()`. Returns whether the socket was torn down.
    fn disconnect(&self) -> bool;
}

/// `nearby::chrome::BluetoothServerSocket`.
pub struct BluetoothServerSocket {
    /// `server_socket_`, which is taken by `close`. The remote is cloned out
    /// of the cell before a call, so that no borrow is held during the call.
    server_socket: RefCell<Option<Rc<dyn ServerSocketRemote>>>,
    /// The queue that the accepted sockets use.
    task_queue: TaskQueue,
    /// The histograms of the accepted sockets.
    histograms: Histograms,
}

impl BluetoothServerSocket {
    /// `BluetoothServerSocket(server_socket)`.
    pub fn new(
        server_socket: Rc<dyn ServerSocketRemote>,
        task_queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self {
            server_socket: RefCell::new(Some(server_socket)),
            task_queue,
            histograms,
        }
    }

    /// `Accept()`. Returns the accepted socket, or `None` when the socket is
    /// closed or the call fails.
    pub fn accept(&self) -> Option<Box<BluetoothSocket>> {
        // Close() may have been called already, when toggling between
        // high-viz and contact based advertising.
        let remote = self.server_socket.borrow().clone();
        let remote = remote?;
        let (success, result) = remote.accept();
        if !success {
            return None;
        }
        let result = result?;
        Some(Box::new(BluetoothSocket::new(
            result.device,
            result.socket,
            result.receive_stream,
            result.send_stream,
            self.task_queue.clone(),
            self.histograms.clone(),
        )))
    }

    /// `Close()`. Releases the remote, and disconnects it once. Later calls do
    /// nothing, and `accept` returns `None`.
    pub fn close(&self) -> Exception {
        let remote = self.server_socket.borrow_mut().take();
        if let Some(remote) = remote {
            // The remote is released before this call, so that a re-entrant
            // `close` does not disconnect it again.
            let _disconnected = remote.disconnect();
        }
        Exception::Success
    }
}

impl Drop for BluetoothServerSocket {
    /// `~BluetoothServerSocket()`.
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::data_pipe;
    use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo as MojomDeviceInfo;
    use std::cell::Cell;

    const DEVICE_ADDRESS: &str = "DeviceAddress";
    const DEVICE_NAME: &str = "DeviceName";

    /// The `bluetooth::mojom::Socket` of the accepted connection. Like the C++
    /// fake, it keeps the other ends of the data pipes alive.
    struct FakeSocket {
        _pipes: (DataPipeProducer, DataPipeConsumer),
    }

    impl BluetoothSocketRemote for FakeSocket {
        fn disconnect(&self) {}
    }

    /// `FakeServerSocket`: returns a result set by the test, or nothing.
    struct FakeServerSocket {
        accept_connection_result: RefCell<Option<AcceptConnectionResult>>,
        accept_success: bool,
        accept_calls: Cell<usize>,
        disconnect_calls: Cell<usize>,
    }

    impl FakeServerSocket {
        fn new(accept_success: bool) -> Rc<Self> {
            Rc::new(Self {
                accept_connection_result: RefCell::new(None),
                accept_success,
                accept_calls: Cell::new(0),
                disconnect_calls: Cell::new(0),
            })
        }
    }

    impl ServerSocketRemote for FakeServerSocket {
        fn accept(&self) -> (bool, Option<AcceptConnectionResult>) {
            self.accept_calls.set(self.accept_calls.get() + 1);
            (
                self.accept_success,
                self.accept_connection_result.borrow_mut().take(),
            )
        }

        fn disconnect(&self) -> bool {
            self.disconnect_calls.set(self.disconnect_calls.get() + 1);
            true
        }
    }

    fn socket(remote: Rc<FakeServerSocket>) -> BluetoothServerSocket {
        BluetoothServerSocket::new(remote, TaskQueue::default(), Histograms::default())
    }

    #[test]
    fn test_accept_success() {
        let remote = FakeServerSocket::new(true);
        // The receive pipe: the socket writes, and the server reads.
        let (receive_producer, receive_consumer) = data_pipe(64);
        // The send pipe: the server writes, and the socket reads.
        let (send_producer, send_consumer) = data_pipe(64);
        let device = MojomDeviceInfo {
            address: DEVICE_ADDRESS.to_string(),
            name_for_display: DEVICE_NAME.to_string(),
            ..MojomDeviceInfo::default()
        };
        *remote.accept_connection_result.borrow_mut() = Some(AcceptConnectionResult {
            device,
            socket: Box::new(FakeSocket {
                _pipes: (receive_producer, send_consumer),
            }),
            receive_stream: receive_consumer,
            send_stream: send_producer,
        });
        let server = socket(Rc::clone(&remote));
        let Some(bluetooth_socket) = server.accept() else {
            panic!("Accept() returned no socket");
        };
        assert_eq!(bluetooth_socket.get_remote_device().get_name(), DEVICE_NAME);
    }

    #[test]
    fn test_accept_no_connection() {
        let remote = FakeServerSocket::new(true);
        let server = socket(Rc::clone(&remote));
        assert!(server.accept().is_none());
    }

    #[test]
    fn test_close() {
        let remote = FakeServerSocket::new(true);
        let server = socket(Rc::clone(&remote));
        assert_eq!(server.close(), Exception::Success);
        assert_eq!(remote.disconnect_calls.get(), 1);
    }

    #[test]
    fn test_close_then_accept() {
        let remote = FakeServerSocket::new(true);
        let server = socket(Rc::clone(&remote));
        assert_eq!(server.close(), Exception::Success);
        assert!(server.accept().is_none());
        assert_eq!(remote.accept_calls.get(), 0);
    }

    #[test]
    fn test_destroy() {
        let remote = FakeServerSocket::new(true);
        let server = socket(Rc::clone(&remote));
        drop(server);
        assert_eq!(remote.disconnect_calls.get(), 1);
    }
}
