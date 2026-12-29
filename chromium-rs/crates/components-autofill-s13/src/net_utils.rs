// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/connectors/core/net_utils.h` and `.cc`.

/// The operating system call `net::GetNetworkList()` with
/// `INCLUDE_HOST_SCOPE_VIRTUAL_INTERFACES`, as a trait.
pub trait NetworkList {
    /// The address of each interface, as `IPAddress::ToString()` writes it.
    /// `None` when the list cannot be read.
    fn get_network_list(&self) -> Option<Vec<String>>;
}

/// `enterprise_connectors::GetLocalIpAddresses()`. The C++ logs
/// `LOG(ERROR) << "GetNetworkList failed"` when the list cannot be read; this
/// port does not log.
pub fn get_local_ip_addresses(network_list: &dyn NetworkList) -> Vec<String> {
    network_list.get_network_list().unwrap_or_default()
}
