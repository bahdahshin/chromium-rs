// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/bluetooth_socket.{h,cc}`.
//!
//! The `bluetooth::mojom::Socket` remote is the [`BluetoothSocketRemote`]
//! trait. The C++ `api::BluetoothDevice&` is an `Rc<BluetoothDevice>` here: an
//! outgoing socket shares the device that the caller discovered, and an
//! incoming one owns the device it was given.

use std::cell::RefCell;
use std::rc::Rc;

use chrome_services_s1::sharing::nearby::platform::Exception;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::Medium;
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;

use super::bidirectional_stream::BidirectionalStream;
use super::bluetooth_device::BluetoothDevice;
use super::input_stream_impl::InputStreamImpl;
use super::output_stream_impl::OutputStreamImpl;

/// The `bluetooth::mojom::Socket` remote, for the one call that this file makes.
pub trait BluetoothSocketRemote {
    /// `Disconnect()`.
    fn disconnect(&self);
}

/// `nearby::chrome::BluetoothSocket`.
pub struct BluetoothSocket {
    /// `remote_device_` or `remote_device_ref_`: the device of the connection.
    remote_device: Rc<BluetoothDevice>,
    /// `socket_`, which is cleared when the socket is closed. `lock_` guards it
    /// in C++.
    socket: RefCell<Option<Box<dyn BluetoothSocketRemote>>>,
    /// `bidirectional_stream_`.
    bidirectional_stream: BidirectionalStream,
}

impl BluetoothSocket {
    /// `BluetoothSocket(device, socket, receive_stream, send_stream)`. The socket
    /// owns `device`.
    pub fn new(
        device: DeviceInfo,
        socket: Box<dyn BluetoothSocketRemote>,
        receive_stream: DataPipeConsumer,
        send_stream: DataPipeProducer,
        task_queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self::from_device(
            Rc::new(BluetoothDevice::new(device, None)),
            socket,
            receive_stream,
            send_stream,
            task_queue,
            histograms,
        )
    }

    /// `BluetoothSocket(remote_device, socket, receive_stream, send_stream)`. The
    /// socket shares `remote_device` with the caller.
    pub fn new_with_remote_device(
        remote_device: Rc<BluetoothDevice>,
        socket: Box<dyn BluetoothSocketRemote>,
        receive_stream: DataPipeConsumer,
        send_stream: DataPipeProducer,
        task_queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self::from_device(
            remote_device,
            socket,
            receive_stream,
            send_stream,
            task_queue,
            histograms,
        )
    }

    fn from_device(
        remote_device: Rc<BluetoothDevice>,
        socket: Box<dyn BluetoothSocketRemote>,
        receive_stream: DataPipeConsumer,
        send_stream: DataPipeProducer,
        task_queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self {
            remote_device,
            socket: RefCell::new(Some(socket)),
            bidirectional_stream: BidirectionalStream::new(
                Medium::kBluetooth,
                task_queue,
                receive_stream,
                send_stream,
                histograms,
            ),
        }
    }

    /// `GetInputStream()`.
    pub fn get_input_stream(&self) -> &InputStreamImpl {
        self.bidirectional_stream.get_input_stream()
    }

    /// `GetOutputStream()`.
    pub fn get_output_stream(&self) -> &OutputStreamImpl {
        self.bidirectional_stream.get_output_stream()
    }

    /// `Close()`: closes the socket, then the streams.
    pub fn close(&self) -> Exception {
        self.close_mojo_socket_if_necessary();
        self.bidirectional_stream.close()
    }

    /// `GetRemoteDevice()`.
    pub fn get_remote_device(&self) -> &BluetoothDevice {
        &self.remote_device
    }

    /// `CloseMojoSocketIfNecessary()`: disconnects the socket, once.
    fn close_mojo_socket_if_necessary(&self) {
        let socket = self.socket.borrow_mut().take();
        if let Some(socket) = socket {
            socket.disconnect();
        }
    }
}

impl Drop for BluetoothSocket {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::Cell;

    use chromium_mojom::bindings::data_pipe;

    /// A socket remote that counts its `Disconnect()` calls.
    struct CountingSocket {
        disconnects: Rc<Cell<u32>>,
    }

    impl BluetoothSocketRemote for CountingSocket {
        fn disconnect(&self) {
            self.disconnects.set(self.disconnects.get() + 1);
        }
    }

    fn device_info(address: &str) -> DeviceInfo {
        DeviceInfo {
            address: address.to_string(),
            name_for_display: "Device".to_string(),
            ..DeviceInfo::default()
        }
    }

    fn socket(disconnects: &Rc<Cell<u32>>) -> BluetoothSocket {
        let (_receive_producer, receive_consumer) = data_pipe(64);
        let (send_producer, _send_consumer) = data_pipe(64);
        BluetoothSocket::new(
            device_info("00:11:22:33:44:55"),
            Box::new(CountingSocket {
                disconnects: disconnects.clone(),
            }),
            receive_consumer,
            send_producer,
            TaskQueue::default(),
            Histograms::default(),
        )
    }

    #[test]
    fn get_remote_device() {
        let disconnects = Rc::new(Cell::new(0));
        let socket = socket(&disconnects);
        assert_eq!(
            socket.get_remote_device().get_mac_address(),
            "00:11:22:33:44:55"
        );
        assert_eq!(socket.get_remote_device().get_name(), "Device");
    }

    #[test]
    fn close_disconnects_the_socket_once() {
        let disconnects = Rc::new(Cell::new(0));
        let socket = socket(&disconnects);
        assert_eq!(socket.close(), Exception::Success);
        assert_eq!(disconnects.get(), 1);
        assert_eq!(socket.close(), Exception::Success);
        assert_eq!(disconnects.get(), 1);
    }

    #[test]
    fn destroy_closes_the_socket() {
        let disconnects = Rc::new(Cell::new(0));
        drop(socket(&disconnects));
        assert_eq!(disconnects.get(), 1);
    }
}
