// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media_router::AsyncPacketSender` and `NetworkServiceAsyncPacketSender`, from
//! `chrome/browser/media/router/providers/openscreen/network_service_async_packet_sender.{h,cc}`.
//!
//! The C++ class creates a `network::mojom::UDPSocket` through the network
//! context and forwards `SendTo` to it. Here the network context is the trait
//! [`CreateUdpSocket`], which has the one call that the class makes. Every
//! `network::mojom::NetworkContext` implements it.
//!
//! The C++ constructor passes `BindNewPipeAndPassReceiver()`, which needs no
//! task runner. The Rust constructor also takes the [`TaskQueue`] that the
//! pipe delivers its calls on.

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIpAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as MojomIpEndPoint;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use chromium_mojom::services::network::public::mojom::udp_socket::{UDPSocket, UDPSocketListener};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{Error, ERR_SOCKET_NOT_CONNECTED, OK};

/// `media_router::AsyncPacketSender`: sends one datagram, and reports the
/// result through `callback`.
pub trait AsyncPacketSender {
    /// `SendTo`. Returns `OK` if the send was started. The callback receives
    /// the result of the send, which is negative on an error.
    fn send_to(&self, dest_addr: &IPEndPoint, data: &[u8], callback: Box<dyn FnOnce(i32)>)
        -> Error;
}

/// The part of `network::mojom::NetworkContext` that the sender uses.
pub trait CreateUdpSocket {
    /// `CreateUDPSocket`.
    fn create_udp_socket(
        &self,
        receiver: PendingReceiver<dyn UDPSocket>,
        listener: Option<PendingRemote<dyn UDPSocketListener>>,
    );
}

impl<T: NetworkContext + ?Sized> CreateUdpSocket for T {
    fn create_udp_socket(
        &self,
        receiver: PendingReceiver<dyn UDPSocket>,
        listener: Option<PendingRemote<dyn UDPSocketListener>>,
    ) {
        NetworkContext::create_udp_socket(self, receiver, listener);
    }
}

/// `NetworkServiceAsyncPacketSender`.
pub struct NetworkServiceAsyncPacketSender {
    /// `socket_`. Set by the constructor, and never unset.
    socket: Option<Remote<dyn UDPSocket>>,
}

impl NetworkServiceAsyncPacketSender {
    /// The constructor. Creates a UDP socket through `network_context`, with
    /// no listener, as `CreateUDPSocket(..., mojo::NullRemote())` does.
    pub fn new(network_context: &dyn CreateUdpSocket, queue: &TaskQueue) -> Self {
        let (remote, receiver) = bindings::pipe::<dyn UDPSocket>(queue);
        network_context.create_udp_socket(receiver, None);
        Self {
            socket: Some(remote.bind()),
        }
    }
}

impl AsyncPacketSender for NetworkServiceAsyncPacketSender {
    fn send_to(
        &self,
        dest_addr: &IPEndPoint,
        data: &[u8],
        callback: Box<dyn FnOnce(i32)>,
    ) -> Error {
        // The socket may still be initializing, or just broken: no way to tell here.
        let Some(socket) = self.socket.as_ref() else {
            return ERR_SOCKET_NOT_CONNECTED;
        };
        // Socket send errors are handled by Mojo setting the int32_t parameter
        // of the callback function to a negative value.
        let dest = MojomIpEndPoint {
            address: MojomIpAddress {
                address_bytes: dest_addr.address().bytes().span().to_vec(),
            },
            port: dest_addr.port(),
        };
        let data = data.to_vec();
        // `net::MutableNetworkTrafficAnnotationTag annotation{}`: value-initialized.
        let annotation = MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: 0,
        };
        socket.call(move |socket| socket.send_to(dest, data, annotation, callback));
        OK
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::udp_socket::UDPSocketOptions;
    use net_base_s1::ip_address::IPAddress;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Records the `CreateUDPSocket` call and keeps its receiver, so the
    /// socket can be served by a fake.
    #[derive(Default)]
    struct FakeNetworkContext {
        receivers: RefCell<Vec<PendingReceiver<dyn UDPSocket>>>,
        listeners_given: RefCell<Vec<bool>>,
    }

    impl CreateUdpSocket for FakeNetworkContext {
        fn create_udp_socket(
            &self,
            receiver: PendingReceiver<dyn UDPSocket>,
            listener: Option<PendingRemote<dyn UDPSocketListener>>,
        ) {
            self.listeners_given.borrow_mut().push(listener.is_some());
            self.receivers.borrow_mut().push(receiver);
        }
    }

    /// A UDP socket that records `SendTo` calls, and answers each with the
    /// result in `reply`.
    #[derive(Default)]
    struct FakeUdpSocket {
        sent: RefCell<Vec<(MojomIpEndPoint, Vec<u8>, u32)>>,
        reply: i32,
    }

    impl UDPSocket for FakeUdpSocket {
        fn bind(
            &self,
            _local_addr: MojomIpEndPoint,
            _socket_options: Option<UDPSocketOptions>,
            _callback: Box<dyn FnOnce(i32, Option<MojomIpEndPoint>)>,
        ) {
        }
        fn connect(
            &self,
            _remote_addr: MojomIpEndPoint,
            _socket_options: Option<UDPSocketOptions>,
            _callback: Box<dyn FnOnce(i32, Option<MojomIpEndPoint>)>,
        ) {
        }
        fn set_broadcast(&self, _broadcast: bool, _callback: Box<dyn FnOnce(i32)>) {}
        fn set_send_buffer_size(&self, _send_buffer_size: i32, _callback: Box<dyn FnOnce(i32)>) {}
        fn set_receive_buffer_size(
            &self,
            _receive_buffer_size: i32,
            _callback: Box<dyn FnOnce(i32)>,
        ) {
        }
        fn set_diff_serv_code_point(&self, _dscp: u8, _callback: Box<dyn FnOnce(i32)>) {}
        fn join_group(
            &self,
            _group_address: MojomIpAddress,
            _source_address: Option<MojomIpAddress>,
            _callback: Box<dyn FnOnce(i32)>,
        ) {
        }
        fn leave_group(
            &self,
            _group_address: MojomIpAddress,
            _source_address: Option<MojomIpAddress>,
            _callback: Box<dyn FnOnce(i32)>,
        ) {
        }
        fn receive_more(&self, _num_additional_datagrams: u32) {}
        fn receive_more_with_buffer_size(&self, _num_additional_datagrams: u32, _buffer_size: u32) {
        }
        fn send_to(
            &self,
            dest_addr: MojomIpEndPoint,
            data: Vec<u8>,
            traffic_annotation: MutableNetworkTrafficAnnotationTag,
            callback: Box<dyn FnOnce(i32)>,
        ) {
            self.sent
                .borrow_mut()
                .push((dest_addr, data, traffic_annotation.unique_id_hash_code));
            callback(self.reply);
        }
        fn send(
            &self,
            _data: Vec<u8>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
            _callback: Box<dyn FnOnce(i32)>,
        ) {
        }
        fn close(&self) {}
    }

    fn endpoint(bytes: [u8; 4], port: u16) -> IPEndPoint {
        IPEndPoint::new(IPAddress::new(&bytes), port, None)
    }

    #[test]
    fn constructor_creates_socket_without_listener() {
        let context = FakeNetworkContext::default();
        let queue = TaskQueue::default();

        let _sender = NetworkServiceAsyncPacketSender::new(&context, &queue);

        assert_eq!(*context.listeners_given.borrow(), vec![false]);
        assert_eq!(context.receivers.borrow().len(), 1);
    }

    #[test]
    fn send_to_forwards_endpoint_data_and_reports_socket_result() {
        let context = FakeNetworkContext::default();
        let queue = TaskQueue::default();
        let sender = NetworkServiceAsyncPacketSender::new(&context, &queue);
        let socket = Rc::new(FakeUdpSocket {
            reply: -7,
            ..FakeUdpSocket::default()
        });
        let target: Rc<dyn UDPSocket> = socket.clone();
        let receiver = context.receivers.borrow_mut().remove(0).bind(target);
        let result: Rc<RefCell<Option<i32>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);

        let status = sender.send_to(
            &endpoint([192, 168, 1, 2], 5353),
            &[1, 2, 255],
            Box::new(move |value| *sink.borrow_mut() = Some(value)),
        );
        queue.run_until_idle();

        assert_eq!(status, OK);
        assert_eq!(*result.borrow(), Some(-7));
        let sent = socket.sent.borrow();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0.port, 5353);
        assert_eq!(sent[0].0.address.address_bytes, vec![192, 168, 1, 2]);
        assert_eq!(sent[0].1, vec![1, 2, 255]);
        assert_eq!(sent[0].2, 0);
        drop(sent);
        drop(receiver);
    }

    #[test]
    fn send_to_with_empty_data_sends_empty_datagram() {
        let context = FakeNetworkContext::default();
        let queue = TaskQueue::default();
        let sender = NetworkServiceAsyncPacketSender::new(&context, &queue);
        let socket = Rc::new(FakeUdpSocket::default());
        let target: Rc<dyn UDPSocket> = socket.clone();
        let receiver = context.receivers.borrow_mut().remove(0).bind(target);

        let status = sender.send_to(&endpoint([10, 0, 0, 1], 9), &[], Box::new(|_| {}));
        queue.run_until_idle();

        assert_eq!(status, OK);
        assert_eq!(socket.sent.borrow()[0].1, Vec::<u8>::new());
        drop(receiver);
    }

    #[test]
    fn send_to_after_socket_pipe_closed_is_dropped_without_callback() {
        let context = FakeNetworkContext::default();
        let queue = TaskQueue::default();
        let sender = NetworkServiceAsyncPacketSender::new(&context, &queue);
        // The receiver is dropped without being bound, so the socket is gone.
        drop(context.receivers.borrow_mut().remove(0));
        let called = Rc::new(RefCell::new(false));
        let flag = Rc::clone(&called);

        let status = sender.send_to(
            &endpoint([10, 0, 0, 1], 9),
            &[4],
            Box::new(move |_| *flag.borrow_mut() = true),
        );
        queue.run_until_idle();

        assert_eq!(status, OK);
        assert!(!*called.borrow());
    }
}
