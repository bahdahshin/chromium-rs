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
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::socket_descriptor::SocketDescriptor;
use net_socket_s1::socket_performance_watcher::SocketPerformanceWatcher;
use net_socket_s1::socket_tag::SocketTag;
use net_socket_s1::stream_socket::{BeforeConnectCallback, StreamSocket};
use net_socket_s1::transport_client_socket::TransportClientSocket;
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_info::SSLInfo;

use crate::tcp_socket::{TcpSocket, TcpSocketFactory};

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

    /// `TCPClientSocket(addresses, watcher, nqe, net_log, source, network)`:
    /// the socket is made by `factory`, with the watcher, the NetLog and the
    /// source. The network quality estimator of the C++ is not taken, since
    /// the C++ does not use it in `tcp_client_socket.cc`.
    pub fn new_with_socket_factory(
        factory: &dyn TcpSocketFactory,
        addresses: AddressList,
        socket_performance_watcher: Option<Box<dyn SocketPerformanceWatcher>>,
        net_log: Option<&NetLog>,
        source: &NetLogSource,
        network: NetworkHandle,
    ) -> Self {
        let socket = factory.create(socket_performance_watcher, net_log, source);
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

/// `Connect`: the body of [`StreamSocket::connect`]. A user callback that runs
/// inside the socket may call it again, as the C++ tests do.
fn connect_inner(inner: &Rc<RefCell<Inner>>, callback: CompletionOnceCallback) -> i32 {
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
        disconnect_inner(inner);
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

    let rv = do_connect_loop(inner, OK);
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

/// `Disconnect`: the body of [`StreamSocket::disconnect`].
fn disconnect_inner(inner: &Rc<RefCell<Inner>>) {
    do_disconnect(inner);

    // Cancel any pending callbacks. Not done in do_disconnect() because a
    // connect failure must still run the connect callback. The callbacks
    // are dropped outside the borrow.
    let (connect, read, write) = {
        let mut s = inner.borrow_mut();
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

impl StreamSocket for TcpClientSocket {
    fn set_before_connect_callback(&mut self, before_connect_callback: BeforeConnectCallback) {
        let mut s = self.inner.borrow_mut();
        debug_assert_eq!(s.next_connect_state, ConnectState::None);
        s.before_connect_callback = Some(before_connect_callback);
    }

    fn connect(&mut self, callback: CompletionOnceCallback) -> i32 {
        connect_inner(&self.inner, callback)
    }

    fn disconnect(&mut self) {
        disconnect_inner(&self.inner);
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
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use net_base_s1::ip_address::{convert_ipv4_to_ipv4_mapped_ipv6, IPAddress};
    use net_base_s2::net_error_list::{ERR_CONNECTION_REFUSED, ERR_TIMED_OUT};
    use net_base_s3::features::RESTRICT_ABUSE_PORTS_ON_LOCALHOST;
    use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBufferWithSize};
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
    };
    use net_socket_s1::socket::Socket;
    use net_socket_s1::socket_performance_watcher::SocketPerformanceWatcher;

    use super::*;
    use crate::fake_tcp_socket::{
        accepted_socket, boxed, complete_connect, complete_read, connect_pair, ipv4, new_state,
        FakeFactory, SharedState,
    };

    fn annotation() -> &'static NetworkTrafficAnnotationTag {
        Box::leak(Box::new(define_network_traffic_annotation(
            StringLiteralToHash::new("socket_test"),
            "",
        )))
    }

    /// A client socket over a scripted fake, with the state the test checks.
    fn make_socket(addresses: Vec<IPEndPoint>) -> (TcpClientSocket, SharedState) {
        let state = new_state();
        let socket = TcpClientSocket::from_socket_for_network(
            boxed(&state),
            AddressList::from_endpoints(addresses),
            INVALID_NETWORK_HANDLE,
        );
        (socket, state)
    }

    /// A client socket that is connected to `server`, and the state of the
    /// accepted socket that the server gives it. The two states are paired, so
    /// the bytes written on one side arrive on the other.
    fn connected_pair(
        server: IPEndPoint,
    ) -> (TcpClientSocket, SharedState, TcpClientSocket, SharedState) {
        let (mut client, client_state) = make_socket(vec![server.clone()]);
        client_state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(client.connect(Box::new(|_| {})), OK);
        let (accepted, accepted_state) = accepted_socket(server.clone());
        connect_pair(&client_state, &accepted_state);
        let accepted =
            TcpClientSocket::from_connected_socket(accepted.socket, accepted.peer_address);
        (client, client_state, accepted, accepted_state)
    }

    fn buffer(size: usize) -> Rc<dyn IOBuffer> {
        Rc::new(IOBufferWithSize::new(size))
    }

    fn fill_once(size: usize) -> Rc<dyn IOBuffer> {
        Rc::new(FillOnceIOBuffer::new(size))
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

    fn count_entries(state: &SharedState, prefix: &str) -> usize {
        state
            .borrow()
            .log
            .iter()
            .filter(|entry| entry.starts_with(prefix))
            .count()
    }

    #[test]
    fn connect_falls_back_to_the_next_address() {
        let (mut socket, state) = make_socket(vec![ipv4(1, 80), ipv4(2, 81)]);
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
        let (mut socket, state) = make_socket(vec![ipv4(1, 80), ipv4(2, 81)]);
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
        assert_eq!(count_entries(&state, "connect"), 2);
    }

    #[test]
    fn suspend_during_connect_fails_the_connect_and_skips_the_fallback() {
        let (mut socket, state) = make_socket(vec![ipv4(1, 80), ipv4(2, 81)]);
        state.borrow_mut().connect_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();

        assert_eq!(socket.connect(callback), ERR_IO_PENDING);
        socket.on_suspend();

        assert_eq!(*result.borrow(), Some(ERR_NETWORK_IO_SUSPENDED));
        assert_eq!(count_entries(&state, "connect"), 1);
    }

    #[test]
    fn a_pending_connect_completes_through_its_callback() {
        let (mut socket, state) = make_socket(vec![ipv4(1, 80)]);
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
        let (mut socket, state) = make_socket(vec![ipv4(1, 80)]);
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
        let (mut socket, state) = make_socket(vec![ipv4(1, 80)]);
        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);

        state.borrow_mut().write_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        assert_eq!(
            socket.write(buffer(4), 4, callback, annotation()),
            ERR_IO_PENDING
        );

        socket.on_suspend();
        assert_eq!(*result.borrow(), Some(ERR_NETWORK_IO_SUSPENDED));
    }

    #[test]
    fn received_bytes_count_reads_and_reset_on_disconnect() {
        let (mut socket, state) = make_socket(vec![ipv4(1, 80)]);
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
        let (mut socket, state) = make_socket(vec![ipv4(1, 80)]);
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
        let (mut socket, state) = make_socket(vec![ipv4(1, 80)]);
        assert_eq!(socket.bind(&ipv4(3, 9000)), OK);
        assert_eq!(state.borrow().log, ["open", "client_options", "bind 9000"]);

        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);
        // The socket is valid, so it is not opened again.
        assert_eq!(count_entries(&state, "open"), 1);
    }

    #[test]
    fn a_failed_bind_leaves_the_socket_open_without_a_bind_address() {
        let (mut socket, state) = make_socket(vec![ipv4(1, 80)]);
        state.borrow_mut().bind_result = ERR_CONNECTION_REFUSED;
        assert_eq!(socket.bind(&ipv4(3, 9000)), ERR_CONNECTION_REFUSED);
        // The socket was opened before the bind, so it stays open, as in the
        // C++. Its own local address is then reported.
        assert!(state.borrow().valid);
        assert_eq!(socket.get_local_address(), Ok(ipv4(1, 0)));
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn bind_after_connect_started_panics() {
        let (mut socket, state) = make_socket(vec![ipv4(1, 80)]);
        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);
        socket.bind(&ipv4(3, 9000));
    }

    // The tests below are ports of the C++ tests of tcp_client_socket_unittest.cc.
    // The C++ tests use real loopback sockets. Here the kernel's answers are
    // scripted: the test sets the result of each call, and it completes the
    // pending operations. The server side of the C++ tests is not modelled.
    // Where the C++ accepts a connection, the test completes the connect, or it
    // gives the client the socket that the accept would return.

    #[test]
    fn bind_loopback_to_loopback() {
        let server = ipv4(1, 4321);
        let (mut socket, state) = make_socket(vec![server.clone()]);

        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );
        assert_eq!(
            socket.get_local_address().map(|address| *address.address()),
            Ok(IPAddress::ipv4_localhost())
        );

        state.borrow_mut().connect_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        assert_eq!(socket.connect(callback), ERR_IO_PENDING);
        complete_connect(&state, OK);
        assert_eq!(*result.borrow(), Some(OK));
        assert_eq!(state.borrow().connected_to, [server]);

        assert!(socket.is_connected());
        socket.disconnect();
        assert!(!socket.is_connected());
        assert_eq!(socket.get_local_address(), Err(ERR_SOCKET_NOT_CONNECTED));
    }

    #[test]
    fn bind_loopback_to_external() {
        let external = IPEndPoint::new(IPAddress::from_ipv4(72, 14, 213, 105), 80, None);
        let (mut socket, state) = make_socket(vec![external.clone()]);
        state
            .borrow_mut()
            .connect_results
            .push_back(ERR_CONNECTION_REFUSED);

        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );
        assert_eq!(
            state.borrow().bound.as_ref().map(|a| *a.address()),
            Some(IPAddress::ipv4_localhost())
        );

        // The connect is made to the external address, and it fails. The C++
        // may get another error on another system.
        let rv = socket.connect(Box::new(|_| {}));
        assert_ne!(rv, OK);
        assert_eq!(state.borrow().connected_to, [external]);
    }

    #[test]
    fn bind_loopback_to_ipv6() {
        let server = IPEndPoint::new(IPAddress::ipv6_localhost(), 4321, None);
        let (mut socket, state) = make_socket(vec![server.clone()]);
        state
            .borrow_mut()
            .connect_results
            .push_back(ERR_CONNECTION_REFUSED);

        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );
        let rv = socket.connect(Box::new(|_| {}));
        assert_ne!(rv, OK);
        assert_eq!(state.borrow().connected_to, [server]);
    }

    #[test]
    fn was_ever_used() {
        let server = ipv4(1, 4321);
        let (mut socket, state) = make_socket(vec![server.clone()]);
        assert!(!socket.was_ever_used());

        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );

        // Just connecting the socket should not set was_ever_used.
        state.borrow_mut().connect_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        assert_eq!(socket.connect(callback), ERR_IO_PENDING);
        assert!(!socket.was_ever_used());
        complete_connect(&state, OK);
        assert_eq!(*result.borrow(), Some(OK));

        assert!(!socket.was_ever_used());
        assert!(socket.is_connected());

        // Writing some data to the socket _should_ set was_ever_used.
        let request = b"GET / HTTP/1.0";
        let write_buffer: Rc<dyn IOBuffer> = Rc::new(net_base_s4::io_buffer::StringIOBuffer::new(
            request.to_vec(),
        ));
        state
            .borrow_mut()
            .write_results
            .push_back(request.len() as i32);
        assert_eq!(
            socket.write(
                write_buffer,
                request.len() as i32,
                Box::new(|_| {}),
                annotation()
            ),
            request.len() as i32
        );
        assert!(socket.was_ever_used());
        socket.disconnect();
        assert!(!socket.is_connected());
        assert!(socket.was_ever_used());

        // Re-use the socket, which should set was_ever_used to false.
        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );
        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);
        assert!(!socket.was_ever_used());
    }

    #[test]
    fn dns_aliases_persist_for_reuse() {
        let server = ipv4(1, 4321);
        let (mut socket, state) = make_socket(vec![server]);
        assert!(!socket.was_ever_used());
        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );

        // The socket's DNS aliases are unset.
        assert!(socket.get_dns_aliases().is_empty());

        // Set the aliases, and verify that they are set.
        socket.set_dns_aliases(
            ["alias1", "alias2", "host"]
                .into_iter()
                .map(String::from)
                .collect(),
        );
        assert_eq!(
            socket
                .get_dns_aliases()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["alias1", "alias2", "host"]
        );

        // Connect the socket.
        state.borrow_mut().connect_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        assert_eq!(socket.connect(callback), ERR_IO_PENDING);
        assert!(!socket.was_ever_used());
        complete_connect(&state, OK);
        assert_eq!(*result.borrow(), Some(OK));
        assert!(!socket.was_ever_used());
        assert!(socket.is_connected());

        // Write some data to the socket to set was_ever_used, so that the
        // socket can be re-used.
        let request = b"GET / HTTP/1.0";
        let write_buffer: Rc<dyn IOBuffer> = Rc::new(net_base_s4::io_buffer::StringIOBuffer::new(
            request.to_vec(),
        ));
        state
            .borrow_mut()
            .write_results
            .push_back(request.len() as i32);
        assert_eq!(
            socket.write(
                write_buffer,
                request.len() as i32,
                Box::new(|_| {}),
                annotation()
            ),
            request.len() as i32
        );
        assert!(socket.was_ever_used());
        socket.disconnect();
        assert!(!socket.is_connected());
        assert!(socket.was_ever_used());

        // Re-use the socket, and verify that the aliases are still set.
        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );
        state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(socket.connect(Box::new(|_| {})), OK);
        assert!(!socket.was_ever_used());
        assert_eq!(
            socket
                .get_dns_aliases()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["alias1", "alias2", "host"]
        );
    }

    #[test]
    fn block_restricted_address() {
        let port = 4321;
        let histograms = Histograms::default();
        let mut features = FeatureList::default();
        features.set_enabled(&RESTRICT_ABUSE_PORTS_ON_LOCALHOST, true);
        features.set_param(
            &RESTRICT_ABUSE_PORTS_ON_LOCALHOST,
            "localhost_restrict_ports",
            &port.to_string(),
        );
        let addresses_to_test = [
            IPAddress::ipv4_localhost(),
            IPAddress::from_ipv4(127, 0, 0, 2),
            IPAddress::ipv4_all_zeros(),
            IPAddress::ipv6_localhost(),
            IPAddress::ipv6_all_zeros(),
            convert_ipv4_to_ipv4_mapped_ipv6(&IPAddress::ipv4_localhost()).unwrap(),
            convert_ipv4_to_ipv4_mapped_ipv6(&IPAddress::ipv4_all_zeros()).unwrap(),
        ];

        for address in addresses_to_test {
            let (mut socket, state) = make_socket(vec![IPEndPoint::new(address, port, None)]);
            socket.set_features_and_histograms(features.clone(), histograms.clone());

            // The connect is refused before any socket is made.
            assert_eq!(socket.connect(Box::new(|_| {})), ERR_UNSAFE_PORT);
            assert_eq!(count_entries(&state, "open"), 0);
        }

        assert_eq!(histograms.total("Net.RestrictedLocalhostPorts"), 7);
        assert_eq!(
            histograms.count("Net.RestrictedLocalhostPorts", i64::from(port)),
            7
        );
    }

    /// Counts the calls of the performance watcher.
    struct TestSocketPerformanceWatcher {
        connection_changed_count: Rc<Cell<usize>>,
    }

    impl SocketPerformanceWatcher for TestSocketPerformanceWatcher {
        fn should_notify_updated_rtt(&self) -> bool {
            true
        }

        fn on_updated_rtt_available(&mut self, _rtt: TimeDelta) {}

        fn on_connection_changed(&mut self) {
            self.connection_changed_count
                .set(self.connection_changed_count.get() + 1);
        }
    }

    /// Tests if the socket performance watcher is notified if the same socket is
    /// used for a different connection.
    #[test]
    fn test_socket_performance_watcher() {
        let addresses = vec![
            IPEndPoint::new(IPAddress::from_ipv4(72, 14, 213, 0), 0, None),
            IPEndPoint::new(IPAddress::from_ipv4(72, 14, 213, 1), 0, None),
        ];

        let connection_changed_count = Rc::new(Cell::new(0_usize));
        let watcher: Box<dyn SocketPerformanceWatcher> = Box::new(TestSocketPerformanceWatcher {
            connection_changed_count: Rc::clone(&connection_changed_count),
        });

        let state = new_state();
        let factory = FakeFactory {
            state: Rc::clone(&state),
        };
        let mut socket = TcpClientSocket::new_with_socket_factory(
            &factory,
            AddressList::from_endpoints(addresses),
            Some(watcher),
            None,
            &NetLogSource::default(),
            INVALID_NETWORK_HANDLE,
        );

        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );

        // Both attempts fail, so the socket moves to the second address.
        state
            .borrow_mut()
            .connect_results
            .extend([ERR_CONNECTION_REFUSED, ERR_CONNECTION_REFUSED]);
        let rv = socket.connect(Box::new(|_| {}));
        assert_ne!(rv, OK);

        // The watcher hears of the change once: when the second address is tried.
        assert_eq!(connection_changed_count.get(), 1);
    }

    #[test]
    fn suspend_before_connect() {
        let server = ipv4(1, 4321);
        let (mut socket, state) = make_socket(vec![server.clone()]);

        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );
        let mut local_address_result = socket.get_local_address();
        assert_eq!(
            local_address_result.as_ref().map(|a| *a.address()),
            Ok(IPAddress::ipv4_localhost())
        );

        // Entering suspend mode does not affect a socket that has not connected.
        // The bound socket is closed, and the next connect opens it again.
        socket.on_suspend();
        assert!(!state.borrow().valid);

        state.borrow_mut().connect_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        assert_eq!(socket.connect(callback), ERR_IO_PENDING);
        complete_connect(&state, OK);
        assert_eq!(*result.borrow(), Some(OK));

        assert!(socket.is_connected());
        local_address_result = socket.get_local_address();
        assert!(local_address_result.is_ok());
        assert_eq!(state.borrow().connected_to, [server]);
    }

    #[test]
    fn suspend_during_connect() {
        let server = ipv4(1, 4321);
        let (mut socket, state) = make_socket(vec![server]);

        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );
        assert_eq!(
            socket.get_local_address().map(|a| *a.address()),
            Ok(IPAddress::ipv4_localhost())
        );

        // The connect never completes on its own.
        state.borrow_mut().connect_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        assert_eq!(socket.connect(callback), ERR_IO_PENDING);
        socket.on_suspend();
        assert_eq!(*result.borrow(), Some(ERR_NETWORK_IO_SUSPENDED));
    }

    #[test]
    fn suspend_during_connect_multiple_addresses() {
        let addresses = vec![ipv4(1, 4321), ipv4(2, 4321)];
        let (mut socket, state) = make_socket(addresses);

        assert_eq!(
            socket.bind(&IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None)),
            OK
        );
        assert_eq!(
            socket.get_local_address().map(|a| *a.address()),
            Ok(IPAddress::ipv4_localhost())
        );

        state.borrow_mut().connect_results.push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        assert_eq!(socket.connect(callback), ERR_IO_PENDING);
        socket.on_suspend();
        assert_eq!(*result.borrow(), Some(ERR_NETWORK_IO_SUSPENDED));
        // The second address is not tried after the suspend.
        assert_eq!(state.borrow().connected_to.len(), 1);
    }

    #[test]
    fn suspend_while_idle() {
        let (mut client, client_state, mut accepted, accepted_state) =
            connected_pair(ipv4(1, 4321));
        assert!(client.is_connected());
        assert!(accepted.is_connected());

        client.on_suspend();
        accepted.on_suspend();
        // Both sockets are disconnected by the suspend.

        // Check that the client socket is disconnected, and actions fail with
        // ERR_NETWORK_IO_SUSPENDED.
        assert!(!client.is_connected());
        let (callback, _) = recording_callback();
        assert_eq!(
            client.read(buffer(1), 1, callback),
            ERR_NETWORK_IO_SUSPENDED
        );
        let (callback, _) = recording_callback();
        assert_eq!(
            client.write(buffer(1), 1, callback, annotation()),
            ERR_NETWORK_IO_SUSPENDED
        );

        // Check that the accepted socket is disconnected, and actions fail with
        // ERR_NETWORK_IO_SUSPENDED.
        assert!(!accepted.is_connected());
        let (callback, _) = recording_callback();
        assert_eq!(
            accepted.read(buffer(1), 1, callback),
            ERR_NETWORK_IO_SUSPENDED
        );
        let (callback, _) = recording_callback();
        assert_eq!(
            accepted.write(buffer(1), 1, callback, annotation()),
            ERR_NETWORK_IO_SUSPENDED
        );

        // Reconnecting the socket should work. The accepted socket is replaced
        // by the one that the server accepts again; the server is not modelled.
        drop(accepted);
        drop(accepted_state);
        client_state
            .borrow_mut()
            .connect_results
            .push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        assert_eq!(client.connect(callback), ERR_IO_PENDING);
        complete_connect(&client_state, OK);
        assert_eq!(*result.borrow(), Some(OK));
        assert!(client.is_connected());
    }

    #[test]
    fn suspend_during_read() {
        let (mut client, client_state, _accepted, _accepted_state) = connected_pair(ipv4(1, 4321));

        // Start a read. This shouldn't complete, since the other end of the pipe
        // writes no data.
        client_state
            .borrow_mut()
            .read_results
            .push_back(ERR_IO_PENDING);
        let (callback, result) = recording_callback();
        assert_eq!(client.read(buffer(1), 1, callback), ERR_IO_PENDING);
        assert_eq!(*result.borrow(), None);

        // Simulate a suspend event.
        client.on_suspend();
        assert_eq!(*result.borrow(), Some(ERR_NETWORK_IO_SUSPENDED));

        // Check that the client socket really is disconnected.
        assert!(!client.is_connected());
        let (callback, _) = recording_callback();
        assert_eq!(
            client.read(buffer(1), 1, callback),
            ERR_NETWORK_IO_SUSPENDED
        );
        let (callback, _) = recording_callback();
        assert_eq!(
            client.write(buffer(1), 1, callback, annotation()),
            ERR_NETWORK_IO_SUSPENDED
        );
    }

    #[test]
    fn suspend_during_write() {
        let (mut client, client_state, _accepted, _accepted_state) = connected_pair(ipv4(1, 4321));

        // Write to the socket until a write doesn't complete synchronously.
        const BUFFER_SIZE: i32 = 4096;
        client_state
            .borrow_mut()
            .write_results
            .extend([BUFFER_SIZE, BUFFER_SIZE, ERR_IO_PENDING]);
        let write_buffer: Rc<dyn IOBuffer> =
            Rc::new(net_base_s4::io_buffer::VectorIOBuffer::new(vec![
                b'1';
                4096
            ]));
        let result = loop {
            let (callback, result) = recording_callback();
            let rv = client.write(
                Rc::clone(&write_buffer),
                BUFFER_SIZE,
                callback,
                annotation(),
            );
            if rv == ERR_IO_PENDING {
                break result;
            }
            assert!(rv > 0);
        };

        // Simulate a suspend event.
        client.on_suspend();
        assert_eq!(*result.borrow(), Some(ERR_NETWORK_IO_SUSPENDED));

        // Check that the client socket really is disconnected.
        assert!(!client.is_connected());
        let (callback, _) = recording_callback();
        assert_eq!(
            client.read(Rc::clone(&write_buffer), 1, callback),
            ERR_NETWORK_IO_SUSPENDED
        );
        let (callback, _) = recording_callback();
        assert_eq!(
            client.write(Rc::clone(&write_buffer), 1, callback, annotation()),
            ERR_NETWORK_IO_SUSPENDED
        );
    }

    #[test]
    fn suspend_during_read_and_write() {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum ReadCallbackAction {
            None,
            DestroySocket,
            DisconnectSocket,
            ReconnectSocket,
        }

        for read_callback_action in [
            ReadCallbackAction::None,
            ReadCallbackAction::DestroySocket,
            ReadCallbackAction::DisconnectSocket,
            ReadCallbackAction::ReconnectSocket,
        ] {
            let (mut client, client_state, _accepted, _accepted_state) =
                connected_pair(ipv4(1, 4321));

            // Start a read. This shouldn't complete, since the other end of the pipe
            // writes no data.
            client_state
                .borrow_mut()
                .read_results
                .push_back(ERR_IO_PENDING);
            let read_result: Rc<RefCell<Option<i32>>> = Rc::new(RefCell::new(None));
            let connected_in_read: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
            // Used in the ReconnectSocket case, since the callback cannot run a
            // nested message loop.
            let nested_result: Rc<RefCell<Option<i32>>> = Rc::new(RefCell::new(None));
            let nested_rv: Rc<Cell<i32>> = Rc::new(Cell::new(0));

            // The read callback runs inside on_suspend, with no borrow held, and
            // it acts on the socket through the state it shares with it.
            let inner = Rc::clone(&client.inner);
            let read_result_cell = Rc::clone(&read_result);
            let connected_cell = Rc::clone(&connected_in_read);
            let nested_result_cell = Rc::clone(&nested_result);
            let nested_rv_cell = Rc::clone(&nested_rv);
            let read_callback: CompletionOnceCallback = Box::new(move |result| {
                *connected_cell.borrow_mut() = Some(inner.borrow().socket.is_connected());
                match read_callback_action {
                    ReadCallbackAction::None => {}
                    // Destroying the socket disconnects it, which cancels the
                    // pending write callback as well.
                    ReadCallbackAction::DestroySocket | ReadCallbackAction::DisconnectSocket => {
                        disconnect_inner(&inner);
                    }
                    ReadCallbackAction::ReconnectSocket => {
                        let cell = nested_result_cell;
                        let rv = connect_inner(
                            &inner,
                            Box::new(move |result| *cell.borrow_mut() = Some(result)),
                        );
                        nested_rv_cell.set(rv);
                    }
                }
                *read_result_cell.borrow_mut() = Some(result);
            });
            assert_eq!(client.read(buffer(1), 1, read_callback), ERR_IO_PENDING);

            // Write to the socket until a write doesn't complete synchronously.
            client_state
                .borrow_mut()
                .write_results
                .extend([4096, ERR_IO_PENDING]);
            let (write_callback, write_result) = recording_callback();
            assert_eq!(
                client.write(fill_once(4096), 4096, write_callback, annotation()),
                4096
            );
            let (write_callback, write_result2) = recording_callback();
            assert_eq!(
                client.write(fill_once(4096), 4096, write_callback, annotation()),
                ERR_IO_PENDING
            );
            assert_eq!(*write_result.borrow(), None);
            assert_eq!(*write_result2.borrow(), None);

            if read_callback_action == ReadCallbackAction::ReconnectSocket {
                // The nested connect waits, as the server has not accepted yet.
                client_state
                    .borrow_mut()
                    .connect_results
                    .push_back(ERR_IO_PENDING);
            }

            // Simulate a suspend event.
            client.on_suspend();
            assert_eq!(*read_result.borrow(), Some(ERR_NETWORK_IO_SUSPENDED));
            assert_eq!(*connected_in_read.borrow(), Some(false));

            if read_callback_action == ReadCallbackAction::None {
                assert_eq!(*write_result2.borrow(), Some(ERR_NETWORK_IO_SUSPENDED));

                // Check that the client socket really is disconnected.
                assert!(!client.is_connected());
                let (callback, _) = recording_callback();
                assert_eq!(
                    client.read(buffer(1), 1, callback),
                    ERR_NETWORK_IO_SUSPENDED
                );
                let (callback, _) = recording_callback();
                assert_eq!(
                    client.write(buffer(1), 1, callback, annotation()),
                    ERR_NETWORK_IO_SUSPENDED
                );
            } else {
                // Each of the actions taken in the read callback cancels the
                // pending write callback, which is never run.
                assert_eq!(*write_result2.borrow(), None);
            }

            if read_callback_action == ReadCallbackAction::ReconnectSocket {
                // Finish establishing a connection, just to make sure the reconnect
                // case completely works. The server is not modelled, so the connect
                // completes here.
                assert_eq!(nested_rv.get(), ERR_IO_PENDING);
                complete_connect(&client_state, OK);
                assert_eq!(*nested_result.borrow(), Some(OK));
            }
        }
    }

    #[test]
    fn no_connect_attempt_timeout_by_default() {
        // The port has no connect timer, so nothing happens with the time: the
        // connect stays pending, as it does after the 4 minutes of the C++ test.
        let server_address = IPEndPoint::new(IPAddress::ipv4_localhost(), 80, None);
        let (mut socket, state) = make_socket(vec![server_address]);
        state.borrow_mut().connect_results.push_back(ERR_IO_PENDING);

        let (callback, result) = recording_callback();
        assert_eq!(socket.connect(callback), ERR_IO_PENDING);

        // After 4 minutes, the socket should still be connecting.
        assert_eq!(*result.borrow(), None);
        assert!(!socket.is_connected());

        // 1 attempt was made.
        assert_eq!(count_entries(&state, "connect"), 1);
    }
}
