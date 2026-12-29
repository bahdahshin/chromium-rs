// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/webrtc/p2p_async_address_resolver.h` and
//! `.cc`.
//!
//! The C++ class holds a `SharedRemote<P2PSocketManager>` and a `base::Unretained`
//! callback into itself. Here the socket manager is an `Rc` trait object, and the
//! state is shared with the mojo callback through a `Weak` reference, so the
//! callback does nothing once the resolver is dropped.
//!
//! `Start` takes the host name rather than the `webrtc::SocketAddress`. The C++
//! only reads `host_name.hostname()` from it, and `webrtc::SocketAddress` is not
//! in any crate.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::services::network::public::mojom::address_family::AddressFamily as MojomAddressFamily;
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIpAddress;
use chromium_mojom::services::network::public::mojom::p2p::P2PSocketManager;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::{to_address_family, AddressFamily};

/// The done callback, `OnceCallback<void(const std::vector<net::IPAddress>&)>`.
pub type DoneCallback = Box<dyn FnOnce(&[IPAddress])>;

/// `P2PAsyncAddressResolver::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Created,
    Sent,
    Finished,
}

/// The state that the mojo callback reaches through a `Weak`.
struct Inner {
    socket_manager: Rc<dyn P2PSocketManager>,
    state: State,
    done_callback: Option<DoneCallback>,
}

/// `sharing::P2PAsyncAddressResolver`.
pub struct P2PAsyncAddressResolver {
    inner: Rc<RefCell<Inner>>,
}

/// `net::ToAddressFamily` for the family of a `webrtc::SocketAddress`.
///
/// # Panics
///
/// Panics on any value that is not `AF_UNSPEC`, `AF_INET` or `AF_INET6`, as the
/// C++ `NOTREACHED()` does.
fn to_address_family_or_panic(family: i32) -> AddressFamily {
    match to_address_family(family) {
        Some(family) => family,
        None => unreachable!("NOTREACHED: unknown address family {family}"),
    }
}

/// The mojom `net::AddressFamily` of `AddressFamily`, as the C++ typemap maps
/// it.
fn address_family_to_mojom(family: AddressFamily) -> MojomAddressFamily {
    match family {
        AddressFamily::Unspecified => MojomAddressFamily::UNSPECIFIED,
        AddressFamily::Ipv4 => MojomAddressFamily::IPV4,
        AddressFamily::Ipv6 => MojomAddressFamily::IPV6,
    }
}

/// The address length that the C++ mojom traits of `net::IPAddress` accept: no
/// address, IPv4 or IPv6.
fn is_valid_address_length(len: usize) -> bool {
    matches!(len, 0 | 4 | 16)
}

/// `IPAddress` as the typemap reads it. `None` when the traits would reject the
/// whole message.
fn ip_address_from_mojom(address: &MojomIpAddress) -> Option<IPAddress> {
    if !is_valid_address_length(address.address_bytes.len()) {
        return None;
    }
    Some(IPAddress::new(&address.address_bytes))
}

impl P2PAsyncAddressResolver {
    /// `P2PAsyncAddressResolver::P2PAsyncAddressResolver`.
    pub fn new(socket_manager: Rc<dyn P2PSocketManager>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                socket_manager,
                state: State::Created,
                done_callback: None,
            })),
        }
    }

    /// `P2PAsyncAddressResolver::Start`. `hostname` is `host_name.hostname()`
    /// of the C++ `webrtc::SocketAddress`. `address_family` is the optional
    /// `int` of the C++, with the `AF_` values.
    ///
    /// # Panics
    ///
    /// Panics when the resolver was started before, and on an address family
    /// that is not known, as the C++ DCHECK and `NOTREACHED()` do.
    pub fn start(&self, hostname: &str, address_family: Option<i32>, done_callback: DoneCallback) {
        let family = address_family.map(to_address_family_or_panic);
        let socket_manager = {
            let mut inner = self.inner.borrow_mut();
            debug_assert_eq!(inner.state, State::Created);
            inner.state = State::Sent;
            inner.done_callback = Some(done_callback);
            Rc::clone(&inner.socket_manager)
        };
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        socket_manager.get_host_address(
            hostname.to_string(),
            family.map(address_family_to_mojom),
            /*enable_mdns=*/ true,
            Box::new(move |addresses: Vec<MojomIpAddress>| {
                // The mojo message is refused as a whole when one address does not
                // convert. The C++ pipe is then closed, and the callback never runs.
                let Some(addresses) = addresses
                    .iter()
                    .map(ip_address_from_mojom)
                    .collect::<Option<Vec<IPAddress>>>()
                else {
                    return;
                };
                if let Some(inner) = weak.upgrade() {
                    Self::on_response_inner(&inner, &addresses);
                }
            }),
        );
    }

    /// `P2PAsyncAddressResolver::Cancel`. A response that arrives later is
    /// ignored. The done callback is dropped after the state is set, as the C++
    /// `Reset()` does.
    pub fn cancel(&self) {
        let done_callback = {
            let mut inner = self.inner.borrow_mut();
            if inner.state != State::Finished {
                inner.state = State::Finished;
            }
            inner.done_callback.take()
        };
        // Dropping the callback may run code, so it is done without the borrow.
        drop(done_callback);
    }

    /// `P2PAsyncAddressResolver::OnResponse`. Runs the done callback once, when
    /// the resolver is still waiting for the response.
    fn on_response_inner(inner: &Rc<RefCell<Inner>>, addresses: &[IPAddress]) {
        let done_callback = {
            let mut inner = inner.borrow_mut();
            if inner.state != State::Sent {
                return;
            }
            inner.state = State::Finished;
            inner.done_callback.take()
        };
        if let Some(done_callback) = done_callback {
            done_callback(addresses);
        }
    }

    /// The state of the resolver, for tests.
    #[cfg(test)]
    fn state(&self) -> State {
        self.inner.borrow().state
    }
}

impl Drop for P2PAsyncAddressResolver {
    /// `P2PAsyncAddressResolver::~P2PAsyncAddressResolver`.
    fn drop(&mut self) {
        let state = self.inner.borrow().state;
        debug_assert!(state == State::Created || state == State::Finished);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
    use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as MojomIpEndPoint;
    use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
    use chromium_mojom::services::network::public::mojom::p2p::{
        P2PHostAndIPEndPoint, P2PNetworkNotificationClient, P2PPortRange, P2PSocket,
        P2PSocketClient, P2PSocketType,
    };
    use std::cell::Cell;

    /// The callback of a `GetHostAddress` call.
    type HostCallback = Box<dyn FnOnce(Vec<MojomIpAddress>)>;

    /// A socket manager that keeps the callback of each `GetHostAddress` call.
    #[derive(Default)]
    struct FakeSocketManager {
        calls: RefCell<Vec<(String, Option<MojomAddressFamily>, bool)>>,
        pending: RefCell<Vec<HostCallback>>,
    }

    impl FakeSocketManager {
        /// Answers the oldest pending `GetHostAddress` call.
        fn respond(&self, addresses: Vec<MojomIpAddress>) {
            let callback = self.pending.borrow_mut().remove(0);
            callback(addresses);
        }
    }

    impl P2PSocketManager for FakeSocketManager {
        fn start_network_notifications(
            &self,
            _client: PendingRemote<dyn P2PNetworkNotificationClient>,
        ) {
            panic!("the resolver does not start network notifications");
        }

        fn get_host_address(
            &self,
            host_name: String,
            address_family: Option<MojomAddressFamily>,
            enable_mdns: bool,
            callback: Box<dyn FnOnce(Vec<MojomIpAddress>)>,
        ) {
            self.calls
                .borrow_mut()
                .push((host_name, address_family, enable_mdns));
            self.pending.borrow_mut().push(callback);
        }

        fn create_socket(
            &self,
            _type: P2PSocketType,
            _local_address: MojomIpEndPoint,
            _port_range: P2PPortRange,
            _remote_address: P2PHostAndIPEndPoint,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
            _client: PendingRemote<dyn P2PSocketClient>,
            _socket: PendingReceiver<dyn P2PSocket>,
        ) {
            panic!("the resolver does not create sockets");
        }
    }

    fn mojom_address(bytes: &[u8]) -> MojomIpAddress {
        MojomIpAddress {
            address_bytes: bytes.to_vec(),
        }
    }

    #[test]
    fn start_asks_for_the_host_with_mdns_and_no_family() {
        let manager = Rc::new(FakeSocketManager::default());
        let resolver = P2PAsyncAddressResolver::new(manager.clone());
        resolver.start("host.local", None, Box::new(|_: &[IPAddress]| {}));
        let calls = manager.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0], ("host.local".to_string(), None, true));
        assert_eq!(resolver.state(), State::Sent);
        resolver.cancel();
    }

    #[test]
    fn start_passes_the_address_family() {
        let manager = Rc::new(FakeSocketManager::default());
        let resolver = P2PAsyncAddressResolver::new(manager.clone());
        resolver.start("192.0.2.1", Some(10), Box::new(|_: &[IPAddress]| {}));
        let calls = manager.calls.borrow();
        assert_eq!(calls[0].1, Some(MojomAddressFamily::IPV6));
        resolver.cancel();
    }

    #[test]
    fn response_runs_the_done_callback_once() {
        let manager = Rc::new(FakeSocketManager::default());
        let resolver = P2PAsyncAddressResolver::new(manager.clone());
        let received: Rc<RefCell<Vec<IPAddress>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&received);
        resolver.start(
            "host.local",
            Some(2),
            Box::new(move |addresses: &[IPAddress]| {
                sink.borrow_mut().extend_from_slice(addresses);
            }),
        );
        manager.respond(vec![mojom_address(&[192, 0, 2, 7])]);
        assert_eq!(*received.borrow(), vec![IPAddress::from_ipv4(192, 0, 2, 7)]);
        assert_eq!(resolver.state(), State::Finished);
    }

    #[test]
    fn cancel_stops_a_later_response() {
        let manager = Rc::new(FakeSocketManager::default());
        let resolver = P2PAsyncAddressResolver::new(manager.clone());
        let called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&called);
        resolver.start(
            "host.local",
            None,
            Box::new(move |_: &[IPAddress]| flag.set(true)),
        );
        resolver.cancel();
        assert_eq!(resolver.state(), State::Finished);
        manager.respond(vec![mojom_address(&[192, 0, 2, 7])]);
        assert!(!called.get());
    }

    #[test]
    fn address_of_an_invalid_length_stops_the_response() {
        let manager = Rc::new(FakeSocketManager::default());
        let resolver = P2PAsyncAddressResolver::new(manager.clone());
        let called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&called);
        resolver.start(
            "host.local",
            None,
            Box::new(move |_: &[IPAddress]| flag.set(true)),
        );
        manager.respond(vec![mojom_address(&[1, 2, 3])]);
        assert!(!called.get());
        assert_eq!(resolver.state(), State::Sent);
        resolver.cancel();
    }

    #[test]
    fn cancelled_before_start_is_dropped_quietly() {
        let manager = Rc::new(FakeSocketManager::default());
        let resolver = P2PAsyncAddressResolver::new(manager.clone());
        assert_eq!(resolver.state(), State::Created);
        resolver.cancel();
        assert_eq!(resolver.state(), State::Finished);
        drop(resolver);
        assert!(manager.calls.borrow().is_empty());
    }

    #[test]
    fn dropping_after_the_response_is_allowed() {
        let manager = Rc::new(FakeSocketManager::default());
        let resolver = P2PAsyncAddressResolver::new(manager.clone());
        resolver.start("host.local", None, Box::new(|_: &[IPAddress]| {}));
        manager.respond(Vec::new());
        assert_eq!(resolver.state(), State::Finished);
        drop(resolver);
    }
}
