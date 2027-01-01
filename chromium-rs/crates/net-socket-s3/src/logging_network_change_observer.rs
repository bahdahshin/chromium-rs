// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/logging_network_change_observer.h` and
//! `net/base/logging_network_change_observer.cc`.
//!
//! [`LoggingNetworkChangeObserver`] writes the changes of the network to a
//! NetLog. It registers with the four observer lists of
//! [`NetworkChangeNotifier`], and removes its registrations when it is dropped.
//!
//! The registrations hold `Rc` clones of the state, not of the observer itself,
//! so they do not keep the observer alive. The NetLog must live for the whole
//! program, as in the C++ the `NetLog` must outlive the observer. The `VLOG`
//! lines of the C++ are not ported.

use std::rc::Rc;

use chromium_base::value::{Dict, Value};
use net_base_s3::network_handle::NetworkHandle;
use net_base_s5::network_change_notifier::{
    ConnectionType, ConnectionTypeObserver, IPAddressChangeType, IPAddressObserver,
    NetworkChangeNotifier, NetworkChangeObserver, NetworkObserver,
};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_log_s1::net_log_source_type::NetLogSourceType;

/// `HumanReadableNetworkHandle`. On Marshmallow the NetID is munged with
/// `0xfacade` by `Network.getNetworkHandle()` in Java. Shifting right by 32 bits
/// undoes that. The C++ function returns an `int`, so the result is truncated to
/// 32 bits.
fn human_readable_network_handle(network: NetworkHandle) -> i32 {
    (network >> 32) as i32
}

/// `NetworkSpecificNetLogParams`: the network that changed, its type, the
/// default network, and the type of each connected network.
fn network_specific_net_log_params(network: NetworkHandle) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "changed_network_handle".to_owned(),
        Value::Int(human_readable_network_handle(network)),
    );
    dict.insert(
        "changed_network_type".to_owned(),
        Value::String(
            NetworkChangeNotifier::connection_type_to_string(
                NetworkChangeNotifier::get_network_connection_type(network),
            )
            .to_owned(),
        ),
    );
    dict.insert(
        "default_active_network_handle".to_owned(),
        Value::Int(human_readable_network_handle(
            NetworkChangeNotifier::get_default_network(),
        )),
    );
    for active_network in NetworkChangeNotifier::get_connected_networks() {
        dict.insert(
            format!(
                "current_active_networks.{}",
                human_readable_network_handle(active_network)
            ),
            Value::String(
                NetworkChangeNotifier::connection_type_to_string(
                    NetworkChangeNotifier::get_network_connection_type(active_network),
                )
                .to_owned(),
            ),
        );
    }
    dict
}

/// `NetLogNetworkSpecific`.
fn net_log_network_specific(
    net_log: &NetLogWithSource<'static>,
    event_type: NetLogEventType,
    network: NetworkHandle,
) {
    net_log.add_event_with_params(event_type, || network_specific_net_log_params(network));
}

/// The state of the observer. The registrations share it.
struct Observer {
    net_log: NetLogWithSource<'static>,
}

impl IPAddressObserver for Observer {
    fn on_ip_address_changed(&self, _change_type: IPAddressChangeType) {
        self.net_log
            .add_event(NetLogEventType::NetworkIpAddressesChanged);
    }
}

impl ConnectionTypeObserver for Observer {
    fn on_connection_type_changed(&self, connection_type: ConnectionType) {
        let type_as_string = NetworkChangeNotifier::connection_type_to_string(connection_type);
        self.net_log.add_event_with_string_params(
            NetLogEventType::NetworkConnectivityChanged,
            "new_connection_type",
            type_as_string,
        );
    }
}

impl NetworkChangeObserver for Observer {
    fn on_network_changed(&self, connection_type: ConnectionType) {
        let type_as_string = NetworkChangeNotifier::connection_type_to_string(connection_type);
        self.net_log.add_event_with_string_params(
            NetLogEventType::NetworkChanged,
            "new_connection_type",
            type_as_string,
        );
    }
}

impl NetworkObserver for Observer {
    fn on_network_connected(&self, network: NetworkHandle) {
        net_log_network_specific(
            &self.net_log,
            NetLogEventType::SpecificNetworkConnected,
            network,
        );
    }

    fn on_network_disconnected(&self, network: NetworkHandle) {
        net_log_network_specific(
            &self.net_log,
            NetLogEventType::SpecificNetworkDisconnected,
            network,
        );
    }

    fn on_network_soon_to_disconnect(&self, network: NetworkHandle) {
        net_log_network_specific(
            &self.net_log,
            NetLogEventType::SpecificNetworkSoonToDisconnect,
            network,
        );
    }

    fn on_network_made_default(&self, network: NetworkHandle) {
        net_log_network_specific(
            &self.net_log,
            NetLogEventType::SpecificNetworkMadeDefault,
            network,
        );
    }
}

/// The registrations of one observer. Dropping them removes the observer from
/// each list, as the C++ destructor does.
struct Registrations {
    ip_address: Rc<dyn IPAddressObserver>,
    connection_type: Rc<dyn ConnectionTypeObserver>,
    network_change: Rc<dyn NetworkChangeObserver>,
    /// Only registered if the platform has network handles.
    network: Option<Rc<dyn NetworkObserver>>,
}

impl Drop for Registrations {
    fn drop(&mut self) {
        NetworkChangeNotifier::remove_ip_address_observer(&self.ip_address);
        NetworkChangeNotifier::remove_connection_type_observer(&self.connection_type);
        NetworkChangeNotifier::remove_network_change_observer(&self.network_change);
        if NetworkChangeNotifier::are_network_handles_supported() {
            if let Some(network) = &self.network {
                NetworkChangeNotifier::remove_network_observer(network);
            }
        }
    }
}

/// Logs the changes of the network to a NetLog.
pub struct LoggingNetworkChangeObserver {
    _registrations: Registrations,
}

impl LoggingNetworkChangeObserver {
    /// Creates the observer and adds it to the observer lists. `net_log` must
    /// live for the whole program. `None` gives a NetLogWithSource with no log.
    pub fn new(net_log: Option<&'static NetLog>) -> Self {
        let state = Rc::new(Observer {
            net_log: NetLogWithSource::make(net_log, NetLogSourceType::NetworkChangeNotifier),
        });
        let ip_address: Rc<dyn IPAddressObserver> = state.clone();
        let connection_type: Rc<dyn ConnectionTypeObserver> = state.clone();
        let network_change: Rc<dyn NetworkChangeObserver> = state.clone();
        let network: Option<Rc<dyn NetworkObserver>> =
            if NetworkChangeNotifier::are_network_handles_supported() {
                Some(state.clone())
            } else {
                None
            };
        NetworkChangeNotifier::add_ip_address_observer(&ip_address);
        NetworkChangeNotifier::add_connection_type_observer(&connection_type);
        NetworkChangeNotifier::add_network_change_observer(&network_change);
        if let Some(network) = &network {
            NetworkChangeNotifier::add_network_observer(network);
        }
        Self {
            _registrations: Registrations {
                ip_address,
                connection_type,
                network_change,
                network,
            },
        }
    }
}
