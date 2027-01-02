// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/net/network_diagnostics/fake_udp_socket.{h,cc}`,
//! for the tests of the UDP prober. The calls that the prober does not make
//! panic, as the C++ `NOTREACHED()` does.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::udp_socket::{
    UDPSocket, UDPSocketListener, UDPSocketOptions,
};
use net_base_s2::net_error_list::ERR_FAILED;

/// Panics for a call that the fakes do not support.
pub fn fake_unused(name: &str) -> ! {
    panic!("the fake UDP socket does not support {name}")
}

/// `FakeUdpSocket`. The C++ class is a `mojom::UDPSocket`. Here the pipe
/// delivers the calls to [`FakeUdpSocketTarget`], which holds a `Weak` to this
/// object, so that the receiver does not own the object that owns it.
pub struct FakeUdpSocket {
    weak_self: Weak<FakeUdpSocket>,
    /// The task environment of the test: the clock that the delays move.
    task_queue: RefCell<Option<TaskQueue>>,
    udp_connect_code: Cell<i32>,
    udp_send_code: Cell<i32>,
    udp_on_received_code: Cell<i32>,
    /// Data of the replies. Copied when a reply is sent.
    udp_on_received_data: RefCell<Option<Vec<u8>>>,
    mojo_disconnect_on_connect: Cell<bool>,
    mojo_disconnect_on_send: Cell<bool>,
    mojo_disconnect_on_receive: Cell<bool>,
    connection_delay: Cell<TimeDelta>,
    send_delay: Cell<TimeDelta>,
    receive_delay: Cell<TimeDelta>,
    receiver: RefCell<Option<Receiver<dyn UDPSocket>>>,
    remote: RefCell<Option<Remote<dyn UDPSocketListener>>>,
}

/// The target of the socket's receiver. It passes the calls on to the fake,
/// when the fake still exists.
pub struct FakeUdpSocketTarget {
    socket: Weak<FakeUdpSocket>,
}

impl FakeUdpSocket {
    /// `FakeUdpSocket()`. The C++ defaults are `net::ERR_FAILED` for the three
    /// codes, no data, no disconnects and zero delays.
    pub fn new() -> Rc<FakeUdpSocket> {
        Rc::new_cyclic(|weak| FakeUdpSocket {
            weak_self: weak.clone(),
            task_queue: RefCell::new(None),
            udp_connect_code: Cell::new(ERR_FAILED),
            udp_send_code: Cell::new(ERR_FAILED),
            udp_on_received_code: Cell::new(ERR_FAILED),
            udp_on_received_data: RefCell::new(None),
            mojo_disconnect_on_connect: Cell::new(false),
            mojo_disconnect_on_send: Cell::new(false),
            mojo_disconnect_on_receive: Cell::new(false),
            connection_delay: Cell::new(TimeDelta::ZERO),
            send_delay: Cell::new(TimeDelta::ZERO),
            receive_delay: Cell::new(TimeDelta::ZERO),
            receiver: RefCell::new(None),
            remote: RefCell::new(None),
        })
    }

    /// `Connect()`: moves the clock by the connection delay, then replies.
    fn connect(
        &self,
        _remote_addr: IPEndPoint,
        callback: Box<dyn FnOnce(i32, Option<IPEndPoint>)>,
    ) {
        self.queue().fast_forward_by(self.connection_delay.get());
        if self.mojo_disconnect_on_connect.get() {
            let receiver = self.receiver.borrow_mut().take();
            drop(receiver);
            return;
        }
        callback(self.udp_connect_code.get(), Some(IPEndPoint::default()));
    }

    /// `ReceiveMore()`: moves the clock by the receive delay, then sends the
    /// reply to the listener.
    fn receive_more(&self) {
        assert!(self.remote.borrow().is_some(), "the listener must be bound");
        self.queue().fast_forward_by(self.receive_delay.get());
        if self.mojo_disconnect_on_receive.get() {
            let remote = self.remote.borrow_mut().take();
            drop(remote);
            return;
        }
        // The C++ span is copied, not moved, so the reply data stays for the
        // next receive. An unset reply is an empty one.
        let data = self
            .udp_on_received_data
            .borrow()
            .clone()
            .unwrap_or_default();
        let code = self.udp_on_received_code.get();
        if let Some(remote) = self.remote.borrow().as_ref() {
            remote.call(move |listener| {
                listener.on_received(code, Some(IPEndPoint::default()), Some(data));
            });
        }
    }

    /// `Send()`: moves the clock by the send delay, then replies.
    fn send(&self, callback: Box<dyn FnOnce(i32)>) {
        self.queue().fast_forward_by(self.send_delay.get());
        if self.mojo_disconnect_on_send.get() {
            let receiver = self.receiver.borrow_mut().take();
            drop(receiver);
            return;
        }
        callback(self.udp_send_code.get());
    }

    /// `BindReceiver()`: binds the socket's pipe to this fake.
    pub fn bind_receiver(&self, socket: PendingReceiver<dyn UDPSocket>) {
        assert!(
            self.receiver.borrow().is_none(),
            "the receiver is already bound"
        );
        let target = Rc::new(FakeUdpSocketTarget {
            socket: self.weak_self.clone(),
        });
        let receiver = socket.bind(target);
        *self.receiver.borrow_mut() = Some(receiver);
    }

    /// `BindRemote()`: keeps the pipe to the listener. A null pipe leaves the
    /// remote unbound.
    pub fn bind_remote(&self, listener: Option<PendingRemote<dyn UDPSocketListener>>) {
        assert!(
            self.remote.borrow().is_none(),
            "the listener is already bound"
        );
        *self.remote.borrow_mut() = listener.map(PendingRemote::bind);
    }

    pub fn set_udp_connect_code(&self, code: i32) {
        self.udp_connect_code.set(code);
    }

    pub fn set_udp_send_code(&self, code: i32) {
        self.udp_send_code.set(code);
    }

    pub fn set_udp_on_received_code(&self, code: i32) {
        self.udp_on_received_code.set(code);
    }

    pub fn set_udp_on_received_data(&self, data: &[u8]) {
        *self.udp_on_received_data.borrow_mut() = Some(data.to_vec());
    }

    pub fn set_disconnect_during_udp_send_attempt(&self, disconnect: bool) {
        self.mojo_disconnect_on_send.set(disconnect);
    }

    pub fn set_disconnect_during_udp_receive_attempt(&self, disconnect: bool) {
        self.mojo_disconnect_on_receive.set(disconnect);
    }

    pub fn set_task_environment_for_testing(&self, queue: TaskQueue) {
        *self.task_queue.borrow_mut() = Some(queue);
    }

    pub fn set_udp_connection_delay(&self, delay: TimeDelta) {
        self.connection_delay.set(delay);
    }

    pub fn set_udp_send_delay(&self, delay: TimeDelta) {
        self.send_delay.set(delay);
    }

    pub fn set_udp_receive_delay(&self, delay: TimeDelta) {
        self.receive_delay.set(delay);
    }

    /// `CHECK(task_environment_)`.
    fn queue(&self) -> TaskQueue {
        self.task_queue
            .borrow()
            .clone()
            .expect("the task environment must be set")
    }
}

impl UDPSocket for FakeUdpSocketTarget {
    fn bind(
        &self,
        _local_addr: IPEndPoint,
        _socket_options: Option<UDPSocketOptions>,
        _callback: Box<dyn FnOnce(i32, Option<IPEndPoint>)>,
    ) {
        fake_unused("Bind")
    }

    fn connect(
        &self,
        remote_addr: IPEndPoint,
        _socket_options: Option<UDPSocketOptions>,
        callback: Box<dyn FnOnce(i32, Option<IPEndPoint>)>,
    ) {
        if let Some(socket) = self.socket.upgrade() {
            socket.connect(remote_addr, callback);
        }
    }

    fn set_broadcast(&self, _broadcast: bool, _callback: Box<dyn FnOnce(i32)>) {
        fake_unused("SetBroadcast")
    }

    fn set_send_buffer_size(&self, _send_buffer_size: i32, _callback: Box<dyn FnOnce(i32)>) {
        fake_unused("SetSendBufferSize")
    }

    fn set_receive_buffer_size(&self, _receive_buffer_size: i32, _callback: Box<dyn FnOnce(i32)>) {
        fake_unused("SetReceiveBufferSize")
    }

    fn set_diff_serv_code_point(&self, _dscp: u8, _callback: Box<dyn FnOnce(i32)>) {
        fake_unused("SetDiffServCodePoint")
    }

    fn join_group(
        &self,
        _group_address: IPAddress,
        _source_address: Option<IPAddress>,
        _callback: Box<dyn FnOnce(i32)>,
    ) {
        fake_unused("JoinGroup")
    }

    fn leave_group(
        &self,
        _group_address: IPAddress,
        _source_address: Option<IPAddress>,
        _callback: Box<dyn FnOnce(i32)>,
    ) {
        fake_unused("LeaveGroup")
    }

    fn receive_more(&self, _num_additional_datagrams: u32) {
        if let Some(socket) = self.socket.upgrade() {
            socket.receive_more();
        }
    }

    fn receive_more_with_buffer_size(&self, _num_additional_datagrams: u32, _buffer_size: u32) {
        fake_unused("ReceiveMoreWithBufferSize")
    }

    fn send_to(
        &self,
        _dest_addr: IPEndPoint,
        _data: Vec<u8>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        _callback: Box<dyn FnOnce(i32)>,
    ) {
        fake_unused("SendTo")
    }

    fn send(
        &self,
        _data: Vec<u8>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        if let Some(socket) = self.socket.upgrade() {
            socket.send(callback);
        }
    }

    fn close(&self) {
        fake_unused("Close")
    }
}
