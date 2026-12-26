// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/wifi_lan_socket.{h,cc}`.
//!
//! The `network::mojom::TCPConnectedSocket` remote is the
//! [`TcpConnectedSocketRemote`] trait. The class only holds it and resets it:
//! dropping the box destroys the remote, as `reset()` does in C++.
//!
//! The streams are the [`BidirectionalStream`] of `chrome-services-s2`.
//!
//! `LOG` and `VLOG` are not ported. The C++ lock that guards the reset is
//! `base::Lock`. Here the socket is used on one thread, so the reset is done
//! with a `RefCell`, and no borrow is held while the remote is dropped.

use std::cell::RefCell;

use chrome_services_s1::sharing::nearby::platform::Exception;
use chrome_services_s2::sharing::nearby::platform::bidirectional_stream::BidirectionalStream;
use chrome_services_s2::sharing::nearby::platform::input_stream_impl::InputStreamImpl;
use chrome_services_s2::sharing::nearby::platform::output_stream_impl::OutputStreamImpl;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::Medium;

/// The `network::mojom::TCPConnectedSocket` remote. The class binds it and
/// resets it; dropping the remote destroys the socket.
pub trait TcpConnectedSocketRemote {}

/// `WifiLanSocket::ConnectedSocketParameters`.
pub struct ConnectedSocketParameters {
    /// `tcp_connected_socket`.
    pub tcp_connected_socket: Box<dyn TcpConnectedSocketRemote>,
    /// `receive_stream`.
    pub receive_stream: DataPipeConsumer,
    /// `send_stream`.
    pub send_stream: DataPipeProducer,
}

/// `nearby::chrome::WifiLanSocket`.
pub struct WifiLanSocket {
    /// `tcp_connected_socket_`. `None` once the socket is closed.
    tcp_connected_socket: RefCell<Option<Box<dyn TcpConnectedSocketRemote>>>,
    /// `bidirectional_stream_`.
    bidirectional_stream: BidirectionalStream,
}

impl WifiLanSocket {
    /// `WifiLanSocket(connected_socket_parameters)`.
    pub fn new(
        connected_socket_parameters: ConnectedSocketParameters,
        task_queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        let bidirectional_stream = BidirectionalStream::new(
            Medium::kWifiLan,
            task_queue,
            connected_socket_parameters.receive_stream,
            connected_socket_parameters.send_stream,
            histograms,
        );
        Self {
            tcp_connected_socket: RefCell::new(Some(
                connected_socket_parameters.tcp_connected_socket,
            )),
            bidirectional_stream,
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

    /// `Close()`: closes the TCP socket, then the streams.
    pub fn close(&self) -> Exception {
        self.close_tcp_socket_if_necessary();
        self.bidirectional_stream.close()
    }

    /// `IsClosed()`: whether the TCP socket is no longer bound.
    pub fn is_closed(&self) -> bool {
        self.tcp_connected_socket.borrow().is_none()
    }

    /// `OnTcpConnectedSocketDisconnected()`: called when the remote TCP socket
    /// disconnects. Closes this socket.
    pub fn on_tcp_connected_socket_disconnected(&self) {
        self.close();
    }

    /// `CloseTcpSocketIfNecessary()`. The remote is taken out of the cell, and
    /// then dropped, so that no borrow is held while the drop runs.
    fn close_tcp_socket_if_necessary(&self) {
        let remote = self.tcp_connected_socket.borrow_mut().take();
        drop(remote);
    }
}

impl Drop for WifiLanSocket {
    /// `~WifiLanSocket()`.
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::data_pipe;
    use std::cell::Cell;
    use std::rc::Rc;

    /// `ash::nearby::FakeTcpConnectedSocket`: records when it is destroyed. It
    /// keeps the other ends of the data pipes alive, as the C++ fake does.
    struct FakeTcpConnectedSocket {
        destroyed: Rc<Cell<bool>>,
        _pipes: (DataPipeProducer, DataPipeConsumer),
    }

    impl TcpConnectedSocketRemote for FakeTcpConnectedSocket {}

    impl Drop for FakeTcpConnectedSocket {
        fn drop(&mut self) {
            self.destroyed.set(true);
        }
    }

    /// A socket with a fake remote, and the flag that says when the remote
    /// was destroyed.
    fn wifi_lan_socket() -> (WifiLanSocket, Rc<Cell<bool>>) {
        let destroyed = Rc::new(Cell::new(false));
        let (receive_producer, receive_consumer) = data_pipe(64);
        let (send_producer, send_consumer) = data_pipe(64);
        let socket = WifiLanSocket::new(
            ConnectedSocketParameters {
                tcp_connected_socket: Box::new(FakeTcpConnectedSocket {
                    destroyed: Rc::clone(&destroyed),
                    _pipes: (receive_producer, send_consumer),
                }),
                receive_stream: receive_consumer,
                send_stream: send_producer,
            },
            TaskQueue::default(),
            Histograms::default(),
        );
        (socket, destroyed)
    }

    #[test]
    fn close() {
        let (socket, destroyed) = wifi_lan_socket();
        assert_eq!(socket.close(), Exception::Success);
        assert!(destroyed.get());
        assert!(socket.is_closed());
        // Close still succeeds after the underlying socket is destroyed.
        assert_eq!(socket.close(), Exception::Success);
    }

    /// The C++ test calls Close from four threads. The socket holds
    /// single-thread types, so the calls are made in turn here. The result is
    /// the same: each call succeeds, and the socket is closed once.
    #[test]
    fn close_called_repeatedly() {
        let (socket, destroyed) = wifi_lan_socket();
        for _ in 0..4 {
            assert_eq!(socket.close(), Exception::Success);
        }
        assert!(destroyed.get());
        assert!(socket.is_closed());
    }

    #[test]
    fn destroy() {
        let (socket, destroyed) = wifi_lan_socket();
        drop(socket);
        assert!(destroyed.get());
    }

    #[test]
    fn disconnect() {
        let (socket, destroyed) = wifi_lan_socket();
        assert!(!socket.is_closed());
        // The remote disconnects, and the socket is told.
        socket.on_tcp_connected_socket_disconnected();
        assert!(destroyed.get());
        assert!(socket.is_closed());
    }
}
