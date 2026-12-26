// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/address_sorter.h`: the interface that sorts IP addresses
//! for the connection, by the RFC 6724 rules of the platform.

use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;

/// `AddressSorter::CallbackType`: called with whether the sort succeeded, and the
/// sorted endpoints.
pub type CallbackType = Box<dyn FnOnce(bool, Vec<IPEndPoint>)>;

/// `AddressSorter`: sorts the endpoints of an address list.
pub trait AddressSorter {
    /// `Sort(endpoints, anonymization_key, target_network, callback)`: sorts
    /// `endpoints`, which must include at least one IPv6 address.
    ///
    /// `target_network` is needed in multi-network scenarios, since sorting can
    /// need a UDP socket that is connected on that network.
    ///
    /// `callback` is called once, possibly before this returns, and possibly
    /// after the sorter is dropped.
    fn sort(
        &self,
        endpoints: &[IPEndPoint],
        anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        callback: CallbackType,
    );
}
