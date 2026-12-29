// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/quic/quic_network_connectivity_tracker.h` and
//! `net/quic/quic_network_connectivity_tracker.cc`.
//!
//! The C++ class is a `NetworkChangeNotifier::IPAddressObserver` that registers
//! itself in its constructor and unregisters in its destructor. Here the
//! observer is a separate object that shares the flag, so that the global
//! observer list holds no reference cycle to the tracker. The tracker removes
//! the observer when it is dropped.

use std::cell::Cell;
use std::rc::Rc;

use net_base_s5::network_change_notifier::{
    IPAddressChangeType, IPAddressObserver, NetworkChangeNotifier,
};

/// The observer that the tracker registers. A change of the IP address resets
/// the flag of the tracker.
struct IpAddressObserverForTracker {
    has_quic_ever_worked_on_current_network: Rc<Cell<bool>>,
}

impl IPAddressObserver for IpAddressObserverForTracker {
    fn on_ip_address_changed(&self, change_type: IPAddressChangeType) {
        let _ = change_type;
        self.has_quic_ever_worked_on_current_network.set(false);
    }
}

/// Tracks whether QUIC has ever been found to work on the current network.
/// Created and owned by the QUIC session pool.
pub struct QuicNetworkConnectivityTracker {
    has_quic_ever_worked_on_current_network: Rc<Cell<bool>>,
    observer: Rc<dyn IPAddressObserver>,
}

impl QuicNetworkConnectivityTracker {
    /// Makes a tracker and registers it as an IP address observer.
    pub fn new() -> Self {
        let has_quic_ever_worked_on_current_network = Rc::new(Cell::new(false));
        let observer: Rc<dyn IPAddressObserver> = Rc::new(IpAddressObserverForTracker {
            has_quic_ever_worked_on_current_network: Rc::clone(
                &has_quic_ever_worked_on_current_network,
            ),
        });
        NetworkChangeNotifier::add_ip_address_observer(&observer);
        Self {
            has_quic_ever_worked_on_current_network,
            observer,
        }
    }

    /// Called when a QUIC connection successfully works on the current network.
    pub fn on_quic_working_on_current_network(&mut self) {
        self.has_quic_ever_worked_on_current_network.set(true);
    }

    /// Resets `has_quic_ever_worked_on_current_network` to false.
    pub fn reset_quic_working_on_current_network(&mut self) {
        self.has_quic_ever_worked_on_current_network.set(false);
    }

    /// Returns true if QUIC has been confirmed to work on the current network.
    pub fn has_quic_ever_worked_on_current_network(&self) -> bool {
        self.has_quic_ever_worked_on_current_network.get()
    }

    /// `OnIPAddressChanged`: the IP address changed, so QUIC is unproven.
    pub fn on_ip_address_changed(&self, change_type: IPAddressChangeType) {
        IpAddressObserverForTracker {
            has_quic_ever_worked_on_current_network: Rc::clone(
                &self.has_quic_ever_worked_on_current_network,
            ),
        }
        .on_ip_address_changed(change_type);
    }
}

impl Default for QuicNetworkConnectivityTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for QuicNetworkConnectivityTracker {
    fn drop(&mut self) {
        NetworkChangeNotifier::remove_ip_address_observer(&self.observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s5::network_change_notifier::{
        IPAddressChangeType, SystemDnsConfigChangeNotifier, SystemDnsConfigChangeObserver,
    };

    /// A DNS notifier that does nothing, for the mock notifier.
    struct NoDnsNotifier;

    impl SystemDnsConfigChangeNotifier for NoDnsNotifier {
        fn add_observer(&self, _observer: &Rc<dyn SystemDnsConfigChangeObserver>) {}
        fn remove_observer(&self, _observer: &Rc<dyn SystemDnsConfigChangeObserver>) {}
    }

    /// The mock notifier of the test fixture (`ScopedMockNetworkChangeNotifier`),
    /// kept alive for the test.
    fn mock_notifier() -> Option<Rc<NetworkChangeNotifier>> {
        NetworkChangeNotifier::create_mock_if_needed(|| Rc::new(NoDnsNotifier))
    }

    #[test]
    fn initial_state() {
        let _mock = mock_notifier();
        let tracker = QuicNetworkConnectivityTracker::new();
        assert!(!tracker.has_quic_ever_worked_on_current_network());
    }

    #[test]
    fn on_quic_working_on_current_network() {
        let _mock = mock_notifier();
        let mut tracker = QuicNetworkConnectivityTracker::new();
        tracker.on_quic_working_on_current_network();
        assert!(tracker.has_quic_ever_worked_on_current_network());
    }

    #[test]
    fn reset_quic_working_on_current_network() {
        let _mock = mock_notifier();
        let mut tracker = QuicNetworkConnectivityTracker::new();
        tracker.on_quic_working_on_current_network();
        assert!(tracker.has_quic_ever_worked_on_current_network());
        tracker.reset_quic_working_on_current_network();
        assert!(!tracker.has_quic_ever_worked_on_current_network());
    }

    #[test]
    fn on_ip_address_changed() {
        let _mock = mock_notifier();
        let mut tracker = QuicNetworkConnectivityTracker::new();
        tracker.on_quic_working_on_current_network();
        assert!(tracker.has_quic_ever_worked_on_current_network());
        tracker.on_ip_address_changed(IPAddressChangeType::Normal);
        assert!(!tracker.has_quic_ever_worked_on_current_network());
    }
}
