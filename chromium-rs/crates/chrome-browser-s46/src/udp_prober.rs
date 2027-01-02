// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/net/network_diagnostics/udp_prober.{h,cc}`.
//!
//! The prober sends `data` over a UDP socket to a host, then waits for a reply
//! and reports how the probe ended.
//!
//! Differences from the C++:
//! - `UdpProber::start` takes the `TaskQueue` that runs the probe. The C++ uses
//!   the current sequence, and this crate has no current sequence.
//! - The thread checks (`CHECK_CURRENTLY_ON(BrowserThread::UI)`) are not
//!   ported. The probe runs only on the queue it is given.
//! - `data` is copied into the prober. The C++ keeps a span of the caller's
//!   memory. The bytes sent are the same.
//! - A callback that arrives after the probe has ended is dropped. The C++
//!   invalidates its weak pointers at that point.
//! - The transient network anonymization key of the host lookup is built from
//!   a random nonce.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::bindings::{self, Receiver, Remote};
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojoUnguessableToken;
use chromium_mojom::services::network::public::mojom::address_list::AddressList;
use chromium_mojom::services::network::public::mojom::host_resolver::{
    DnsQueryType, HostResolverHost, ResolveHostParameters, ResolveHostParameters_CacheUsage,
};
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MojoMutableTag;
use chromium_mojom::services::network::public::mojom::network_anonymization_key::{
    NetworkAnonymizationKey, NonEmptyNetworkAnonymizationKey,
};
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use chromium_mojom::services::network::public::mojom::network_isolation_partition::NetworkIsolationPartition;
use chromium_mojom::services::network::public::mojom::network_param::HostPortPair as MojoHostPortPair;
use chromium_mojom::services::network::public::mojom::schemeful_site::SchemefulSite;
use chromium_mojom::services::network::public::mojom::udp_socket::{UDPSocket, UDPSocketListener};
use chromium_mojom::url::mojom::origin::Origin;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_TIMED_OUT, OK};
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s1::network_context_getter::NetworkContextGetter;
use services_network_s3::simple_host_resolver::{self, SimpleHostResolver};

#[cfg(test)]
mod fake_network_context;
#[cfg(test)]
mod fake_udp_socket;
#[cfg(test)]
mod tests;

/// `UdpProber::ProbeExitEnum`: how a probe ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeExitEnum {
    /// `kDnsFailure`.
    DnsFailure,
    /// `kConnectFailure`.
    ConnectFailure,
    /// `kSendFailure`.
    SendFailure,
    /// `kNetworkErrorOnReceiveFailure`.
    NetworkErrorOnReceiveFailure,
    /// `kMojoDisconnectFailure`.
    MojoDisconnectFailure,
    /// `kNoDataReceivedFailure`.
    NoDataReceivedFailure,
    /// `kTimeout`.
    Timeout,
    /// `kSuccess`.
    Success,
}

/// `UdpProber::UdpProbeCompleteCallback`: `(int result, ProbeExitEnum)`.
pub type UdpProbeCompleteCallback = Box<dyn FnOnce(i32, ProbeExitEnum)>;

/// `UdpProber`: a probe that is running. Dropping it ends the probe, and the
/// callback is not run.
pub struct UdpProber {
    imp: Rc<UdpProberImpl>,
}

impl UdpProber {
    /// `UdpProber::Start()`: resolves `host_port_pair`, then sends `data` to
    /// it over UDP and waits for a reply. The probe ends after
    /// `timeout_after_host_resolution` from the end of the resolution, or when
    /// the reply or an error arrives.
    ///
    /// Panics where the C++ `CHECK`s fail: when `data` is empty, when
    /// `host_port_pair` is empty, or when the network context is missing.
    pub fn start(
        queue: TaskQueue,
        network_context_getter: NetworkContextGetter,
        host_port_pair: HostPortPair,
        data: &[u8],
        tag: NetworkTrafficAnnotationTag,
        timeout_after_host_resolution: TimeDelta,
        callback: UdpProbeCompleteCallback,
    ) -> Box<UdpProber> {
        let imp = UdpProberImpl::new(
            queue,
            network_context_getter,
            host_port_pair,
            data,
            tag,
            timeout_after_host_resolution,
            callback,
        );
        Box::new(UdpProber { imp })
    }

    /// Whether the probe has ended, and its callback has run or will not run.
    /// The C++ class has no such method.
    pub fn is_finished(&self) -> bool {
        self.imp.finished.get()
    }
}

/// `UdpProberImpl`. The C++ hands out weak pointers to this object. Here the
/// callbacks hold a `Weak` and check `finished` through [`live`].
struct UdpProberImpl {
    weak_self: Weak<UdpProberImpl>,
    queue: TaskQueue,
    network_context_getter: NetworkContextGetter,
    host_port_pair: HostPortPair,
    /// Data to be sent. Moved out when the send starts.
    data: RefCell<Vec<u8>>,
    tag: NetworkTrafficAnnotationTag,
    timeout_after_host_resolution: TimeDelta,
    /// The timer that ends the probe with `Timeout`.
    timer: Cell<Option<TaskId>>,
    /// Host resolver used for DNS lookup.
    host_resolver: RefCell<Option<Box<dyn SimpleHostResolver>>>,
    /// The UDP socket, as seen from the prober.
    udp_socket_remote: RefCell<Option<Remote<dyn UDPSocket>>>,
    /// Receives the replies of the socket.
    udp_socket_listener_receiver: RefCell<Option<Receiver<dyn UDPSocketListener>>>,
    /// Invoked once when the probe ends.
    callback: RefCell<Option<UdpProbeCompleteCallback>>,
    /// Set by `on_done`. Later callbacks do nothing.
    finished: Cell<bool>,
}

/// The weak pointers of the C++ callbacks: `None` once the object is gone or
/// the probe has ended.
fn live(weak: &Weak<UdpProberImpl>) -> Option<Rc<UdpProberImpl>> {
    weak.upgrade().filter(|prober| !prober.finished.get())
}

/// Receives the replies of the socket. It holds only a `Weak` to the prober, so
/// that the receiver does not keep the prober alive.
struct ListenerTarget {
    prober: Weak<UdpProberImpl>,
}

impl UDPSocketListener for ListenerTarget {
    fn on_received(&self, result: i32, src_addr: Option<IPEndPoint>, data: Option<Vec<u8>>) {
        if let Some(prober) = live(&self.prober) {
            prober.on_received(result, src_addr, data);
        }
    }
}

/// `UdpProberImpl::UdpProberImpl()`.
impl UdpProberImpl {
    fn new(
        queue: TaskQueue,
        network_context_getter: NetworkContextGetter,
        host_port_pair: HostPortPair,
        data: &[u8],
        tag: NetworkTrafficAnnotationTag,
        timeout_after_host_resolution: TimeDelta,
        callback: UdpProbeCompleteCallback,
    ) -> Rc<UdpProberImpl> {
        assert!(!data.is_empty(), "the probe needs data to send");
        assert!(!host_port_pair.is_empty(), "the probe needs a host");
        let imp = Rc::new_cyclic(|weak| UdpProberImpl {
            weak_self: weak.clone(),
            queue,
            network_context_getter,
            host_port_pair,
            data: RefCell::new(data.to_vec()),
            tag,
            timeout_after_host_resolution,
            timer: Cell::new(None),
            host_resolver: RefCell::new(None),
            udp_socket_remote: RefCell::new(None),
            udp_socket_listener_receiver: RefCell::new(None),
            callback: RefCell::new(Some(callback)),
            finished: Cell::new(false),
        });
        imp.start_host_resolution();
        imp
    }

    /// The start of the constructor: resolves the host name. The DNS lookup
    /// uses A records only, and never the cache.
    fn start_host_resolution(&self) {
        let network_context = self.network_context();
        let host_resolver = simple_host_resolver::create(network_context, self.queue.clone());

        // The resolver host parameter source must be unset or set to ANY for
        // DNS queries to work with the BuiltInDnsClientEnabled policy disabled
        // (b/353448388).
        let parameters = ResolveHostParameters {
            dns_query_type: DnsQueryType::A,
            cache_usage: ResolveHostParameters_CacheUsage::DISALLOWED,
            ..Default::default()
        };
        let host = HostResolverHost::HostPortPair(MojoHostPortPair {
            host: self.host_port_pair.host().to_string(),
            port: self.host_port_pair.port(),
        });
        let weak = self.weak_self.clone();
        host_resolver.resolve_host(
            host,
            transient_network_anonymization_key(),
            Some(parameters),
            Box::new(
                move |result, _resolve_error_info, resolved_addresses, _endpoints| {
                    if let Some(prober) = live(&weak) {
                        prober.on_host_resolution_complete(result, resolved_addresses);
                    }
                },
            ),
        );
        *self.host_resolver.borrow_mut() = Some(host_resolver);
    }

    /// `UdpProberImpl::NetworkContext()`: the result of the getter.
    fn network_context(&self) -> Rc<dyn NetworkContext> {
        (self.network_context_getter)().expect("the network context must be set")
    }

    /// `OnHostResolutionComplete()`: processes the result of the DNS lookup.
    fn on_host_resolution_complete(&self, result: i32, resolved_addresses: AddressList) {
        if result != OK {
            assert!(resolved_addresses.addresses.is_empty());
            self.on_done(result, ProbeExitEnum::DnsFailure);
            return;
        }
        assert!(!resolved_addresses.addresses.is_empty());

        let network_context = self.network_context();

        let (pending_remote, pending_receiver) = bindings::pipe::<dyn UDPSocket>(&self.queue);
        let remote = pending_remote.bind();
        let weak = self.weak_self.clone();
        remote.set_disconnect_handler(disconnect_handler(&weak));
        *self.udp_socket_remote.borrow_mut() = Some(remote);

        let (pending_listener, listener_pipe) =
            bindings::pipe::<dyn UDPSocketListener>(&self.queue);
        let listener_receiver = listener_pipe.bind(Rc::new(ListenerTarget {
            prober: weak.clone(),
        }));
        listener_receiver.set_disconnect_handler(disconnect_handler(&weak));
        *self.udp_socket_listener_receiver.borrow_mut() = Some(listener_receiver);

        network_context.create_udp_socket(pending_receiver, Some(pending_listener));

        let timer_weak = weak.clone();
        let timer = self
            .queue
            .post_delayed(self.timeout_after_host_resolution, move || {
                if let Some(prober) = live(&timer_weak) {
                    prober.on_done(ERR_TIMED_OUT, ProbeExitEnum::Timeout);
                }
            });
        self.timer.set(Some(timer));

        let remote_addr = resolved_addresses.addresses[0].clone();
        let connect_weak = weak.clone();
        self.with_socket(|socket| {
            socket.call(move |udp_socket| {
                udp_socket.connect(
                    remote_addr,
                    None,
                    Box::new(move |result, _local_addr_out| {
                        if let Some(prober) = live(&connect_weak) {
                            prober.on_connect_complete(result);
                        }
                    }),
                );
            });
        });
    }

    /// `OnConnectComplete()`: on success the socket is connected, and the data
    /// is sent.
    fn on_connect_complete(&self, result: i32) {
        if result != OK {
            self.on_done(result, ProbeExitEnum::ConnectFailure);
            return;
        }
        let data = std::mem::take(&mut *self.data.borrow_mut());
        let tag = self.mutable_tag();
        let weak = self.weak_self.clone();
        self.with_socket(|socket| {
            socket.call(move |udp_socket| {
                udp_socket.send(
                    data,
                    tag,
                    Box::new(move |result| {
                        if let Some(prober) = live(&weak) {
                            prober.on_send_complete(result);
                        }
                    }),
                );
            });
        });
    }

    /// `OnSendComplete()`: on success the socket is ready to receive one
    /// datagram.
    fn on_send_complete(&self, result: i32) {
        if result != OK {
            self.on_done(result, ProbeExitEnum::SendFailure);
            return;
        }
        self.with_socket(|socket| {
            socket.call(|udp_socket| udp_socket.receive_more(1));
        });
    }

    /// `OnReceived()`: a reply arrived. Any non-empty reply counts, and its
    /// content is not checked.
    fn on_received(&self, result: i32, _src_ip: Option<IPEndPoint>, data: Option<Vec<u8>>) {
        if result != OK {
            self.on_done(result, ProbeExitEnum::NetworkErrorOnReceiveFailure);
            return;
        }
        match data {
            Some(data) if !data.is_empty() => self.on_done(OK, ProbeExitEnum::Success),
            // `ERR_FAILED` is reported even if `result` is OK when no data is
            // received.
            _ => self.on_done(ERR_FAILED, ProbeExitEnum::NoDataReceivedFailure),
        }
    }

    /// `OnDone()`: ends the probe. The socket, the listener and the resolver
    /// are released, then the callback runs once.
    fn on_done(&self, result: i32, probe_exit_enum: ProbeExitEnum) {
        if self.finished.replace(true) {
            return;
        }
        if let Some(timer) = self.timer.take() {
            self.queue.cancel(timer);
        }
        // Each value is taken out of its cell before it is dropped, since a
        // drop can run code that uses the prober.
        let listener = self.udp_socket_listener_receiver.borrow_mut().take();
        drop(listener);
        let socket = self.udp_socket_remote.borrow_mut().take();
        drop(socket);
        let resolver = self.host_resolver.borrow_mut().take();
        drop(resolver);

        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(result, probe_exit_enum);
        }
    }

    /// `OnDisconnect()`: a pipe to the socket or the listener broke.
    fn on_disconnect(&self) {
        self.on_done(ERR_FAILED, ProbeExitEnum::MojoDisconnectFailure);
    }

    /// Runs `call` on the socket's remote. The socket exists until the probe
    /// ends, and the callers run only before that.
    fn with_socket(&self, call: impl FnOnce(&Remote<dyn UDPSocket>)) {
        let socket = self.udp_socket_remote.borrow();
        call(
            socket
                .as_ref()
                .expect("the socket exists until the probe ends"),
        );
    }

    /// The traffic annotation as the mojom type of the socket calls.
    fn mutable_tag(&self) -> MojoMutableTag {
        MojoMutableTag {
            unique_id_hash_code: self.tag.unique_id_hash_code as u32,
        }
    }
}

impl Drop for UdpProberImpl {
    /// Cancels the timer, as the C++ destruction of its `OneShotTimer` does.
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            self.queue.cancel(timer);
        }
    }
}

/// The disconnect handler of the socket and of the listener. Its call ends the
/// probe with `MojoDisconnectFailure`.
fn disconnect_handler(weak: &Weak<UdpProberImpl>) -> impl FnOnce() + 'static {
    let weak = weak.clone();
    move || {
        if let Some(prober) = live(&weak) {
            prober.on_disconnect();
        }
    }
}

/// `net::NetworkAnonymizationKey::CreateTransient()`: a non-empty key whose top
/// frame site is a new opaque origin, so no other request shares it. The
/// origin's nonce is the random token.
fn transient_network_anonymization_key() -> NetworkAnonymizationKey {
    let token = UnguessableToken::create(&SystemRandom).token();
    let opaque_origin = Origin {
        scheme: String::new(),
        host: String::new(),
        port: 0,
        nonce_if_opaque: Some(MojoUnguessableToken {
            high: token.high,
            low: token.low,
        }),
    };
    NetworkAnonymizationKey::NonEmpty(NonEmptyNetworkAnonymizationKey {
        top_frame_site: SchemefulSite {
            site_as_origin: opaque_origin,
        },
        is_cross_site: false,
        nonce: None,
        network_isolation_partition: NetworkIsolationPartition::default(),
    })
}

#[cfg(test)]
mod transient_key_tests {
    use super::*;

    #[test]
    fn transient_keys_have_an_opaque_site_and_no_nonce() {
        let first = transient_network_anonymization_key();
        let second = transient_network_anonymization_key();
        assert_ne!(first, second, "each transient key has its own origin");
        for key in [first, second] {
            let NetworkAnonymizationKey::NonEmpty(key) = key else {
                panic!("the transient key is non-empty");
            };
            let origin = key.top_frame_site.site_as_origin;
            assert!(origin.scheme.is_empty() && origin.host.is_empty());
            assert!(origin.nonce_if_opaque.is_some());
            assert!(key.nonce.is_none());
            assert!(!key.is_cross_site);
        }
    }
}
