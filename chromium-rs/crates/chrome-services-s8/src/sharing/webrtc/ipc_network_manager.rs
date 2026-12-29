// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/webrtc/ipc_network_manager.{h,cc}`.
//!
//! [`IpcNetworkManager`] gets the list of network interfaces from the browser
//! process over mojo, and gives WebRTC the networks that it needs.
//!
//! Differences from the C++:
//! - `webrtc::NetworkManagerBase` is WebRTC's class and is not in this tree. Its
//!   methods that this class calls are the trait [`NetworkManagerBase`], which
//!   the caller implements. The WebRTC address helpers (`TruncateIP`,
//!   `IPIsMacBased`, `IPIsLinkLocal`, `IPIsLoopback` and
//!   `GetAdapterTypeFromName`) are the trait [`RtcAddressHelpers`].
//! - `webrtc::IPAddress` is represented by `net::IPAddress`. The conversion
//!   functions keep the address bytes, so they are the identity.
//! - `webrtc::Network::set_default_local_address_provider` and
//!   `set_mdns_responder_provider` are not called. The provider is this object,
//!   which WebRTC reaches through `NetworkManagerBase`.
//! - The mojo receiver is registered through [`NetworkNotificationRegistrar`],
//!   because the pipe is made by the mojo layer. `StartUpdating` posts to the
//!   [`SingleThreadTaskRunner`] of the caller.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIPAddress;
use chromium_mojom::services::network::public::mojom::network_change_manager::ConnectionType;
use chromium_mojom::services::network::public::mojom::network_interface::NetworkInterface;
use chromium_mojom::services::network::public::mojom::p2p::P2PNetworkNotificationClient;
use net_base_s1::ip_address::IPAddress;

use super::mdns_responder_adapter::MdnsResponderInterface;

/// `IP_ADDRESS_ATTRIBUTE_DEPRECATED`: `1 << 1` in `net/base/network_interfaces.h`.
const IP_ADDRESS_ATTRIBUTE_DEPRECATED: i32 = 1 << 1;

/// `webrtc::AdapterType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AdapterType {
    #[default]
    Unknown,
    Ethernet,
    Wifi,
    Cellular,
}

/// `ConvertConnectionTypeToAdapterType`.
pub fn convert_connection_type_to_adapter_type(connection_type: ConnectionType) -> AdapterType {
    match connection_type {
        ConnectionType::CONNECTION_UNKNOWN => AdapterType::Unknown,
        ConnectionType::CONNECTION_ETHERNET => AdapterType::Ethernet,
        ConnectionType::CONNECTION_WIFI => AdapterType::Wifi,
        ConnectionType::CONNECTION_2G
        | ConnectionType::CONNECTION_3G
        | ConnectionType::CONNECTION_4G
        | ConnectionType::CONNECTION_5G => AdapterType::Cellular,
        _ => AdapterType::Unknown,
    }
}

/// `webrtc::InterfaceAddress`: an address with its attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InterfaceAddress {
    pub ip: IPAddress,
    pub attributes: i32,
}

/// `webrtc::Network`: a network interface, with the addresses that WebRTC uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RtcNetwork {
    pub name: String,
    pub description: String,
    pub prefix: IPAddress,
    pub prefix_length: u32,
    pub adapter_type: AdapterType,
    pub ips: Vec<InterfaceAddress>,
}

impl RtcNetwork {
    /// `CreateNetwork(name, description, prefix, prefix_length, adapter_type)`.
    pub fn new(
        name: &str,
        description: &str,
        prefix: IPAddress,
        prefix_length: u32,
        adapter_type: AdapterType,
    ) -> Self {
        Self {
            name: name.to_owned(),
            description: description.to_owned(),
            prefix,
            prefix_length,
            adapter_type,
            ips: Vec::new(),
        }
    }

    /// `Network::AddIP`.
    pub fn add_ip(&mut self, address: InterfaceAddress) {
        self.ips.push(address);
    }
}

/// The WebRTC address helpers that this class uses.
pub trait RtcAddressHelpers {
    /// `TruncateIP(ip, prefix_length)`: the network part of `ip`.
    fn truncate_ip(&self, ip: &IPAddress, prefix_length: u32) -> IPAddress;

    /// `IPIsMacBased(addr)`.
    fn is_mac_based(&self, address: &InterfaceAddress) -> bool;

    /// `IPIsLinkLocal(addr)`.
    fn is_link_local(&self, address: &InterfaceAddress) -> bool;

    /// `IPIsLoopback(addr)`.
    fn is_loopback(&self, address: &InterfaceAddress) -> bool;

    /// `GetAdapterTypeFromName(name)`: the type from the name of the interface.
    fn get_adapter_type_from_name(&self, name: &str) -> AdapterType;
}

/// The part of `webrtc::NetworkManagerBase` that this class calls.
pub trait NetworkManagerBase {
    /// `set_default_local_addresses(ipv4, ipv6)`. A nil address means none.
    fn set_default_local_addresses(&self, ipv4: IPAddress, ipv6: IPAddress);

    /// `MergeNetworkList(networks, &changed)`. Returns `changed`.
    fn merge_network_list(&self, networks: Vec<RtcNetwork>) -> bool;

    /// `NotifyNetworksChanged()`.
    fn notify_networks_changed(&self);
}

/// The task runner of the thread that runs the network manager:
/// `base::SingleThreadTaskRunner::GetCurrentDefault()`.
pub trait SingleThreadTaskRunner {
    /// `PostTask(FROM_HERE, task)`.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// Registers a client for the network notifications of the browser process:
/// `P2PSocketManager::StartNetworkNotifications`. The mojo layer makes the pipe.
pub trait NetworkNotificationRegistrar {
    /// Gives `client` to the socket manager, which calls it with each list.
    fn start_network_notifications(&self, client: Rc<dyn P2PNetworkNotificationClient>);
}

/// The mojo address to `net::IPAddress`. An address that is not 4 or 16 bytes
/// long is invalid, as in the typemap.
fn mojom_to_net(address: &MojomIPAddress) -> IPAddress {
    IPAddress::new(&address.address_bytes)
}

#[derive(Default)]
struct State {
    start_count: u32,
    network_list_received: bool,
}

/// `IpcNetworkManager`.
pub struct IpcNetworkManager {
    base: Box<dyn NetworkManagerBase>,
    helpers: Box<dyn RtcAddressHelpers>,
    mdns_responder: Box<dyn MdnsResponderInterface>,
    task_runner: Rc<dyn SingleThreadTaskRunner>,
    state: RefCell<State>,
    weak_self: Weak<Self>,
}

impl IpcNetworkManager {
    /// `IpcNetworkManager(socket_manager, mdns_responder)`: registers with the
    /// socket manager, through `registrar`.
    pub fn new(
        registrar: &dyn NetworkNotificationRegistrar,
        base: Box<dyn NetworkManagerBase>,
        helpers: Box<dyn RtcAddressHelpers>,
        mdns_responder: Box<dyn MdnsResponderInterface>,
        task_runner: Rc<dyn SingleThreadTaskRunner>,
    ) -> Rc<Self> {
        let manager = Rc::new_cyclic(|weak_self| Self {
            base,
            helpers,
            mdns_responder,
            task_runner,
            state: RefCell::new(State::default()),
            weak_self: weak_self.clone(),
        });
        let client: Rc<dyn P2PNetworkNotificationClient> = manager.clone();
        registrar.start_network_notifications(client);
        manager
    }

    /// `StartUpdating()`. If the list is already known, the signal is posted,
    /// so that it does not run inside the caller.
    pub fn start_updating(&self) {
        let received = self.state.borrow().network_list_received;
        if received {
            // Post a task to avoid reentrancy.
            let weak = self.weak_self.clone();
            self.task_runner.post_task(Box::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.send_networks_changed_signal();
                }
            }));
        }
        // Otherwise the list is still awaited from the browser process.
        let mut state = self.state.borrow_mut();
        state.start_count += 1;
    }

    /// `StopUpdating()`. The C++ DCHECKs that the count is positive; here an
    /// unmatched stop leaves the count at zero.
    pub fn stop_updating(&self) {
        let mut state = self.state.borrow_mut();
        state.start_count = state.start_count.saturating_sub(1);
    }

    /// `GetMdnsResponder()`.
    pub fn get_mdns_responder(&self) -> &dyn MdnsResponderInterface {
        self.mdns_responder.as_ref()
    }

    /// `SendNetworksChangedSignal()`.
    fn send_networks_changed_signal(&self) {
        self.base.notify_networks_changed();
    }

    /// `start_count_`, for tests.
    pub fn start_count(&self) -> u32 {
        self.state.borrow().start_count
    }
}

impl P2PNetworkNotificationClient for IpcNetworkManager {
    /// `NetworkListChanged`: builds the networks from the list, and gives them to
    /// WebRTC. The default addresses are used only when they are in the list.
    fn network_list_changed(
        &self,
        list: Vec<NetworkInterface>,
        default_ipv4_local_address: MojomIPAddress,
        default_ipv6_local_address: MojomIPAddress,
    ) {
        // Update the flag when the network list arrives for the first time.
        self.state.borrow_mut().network_list_received = true;

        let default_ipv4 = mojom_to_net(&default_ipv4_local_address);
        let default_ipv6 = mojom_to_net(&default_ipv6_local_address);
        // The default addresses are set only when they are in the filtered list.
        let mut use_default_ipv4_address = false;
        let mut use_default_ipv6_address = false;

        let mut networks = Vec::new();
        for interface in list {
            let address = mojom_to_net(&interface.address);
            // webrtc::Network compares prefixes to tell the interfaces apart.
            let prefix = self.helpers.truncate_ip(&address, interface.prefix_length);
            let mut adapter_type = convert_connection_type_to_adapter_type(interface.r#type);
            // If the type is unknown, WebRTC's string matching guesses it.
            if adapter_type == AdapterType::Unknown {
                adapter_type = self.helpers.get_adapter_type_from_name(&interface.name);
            }
            let mut network = RtcNetwork::new(
                &interface.name,
                &interface.name,
                prefix,
                interface.prefix_length,
                adapter_type,
            );

            if address.is_ipv4() {
                use_default_ipv4_address |= default_ipv4 == address;
                network.add_ip(InterfaceAddress {
                    ip: address,
                    attributes: 0,
                });
            } else {
                let iface_addr = InterfaceAddress {
                    ip: address,
                    attributes: interface.ip_address_attributes,
                };
                // Only non-link-local, non-loopback, non-deprecated IPv6 addresses
                // that do not contain a MAC address are allowed.
                if self.helpers.is_mac_based(&iface_addr)
                    || (interface.ip_address_attributes & IP_ADDRESS_ATTRIBUTE_DEPRECATED) != 0
                    || self.helpers.is_link_local(&iface_addr)
                    || self.helpers.is_loopback(&iface_addr)
                {
                    continue;
                }
                use_default_ipv6_address |= default_ipv6 == address;
                network.add_ip(iface_addr);
            }
            networks.push(network);
        }

        // Update the default local addresses.
        let ipv4_default = if use_default_ipv4_address {
            default_ipv4
        } else {
            IPAddress::default()
        };
        let ipv6_default = if use_default_ipv6_address {
            default_ipv6
        } else {
            IPAddress::default()
        };
        self.base
            .set_default_local_addresses(ipv4_default, ipv6_default);

        let changed = self.base.merge_network_list(networks);
        if changed {
            self.base.notify_networks_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::network_change_manager::ConnectionType as Mojom;
    use std::cell::Cell;

    #[test]
    fn connection_types_map_to_adapter_types() {
        assert_eq!(
            convert_connection_type_to_adapter_type(Mojom::CONNECTION_UNKNOWN),
            AdapterType::Unknown
        );
        assert_eq!(
            convert_connection_type_to_adapter_type(Mojom::CONNECTION_ETHERNET),
            AdapterType::Ethernet
        );
        assert_eq!(
            convert_connection_type_to_adapter_type(Mojom::CONNECTION_WIFI),
            AdapterType::Wifi
        );
        for cellular in [
            Mojom::CONNECTION_2G,
            Mojom::CONNECTION_3G,
            Mojom::CONNECTION_4G,
            Mojom::CONNECTION_5G,
        ] {
            assert_eq!(
                convert_connection_type_to_adapter_type(cellular),
                AdapterType::Cellular
            );
        }
        assert_eq!(
            convert_connection_type_to_adapter_type(Mojom::CONNECTION_BLUETOOTH),
            AdapterType::Unknown
        );
    }

    /// The helpers of the tests. A link-local IPv6 address starts with fe80.
    struct TestHelpers;

    impl RtcAddressHelpers for TestHelpers {
        fn truncate_ip(&self, ip: &IPAddress, _prefix_length: u32) -> IPAddress {
            *ip
        }
        fn is_mac_based(&self, _address: &InterfaceAddress) -> bool {
            false
        }
        fn is_link_local(&self, address: &InterfaceAddress) -> bool {
            address.ip.bytes().span().starts_with(&[0xfe, 0x80])
        }
        fn is_loopback(&self, address: &InterfaceAddress) -> bool {
            address.ip.bytes().span()
                == [0u8; 15]
                    .iter()
                    .chain(&[1u8])
                    .copied()
                    .collect::<Vec<u8>>()
                    .as_slice()
        }
        fn get_adapter_type_from_name(&self, name: &str) -> AdapterType {
            if name.starts_with("wlan") {
                AdapterType::Wifi
            } else {
                AdapterType::Unknown
            }
        }
    }

    /// The base records what it gets.
    #[derive(Default)]
    struct TestBase {
        default_ipv4: RefCell<Option<IPAddress>>,
        merged: RefCell<Vec<RtcNetwork>>,
        notified: Cell<u32>,
        changed: Cell<bool>,
    }

    impl NetworkManagerBase for Rc<TestBase> {
        fn set_default_local_addresses(&self, ipv4: IPAddress, _ipv6: IPAddress) {
            *self.default_ipv4.borrow_mut() = Some(ipv4);
        }
        fn merge_network_list(&self, networks: Vec<RtcNetwork>) -> bool {
            *self.merged.borrow_mut() = networks;
            self.changed.get()
        }
        fn notify_networks_changed(&self) {
            self.notified.set(self.notified.get() + 1);
        }
    }

    struct NullMdns;

    impl MdnsResponderInterface for NullMdns {
        fn create_name_for_address(
            &self,
            _addr: &IPAddress,
            callback: super::super::mdns_responder_adapter::NameCreatedCallback,
        ) {
            callback(&IPAddress::default(), "");
        }
        fn remove_name_for_address(
            &self,
            _addr: &IPAddress,
            callback: super::super::mdns_responder_adapter::NameRemovedCallback,
        ) {
            callback(false);
        }
    }

    /// Runs the posted tasks when the test calls `run`.
    #[derive(Default)]
    struct TestTaskRunner {
        tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl SingleThreadTaskRunner for TestTaskRunner {
        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push(task);
        }
    }

    impl TestTaskRunner {
        fn run(&self) {
            let tasks: Vec<Box<dyn FnOnce()>> = std::mem::take(&mut *self.tasks.borrow_mut());
            for task in tasks {
                task();
            }
        }
    }

    struct Registrar(RefCell<Option<Rc<dyn P2PNetworkNotificationClient>>>);

    impl NetworkNotificationRegistrar for Registrar {
        fn start_network_notifications(&self, client: Rc<dyn P2PNetworkNotificationClient>) {
            *self.0.borrow_mut() = Some(client);
        }
    }

    fn mojom_address(bytes: &[u8]) -> MojomIPAddress {
        MojomIPAddress {
            address_bytes: bytes.to_vec(),
        }
    }

    fn interface(name: &str, bytes: &[u8], attributes: i32, connection: Mojom) -> NetworkInterface {
        NetworkInterface {
            name: name.to_owned(),
            friendly_name: name.to_owned(),
            interface_index: 1,
            r#type: connection,
            address: mojom_address(bytes),
            prefix_length: 24,
            ip_address_attributes: attributes,
            mac_address: None,
        }
    }

    #[test]
    fn network_list_filters_ipv6_and_keeps_default_ipv4() {
        let base = Rc::new(TestBase::default());
        base.changed.set(true);
        let runner = Rc::new(TestTaskRunner::default());
        let registrar = Registrar(RefCell::new(None));
        let manager = IpcNetworkManager::new(
            &registrar,
            Box::new(Rc::clone(&base)),
            Box::new(TestHelpers),
            Box::new(NullMdns),
            Rc::clone(&runner) as Rc<dyn SingleThreadTaskRunner>,
        );
        let client = registrar.0.borrow().clone();
        let Some(client) = client else {
            panic!("the manager registers with the socket manager");
        };
        let v4 = [192, 168, 0, 7];
        let loopback_v6: Vec<u8> = [0u8; 15].iter().chain(&[1u8]).copied().collect();
        client.network_list_changed(
            vec![
                interface("eth0", &v4, 0, Mojom::CONNECTION_ETHERNET),
                interface("wlan0", &[10, 0, 0, 9], 0, Mojom::CONNECTION_UNKNOWN),
                interface("lo", &loopback_v6, 0, Mojom::CONNECTION_UNKNOWN),
            ],
            mojom_address(&v4),
            mojom_address(&[]),
        );
        let merged = base.merged.borrow();
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].adapter_type, AdapterType::Ethernet);
        // The type of wlan0 comes from its name.
        assert_eq!(merged[1].adapter_type, AdapterType::Wifi);
        assert_eq!(merged[0].ips.len(), 1);
        assert_eq!(
            base.default_ipv4
                .borrow()
                .map(|ip| ip.bytes().span().to_vec()),
            Some(v4.to_vec())
        );
        // The change is announced once.
        assert_eq!(base.notified.get(), 1);
        drop(merged);
        drop(manager);
    }

    #[test]
    fn start_updating_posts_the_signal_once_the_list_is_known() {
        let base = Rc::new(TestBase::default());
        let runner = Rc::new(TestTaskRunner::default());
        let registrar = Registrar(RefCell::new(None));
        let manager = IpcNetworkManager::new(
            &registrar,
            Box::new(Rc::clone(&base)),
            Box::new(TestHelpers),
            Box::new(NullMdns),
            Rc::clone(&runner) as Rc<dyn SingleThreadTaskRunner>,
        );
        let client = registrar.0.borrow().clone();
        let Some(client) = client else {
            panic!("the manager registers with the socket manager");
        };
        // Before the list is known, nothing is posted.
        manager.start_updating();
        runner.run();
        assert_eq!(base.notified.get(), 0);
        manager.stop_updating();

        client.network_list_changed(Vec::new(), mojom_address(&[]), mojom_address(&[]));
        manager.start_updating();
        assert_eq!(manager.start_count(), 1);
        runner.run();
        // Only the posted signal fires: the empty list did not change the networks.
        assert_eq!(base.notified.get(), 1);
        manager.stop_updating();
        drop(manager);
    }

    #[test]
    fn deprecated_ipv6_addresses_are_dropped() {
        let base = Rc::new(TestBase::default());
        let runner = Rc::new(TestTaskRunner::default());
        let registrar = Registrar(RefCell::new(None));
        let manager = IpcNetworkManager::new(
            &registrar,
            Box::new(Rc::clone(&base)),
            Box::new(TestHelpers),
            Box::new(NullMdns),
            Rc::clone(&runner) as Rc<dyn SingleThreadTaskRunner>,
        );
        let client = registrar.0.borrow().clone();
        let Some(client) = client else {
            panic!("the manager registers with the socket manager");
        };
        let global_v6: Vec<u8> = [0x20u8, 0x01].iter().chain(&[0u8; 14]).copied().collect();
        client.network_list_changed(
            vec![interface(
                "eth1",
                &global_v6,
                IP_ADDRESS_ATTRIBUTE_DEPRECATED,
                Mojom::CONNECTION_ETHERNET,
            )],
            mojom_address(&[]),
            mojom_address(&[]),
        );
        assert!(base.merged.borrow().is_empty());
        assert_eq!(base.notified.get(), 0);
        drop(manager);
    }
}
