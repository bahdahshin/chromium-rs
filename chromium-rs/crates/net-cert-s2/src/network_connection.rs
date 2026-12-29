// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/quic/network_connection.h` and `net/quic/network_connection.cc`.
//!
//! The C++ class is an observer of the network change notifier, and it is
//! both observers at once. In Rust the two observer roles are two small
//! objects, `Rc`s that the notifier holds, and they share the cached state
//! through an `Rc`. Dropping the `NetworkConnection` removes both observers, as
//! the C++ destructor does.

use std::cell::Cell;
use std::rc::Rc;

use net_base_s5::network_change_notifier::{
    ConnectionType, ConnectionTypeObserver, IPAddressChangeType, IPAddressObserver,
    NetworkChangeNotifier,
};

/// The cached state of a `NetworkConnection`.
#[derive(Debug)]
struct State {
    connection_type: Cell<ConnectionType>,
    // `None` is the null pointer of the C++ member.
    connection_description: Cell<Option<&'static str>>,
}

impl Default for State {
    /// The C++ member starts as `CONNECTION_UNKNOWN` and a null description.
    fn default() -> Self {
        State {
            connection_type: Cell::new(ConnectionType::Unknown),
            connection_description: Cell::new(None),
        }
    }
}

impl State {
    /// `OnConnectionTypeChanged`: stores the type and its name.
    fn on_connection_type_changed(&self, connection_type: ConnectionType) {
        self.connection_type.set(connection_type);
        self.connection_description
            .set(Some(NetworkChangeNotifier::connection_type_to_string(
                connection_type,
            )));
    }
}

/// The IP address observer role of a `NetworkConnection`.
struct IpAddressRole(Rc<State>);

impl IPAddressObserver for IpAddressRole {
    /// `OnIPAddressChanged`: the connection type is read again.
    fn on_ip_address_changed(&self, _change_type: IPAddressChangeType) {
        self.0
            .on_connection_type_changed(NetworkChangeNotifier::get_connection_type());
    }
}

/// The connection type observer role of a `NetworkConnection`.
struct ConnectionTypeRole(Rc<State>);

impl ConnectionTypeObserver for ConnectionTypeRole {
    fn on_connection_type_changed(&self, connection_type: ConnectionType) {
        self.0.on_connection_type_changed(connection_type);
    }
}

/// The type of the network connection, cached from the notifier.
pub struct NetworkConnection {
    state: Rc<State>,
    ip_address_observer: Rc<dyn IPAddressObserver>,
    connection_type_observer: Rc<dyn ConnectionTypeObserver>,
}

impl NetworkConnection {
    /// Adds both observers, and reads the current connection type. The
    /// `NetworkConnection` of C++ does the same in its constructor.
    pub fn new() -> Self {
        let state = Rc::new(State::default());
        let ip_address_observer: Rc<dyn IPAddressObserver> = Rc::new(IpAddressRole(state.clone()));
        let connection_type_observer: Rc<dyn ConnectionTypeObserver> =
            Rc::new(ConnectionTypeRole(state.clone()));
        NetworkChangeNotifier::add_ip_address_observer(&ip_address_observer);
        NetworkChangeNotifier::add_connection_type_observer(&connection_type_observer);
        ip_address_observer.on_ip_address_changed(IPAddressChangeType::Normal);
        NetworkConnection {
            state,
            ip_address_observer,
            connection_type_observer,
        }
    }

    /// The last connection type that was seen, `connection_type`.
    pub fn connection_type(&self) -> ConnectionType {
        self.state.connection_type.get()
    }

    /// The name of the last connection type, `connection_description`. `None`
    /// before any type has been read.
    pub fn connection_description(&self) -> Option<&'static str> {
        self.state.connection_description.get()
    }
}

impl Default for NetworkConnection {
    fn default() -> Self {
        NetworkConnection::new()
    }
}

impl Drop for NetworkConnection {
    /// Removes the observers, connection type first, as the C++ destructor does.
    fn drop(&mut self) {
        NetworkChangeNotifier::remove_connection_type_observer(&self.connection_type_observer);
        NetworkChangeNotifier::remove_ip_address_observer(&self.ip_address_observer);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::task::TaskQueue;
    use net_base_s5::network_change_notifier::{
        NetworkChangeCalculatorParams, NetworkChangeNotifierBackend, SystemDnsConfigChangeNotifier,
        SystemDnsConfigChangeObserver,
    };

    use super::*;

    /// The connection type that the test sets, as `MockNetworkChangeNotifier`.
    struct MockBackend {
        connection_type: Rc<Cell<ConnectionType>>,
    }

    impl NetworkChangeNotifierBackend for MockBackend {
        fn current_connection_type(&self) -> ConnectionType {
            self.connection_type.get()
        }
    }

    /// A DNS configuration notifier that never reports a change.
    struct NoDnsNotifier;

    impl SystemDnsConfigChangeNotifier for NoDnsNotifier {
        fn add_observer(&self, _observer: &Rc<dyn SystemDnsConfigChangeObserver>) {}

        fn remove_observer(&self, _observer: &Rc<dyn SystemDnsConfigChangeObserver>) {}
    }

    /// Installs a mock notifier for this thread, as `ScopedMockNetworkChangeNotifier`.
    /// The returned handle sets the connection type that the mock reports. The
    /// notifier itself is returned too, and it must be kept alive.
    fn install_mock_notifier(
        initial: ConnectionType,
    ) -> (Rc<NetworkChangeNotifier>, Rc<Cell<ConnectionType>>) {
        let connection_type = Rc::new(Cell::new(initial));
        let notifier = NetworkChangeNotifier::new(
            Box::new(MockBackend {
                connection_type: connection_type.clone(),
            }),
            NetworkChangeCalculatorParams::default(),
            Rc::new(NoDnsNotifier),
            true,
            TaskQueue::default(),
        );
        (notifier, connection_type)
    }

    #[test]
    fn connection_2g() {
        let (_notifier, _) = install_mock_notifier(ConnectionType::Cellular2G);
        let network_connection = NetworkConnection::new();
        assert_eq!(
            network_connection.connection_type(),
            ConnectionType::Cellular2G
        );
        assert_eq!(
            network_connection.connection_description(),
            Some(NetworkChangeNotifier::connection_type_to_string(
                ConnectionType::Cellular2G
            ))
        );
    }

    #[test]
    fn connection_3g() {
        let (_notifier, _) = install_mock_notifier(ConnectionType::Cellular3G);
        let network_connection = NetworkConnection::new();
        assert_eq!(
            network_connection.connection_type(),
            ConnectionType::Cellular3G
        );
        assert_eq!(
            network_connection.connection_description(),
            Some(NetworkChangeNotifier::connection_type_to_string(
                ConnectionType::Cellular3G
            ))
        );
    }

    #[test]
    fn connection_ethernet() {
        let (_notifier, _) = install_mock_notifier(ConnectionType::Ethernet);
        let network_connection = NetworkConnection::new();
        assert_eq!(
            network_connection.connection_type(),
            ConnectionType::Ethernet
        );
        assert_eq!(
            network_connection.connection_description(),
            Some(NetworkChangeNotifier::connection_type_to_string(
                ConnectionType::Ethernet
            ))
        );
    }

    #[test]
    fn connection_wifi() {
        let (_notifier, _) = install_mock_notifier(ConnectionType::Wifi);
        let network_connection = NetworkConnection::new();
        assert_eq!(network_connection.connection_type(), ConnectionType::Wifi);
        assert!(network_connection.connection_description().is_some());
    }

    #[test]
    fn connection_change() {
        let (_notifier, mock_type) = install_mock_notifier(ConnectionType::Cellular2G);
        let network_connection = NetworkConnection::new();
        let description_2g = network_connection.connection_description();

        mock_type.set(ConnectionType::Cellular3G);
        NetworkChangeNotifier::notify_observers_of_ip_address_change_for_tests(
            IPAddressChangeType::Normal,
        );
        assert_eq!(
            network_connection.connection_type(),
            ConnectionType::Cellular3G
        );
        let description_3g = network_connection.connection_description();

        NetworkChangeNotifier::notify_observers_of_connection_type_change_for_tests(
            ConnectionType::Ethernet,
        );
        assert_eq!(
            network_connection.connection_type(),
            ConnectionType::Ethernet
        );
        let description_ethernet = network_connection.connection_description();

        NetworkChangeNotifier::notify_observers_of_connection_type_change_for_tests(
            ConnectionType::Wifi,
        );
        assert!(network_connection.connection_description().is_some());

        assert_eq!(
            description_2g,
            Some(NetworkChangeNotifier::connection_type_to_string(
                ConnectionType::Cellular2G
            ))
        );
        assert_eq!(
            description_3g,
            Some(NetworkChangeNotifier::connection_type_to_string(
                ConnectionType::Cellular3G
            ))
        );
        assert_eq!(
            description_ethernet,
            Some(NetworkChangeNotifier::connection_type_to_string(
                ConnectionType::Ethernet
            ))
        );
    }

    #[test]
    fn roles_update_shared_state() {
        let state = Rc::new(State::default());
        IpAddressRole(state.clone()).on_ip_address_changed(IPAddressChangeType::Normal);
        ConnectionTypeRole(state.clone()).on_connection_type_changed(ConnectionType::Wifi);
        assert_eq!(state.connection_type.get(), ConnectionType::Wifi);
        assert_eq!(
            state.connection_description.get(),
            Some(NetworkChangeNotifier::connection_type_to_string(
                ConnectionType::Wifi
            ))
        );
    }
}
