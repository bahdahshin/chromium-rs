// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/dns_config_change_manager.h` and `.cc`.
//!
//! The C++ object registers itself as a DNS observer in its constructor. Here
//! `new` returns it in an `Rc`, and registers that. The observer list holds
//! observers weakly, so the C++ destructor's `RemoveDNSObserver` has nothing to
//! do here.

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet, RemoteSet};
use chromium_mojom::services::network::public::mojom::host_resolver::{
    DnsConfigChangeManager as DnsConfigChangeManagerMojom, DnsConfigChangeManagerClient,
};
use net_base_s5::network_change_notifier::{DNSObserver, NetworkChangeNotifier};
use std::rc::Rc;

/// `network::DnsConfigChangeManager`.
pub struct DnsConfigChangeManager {
    receivers: ReceiverSet<dyn DnsConfigChangeManagerMojom>,
    clients: RemoteSet<dyn DnsConfigChangeManagerClient>,
}

impl DnsConfigChangeManager {
    /// The C++ constructor. Registers the manager as a DNS observer.
    pub fn new() -> Rc<Self> {
        let manager = Rc::new(Self {
            receivers: ReceiverSet::default(),
            clients: RemoteSet::default(),
        });
        let observer: Rc<dyn DNSObserver> = manager.clone();
        NetworkChangeNotifier::add_dns_observer(&observer);
        manager
    }

    /// `AddReceiver()`: binds `receiver` to this manager.
    pub fn add_receiver(
        self: &Rc<Self>,
        receiver: PendingReceiver<dyn DnsConfigChangeManagerMojom>,
    ) {
        let target: Rc<dyn DnsConfigChangeManagerMojom> = self.clone();
        self.receivers.add(target, receiver);
    }
}

impl DnsConfigChangeManagerMojom for DnsConfigChangeManager {
    /// `RequestNotifications()`: keeps `client` to be told about DNS changes.
    fn request_notifications(&self, client: PendingRemote<dyn DnsConfigChangeManagerClient>) {
        self.clients.add(client);
    }
}

impl DNSObserver for DnsConfigChangeManager {
    /// `OnDNSChanged()`: tells every client that the DNS configuration changed.
    fn on_dns_changed(&self) {
        self.clients
            .call_all(|client| client.on_dns_config_changed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};
    use net_base_s5::network_change_notifier::{
        SystemDnsConfigChangeNotifier, SystemDnsConfigChangeObserver,
    };
    use std::cell::Cell;

    /// A system DNS notifier that never reports a change, as the mock notifier
    /// needs one.
    struct NoopDnsNotifier;

    impl SystemDnsConfigChangeNotifier for NoopDnsNotifier {
        fn add_observer(&self, _observer: &Rc<dyn SystemDnsConfigChangeObserver>) {}
        fn remove_observer(&self, _observer: &Rc<dyn SystemDnsConfigChangeObserver>) {}
    }

    /// `TestDnsConfigChangeManagerClient`. The C++ run loop is replaced by
    /// `TaskQueue::run_until_idle` in each test.
    struct TestClient {
        num_notifications: Cell<i32>,
    }

    impl DnsConfigChangeManagerClient for TestClient {
        fn on_dns_config_changed(&self) {
            self.num_notifications.set(self.num_notifications.get() + 1);
        }
    }

    /// Adds a manager receiver, requests notifications, and binds a client.
    /// The returned receiver must be kept alive, as C++ keeps `receiver_`.
    fn add_client(
        queue: &TaskQueue,
        manager: &Rc<DnsConfigChangeManager>,
    ) -> (Rc<TestClient>, Receiver<dyn DnsConfigChangeManagerClient>) {
        let (manager_remote, manager_receiver) = pipe::<dyn DnsConfigChangeManagerMojom>(queue);
        manager.add_receiver(manager_receiver);
        let (client_remote, client_receiver) = pipe::<dyn DnsConfigChangeManagerClient>(queue);
        manager_remote
            .bind()
            .call(move |m| m.request_notifications(client_remote));
        let client = Rc::new(TestClient {
            num_notifications: Cell::new(0),
        });
        let target: Rc<dyn DnsConfigChangeManagerClient> = client.clone();
        (client, client_receiver.bind(target))
    }

    #[test]
    fn notification() {
        let _notifier = NetworkChangeNotifier::create_mock_if_needed(|| Rc::new(NoopDnsNotifier));
        let queue = TaskQueue::default();
        let manager = DnsConfigChangeManager::new();
        let (client, _receiver) = add_client(&queue, &manager);
        queue.run_until_idle();
        assert_eq!(0, client.num_notifications.get());
        NetworkChangeNotifier::notify_observers_of_dns_change_for_tests();
        queue.run_until_idle();
        assert_eq!(1, client.num_notifications.get());
        queue.run_until_idle();
        assert_eq!(1, client.num_notifications.get());
    }

    #[test]
    fn multiple_notification() {
        let _notifier = NetworkChangeNotifier::create_mock_if_needed(|| Rc::new(NoopDnsNotifier));
        let queue = TaskQueue::default();
        let manager = DnsConfigChangeManager::new();
        let (client, _receiver) = add_client(&queue, &manager);
        queue.run_until_idle();
        assert_eq!(0, client.num_notifications.get());
        NetworkChangeNotifier::notify_observers_of_dns_change_for_tests();
        NetworkChangeNotifier::notify_observers_of_dns_change_for_tests();
        queue.run_until_idle();
        assert_eq!(2, client.num_notifications.get());
        queue.run_until_idle();
        assert_eq!(2, client.num_notifications.get());
    }

    #[test]
    fn multiple_clients() {
        let _notifier = NetworkChangeNotifier::create_mock_if_needed(|| Rc::new(NoopDnsNotifier));
        let queue = TaskQueue::default();
        let manager = DnsConfigChangeManager::new();
        let (client, _receiver) = add_client(&queue, &manager);
        let (client2, _receiver2) = add_client(&queue, &manager);
        queue.run_until_idle();
        assert_eq!(0, client.num_notifications.get());
        assert_eq!(0, client2.num_notifications.get());
        NetworkChangeNotifier::notify_observers_of_dns_change_for_tests();
        queue.run_until_idle();
        assert_eq!(1, client.num_notifications.get());
        assert_eq!(1, client2.num_notifications.get());
        queue.run_until_idle();
        assert_eq!(1, client.num_notifications.get());
        assert_eq!(1, client2.num_notifications.get());
    }
}
