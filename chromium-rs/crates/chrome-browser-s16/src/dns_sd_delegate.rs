// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/router/discovery/mdns/dns_sd_delegate.{h,cc}`.

use net_base_s2::host_port_pair::HostPortPair;

/// `DnsSdService`. The metadata strings are bytes, as in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DnsSdService {
    pub service_name: String,
    pub service_host_port: HostPortPair,
    pub ip_address: String,
    pub service_data: Vec<Vec<u8>>,
}

/// `DnsSdDelegate`: receives the changes of the services found by mDNS.
pub trait DnsSdDelegate {
    fn service_changed(&self, service_type: &str, added: bool, service: &DnsSdService);
    fn service_removed(&self, service_type: &str, service_name: &str);
    fn services_flushed(&self, service_type: &str);
    fn services_permission_rejected(&self);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_service_is_empty() {
        let service = DnsSdService::default();
        assert!(service.service_name.is_empty());
        assert!(service.ip_address.is_empty());
        assert!(service.service_data.is_empty());
        assert_eq!(service, service.clone());
    }
}
