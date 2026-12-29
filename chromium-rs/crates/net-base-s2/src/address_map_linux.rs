// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/address_map_linux.h` and `net/base/address_map_linux.cc`.
//!
//! The `ifaddrmsg` of netlink is a plain structure, so it is written out here
//! as [`IfAddrMsg`].

use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use net_base_s1::ip_address::IPAddress;

/// `struct ifaddrmsg` of `<linux/rtnetlink.h>`: the interface of an address.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IfAddrMsg {
    pub ifa_family: u8,
    pub ifa_prefixlen: u8,
    pub ifa_flags: u8,
    pub ifa_scope: u8,
    /// The interface index.
    pub ifa_index: u32,
}

/// `AddressMapOwnerLinux::AddressMap`: each address and its interface.
pub type AddressMap = BTreeMap<IPAddress, IfAddrMsg>;

/// `AddressMapOwnerLinux::AddressMapDiff`: addresses that were removed (`None`)
/// or added and updated (`Some`).
pub type AddressMapDiff = BTreeMap<IPAddress, Option<IfAddrMsg>>;

/// `AddressMapOwnerLinux::OnlineLinksDiff`: interface indices that came online
/// (`true`) or went offline (`false`).
pub type OnlineLinksDiff = BTreeMap<i32, bool>;

/// `AddressMapOwnerLinux::DiffCallback`, called by the address tracker.
pub type DiffCallback = Rc<dyn Fn(&AddressMapDiff, &OnlineLinksDiff)>;

/// `net::AddressMapOwnerLinux`: the real-time address map, which is safe to read
/// from any thread. Implementations use locking if they need it.
///
/// The C++ `GetAddressTrackerLinux` and `GetAddressMapCacheLinux` are not here:
/// they return the `AddressTrackerLinux` and `AddressMapCacheLinux` classes,
/// which are not ported yet.
pub trait AddressMapOwnerLinux {
    /// Returns the current address map.
    fn get_address_map(&self) -> AddressMap;

    /// Returns the indices of the interfaces that are online.
    fn get_online_links(&self) -> HashSet<i32>;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedMap(AddressMap);

    impl AddressMapOwnerLinux for FixedMap {
        fn get_address_map(&self) -> AddressMap {
            self.0.clone()
        }
        fn get_online_links(&self) -> HashSet<i32> {
            self.0.values().map(|m| m.ifa_index as i32).collect()
        }
    }

    #[test]
    fn owner_reports_links_of_its_addresses() {
        let mut map = AddressMap::new();
        let mut address = IPAddress::default();
        assert!(address.assign_from_ip_literal("10.0.0.5"));
        map.insert(
            address,
            IfAddrMsg {
                ifa_index: 3,
                ..IfAddrMsg::default()
            },
        );
        let owner = FixedMap(map);
        assert_eq!(owner.get_online_links(), HashSet::from([3]));
        assert_eq!(owner.get_address_map().len(), 1);
    }
}
