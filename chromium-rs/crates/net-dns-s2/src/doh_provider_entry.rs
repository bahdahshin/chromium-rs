// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The data of `DohProviderEntry` from `net/dns/public/doh_provider_entry.h`.
//!
//! The C++ class has a static list, `DohProviderEntry::GetList()`, that is
//! defined in `doh_provider_entry.cc`. That file is in no slice, so it is not
//! ported. The functions in `dns_util` take the list as a slice instead.

use std::collections::BTreeSet;

use chromium_base::feature::Feature;
use net_base_s1::ip_address::IPAddress;

use crate::dns_over_https_server_config::DnsOverHttpsServerConfig;

/// `DohProviderEntry`: insecure DNS, DoT and DoH services run by one provider.
#[derive(Clone, Debug)]
pub struct DohProviderEntry {
    /// `provider`: the name used for histograms.
    pub provider: &'static str,
    /// `feature`: if it is disabled, the entry is used for neither auto-upgrade
    /// nor the dropdown menu.
    pub feature: Feature,
    /// `ip_addresses`: the insecure DNS server addresses of the provider.
    pub ip_addresses: BTreeSet<IPAddress>,
    /// `dns_over_tls_hostnames`: the DoT hostnames of the provider.
    pub dns_over_tls_hostnames: BTreeSet<&'static str>,
    /// `doh_server_config`: the DoH server of the provider.
    pub doh_server_config: DnsOverHttpsServerConfig,
    /// `ui_name`.
    pub ui_name: &'static str,
    /// `privacy_policy`.
    pub privacy_policy: &'static str,
    /// `display_globally`.
    pub display_globally: bool,
    /// `display_countries`: ISO 3166-1 two-letter codes.
    pub display_countries: BTreeSet<String>,
}
