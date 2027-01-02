// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/websocket_stream_socket.h` and `.cc`.
//!
//! `WebSocketStreamSocket` wraps a socket. Its `connect` first takes the
//! WebSocket endpoint lock for the destination, so that at most one WebSocket
//! connects to an endpoint at a time. The wrapped socket connects when the lock
//! is granted. All other calls go straight to the wrapped socket.
//!
//! The wrapped socket is shared with the lock callback through a `Weak`. The
//! callback does nothing if this socket is gone, as the C++ does when the
//! `EndpointLock` is destroyed before the callback runs.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_IO_PENDING, ERR_UNEXPECTED};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s8::websocket_endpoint_lock_manager::{EndpointLock, WebSocketEndpointLockManager};
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::socket_tag::SocketTag;
use net_socket_s1::stream_socket::{BeforeConnectCallback, StreamSocket};
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_info::SSLInfo;

/// The wrapped socket. It is shared with the endpoint lock callback.
type SharedSocket = Rc<RefCell<Box<dyn StreamSocket>>>;

/// A callback that is shared between two places, as `base::SplitOnceCallback`
/// gives two halves. The first half runs the callback, and takes it out of the
/// slot. The slot keeps it when the first half is not used, so the caller can
/// run it.
type CallbackSlot = Rc<RefCell<Option<CompletionOnceCallback>>>;

/// `base::SplitOnceCallback(callback)`. Returns the half to hand to a call that
/// might complete later, and the slot to take the callback back from.
fn split_once(callback: CompletionOnceCallback) -> (CompletionOnceCallback, CallbackSlot) {
    let slot: CallbackSlot = Rc::new(RefCell::new(Some(callback)));
    let for_call = Rc::clone(&slot);
    let half: CompletionOnceCallback = Box::new(move |result| {
        // The slot is borrowed only to take the callback. It is run outside
        // the borrow.
        let callback = for_call.borrow_mut().take();
        if let Some(callback) = callback {
            callback(result);
        }
    });
    (half, slot)
}

/// `WebSocketStreamSocket`.
pub struct WebSocketStreamSocket {
    socket_base: SocketBase,
    /// The DNS aliases that were last set through this socket. See
    /// [`Socket::get_dns_aliases`] below.
    dns_aliases: BTreeSet<String>,
    wrapped_socket: SharedSocket,
    endpoint_lock: EndpointLock,
    /// A copy of the net log of the wrapped socket. The trait returns a borrow,
    /// and the wrapped socket is behind a `RefCell`, so the log is kept here.
    net_log: NetLogWithSource<'static>,
}

impl WebSocketStreamSocket {
    /// `endpoint` must be the endpoint that `stream_socket` connects to. The
    /// `net_log` must be the net log of `stream_socket`, copied here.
    pub fn new(
        websocket_endpoint_lock_manager: &WebSocketEndpointLockManager,
        endpoint: &IPEndPoint,
        stream_socket: Box<dyn StreamSocket>,
        network_anonymization_key: &NetworkAnonymizationKey,
        net_log: NetLogWithSource<'static>,
    ) -> Self {
        Self {
            socket_base: SocketBase::default(),
            dns_aliases: BTreeSet::new(),
            wrapped_socket: Rc::new(RefCell::new(stream_socket)),
            endpoint_lock: EndpointLock::new(
                websocket_endpoint_lock_manager,
                endpoint.clone(),
                network_anonymization_key.clone(),
            ),
            net_log,
        }
    }
}

/// `OnWebSocketEndpointLockObtained`: the lock is granted, so the wrapped
/// socket connects. The callback runs at once if the connect does not wait.
fn on_websocket_endpoint_lock_obtained(wrapped: &SharedSocket, callback: CompletionOnceCallback) {
    let (half, slot) = split_once(callback);
    let rv = wrapped.borrow_mut().connect(half);
    if rv != ERR_IO_PENDING {
        let callback = slot.borrow_mut().take();
        if let Some(callback) = callback {
            callback(rv);
        }
    }
}

impl Socket for WebSocketStreamSocket {
    fn base(&self) -> &SocketBase {
        &self.socket_base
    }

    fn base_mut(&mut self) -> &mut SocketBase {
        &mut self.socket_base
    }

    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.wrapped_socket
            .borrow_mut()
            .read(buf, buf_len, callback)
    }

    fn read_if_ready(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.wrapped_socket
            .borrow_mut()
            .read_if_ready(buf, buf_len, callback)
    }

    fn cancel_read_if_ready(&mut self) -> i32 {
        self.wrapped_socket.borrow_mut().cancel_read_if_ready()
    }

    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        self.wrapped_socket
            .borrow_mut()
            .write(buf, buf_len, callback, traffic_annotation)
    }

    fn set_receive_buffer_size(&mut self, size: i32) -> i32 {
        self.wrapped_socket
            .borrow_mut()
            .set_receive_buffer_size(size)
    }

    fn set_send_buffer_size(&mut self, size: i32) -> i32 {
        self.wrapped_socket.borrow_mut().set_send_buffer_size(size)
    }

    /// Forwarded to the wrapped socket, and kept here too. The copy follows the
    /// same rule as [`Socket::set_dns_aliases`]: a single empty alias means no
    /// aliases.
    fn set_dns_aliases(&mut self, aliases: BTreeSet<String>) {
        self.wrapped_socket
            .borrow_mut()
            .set_dns_aliases(aliases.clone());
        self.dns_aliases = if aliases.len() == 1 && aliases.iter().all(String::is_empty) {
            BTreeSet::new()
        } else {
            aliases
        };
    }

    /// The aliases that were last set through this socket. A borrow cannot
    /// come out of the `RefCell` that holds the wrapped socket, so the copy is
    /// returned. It differs from the wrapped socket only if the wrapped socket
    /// changed its aliases itself.
    fn get_dns_aliases(&self) -> &BTreeSet<String> {
        &self.dns_aliases
    }
}

impl StreamSocket for WebSocketStreamSocket {
    /// Not forwarded. The C++ header does not override it, so the C++ class
    /// does nothing with it either.
    fn set_before_connect_callback(&mut self, _before_connect_callback: BeforeConnectCallback) {}

    /// `WebSocketStreamSocket::Connect`: takes the endpoint lock, then connects
    /// the wrapped socket. If the lock is granted at once, the wrapped socket
    /// connects now, and its result is returned.
    fn connect(&mut self, callback: CompletionOnceCallback) -> i32 {
        let slot: CallbackSlot = Rc::new(RefCell::new(Some(callback)));
        let lock_slot = Rc::clone(&slot);
        let weak: Weak<RefCell<Box<dyn StreamSocket>>> = Rc::downgrade(&self.wrapped_socket);
        let rv = self.endpoint_lock.lock_endpoint(Box::new(move || {
            // The callback is taken from the slot, so it runs once.
            let callback = lock_slot.borrow_mut().take();
            if let (Some(wrapped), Some(callback)) = (weak.upgrade(), callback) {
                on_websocket_endpoint_lock_obtained(&wrapped, callback);
            }
        }));
        if rv == ERR_IO_PENDING {
            return rv;
        }
        // The lock was granted now, so the lock callback was not run and the
        // callback is still in the slot.
        let callback = slot.borrow_mut().take();
        let Some(callback) = callback else {
            debug_assert!(
                false,
                "the endpoint lock callback ran for an immediate grant"
            );
            return ERR_UNEXPECTED;
        };
        self.wrapped_socket.borrow_mut().connect(callback)
    }

    fn disconnect(&mut self) {
        self.wrapped_socket.borrow_mut().disconnect();
    }

    fn is_connected(&self) -> bool {
        self.wrapped_socket.borrow().is_connected()
    }

    fn is_connected_and_idle(&self) -> bool {
        self.wrapped_socket.borrow().is_connected_and_idle()
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        self.wrapped_socket.borrow().get_peer_address()
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        self.wrapped_socket.borrow().get_local_address()
    }

    fn net_log(&self) -> &NetLogWithSource<'_> {
        &self.net_log
    }

    fn was_ever_used(&self) -> bool {
        self.wrapped_socket.borrow().was_ever_used()
    }

    fn get_negotiated_protocol(&self) -> NextProto {
        self.wrapped_socket.borrow().get_negotiated_protocol()
    }

    fn get_ssl_info(&self) -> Option<SSLInfo> {
        self.wrapped_socket.borrow().get_ssl_info()
    }

    fn get_total_received_bytes(&self) -> i64 {
        self.wrapped_socket.borrow().get_total_received_bytes()
    }

    fn apply_socket_tag(&mut self, tag: &SocketTag) {
        self.wrapped_socket.borrow_mut().apply_socket_tag(tag);
    }
}

#[cfg(test)]
#[path = "websocket_stream_socket_tests.rs"]
mod tests;
