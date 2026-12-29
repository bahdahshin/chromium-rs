// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the free functions of `net/dns/mdns_client.cc`.
//!
//! The tests of `mdns_client_unittest.cc` that drive `MDnsClientImpl` are in
//! `mdns_client_impl/tests.rs`. The tests below use fake sockets and a fake
//! network list, with expected values read from the C++ code.

use std::cell::RefCell;
use std::rc::Rc;

use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_FAILED, OK};
use net_base_s5::network_change_notifier::ConnectionType;
use net_base_s5::network_interfaces::{
    HostAddressSelectionPolicy, NetworkInterface, NetworkInterfaceList, NetworkInterfaceSource,
    ScopedWifiOptions,
};

use super::{
    create_and_bind_mdns_socket, get_mdns_group_end_point, get_mdns_interfaces_to_bind,
    get_mdns_receive_end_point, DatagramServerSocket,
};

/// What a fake socket was asked to do, in order.
#[derive(Default)]
struct Record {
    calls: Vec<String>,
    listened_on: Option<IPEndPoint>,
    joined_group: Option<IPAddress>,
}

/// A socket that writes its calls to a shared record. Its `listen` returns
/// `listen_result`.
struct FakeSocket {
    record: Rc<RefCell<Record>>,
    listen_result: i32,
}

impl DatagramServerSocket for FakeSocket {
    fn allow_address_sharing_for_multicast(&mut self) {
        self.record
            .borrow_mut()
            .calls
            .push("allow_address_sharing".to_owned());
    }

    fn set_multicast_interface(&mut self, interface_index: u32) {
        self.record
            .borrow_mut()
            .calls
            .push(format!("set_multicast_interface {interface_index}"));
    }

    fn listen(&mut self, local_address: &IPEndPoint) -> i32 {
        let mut record = self.record.borrow_mut();
        record.calls.push("listen".to_owned());
        record.listened_on = Some(local_address.clone());
        self.listen_result
    }

    fn join_group(&mut self, group_address: &IPAddress) -> i32 {
        let mut record = self.record.borrow_mut();
        record.calls.push("join_group".to_owned());
        record.joined_group = Some(*group_address);
        OK
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        Err(ERR_FAILED)
    }

    fn recv_from(
        &mut self,
        _buffer: Rc<dyn net_base_s4::io_buffer::IOBuffer>,
        _size: usize,
        _callback: Box<dyn FnOnce(i32, IPEndPoint)>,
    ) -> Result<(usize, IPEndPoint), i32> {
        Err(net_base_s2::net_error_list::ERR_IO_PENDING)
    }

    fn send_to(
        &mut self,
        data: &[u8],
        _address: &IPEndPoint,
        _callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        i32::try_from(data.len()).unwrap_or(i32::MAX)
    }
}

/// A fake `GetNetworkList`. It returns `None` when `list` is `None`.
struct FakeNetworks {
    list: Option<NetworkInterfaceList>,
}

impl NetworkInterfaceSource for FakeNetworks {
    fn get_network_list(&self, policy: HostAddressSelectionPolicy) -> Option<NetworkInterfaceList> {
        assert_eq!(
            HostAddressSelectionPolicy::IncludeHostScopeVirtualInterfaces,
            policy
        );
        self.list.clone()
    }

    fn get_wifi_ssid(&self) -> String {
        String::new()
    }

    fn set_wifi_options(&self, _options: i32) -> Box<dyn ScopedWifiOptions> {
        unreachable!("not used by mDNS")
    }
}

fn interface(index: u32, address: IPAddress) -> NetworkInterface {
    NetworkInterface::new(
        "eth0".to_owned(),
        "eth0".to_owned(),
        index,
        ConnectionType::Unknown,
        address,
        24,
        0,
        None,
    )
}

fn ipv6_loopback() -> IPAddress {
    let mut bytes = [0u8; 16];
    if let Some(last) = bytes.last_mut() {
        *last = 1;
    }
    IPAddress::new(&bytes)
}

#[test]
fn get_mdns_interfaces_to_bind_sorts_and_removes_duplicates() {
    let networks = FakeNetworks {
        list: Some(vec![
            interface(3, IPAddress::from_ipv4(192, 168, 1, 2)),
            interface(1, IPAddress::from_ipv4(127, 0, 0, 1)),
            // Same interface and family as the first entry: removed.
            interface(3, IPAddress::from_ipv4(192, 168, 1, 5)),
            interface(2, ipv6_loopback()),
        ]),
    };

    assert_eq!(
        vec![
            (1, AddressFamily::Ipv4),
            (2, AddressFamily::Ipv6),
            (3, AddressFamily::Ipv4),
        ],
        get_mdns_interfaces_to_bind(&networks)
    );
}

#[test]
fn get_mdns_interfaces_to_bind_is_empty_when_the_list_fails() {
    let networks = FakeNetworks { list: None };
    assert!(get_mdns_interfaces_to_bind(&networks).is_empty());
}

#[test]
fn create_and_bind_sets_up_the_ipv4_socket() {
    let record = Rc::new(RefCell::new(Record::default()));
    let socket = create_and_bind_mdns_socket(AddressFamily::Ipv4, 7, || {
        Box::new(FakeSocket {
            record: Rc::clone(&record),
            listen_result: OK,
        })
    });
    assert!(socket.is_some());

    let record = record.borrow();
    assert_eq!(
        vec![
            "allow_address_sharing".to_owned(),
            "set_multicast_interface 7".to_owned(),
            "listen".to_owned(),
            "join_group".to_owned(),
        ],
        record.calls
    );
    // The receive endpoint and the group are both 224.0.0.251 port 5353.
    assert_eq!(
        get_mdns_receive_end_point(AddressFamily::Ipv4),
        record.listened_on
    );
    assert_eq!(
        Some(IPAddress::from_ipv4(224, 0, 0, 251)),
        record.joined_group
    );
    assert_eq!(
        Some(IPEndPoint::new(
            IPAddress::from_ipv4(224, 0, 0, 251),
            5353,
            None
        )),
        get_mdns_group_end_point(AddressFamily::Ipv4)
    );
}

#[test]
fn create_and_bind_returns_none_when_listen_fails() {
    let record = Rc::new(RefCell::new(Record::default()));
    let socket = create_and_bind_mdns_socket(AddressFamily::Ipv4, 1, || {
        Box::new(FakeSocket {
            record: Rc::clone(&record),
            listen_result: ERR_FAILED,
        })
    });
    assert!(socket.is_none());
    // Binding stopped at `listen`, so the group was not joined.
    assert_eq!(
        vec![
            "allow_address_sharing".to_owned(),
            "set_multicast_interface 1".to_owned(),
            "listen".to_owned(),
        ],
        record.borrow().calls
    );
}

/// `MDnsSocketTest.CreateSocket`. The C++ test binds a real UDP socket with
/// `NetLog::Get()`, and it is enabled on Linux (only Fuchsia disables it). The
/// fake socket here succeeds in each step, which checks the same sequence of
/// calls without a network.
#[test]
fn create_socket() {
    let record = Rc::new(RefCell::new(Record::default()));
    let socket = create_and_bind_mdns_socket(AddressFamily::Ipv4, 1, || {
        Box::new(FakeSocket {
            record: Rc::clone(&record),
            listen_result: OK,
        })
    });
    assert!(socket.is_some());
}
