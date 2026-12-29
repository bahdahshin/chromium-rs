// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/webrtc/mdns_responder_adapter.{h,cc}`.
//!
//! [`MdnsResponderAdapter`] implements WebRTC's mDNS responder interface on top
//! of the network service's `MdnsResponder` mojo interface.
//!
//! Differences from the C++:
//! - `webrtc::MdnsResponderInterface` is WebRTC's class, which is not in this
//!   tree. The interface is the trait [`MdnsResponderInterface`] with the
//!   callbacks of WebRTC.
//! - `webrtc::IPAddress` is represented by `net::IPAddress`. The conversion
//!   `RtcIPAddressToNetIPAddress` keeps the address bytes, so it is the identity.
//! - `mojo::Remote` is the [`MdnsRemote`] trait, which adds the `is_bound` and
//!   `is_connected` checks of the remote.

use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIPAddress;
use chromium_mojom::services::network::public::mojom::mdns_responder::MdnsResponder;
use net_base_s1::ip_address::IPAddress;

/// `webrtc::MdnsResponderInterface::NameCreatedCallback`: the address and the
/// name. The name is empty when the responder is not available.
pub type NameCreatedCallback = Box<dyn FnOnce(&IPAddress, &str)>;

/// `webrtc::MdnsResponderInterface::NameRemovedCallback`.
pub type NameRemovedCallback = Box<dyn FnOnce(bool)>;

/// `webrtc::MdnsResponderInterface`.
pub trait MdnsResponderInterface {
    /// `CreateNameForAddress(addr, callback)`.
    fn create_name_for_address(&self, addr: &IPAddress, callback: NameCreatedCallback);

    /// `RemoveNameForAddress(addr, callback)`.
    fn remove_name_for_address(&self, addr: &IPAddress, callback: NameRemovedCallback);
}

/// `mojo::Remote<network::mojom::MdnsResponder>`: the interface and the state of
/// its pipe.
pub trait MdnsRemote: MdnsResponder {
    /// `is_bound()`.
    fn is_bound(&self) -> bool;

    /// `is_connected()`.
    fn is_connected(&self) -> bool;
}

/// `net::IPAddress` to the mojo `IPAddress`: the same bytes.
fn to_mojom(addr: &IPAddress) -> MojomIPAddress {
    MojomIPAddress {
        address_bytes: addr.bytes().span().to_vec(),
    }
}

/// `MdnsResponderAdapter`.
pub struct MdnsResponderAdapter {
    mdns_responder: Box<dyn MdnsRemote>,
}

impl MdnsResponderAdapter {
    /// `MdnsResponderAdapter(mdns_responder)`.
    pub fn new(mdns_responder: Box<dyn MdnsRemote>) -> Self {
        debug_assert!(mdns_responder.is_bound());
        Self { mdns_responder }
    }

    /// The check that the C++ makes before each call: the remote is bound and
    /// still connected.
    fn is_available(&self) -> bool {
        self.mdns_responder.is_bound() && self.mdns_responder.is_connected()
    }
}

impl MdnsResponderInterface for MdnsResponderAdapter {
    /// `MdnsResponderAdapter::CreateNameForAddress`. If the responder is gone,
    /// the callback runs now with an empty name, which is the only error signal.
    fn create_name_for_address(&self, addr: &IPAddress, callback: NameCreatedCallback) {
        if !self.is_available() {
            // The mDNS responder is no longer available over mojo.
            callback(addr, "");
            return;
        }
        let addr_copy = *addr;
        self.mdns_responder.create_name_for_address(
            to_mojom(addr),
            Box::new(move |name: String, _announcement_scheduled: bool| {
                // The announcement that is scheduled for the name is ignored.
                callback(&addr_copy, &name);
            }),
        );
    }

    /// `MdnsResponderAdapter::RemoveNameForAddress`. If the responder is gone,
    /// the callback runs now with `false`.
    fn remove_name_for_address(&self, addr: &IPAddress, callback: NameRemovedCallback) {
        if !self.is_available() {
            // The mDNS responder is no longer available over mojo.
            callback(false);
            return;
        }
        self.mdns_responder.remove_name_for_address(
            to_mojom(addr),
            Box::new(move |removed: bool, _goodbye_scheduled: bool| {
                // The goodbye that is scheduled for the name is ignored.
                callback(removed);
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// A responder that answers the calls it gets, and records them.
    #[derive(Default)]
    struct FakeResponder {
        bound: Cell<bool>,
        connected: Cell<bool>,
        created: RefCell<Vec<Vec<u8>>>,
        removed: RefCell<Vec<Vec<u8>>>,
        /// The name that is returned, and whether an announcement is scheduled.
        name: RefCell<String>,
        announcement_scheduled: Cell<bool>,
        removed_result: Cell<bool>,
        goodbye_scheduled: Cell<bool>,
    }

    impl MdnsResponder for FakeResponder {
        fn create_name_for_address(
            &self,
            address: MojomIPAddress,
            callback: Box<dyn FnOnce(String, bool)>,
        ) {
            self.created.borrow_mut().push(address.address_bytes);
            callback(
                self.name.borrow().clone(),
                self.announcement_scheduled.get(),
            );
        }

        fn remove_name_for_address(
            &self,
            address: MojomIPAddress,
            callback: Box<dyn FnOnce(bool, bool)>,
        ) {
            self.removed.borrow_mut().push(address.address_bytes);
            callback(self.removed_result.get(), self.goodbye_scheduled.get());
        }
    }

    /// The remote of the fake: it forwards to a shared responder.
    struct FakeRemote {
        responder: Rc<FakeResponder>,
    }

    impl MdnsResponder for FakeRemote {
        fn create_name_for_address(
            &self,
            address: MojomIPAddress,
            callback: Box<dyn FnOnce(String, bool)>,
        ) {
            self.responder.create_name_for_address(address, callback);
        }

        fn remove_name_for_address(
            &self,
            address: MojomIPAddress,
            callback: Box<dyn FnOnce(bool, bool)>,
        ) {
            self.responder.remove_name_for_address(address, callback);
        }
    }

    impl MdnsRemote for FakeRemote {
        fn is_bound(&self) -> bool {
            self.responder.bound.get()
        }

        fn is_connected(&self) -> bool {
            self.responder.connected.get()
        }
    }

    fn adapter(responder: &Rc<FakeResponder>) -> MdnsResponderAdapter {
        responder.bound.set(true);
        responder.connected.set(true);
        MdnsResponderAdapter::new(Box::new(FakeRemote {
            responder: Rc::clone(responder),
        }))
    }

    #[test]
    fn create_name_passes_the_name_and_the_address() {
        let responder = Rc::new(FakeResponder::default());
        *responder.name.borrow_mut() = "abc.local".to_owned();
        responder.announcement_scheduled.set(true);
        let adapter = adapter(&responder);
        let addr = IPAddress::from_ipv4(192, 168, 1, 2);
        let seen: Rc<RefCell<Option<(IPAddress, String)>>> = Rc::new(RefCell::new(None));
        let seen_in = Rc::clone(&seen);
        adapter.create_name_for_address(
            &addr,
            Box::new(move |address: &IPAddress, name: &str| {
                *seen_in.borrow_mut() = Some((*address, name.to_owned()));
            }),
        );
        assert_eq!(
            responder.created.borrow().as_slice(),
            &[vec![192, 168, 1, 2]]
        );
        let (address, name) = seen
            .borrow()
            .clone()
            .unwrap_or((IPAddress::default(), String::new()));
        assert_eq!(name, "abc.local");
        assert_eq!(address.bytes().span(), &[192, 168, 1, 2]);
    }

    #[test]
    fn create_name_without_a_connection_returns_an_empty_name() {
        let responder = Rc::new(FakeResponder::default());
        let adapter = adapter(&responder);
        responder.connected.set(false);
        let name = Rc::new(RefCell::new(None::<String>));
        let name_in = Rc::clone(&name);
        adapter.create_name_for_address(
            &IPAddress::from_ipv4(10, 0, 0, 1),
            Box::new(move |_address: &IPAddress, name: &str| {
                *name_in.borrow_mut() = Some(name.to_owned());
            }),
        );
        // The call never reached the responder.
        assert!(responder.created.borrow().is_empty());
        assert_eq!(name.borrow().as_deref(), Some(""));
    }

    #[test]
    fn remove_name_reports_the_result() {
        let responder = Rc::new(FakeResponder::default());
        responder.removed_result.set(true);
        responder.goodbye_scheduled.set(true);
        let adapter = adapter(&responder);
        let result = Rc::new(Cell::new(None::<bool>));
        let result_in = Rc::clone(&result);
        adapter.remove_name_for_address(
            &IPAddress::from_ipv4(10, 0, 0, 2),
            Box::new(move |removed: bool| result_in.set(Some(removed))),
        );
        assert_eq!(responder.removed.borrow().len(), 1);
        assert_eq!(result.get(), Some(true));
    }

    #[test]
    fn remove_name_without_a_connection_returns_false() {
        let responder = Rc::new(FakeResponder::default());
        let adapter = adapter(&responder);
        responder.bound.set(false);
        let result = Rc::new(Cell::new(None::<bool>));
        let result_in = Rc::clone(&result);
        adapter.remove_name_for_address(
            &IPAddress::from_ipv4(10, 0, 0, 3),
            Box::new(move |removed: bool| result_in.set(Some(removed))),
        );
        assert!(responder.removed.borrow().is_empty());
        assert_eq!(result.get(), Some(false));
    }
}
