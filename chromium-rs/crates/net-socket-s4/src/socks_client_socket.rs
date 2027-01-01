// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/socks_client_socket.h` and
//! `net/socket/socks_client_socket.cc`.
//!
//! The SOCKS4 and SOCKS4a handshake is driven by a state machine, as in the C++.
//! The transport socket, the handshake buffers and the state are held in an
//! `Rc<RefCell<_>>`, and the callbacks that the transport and the host
//! resolver get hold a `Weak` to it. That is the Rust form of
//! `base::Unretained(this)`, without a reference cycle.
//!
//! The port relies on the rule that a socket posts its callbacks and never
//! calls them inside the call that starts the operation. The `RefCell` borrow
//! is held during the calls to the transport, so a synchronous callback would
//! find it taken.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use net_base_s2::address_family::AddressFamily;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    ERR_CONNECTION_CLOSED, ERR_IO_PENDING, ERR_SOCKS_CONNECTION_FAILED,
    ERR_SOCKS_CONNECTION_HOST_UNREACHABLE, ERR_UNEXPECTED, OK,
};
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::network_handle::INVALID_NETWORK_HANDLE;
use net_base_s4::io_buffer::{
    DrainableIOBuffer, FillOnceIOBuffer, GrowableIOBuffer, IOBuffer, VectorIOBuffer,
};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::dns_query_type::DnsQueryType;
use net_dns_s1::host_resolver::{HostResolver, ResolveHostParameters, ResolveHostRequest};
use net_dns_s1::resolve_error_info::ResolveErrorInfo;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::socket_tag::SocketTag;
use net_socket_s1::stream_socket::{BeforeConnectCallback, StreamSocket};
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::secure_dns_policy::SecureDnsPolicy;
use net_ssl_s1::ssl_info::SSLInfo;

/// For SOCKS4, the client sends 8 bytes plus the size of the user-id.
const WRITE_HEADER_SIZE: usize = 8;

/// For SOCKS4 the server sends 8 bytes for acknowledgement.
const READ_HEADER_SIZE: usize = 8;

/// Server response codes for SOCKS.
const SERVER_RESPONSE_OK: u8 = 0x5A;
const SERVER_RESPONSE_REJECTED: u8 = 0x5B;
const SERVER_RESPONSE_NOT_REACHABLE: u8 = 0x5C;
const SERVER_RESPONSE_MISMATCHED_USER_ID: u8 = 0x5D;

const SOCKS_VERSION4: u8 = 0x04;
const SOCKS_STREAM_REQUEST: u8 = 0x01;

/// The states of the handshake, as in the C++ `State` enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    ResolveHost,
    ResolveHostComplete,
    HandshakeWrite,
    HandshakeWriteComplete,
    HandshakeRead,
    HandshakeReadComplete,
    None,
}

/// The state that the callbacks of the socket share.
struct Inner {
    /// Points to this state, for the callbacks that the transport and the
    /// resolver keep.
    this: Weak<RefCell<Inner>>,
    transport_socket: Box<dyn StreamSocket>,
    next_state: State,
    /// The callback of the layer above, run when Connect() completes.
    user_callback: Option<CompletionOnceCallback>,
    /// The handshake that is written. `None` once it is sent.
    handshake_write_buf: Option<DrainableIOBuffer>,
    /// The handshake that is read. Sized to the expected reply.
    handshake_read_buf: Option<GrowableIOBuffer>,
    /// The buffer of the read that is pending. It gets the bytes the transport
    /// read.
    pending_read_buf: Option<Rc<FillOnceIOBuffer>>,
    completed_handshake: bool,
    was_ever_used: bool,
    secure_dns_policy: SecureDnsPolicy,
    resolve_host_request: Option<Box<dyn ResolveHostRequest>>,
    destination: HostPortPair,
    network_anonymization_key: NetworkAnonymizationKey,
    priority: RequestPriority,
    resolve_error_info: ResolveErrorInfo,
    net_log: NetLogWithSource<'static>,
    traffic_annotation: NetworkTrafficAnnotationTag,
}

/// The SOCKS client socket implementation. It is a stream socket that runs the
/// SOCKS4 or SOCKS4a handshake on top of another stream socket.
pub struct SOCKSClientSocket<'a> {
    inner: Rc<RefCell<Inner>>,
    socket_base: SocketBase,
    net_log: NetLogWithSource<'static>,
    /// Used to resolve the hostname to which the SOCKS proxy will connect. Not
    /// in `Inner`, whose callbacks must not borrow it.
    host_resolver: &'a dyn HostResolver,
}

impl<'a> SOCKSClientSocket<'a> {
    /// Creates a socket that performs the SOCKS handshake with `destination`
    /// over `transport_socket`.
    ///
    /// `net_log` is the log of the socket. The C++ takes it from the transport
    /// socket. The trait gives that log only for as long as the transport is
    /// borrowed, so the caller passes the same log here.
    #[allow(clippy::too_many_arguments)] // The arguments of the C++ constructor.
    pub fn new(
        transport_socket: Box<dyn StreamSocket>,
        net_log: NetLogWithSource<'static>,
        destination: &HostPortPair,
        network_anonymization_key: &NetworkAnonymizationKey,
        priority: RequestPriority,
        host_resolver: &'a dyn HostResolver,
        secure_dns_policy: SecureDnsPolicy,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> Self {
        let inner = Rc::new_cyclic(|this| {
            RefCell::new(Inner {
                this: this.clone(),
                transport_socket,
                next_state: State::None,
                user_callback: None,
                handshake_write_buf: None,
                handshake_read_buf: None,
                pending_read_buf: None,
                completed_handshake: false,
                was_ever_used: false,
                secure_dns_policy,
                resolve_host_request: None,
                destination: destination.clone(),
                network_anonymization_key: network_anonymization_key.clone(),
                priority,
                resolve_error_info: ResolveErrorInfo::new(OK, false),
                net_log,
                traffic_annotation: *traffic_annotation,
            })
        });
        Self {
            inner,
            socket_base: SocketBase::new(),
            net_log,
            host_resolver,
        }
    }

    /// Returns error information about any host resolution attempt.
    pub fn get_resolve_error_info(&self) -> ResolveErrorInfo {
        self.inner.borrow().resolve_error_info
    }
}

impl Drop for SOCKSClientSocket<'_> {
    /// On destruction Disconnect() is called.
    fn drop(&mut self) {
        StreamSocket::disconnect(self);
    }
}

impl Socket for SOCKSClientSocket<'_> {
    fn base(&self) -> &SocketBase {
        &self.socket_base
    }

    fn base_mut(&mut self) -> &mut SocketBase {
        &mut self.socket_base
    }

    /// Read is called by the transport layer above to read. This can only be
    /// done if the SOCKS handshake is complete.
    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let weak = Rc::downgrade(&self.inner);
        let mut inner = self.inner.borrow_mut();
        debug_assert!(inner.completed_handshake);
        debug_assert_eq!(inner.next_state, State::None);
        let rv = inner
            .transport_socket
            .read(buf, buf_len, on_read_write_complete(weak, callback));
        if rv > 0 {
            inner.was_ever_used = true;
        }
        rv
    }

    /// Passes `callback` directly to the transport. The flag that says the
    /// socket was used is set only when data is read.
    fn read_if_ready(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let mut inner = self.inner.borrow_mut();
        debug_assert!(inner.completed_handshake);
        debug_assert_eq!(inner.next_state, State::None);
        let rv = inner.transport_socket.read_if_ready(buf, buf_len, callback);
        if rv > 0 {
            inner.was_ever_used = true;
        }
        rv
    }

    fn cancel_read_if_ready(&mut self) -> i32 {
        self.inner
            .borrow_mut()
            .transport_socket
            .cancel_read_if_ready()
    }

    /// Write is called by the transport layer. This can only be done if the
    /// SOCKS handshake is complete.
    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        let weak = Rc::downgrade(&self.inner);
        let mut inner = self.inner.borrow_mut();
        debug_assert!(inner.completed_handshake);
        debug_assert_eq!(inner.next_state, State::None);
        let rv = inner.transport_socket.write(
            buf,
            buf_len,
            on_read_write_complete(weak, callback),
            traffic_annotation,
        );
        if rv > 0 {
            inner.was_ever_used = true;
        }
        rv
    }

    fn set_receive_buffer_size(&mut self, size: i32) -> i32 {
        self.inner
            .borrow_mut()
            .transport_socket
            .set_receive_buffer_size(size)
    }

    fn set_send_buffer_size(&mut self, size: i32) -> i32 {
        self.inner
            .borrow_mut()
            .transport_socket
            .set_send_buffer_size(size)
    }
}

impl StreamSocket for SOCKSClientSocket<'_> {
    /// Forwarded to the transport. The C++ base class has no behaviour for it.
    fn set_before_connect_callback(&mut self, before_connect_callback: BeforeConnectCallback) {
        self.inner
            .borrow_mut()
            .transport_socket
            .set_before_connect_callback(before_connect_callback);
    }

    /// Does the SOCKS handshake and completes the protocol.
    fn connect(&mut self, callback: CompletionOnceCallback) -> i32 {
        let mut inner = self.inner.borrow_mut();
        debug_assert!(inner.next_state == State::None);
        debug_assert!(inner.user_callback.is_none());

        // If already connected, then just return OK.
        if inner.completed_handshake {
            return OK;
        }

        inner.next_state = State::ResolveHost;

        inner.net_log.begin_event(NetLogEventType::SocksConnect);

        let rv = inner.do_loop(Some(self.host_resolver), OK);
        if rv == ERR_IO_PENDING {
            inner.user_callback = Some(callback);
        } else {
            inner
                .net_log
                .end_event_with_net_error_code(NetLogEventType::SocksConnect, rv);
        }
        rv
    }

    /// Resets the handshake and disconnects the transport. The resolve request
    /// is released, and so the resolver cancels it, outside the borrow.
    fn disconnect(&mut self) {
        let (request, callback) = {
            let mut inner = self.inner.borrow_mut();
            inner.completed_handshake = false;
            let request = inner.resolve_host_request.take();
            inner.transport_socket.disconnect();

            // Reset other states to make sure they aren't mistakenly used later.
            // These are the states initialized by Connect().
            inner.next_state = State::None;
            (request, inner.user_callback.take())
        };
        drop(request);
        drop(callback);
    }

    fn is_connected(&self) -> bool {
        let inner = self.inner.borrow();
        inner.completed_handshake && inner.transport_socket.is_connected()
    }

    fn is_connected_and_idle(&self) -> bool {
        let inner = self.inner.borrow();
        inner.completed_handshake && inner.transport_socket.is_connected_and_idle()
    }

    fn net_log(&self) -> &NetLogWithSource<'_> {
        &self.net_log
    }

    fn was_ever_used(&self) -> bool {
        self.inner.borrow().was_ever_used
    }

    fn get_negotiated_protocol(&self) -> NextProto {
        self.inner
            .borrow()
            .transport_socket
            .get_negotiated_protocol()
    }

    fn get_ssl_info(&self) -> Option<SSLInfo> {
        self.inner.borrow().transport_socket.get_ssl_info()
    }

    fn get_total_received_bytes(&self) -> i64 {
        self.inner
            .borrow()
            .transport_socket
            .get_total_received_bytes()
    }

    fn apply_socket_tag(&mut self, tag: &SocketTag) {
        self.inner
            .borrow_mut()
            .transport_socket
            .apply_socket_tag(tag);
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        self.inner.borrow().transport_socket.get_peer_address()
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        self.inner.borrow().transport_socket.get_local_address()
    }
}

/// The callback of a read or write of the transport. It sets the flag that the
/// socket was used, when data moved, and then runs the callback of the layer
/// above. The flag is not set when the socket has been dropped.
fn on_read_write_complete(
    weak: Weak<RefCell<Inner>>,
    callback: CompletionOnceCallback,
) -> CompletionOnceCallback {
    Box::new(move |result: i32| {
        debug_assert_ne!(result, ERR_IO_PENDING);
        if result > 0 {
            if let Some(inner) = weak.upgrade() {
                inner.borrow_mut().was_ever_used = true;
            }
        }
        callback(result);
    })
}

/// The callback of the resolver and of the handshake reads and writes. It runs
/// the state machine again, and reports the result when it is final.
fn on_io_complete(weak: &Weak<RefCell<Inner>>, result: i32) {
    let Some(inner_rc) = weak.upgrade() else {
        return;
    };
    let (rv, callback) = {
        let mut inner = inner_rc.borrow_mut();
        debug_assert_ne!(inner.next_state, State::None);
        let rv = inner.do_loop(None, result);
        if rv == ERR_IO_PENDING {
            return;
        }
        inner
            .net_log
            .end_event_with_net_error_code(NetLogEventType::SocksConnect, rv);
        (rv, inner.user_callback.take())
    };
    // The callback may call back into the socket, so it runs outside the borrow.
    do_callback(callback, rv);
}

/// Runs the callback of Connect() with the final result.
fn do_callback(callback: Option<CompletionOnceCallback>, result: i32) {
    debug_assert_ne!(result, ERR_IO_PENDING);
    if let Some(callback) = callback {
        callback(result);
    }
}

impl Inner {
    /// The callback of an operation of the transport, or of the resolver. It
    /// runs the state machine.
    fn io_callback(&self) -> CompletionOnceCallback {
        let weak = self.this.clone();
        Box::new(move |result: i32| on_io_complete(&weak, result))
    }

    /// Runs the state machine until it waits for I/O, or it is done.
    /// The resolver is needed only in the first state, which `connect` runs.
    /// A callback passes `None`.
    fn do_loop(&mut self, host_resolver: Option<&dyn HostResolver>, last_io_result: i32) -> i32 {
        debug_assert_ne!(self.next_state, State::None);
        let mut rv = last_io_result;
        loop {
            let state = self.next_state;
            self.next_state = State::None;
            rv = match state {
                State::ResolveHost => {
                    debug_assert_eq!(OK, rv);
                    match host_resolver {
                        Some(host_resolver) => self.do_resolve_host(host_resolver),
                        None => ERR_UNEXPECTED,
                    }
                }
                State::ResolveHostComplete => self.do_resolve_host_complete(rv),
                State::HandshakeWrite => {
                    debug_assert_eq!(OK, rv);
                    self.do_handshake_write()
                }
                State::HandshakeWriteComplete => self.do_handshake_write_complete(rv),
                State::HandshakeRead => {
                    debug_assert_eq!(OK, rv);
                    self.do_handshake_read()
                }
                State::HandshakeReadComplete => self.do_handshake_read_complete(rv),
                State::None => {
                    // The C++ reaches NOTREACHED() here, which ends the process.
                    // The loop ends with the last result instead.
                    return rv;
                }
            };
            if rv == ERR_IO_PENDING || self.next_state == State::None {
                break;
            }
        }
        rv
    }

    fn do_resolve_host(&mut self, host_resolver: &dyn HostResolver) -> i32 {
        self.next_state = State::ResolveHostComplete;
        // SOCKS4 only supports IPv4 addresses, so only try getting the IPv4
        // addresses for the target host.
        let parameters = ResolveHostParameters {
            dns_query_type: DnsQueryType::A,
            initial_priority: self.priority,
            secure_dns_policy: self.secure_dns_policy,
            ..ResolveHostParameters::default()
        };
        // Not supported yet: targeting a network for SOCKS proxies
        // (crbug.com/516746763).
        let mut request = host_resolver.create_request_for_host_port(
            &self.destination,
            &self.network_anonymization_key,
            INVALID_NETWORK_HANDLE,
            &self.net_log_with_source(),
            &Some(parameters),
        );
        let rv = request.start(self.io_callback());
        self.resolve_host_request = Some(request);
        rv
    }

    /// The net log of the socket, as a reference that does not borrow `self`.
    fn net_log_with_source(&self) -> NetLogWithSource<'static> {
        self.net_log
    }

    fn do_resolve_host_complete(&mut self, result: i32) -> i32 {
        if let Some(request) = &self.resolve_host_request {
            self.resolve_error_info = request.get_resolve_error_info();
        }
        if result != OK {
            // Resolving the hostname failed; fail the request rather than
            // automatically falling back to SOCKS4a (since it can be confusing to
            // see invalid IP addresses being sent to the SOCKS4 server when it
            // doesn't support 4A.)
            return result;
        }

        self.next_state = State::HandshakeWrite;
        OK
    }

    /// Builds the buffer that is to be sent to the server.
    ///
    /// Returns `ERR_UNEXPECTED` where the C++ checks that the resolver gave an
    /// IPv4 address fail.
    fn build_handshake_write_buffer(&self) -> Result<Vec<u8>, i32> {
        let mut port_and_ip = [0u8; 6];
        let destination_port = self.destination.port();
        let request = self.resolve_host_request.as_ref().ok_or(ERR_UNEXPECTED)?;
        let endpoint = request
            .get_address_results()
            .front()
            .ok_or(ERR_UNEXPECTED)?;

        // We disabled IPv6 results when resolving the hostname, so none of the
        // results in the list will be IPv6.
        // Only the first address of the list is used. Trying every address
        // before failing the connect attempt would be more robust, as the C++
        // notes.
        if endpoint.get_family() != AddressFamily::Ipv4 {
            return Err(ERR_UNEXPECTED);
        }
        let address = endpoint.address().bytes().span();
        if address.len() > 4 {
            return Err(ERR_UNEXPECTED);
        }
        // The address is copied into the four bytes of the request.
        let ip = port_and_ip.get_mut(2..6).ok_or(ERR_UNEXPECTED)?;
        if address.len() != ip.len() {
            return Err(ERR_UNEXPECTED);
        }
        ip.copy_from_slice(address);
        port_and_ip[..2].copy_from_slice(&destination_port.to_be_bytes());

        let mut handshake_data = Vec::with_capacity(WRITE_HEADER_SIZE + 1);
        handshake_data.push(SOCKS_VERSION4);
        handshake_data.push(SOCKS_STREAM_REQUEST);
        handshake_data.extend_from_slice(&port_and_ip);
        // Append an empty user ID, which is a nul-terminated string.
        handshake_data.push(0);
        Ok(handshake_data)
    }

    /// Writes the SOCKS handshake data to the underlying socket connection.
    fn do_handshake_write(&mut self) -> i32 {
        self.next_state = State::HandshakeWriteComplete;

        if self.handshake_write_buf.is_none() {
            let data = match self.build_handshake_write_buffer() {
                Ok(data) => data,
                Err(error) => return error,
            };
            let size = data.len();
            let vector_buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(data));
            self.handshake_write_buf = Some(DrainableIOBuffer::new(vector_buffer, size));
        }

        let Some(write_buf) = &self.handshake_write_buf else {
            return ERR_UNEXPECTED;
        };
        // Should only end up here if there's still data left to write.
        debug_assert!(write_buf.size() > 0);
        let size = write_buf.size();
        // The transport writes from a copy of the bytes that are left. It does
        // not keep the buffer after the write completes.
        let pending: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::from_span(write_buf.span()));
        let callback = self.io_callback();
        let traffic_annotation = self.traffic_annotation;
        self.transport_socket
            .write(pending, size, callback, &traffic_annotation)
    }

    fn do_handshake_write_complete(&mut self, result: i32) -> i32 {
        if result < 0 {
            return result;
        }

        // We ignore the case when result is 0, since the underlying Write may
        // return spurious writes while waiting on the socket.
        let Some(write_buf) = &mut self.handshake_write_buf else {
            return ERR_UNEXPECTED;
        };
        write_buf.did_consume(result);
        if write_buf.size() == 0 {
            self.next_state = State::HandshakeRead;
            self.handshake_write_buf = None;
        } else {
            self.next_state = State::HandshakeWrite;
        }

        OK
    }

    fn do_handshake_read(&mut self) -> i32 {
        self.next_state = State::HandshakeReadComplete;

        let read_buf = self.handshake_read_buf.get_or_insert_with(|| {
            let mut buf = GrowableIOBuffer::new();
            buf.set_capacity(READ_HEADER_SIZE as i32);
            buf
        });

        // Should only end up here if there's still data left to read.
        let remaining = read_buf.size();
        debug_assert!(remaining > 0);

        // The transport fills a buffer that it shares, so this read gets one of
        // the size that is left. The bytes it reads are copied back on completion.
        let fill_buf = Rc::new(FillOnceIOBuffer::new(remaining.max(0) as usize));
        self.pending_read_buf = Some(Rc::clone(&fill_buf));
        let shared: Rc<dyn IOBuffer> = fill_buf;
        let callback = self.io_callback();
        self.transport_socket.read(shared, remaining, callback)
    }

    fn do_handshake_read_complete(&mut self, result: i32) -> i32 {
        if result < 0 {
            return result;
        }

        // The underlying socket closed unexpectedly.
        if result == 0 {
            return ERR_CONNECTION_CLOSED;
        }

        let Some(fill_buf) = self.pending_read_buf.take() else {
            return ERR_UNEXPECTED;
        };
        let Some(read_buf) = &mut self.handshake_read_buf else {
            return ERR_UNEXPECTED;
        };
        let Ok(count) = usize::try_from(result) else {
            return ERR_UNEXPECTED;
        };
        let Some(received) = fill_buf.span().get(..count) else {
            return ERR_UNEXPECTED;
        };
        let Some(dest) = read_buf.span_mut().get_mut(..count) else {
            return ERR_UNEXPECTED;
        };
        dest.copy_from_slice(received);
        read_buf.did_consume(result);

        // If the entire buffer hasn't been written to, still need to read more
        // bytes to get the full SOCKS4 handshake.
        if read_buf.size() != 0 {
            self.next_state = State::HandshakeRead;
            return OK;
        }

        // The SOCKS4 server response is the first eight bytes. The port and the
        // address that follow are not used.
        let response = read_buf.span_before_offset().to_vec();
        self.handshake_read_buf = None;

        let (Some(&reserved_null), Some(&code)) = (response.first(), response.get(1)) else {
            return ERR_UNEXPECTED;
        };
        if reserved_null != 0x00 {
            return ERR_SOCKS_CONNECTION_FAILED;
        }

        match code {
            SERVER_RESPONSE_OK => {
                self.completed_handshake = true;
                OK
            }
            SERVER_RESPONSE_REJECTED => ERR_SOCKS_CONNECTION_FAILED,
            SERVER_RESPONSE_NOT_REACHABLE => ERR_SOCKS_CONNECTION_HOST_UNREACHABLE,
            SERVER_RESPONSE_MISMATCHED_USER_ID => ERR_SOCKS_CONNECTION_FAILED,
            _ => ERR_SOCKS_CONNECTION_FAILED,
        }
    }
}

#[cfg(test)]
#[path = "socks_client_socket_tests.rs"]
mod tests;
