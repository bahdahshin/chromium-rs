// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/tcp_client_socket.{h,cc}`, for Linux and ChromeOS.
//!
//! The C++ callbacks are bound to `this` with `base::Unretained`. Here the
//! state that the callbacks change lives in an `Rc<RefCell<Inner>>`. The
//! socket's callbacks hold a `Weak` to it, and each callback takes the user's
//! callback out of the state and runs it after the borrow has ended. A user
//! callback can therefore call back into the socket.
//!
//! The C++ `base::WeakPtr` checks are replaced by a generation counter. It
//! changes where C++ calls `InvalidateWeakPtrs()`, in `DoDisconnect`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    ERR_ABORTED, ERR_FAILED, ERR_IO_PENDING, ERR_NETWORK_IO_SUSPENDED, ERR_SOCKET_NOT_CONNECTED,
    ERR_UNSAFE_PORT, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use net_base_s4::address_list::AddressList;
use net_base_s4::io_buffer::IOBuffer;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s8::port_util::is_port_allowed_for_ip_endpoint;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::socket_descriptor::SocketDescriptor;
use net_socket_s1::socket_tag::SocketTag;
use net_socket_s1::stream_socket::{BeforeConnectCallback, StreamSocket};
use net_socket_s1::transport_client_socket::TransportClientSocket;
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_info::SSLInfo;

use crate::tcp_socket::TcpSocket;

/// Histogram of the latency of a connect attempt that succeeded, in
/// milliseconds. `DEPRECATED_UMA_HISTOGRAM_MEDIUM_TIMES` in the C++.
pub const CONNECT_ATTEMPT_LATENCY_SUCCESS: &str = "Net.TcpConnectAttempt.Latency.Success";
/// Histogram of the latency of a connect attempt that failed.
pub const CONNECT_ATTEMPT_LATENCY_ERROR: &str = "Net.TcpConnectAttempt.Latency.Error";

/// `ConnectState` of the C++ class: the states of the connect state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConnectState {
    Connect,
    ConnectComplete,
    None,
}

/// The state that the socket's callbacks change. Every field is the C++
/// member of the same name, in snake case.
struct Inner {
    socket: Box<dyn TcpSocket>,
    /// Local address the socket is bound to. `None` if `bind` was not called.
    bind_address: Option<IPEndPoint>,
    /// The addresses to try in order.
    addresses: AddressList,
    /// Index in `addresses` of the current attempt, or -1.
    current_address_index: i32,
    connect_callback: Option<CompletionOnceCallback>,
    read_callback: Option<CompletionOnceCallback>,
    write_callback: Option<CompletionOnceCallback>,
    next_connect_state: ConnectState,
    /// The socket was disconnected, and has not been reconnected since.
    previously_disconnected: bool,
    total_received_bytes: i64,
    before_connect_callback: Option<BeforeConnectCallback>,
    was_ever_used: bool,
    /// Set when the socket was closed on suspend. Reads and writes then fail
    /// with `ERR_NETWORK_IO_SUSPENDED` until `connect` or `disconnect`.
    was_disconnected_on_suspend: bool,
    /// When the latest connect attempt started.
    start_connect_attempt: Option<TimeTicks>,
    /// The network the socket must be bound to, or `INVALID_NETWORK_HANDLE`.
    network: NetworkHandle,
    /// The feature flags that `IsPortAllowedForIpEndpoint` reads. The C++ uses
    /// the global list; the default list has no restrictions.
    features: FeatureList,
    /// Where the histograms of this socket are recorded.
    histograms: Histograms,
    /// Changes where the C++ invalidates its weak pointers.
    weak_generation: u64,
    /// The socket's own callbacks use this to reach the state.
    self_weak: Weak<RefCell<Inner>>,
}

/// The time of the monotonic clock, as the C++ `TimeTicks::Now()`.
fn now_ticks() -> TimeTicks {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = *ORIGIN.get_or_init(Instant::now);
    let micros = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

/// Completion callback that the socket runs for a connect, read or write.
type SocketCallback = Box<dyn FnOnce(i32)>;

/// Makes the callback that the socket runs when the connect completes.
fn connect_completion(weak: Weak<RefCell<Inner>>) -> CompletionOnceCallback {
    Box::new(move |result| {
        if let Some(inner) = weak.upgrade() {
            did_complete_connect(&inner, result);
        }
    })
}

/// Makes the callback that the socket runs when a read completes.
fn read_completion(weak: Weak<RefCell<Inner>>) -> SocketCallback {
    Box::new(move |result| {
        if let Some(inner) = weak.upgrade() {
            did_complete_read(&inner, result);
        }
    })
}

/// Makes the callback that the socket runs when a write completes.
fn write_completion(weak: Weak<RefCell<Inner>>) -> SocketCallback {
    Box::new(move |result| {
        if let Some(inner) = weak.upgrade() {
            did_complete_write(&inner, result);
        }
    })
}

/// `OpenSocket`: opens the socket of `family` and applies the network binding
/// and the client options. A failed binding closes the socket again.
fn open_socket(s: &mut Inner, family: AddressFamily) -> i32 {
    debug_assert!(!s.socket.is_valid());
    if let Err(rv) = s.socket.open(family) {
        return rv;
    }
    if s.network != INVALID_NETWORK_HANDLE {
        if let Err(rv) = s.socket.bind_to_network(s.network) {
            s.socket.close();
            return rv;
        }
    }
    s.socket.set_default_options_for_client();
    OK
}

/// `DoConnect`: starts the attempt to the current address.
fn do_connect(inner: &Rc<RefCell<Inner>>) -> i32 {
    // First part: everything that uses the socket and no user callback.
    let (endpoint, before_connect) = {
        let mut guard = inner.borrow_mut();
        let s = &mut *guard;
        let Some(endpoint) = usize::try_from(s.current_address_index)
            .ok()
            .and_then(|index| s.addresses.endpoints().get(index).cloned())
        else {
            debug_assert!(false, "current_address_index is out of range");
            return ERR_FAILED;
        };

        if s.previously_disconnected {
            s.was_ever_used = false;
            s.previously_disconnected = false;
        }

        s.next_connect_state = ConnectState::ConnectComplete;

        if !is_port_allowed_for_ip_endpoint(&s.features, &s.histograms, &endpoint) {
            return ERR_UNSAFE_PORT;
        }

        if !s.socket.is_valid() {
            let rv = open_socket(s, endpoint.get_family());
            if rv != OK {
                return rv;
            }
            if let Some(bind_address) = s.bind_address.clone() {
                if let Err(rv) = s.socket.bind(&bind_address) {
                    s.socket.close();
                    return rv;
                }
            }
        }
        (endpoint, s.before_connect_callback.clone())
    };

    // The before-connect callback runs with no borrow held, since it may call
    // back into this socket.
    if let Some(before_connect) = before_connect {
        let rv = before_connect();
        debug_assert_ne!(rv, ERR_IO_PENDING);
        if rv != OK {
            return rv;
        }
    }

    let mut guard = inner.borrow_mut();
    let s = &mut *guard;
    // The performance watcher hears of a change only when the socket is reused
    // for another address.
    if s.current_address_index != 0 {
        if let Some(watcher) = s.socket.socket_performance_watcher() {
            watcher.on_connection_changed();
        }
    }

    s.start_connect_attempt = Some(now_ticks());

    connect_internal(s, &endpoint)
}

/// `ConnectInternal`: calls the connect of the socket. The C++ tests override
/// it, to make a socket that never connects.
fn connect_internal(s: &mut Inner, endpoint: &IPEndPoint) -> i32 {
    s.socket
        .connect(endpoint, connect_completion(s.self_weak.clone()))
}

/// `DoConnectComplete`: decides whether to try the next address.
fn do_connect_complete(inner: &Rc<RefCell<Inner>>, result: i32) -> i32 {
    {
        let mut guard = inner.borrow_mut();
        if let Some(start) = guard.start_connect_attempt.take() {
            emit_connect_attempt_histograms(&guard, start, result);
        }
    }

    if result == OK {
        return OK; // Done!
    }

    // Don't try the next address if entering suspend mode.
    if result == ERR_NETWORK_IO_SUSPENDED {
        return result;
    }

    // Close whatever partially connected socket we currently have.
    do_disconnect(inner);

    let mut guard = inner.borrow_mut();
    let s = &mut *guard;
    // Try to fall back to the next address in the list.
    let next_index = s.current_address_index.saturating_add(1);
    if usize::try_from(next_index).is_ok_and(|next| next < s.addresses.size()) {
        s.next_connect_state = ConnectState::Connect;
        s.current_address_index = next_index;
        return OK;
    }

    // Otherwise there is nothing to fall back to, so give up.
    result
}

/// `DoConnectLoop`: runs the connect state machine until it waits or ends.
fn do_connect_loop(inner: &Rc<RefCell<Inner>>, result: i32) -> i32 {
    debug_assert_ne!(inner.borrow().next_connect_state, ConnectState::None);

    let mut rv = result;
    loop {
        let state = {
            let mut s = inner.borrow_mut();
            let state = s.next_connect_state;
            s.next_connect_state = ConnectState::None;
            state
        };
        match state {
            ConnectState::Connect => {
                debug_assert_eq!(OK, rv);
                rv = do_connect(inner);
            }
            ConnectState::ConnectComplete => {
                rv = do_connect_complete(inner, rv);
            }
            ConnectState::None => break,
        }
        if rv == ERR_IO_PENDING || inner.borrow().next_connect_state == ConnectState::None {
            break;
        }
    }
    rv
}

/// `DidCompleteConnect`: the socket finished one connect attempt.
fn did_complete_connect(inner: &Rc<RefCell<Inner>>, result: i32) {
    debug_assert_eq!(
        inner.borrow().next_connect_state,
        ConnectState::ConnectComplete
    );
    debug_assert_ne!(result, ERR_IO_PENDING);
    debug_assert!(inner.borrow().connect_callback.is_some());

    let rv = do_connect_loop(inner, result);
    if rv != ERR_IO_PENDING {
        let callback = {
            let mut s = inner.borrow_mut();
            s.socket.end_logging_multiple_connect_attempts(rv);
            s.connect_callback.take()
        };
        if let Some(callback) = callback {
            callback(rv);
        }
    }
}

/// `DidCompleteRead`: the socket finished a read.
fn did_complete_read(inner: &Rc<RefCell<Inner>>, result: i32) {
    let callback = {
        let mut s = inner.borrow_mut();
        debug_assert!(s.read_callback.is_some());
        if result > 0 {
            s.total_received_bytes += i64::from(result);
        }
        s.read_callback.take()
    };
    did_complete_read_write(inner, callback, result);
}

/// `DidCompleteWrite`: the socket finished a write.
fn did_complete_write(inner: &Rc<RefCell<Inner>>, result: i32) {
    let callback = {
        let mut s = inner.borrow_mut();
        debug_assert!(s.write_callback.is_some());
        s.write_callback.take()
    };
    did_complete_read_write(inner, callback, result);
}

/// `DidCompleteReadWrite`: marks the socket as used, then runs `callback`.
fn did_complete_read_write(
    inner: &Rc<RefCell<Inner>>,
    callback: Option<CompletionOnceCallback>,
    result: i32,
) {
    if result > 0 {
        inner.borrow_mut().was_ever_used = true;
    }
    if let Some(callback) = callback {
        callback(result);
    }
}

/// `DoDisconnect`: disconnects, but keeps the address index and the bind
/// address. Used by `disconnect` and after a failed attempt.
fn do_disconnect(inner: &Rc<RefCell<Inner>>) {
    let mut guard = inner.borrow_mut();
    let s = &mut *guard;
    if let Some(start) = s.start_connect_attempt.take() {
        emit_connect_attempt_histograms(s, start, ERR_ABORTED);
    }

    s.total_received_bytes = 0;

    // If connecting or already connected, record that the socket has been
    // disconnected.
    s.previously_disconnected = s.socket.is_valid() && s.current_address_index >= 0;
    s.socket.close();

    // Invalidate the weak pointers.
    s.weak_generation = s.weak_generation.wrapping_add(1);
}

/// `EmitConnectAttemptHistograms`: records how long the attempt took.
fn emit_connect_attempt_histograms(s: &Inner, start: TimeTicks, result: i32) {
    // The C++ DCHECKs that the attempt is running. Here the caller holds it.
    let duration = now_ticks() - start;
    let name = if result == OK {
        CONNECT_ATTEMPT_LATENCY_SUCCESS
    } else {
        CONNECT_ATTEMPT_LATENCY_ERROR
    };
    s.histograms.record(name, duration.in_millis());
}

/// A client socket that uses TCP as the transport layer.
pub struct TcpClientSocket {
    inner: Rc<RefCell<Inner>>,
    /// The DNS aliases of the socket.
    base: SocketBase,
    /// The NetLog of the socket. Copied from the socket when it is created.
    net_log: NetLogWithSource<'static>,
}

impl TcpClientSocket {
    /// `TCPClientSocket(connected_socket, peer_address)`: adopts a connected
    /// socket, and then acts as if `connect` had been called. `TCPServerSocket`
    /// uses this for each accepted connection.
    pub fn from_connected_socket(
        connected_socket: Box<dyn TcpSocket>,
        peer_address: IPEndPoint,
    ) -> Self {
        Self::new_internal(
            connected_socket,
            AddressList::from_endpoint(peer_address),
            0,
            None,
            INVALID_NETWORK_HANDLE,
        )
    }

    /// `TCPClientSocket(unconnected_socket, addresses, bound_address, ...)`:
    /// adopts a socket that may be bound. The network quality estimator of
    /// the C++ constructor is unused there, and it is not taken here.
    pub fn from_unconnected_socket(
        unconnected_socket: Box<dyn TcpSocket>,
        addresses: AddressList,
        bound_address: Option<IPEndPoint>,
    ) -> Self {
        Self::new_internal(
            unconnected_socket,
            addresses,
            -1,
            bound_address,
            INVALID_NETWORK_HANDLE,
        )
    }

    /// The constructor that binds the socket to a network. The C++ one creates
    /// its `TCPSocket` from the watcher, the NetLog and the source. Here the
    /// caller creates the socket, and it is passed in.
    pub fn from_socket_for_network(
        socket: Box<dyn TcpSocket>,
        addresses: AddressList,
        network: NetworkHandle,
    ) -> Self {
        Self::new_internal(socket, addresses, -1, None, network)
    }

    /// `CreateFromBoundSocket`: a client socket from a bound socket that is
    /// not connected.
    pub fn create_from_bound_socket(
        bound_socket: Box<dyn TcpSocket>,
        addresses: AddressList,
        bound_address: IPEndPoint,
    ) -> Box<Self> {
        Box::new(Self::new_internal(
            bound_socket,
            addresses,
            -1,
            Some(bound_address),
            INVALID_NETWORK_HANDLE,
        ))
    }

    /// The main constructor. `current_address_index` is the index in
    /// `addresses` of the server that `socket` is connected to, or -1 if it is
    /// not connected.
    fn new_internal(
        socket: Box<dyn TcpSocket>,
        addresses: AddressList,
        current_address_index: i32,
        bind_address: Option<IPEndPoint>,
        network: NetworkHandle,
    ) -> Self {
        let net_log = socket.net_log();
        let inner = Rc::new_cyclic(|weak| {
            RefCell::new(Inner {
                socket,
                bind_address,
                addresses,
                current_address_index,
                connect_callback: None,
                read_callback: None,
                write_callback: None,
                next_connect_state: ConnectState::None,
                previously_disconnected: false,
                total_received_bytes: 0,
                before_connect_callback: None,
                was_ever_used: false,
                was_disconnected_on_suspend: false,
                start_connect_attempt: None,
                network,
                features: FeatureList::default(),
                histograms: Histograms::default(),
                weak_generation: 0,
                self_weak: weak.clone(),
            })
        });
        {
            let mut s = inner.borrow_mut();
            if s.socket.is_valid() {
                s.socket.set_default_options_for_client();
            }
        }
        TcpClientSocket {
            inner,
            base: SocketBase::new(),
            net_log,
        }
    }

    /// Sets the feature flags and the histograms that this socket uses. The C++
    /// reads the global ones. The default has no port restrictions.
    pub fn set_features_and_histograms(&mut self, features: FeatureList, histograms: Histograms) {
        let mut s = self.inner.borrow_mut();
        s.features = features;
        s.histograms = histograms;
    }

    /// `ReadCommon`: shared by `read` and `read_if_ready`.
    fn read_common(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        read_if_ready: bool,
    ) -> i32 {
        let weak = {
            let s = self.inner.borrow();
            debug_assert!(s.read_callback.is_none());
            if s.was_disconnected_on_suspend {
                return ERR_NETWORK_IO_SUSPENDED;
            }
            s.self_weak.clone()
        };

        let result = {
            let mut s = self.inner.borrow_mut();
            let complete = read_completion(weak);
            if read_if_ready {
                s.socket.read_if_ready(buf, buf_len, complete)
            } else {
                s.socket.read(buf, buf_len, complete)
            }
        };

        let mut s = self.inner.borrow_mut();
        if result == ERR_IO_PENDING {
            s.read_callback = Some(callback);
        } else if result > 0 {
            s.was_ever_used = true;
            s.total_received_bytes += i64::from(result);
        }
        result
    }

    /// `OnSuspend`: called when the machine suspends. If the socket is
    /// connected or connecting, its pending and later operations fail with
    /// `ERR_NETWORK_IO_SUSPENDED` until it is reconnected.
    ///
    /// The C++ observes the power monitor on every platform except Android.
    /// Registering with a power monitor is left to the caller, which calls
    /// this method on suspend.
    pub fn on_suspend(&mut self) {
        let inner = Rc::clone(&self.inner);

        if inner.borrow().next_connect_state != ConnectState::None {
            inner.borrow_mut().socket.close();
            did_complete_connect(&inner, ERR_NETWORK_IO_SUSPENDED);
            return;
        }

        // Nothing to do. Use is_valid() rather than is_connected(), as the C++.
        if !inner.borrow().socket.is_valid() {
            return;
        }

        // Use close() rather than disconnect(), which would change the state.
        let write_callback = {
            let mut s = inner.borrow_mut();
            s.socket.close();
            s.was_disconnected_on_suspend = true;
            // The write callback is taken now. The read callback can reconnect
            // the socket and start a new write, which must not see this one.
            s.write_callback.take()
        };

        // The C++ takes a weak pointer here. Its generation changes if a
        // callback disconnects the socket.
        let generation = inner.borrow().weak_generation;

        if inner.borrow().read_callback.is_some() {
            did_complete_read(&inner, ERR_NETWORK_IO_SUSPENDED);
        }

        let still_connected_to_this = inner.borrow().weak_generation == generation;
        if still_connected_to_this {
            if let Some(write_callback) = write_callback {
                write_callback(ERR_NETWORK_IO_SUSPENDED);
            }
        }
    }

    /// `SocketDescriptorForTesting`: the descriptor of the socket, for tests.
    pub fn socket_descriptor_for_testing(&self) -> SocketDescriptor {
        self.inner.borrow().socket.socket_descriptor_for_testing()
    }
}

impl Drop for TcpClientSocket {
    /// `~TCPClientSocket`: disconnects. The C++ also removes the power
    /// observer, which the caller does when it registers it.
    fn drop(&mut self) {
        self.disconnect();
    }
}

impl Socket for TcpClientSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SocketBase {
        &mut self.base
    }

    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.read_common(buf, buf_len, callback, false)
    }

    fn read_if_ready(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.read_common(buf, buf_len, callback, true)
    }

    fn cancel_read_if_ready(&mut self) -> i32 {
        // The C++ DCHECKs that a read is pending. The callback is dropped
        // outside the borrow.
        let callback = {
            let mut s = self.inner.borrow_mut();
            debug_assert!(s.read_callback.is_some());
            s.read_callback.take()
        };
        drop(callback);
        self.inner.borrow_mut().socket.cancel_read_if_ready()
    }

    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        let weak = {
            let s = self.inner.borrow();
            debug_assert!(s.write_callback.is_none());
            if s.was_disconnected_on_suspend {
                return ERR_NETWORK_IO_SUSPENDED;
            }
            s.self_weak.clone()
        };

        let result = self.inner.borrow_mut().socket.write(
            buf,
            buf_len,
            write_completion(weak),
            traffic_annotation,
        );

        let mut s = self.inner.borrow_mut();
        if result == ERR_IO_PENDING {
            s.write_callback = Some(callback);
        } else if result > 0 {
            s.was_ever_used = true;
        }
        result
    }

    fn set_receive_buffer_size(&mut self, size: i32) -> i32 {
        self.inner.borrow_mut().socket.set_receive_buffer_size(size)
    }

    fn set_send_buffer_size(&mut self, size: i32) -> i32 {
        self.inner.borrow_mut().socket.set_send_buffer_size(size)
    }
}

impl StreamSocket for TcpClientSocket {
    fn set_before_connect_callback(&mut self, before_connect_callback: BeforeConnectCallback) {
        let mut s = self.inner.borrow_mut();
        debug_assert_eq!(s.next_connect_state, ConnectState::None);
        s.before_connect_callback = Some(before_connect_callback);
    }

    fn connect(&mut self, callback: CompletionOnceCallback) -> i32 {
        let inner = Rc::clone(&self.inner);

        // If connecting or already connected, then just return OK.
        {
            let s = inner.borrow();
            if s.socket.is_valid() && s.current_address_index >= 0 {
                return OK;
            }
            debug_assert!(s.read_callback.is_none());
            debug_assert!(s.write_callback.is_none());
        }

        let was_disconnected_on_suspend = inner.borrow().was_disconnected_on_suspend;
        if was_disconnected_on_suspend {
            self.disconnect();
            inner.borrow_mut().was_disconnected_on_suspend = false;
        }

        {
            let mut guard = inner.borrow_mut();
            let s = &mut *guard;
            s.socket
                .start_logging_multiple_connect_attempts(&s.addresses);
            // Start with the first address in the list.
            s.next_connect_state = ConnectState::Connect;
            s.current_address_index = 0;
        }

        let rv = do_connect_loop(&inner, OK);
        if rv == ERR_IO_PENDING {
            inner.borrow_mut().connect_callback = Some(callback);
        } else {
            inner
                .borrow_mut()
                .socket
                .end_logging_multiple_connect_attempts(rv);
        }
        rv
    }

    fn disconnect(&mut self) {
        do_disconnect(&self.inner);

        // Cancel any pending callbacks. Not done in do_disconnect() because a
        // connect failure must still run the connect callback. The callbacks
        // are dropped outside the borrow.
        let (connect, read, write) = {
            let mut s = self.inner.borrow_mut();
            s.current_address_index = -1;
            s.bind_address = None;
            s.was_disconnected_on_suspend = false;
            (
                s.connect_callback.take(),
                s.read_callback.take(),
                s.write_callback.take(),
            )
        };
        drop((connect, read, write));
    }

    fn is_connected(&self) -> bool {
        self.inner.borrow().socket.is_connected()
    }

    fn is_connected_and_idle(&self) -> bool {
        self.inner.borrow().socket.is_connected_and_idle()
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        self.inner.borrow().socket.get_peer_address()
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        let s = self.inner.borrow();
        if !s.socket.is_valid() {
            if let Some(bind_address) = &s.bind_address {
                return Ok(bind_address.clone());
            }
            return Err(ERR_SOCKET_NOT_CONNECTED);
        }
        s.socket.get_local_address()
    }

    fn net_log(&self) -> &NetLogWithSource<'_> {
        &self.net_log
    }

    fn was_ever_used(&self) -> bool {
        self.inner.borrow().was_ever_used
    }

    fn get_negotiated_protocol(&self) -> NextProto {
        NextProto::ProtoUnknown
    }

    fn get_ssl_info(&self) -> Option<SSLInfo> {
        None
    }

    fn get_total_received_bytes(&self) -> i64 {
        self.inner.borrow().total_received_bytes
    }

    fn apply_socket_tag(&mut self, tag: &SocketTag) {
        self.inner.borrow_mut().socket.apply_socket_tag(tag);
    }
}

impl TransportClientSocket for TcpClientSocket {
    /// `Bind`: binds the socket before it connects. Panics if the socket is
    /// already connecting or bound, as the C++ `NOTREACHED()` does.
    fn bind(&mut self, address: &IPEndPoint) -> i32 {
        let mut guard = self.inner.borrow_mut();
        let s = &mut *guard;
        if s.current_address_index >= 0 || s.bind_address.is_some() {
            // Cannot bind the socket if it is already connected or connecting.
            panic!("NOTREACHED: bind on a connected or connecting TCPClientSocket");
        }

        if !s.socket.is_valid() {
            let rv = open_socket(s, address.get_family());
            if rv != OK {
                return rv;
            }
        }

        if let Err(rv) = s.socket.bind(address) {
            return rv;
        }

        s.bind_address = Some(address.clone());
        OK
    }

    fn set_no_delay(&mut self, no_delay: bool) -> bool {
        self.inner.borrow_mut().socket.set_no_delay(no_delay)
    }

    fn set_keep_alive(&mut self, enable: bool, delay_secs: i32) -> bool {
        self.inner
            .borrow_mut()
            .socket
            .set_keep_alive(enable, delay_secs)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use net_base_s1::ip_address::IPAddress;
    use net_base_s2::net_error_list::{ERR_CONNECTION_REFUSED, ERR_TIMED_OUT};
    use net_base_s4::io_buffer::IOBufferWithSize;
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
    };
    use net_socket_s1::socket_performance_watcher::SocketPerformanceWatcher;

    use super::*;
    use crate::tcp_socket::{AcceptedTcpSocket, TcpAcceptCallback};

    /// A scripted `TcpSocket`. The test sets the results, and completes the
    /// pending operations itself. The log records the calls in order.
    #[derive(Default)]
    struct State {
        log: Vec<String>,
        valid: bool,
        /// Results of the next connect calls. `ERR_IO_PENDING` keeps the
        /// callback for the test to run.
        connect_results: VecDeque<i32>,
        pending_connect: Option<CompletionOnceCallback>,
        read_results: VecDeque<i32>,
        pending_read: Option<CompletionOnceCallback>,
        write_results: VecDeque<i32>,
        pending_write: Option<CompletionOnceCallback>,
        bind_result: i32,
    }

    struct FakeSocket {
        state: Rc<RefCell<State>>,
    }

    fn log(state: &Rc<RefCell<State>>, entry: String) {
        state.borrow_mut().log.push(entry);
    }

    fn endpoint(last_octet: u8, port: u16) -> IPEndPoint {
        IPEndPoint::new(IPAddress::from_ipv4(127, 0, 0, last_octet), port, None)
    }

    impl TcpSocket for FakeSocket {
        fn net_log(&self) -> NetLogWithSource<'static> {
            NetLogWithSource::default()
        }
        fn adopt_unconnected_socket(&mut self, _socket: SocketDescriptor) -> Result<(), i32> {
            Ok(())
        }
        fn open(&mut self, _family: AddressFamily) -> Result<(), i32> {
            log(&self.state, "open".to_string());
            self.state.borrow_mut().valid = true;
            Ok(())
        }
        fn is_valid(&self) -> bool {
            self.state.borrow().valid
        }
        fn set_ipv6_only(&mut self, _ipv6_only: bool) -> Result<(), i32> {
            Ok(())
        }
        fn set_default_options_for_server(&mut self) -> Result<(), i32> {
            Ok(())
        }
        fn set_default_options_for_client(&mut self) {
            log(&self.state, "client_options".to_string());
        }
        fn bind(&mut self, address: &IPEndPoint) -> Result<(), i32> {
            log(&self.state, format!("bind {}", address.port()));
            let code = self.state.borrow().bind_result;
            if code == OK {
                Ok(())
            } else {
                Err(code)
            }
        }
        fn bind_to_network(&mut self, _network: NetworkHandle) -> Result<(), i32> {
            Ok(())
        }
        fn listen(&mut self, _backlog: i32) -> Result<(), i32> {
            Ok(())
        }
        fn close(&mut self) {
            log(&self.state, "close".to_string());
            let mut s = self.state.borrow_mut();
            s.valid = false;
            // A closed socket never runs its callbacks.
            s.pending_connect = None;
            s.pending_read = None;
            s.pending_write = None;
        }
        fn get_local_address(&self) -> Result<IPEndPoint, i32> {
            Ok(endpoint(1, 0))
        }
        fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
            Ok(endpoint(2, 80))
        }
        fn connect(&mut self, endpoint: &IPEndPoint, callback: CompletionOnceCallback) -> i32 {
            log(&self.state, format!("connect {}", endpoint.port()));
            let result = self
                .state
                .borrow_mut()
                .connect_results
                .pop_front()
                .unwrap_or(ERR_FAILED);
            if result == ERR_IO_PENDING {
                self.state.borrow_mut().pending_connect = Some(callback);
            }
            result
        }
        fn is_connected(&self) -> bool {
            self.state.borrow().valid
        }
        fn is_connected_and_idle(&self) -> bool {
            self.state.borrow().valid
        }
        fn set_keep_alive(&mut self, _enable: bool, _delay: i32) -> bool {
            true
        }
        fn set_no_delay(&mut self, _no_delay: bool) -> bool {
            true
        }
        fn socket_performance_watcher(&mut self) -> Option<&mut dyn SocketPerformanceWatcher> {
            None
        }
        fn start_logging_multiple_connect_attempts(&mut self, _addresses: &AddressList) {
            log(&self.state, "start_logging".to_string());
        }
        fn end_logging_multiple_connect_attempts(&mut self, result: i32) {
            log(&self.state, format!("end_logging {result}"));
        }
        fn read(
            &mut self,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            callback: CompletionOnceCallback,
        ) -> i32 {
            let result = self
                .state
                .borrow_mut()
                .read_results
                .pop_front()
                .unwrap_or(ERR_FAILED);
            if result == ERR_IO_PENDING {
                self.state.borrow_mut().pending_read = Some(callback);
            }
            result
        }
        fn read_if_ready(
            &mut self,
            buf: Rc<dyn IOBuffer>,
            buf_len: i32,
            callback: CompletionOnceCallback,
        ) -> i32 {
            self.read(buf, buf_len, callback)
        }
        fn cancel_read_if_ready(&mut self) -> i32 {
            self.state.borrow_mut().pending_read = None;
            OK
        }
        fn write(
            &mut self,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            callback: CompletionOnceCallback,
            _traffic_annotation: &NetworkTrafficAnnotationTag,
        ) -> i32 {
            let result = self
                .state
                .borrow_mut()
                .write_results
                .pop_front()
                .unwrap_or(ERR_FAILED);
            if result == ERR_IO_PENDING {
                self.state.borrow_mut().pending_write = Some(callback);
            }
            result
        }
        fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
            OK
        }
        fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
            OK
        }
        fn socket_descriptor_for_testing(&self) -> SocketDescriptor {
            -1
        }
        fn apply_socket_tag(&mut self, _tag: &SocketTag) {}
        fn accept(&mut self, _callback: TcpAcceptCallback) -> Result<AcceptedTcpSocket, i32> {
            Err(ERR_FAILED)
        }
        fn detach_from_thread(&mut self) {}
    }

    /// A client socket over a scripted fake, with the state the test checks.
    fn make_socket(addresses: Vec<IPEndPoint>) -> (TcpClientSocket, Rc<RefCell<State>>) {
        let state = Rc::new(RefCell::new(State::default()));
        let fake = FakeSocket {
            state: Rc::clone(&state),
        };
        let socket = TcpClientSocket::from_socket_for_network(
            Box::new(fake),
            AddressList::from_endpoints(addresses),
            INVALID_NETWORK_HANDLE,
        );
        (socket, state)
    }

    fn buffer(size: usize) -> Rc<dyn IOBuffer> {
        Rc::new(IOBufferWithSize::new(size))
    }

    /// Runs a pending connect callback, after the state has been released.
    fn complete_connect(state: &Rc<RefCell<State>>, result: i32) {
        let callback = state.borrow_mut().pending_connect.take();
        if let Some(callback) = callback {
            callback(result);
        }
    }

    fn complete_read(state: &Rc<RefCell<State>>, result: i32) {
        let callback = state.borrow_mut().pending_read.take();
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// A callback that records its result in the returned cell.
    fn recording_callback() -> (CompletionOnceCallback, Rc<RefCell<Option<i32>>>) {
        let cell = Rc::new(RefCell::new(None));
        let seen = Rc::clone(&cell);
        (
            Box::new(move |result| *seen.borrow_mut() = Some(result)),
            cell,
        )
    }

    #[test]
    fn connect_falls_back_to_the_next_address() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80), endpoint(2, 81)]);
        state
            .borrow_mut()
            .connect_results
            .extend([ERR_CONNECTION_REFUSED, OK]);

        assert_eq!(socket.connect(Box::new(|_| {})), OK);
        assert_eq!(
            state.borrow().log,
            [
                "start_logging",
                "open",
                "client_options",
                "connect 80",
                "close",
                "open",
                "client_options",
                "connect 81",
                "end_logging 0",
            ]
        );
        assert!(socket.is_connected());
    }

    #[test]
    fn connect_returns_the_last_error_when_every_address_fails() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80), endpoint(2, 81)]);
        state
            .borrow_mut()
            .connect_results
            .extend([ERR_CONNECTION_REFUSED, ERR_TIMED_OUT]);

        assert_eq!(socket.connect(Box::new(|_| {})), ERR_TIMED_OUT);
        assert!(!socket.is_connected());
        assert_eq!(
            state.borrow().log.last().map(String::as_str),
            Some("end_logging -7")
        );
        // Both addresses were tried, and the socket was closed after each.
        let connects = state
            .borrow()
            .log
            .iter()
            .filter(|entry| entry.starts_with("connect"))
            .count();
        assert_eq!(connects, 2);
    }

    #[test]
    fn suspend_during_connect_fails_the_connect_and_skips_the_fallback() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80), endpoint(2, 81)]);
        state.borrow_mut().connect_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();

        assert_eq!(socket.connect(callback), ERR_IO_PENDING);
        socket.on_suspend();

        assert_eq!(*result.borrow(), Some(ERR_NETWORK_IO_SUSPENDED));
        let connects = state
            .borrow()
            .log
            .iter()
            .filter(|entry| entry.starts_with("connect"))
            .count();
        assert_eq!(connects, 1);
    }

    #[test]
    fn a_pending_connect_completes_through_its_callback() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80)]);
        state.borrow_mut().connect_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();

        assert_eq!(socket.connect(callback), ERR_IO_PENDING);
        assert_eq!(*result.borrow(), None);
        complete_connect(&state, OK);
        assert_eq!(*result.borrow(), Some(OK));
        assert!(!socket.was_ever_used());
    }

    #[test]
    fn read_after_suspend_fails_until_the_socket_connects_again() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80)]);
        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);

        socket.on_suspend();
        assert_eq!(
            socket.read(buffer(8), 8, Box::new(|_| {})),
            ERR_NETWORK_IO_SUSPENDED
        );

        // Connect disconnects the suspended socket, and then connects again.
        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);
        state.borrow_mut().read_results.push_back(3);
        assert_eq!(socket.read(buffer(8), 8, Box::new(|_| {})), 3);
    }

    #[test]
    fn suspend_during_write_fails_the_pending_write() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80)]);
        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);

        state.borrow_mut().write_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        let annotation =
            define_network_traffic_annotation(StringLiteralToHash::new("socket_test"), "");
        assert_eq!(
            socket.write(buffer(4), 4, callback, &annotation),
            ERR_IO_PENDING
        );

        socket.on_suspend();
        assert_eq!(*result.borrow(), Some(ERR_NETWORK_IO_SUSPENDED));
    }

    #[test]
    fn received_bytes_count_reads_and_reset_on_disconnect() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80)]);
        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);

        state.borrow_mut().read_results.push_back(5);
        assert_eq!(socket.read(buffer(8), 8, Box::new(|_| {})), 5);
        assert_eq!(socket.get_total_received_bytes(), 5);
        assert!(socket.was_ever_used());

        socket.disconnect();
        assert_eq!(socket.get_total_received_bytes(), 0);
    }

    #[test]
    fn a_pending_read_completes_through_its_callback() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80)]);
        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);

        state.borrow_mut().read_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        assert_eq!(socket.read(buffer(8), 8, callback), ERR_IO_PENDING);
        complete_read(&state, 7);

        assert_eq!(*result.borrow(), Some(7));
        assert_eq!(socket.get_total_received_bytes(), 7);
    }

    #[test]
    fn bind_opens_the_socket_and_the_connect_reuses_it() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80)]);
        assert_eq!(socket.bind(&endpoint(3, 9000)), OK);
        assert_eq!(state.borrow().log, ["open", "client_options", "bind 9000"]);

        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);
        // The socket is valid, so it is not opened again.
        let opens = state
            .borrow()
            .log
            .iter()
            .filter(|entry| entry.as_str() == "open")
            .count();
        assert_eq!(opens, 1);
    }

    #[test]
    fn a_failed_bind_leaves_the_socket_open_without_a_bind_address() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80)]);
        state.borrow_mut().bind_result = ERR_CONNECTION_REFUSED;
        assert_eq!(socket.bind(&endpoint(3, 9000)), ERR_CONNECTION_REFUSED);
        // The socket was opened before the bind, so it stays open, as in the
        // C++. Its own local address is then reported.
        assert!(state.borrow().valid);
        assert_eq!(socket.get_local_address(), Ok(endpoint(1, 0)));
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn bind_after_connect_started_panics() {
        let (mut socket, state) = make_socket(vec![endpoint(1, 80)]);
        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);
        socket.bind(&endpoint(3, 9000));
    }
}
