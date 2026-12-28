// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_util.{h,cc}`, for Linux and ChromeOS.
//!
//! Functions that need the DoH provider list take it as `providers`, because
//! `DohProviderEntry::GetList()` is not ported. Functions that check whether a
//! feature is enabled take the `features` list, as `base::FeatureList` is not
//! global here.

use chromium_base::strings::trim_ascii_whitespace;
use std::ptr;

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s5::network_change_notifier::ConnectionType;
use net_cert_s2::dns_protocol;
use net_cert_s2::secure_dns_mode::SecureDnsMode;
use net_dns_s1::dns_query_type::DnsQueryType;

use crate::dns_over_https_server_config::DnsOverHttpsServerConfig;
use crate::doh_provider_entry::DohProviderEntry;
use crate::uri_template::UriTemplateExpander;

/// `GetDohProviderEntriesFromNameservers`: the entries of `providers` that have
/// one of `dns_servers` as an address and whose feature is enabled. Each entry
/// is listed at most once: in the order of `dns_servers`, then of `providers`.
fn get_doh_provider_entries_from_nameservers<'a>(
    providers: &'a [DohProviderEntry],
    features: &FeatureList,
    dns_servers: &[IPEndPoint],
) -> Vec<&'a DohProviderEntry> {
    let mut entries: Vec<&DohProviderEntry> = Vec::new();
    for server in dns_servers {
        for entry in providers {
            // DoH servers should only be added once. The provider is checked
            // for being enabled *after* the IP addresses match, so that an
            // experiment only includes possible users of the provider.
            if entry.ip_addresses.contains(server.address())
                && features.is_enabled(&entry.feature)
                && !entries.iter().any(|e| ptr::eq(*e, entry))
            {
                entries.push(entry);
            }
        }
    }
    entries
}

/// `GetURLFromTemplateWithoutParameters`: the expanded template when no
/// variables have values.
pub fn get_url_from_template_without_parameters(
    expander: &dyn UriTemplateExpander,
    server_template: &str,
) -> String {
    let params = std::collections::BTreeMap::new();
    let (_valid, url_string, _vars_found) = expander.expand(server_template, &params);
    url_string
}

/// `GetTimeDeltaForConnectionTypeFromFieldTrial`. `find_full_name` is
/// `base::FieldTrialList::FindFullName`: the name of the group of a trial, or
/// an empty string.
fn get_time_delta_for_connection_type_from_field_trial(
    find_full_name: &dyn Fn(&str) -> String,
    field_trial: &str,
    connection_type: ConnectionType,
) -> Option<TimeDelta> {
    let group = find_full_name(field_trial);
    if group.is_empty() {
        return None;
    }
    let group_parts: Vec<&str> = group.split(':').map(trim_ascii_whitespace).collect();
    let type_index = connection_type as i32;
    if type_index < 0 {
        return None;
    }
    let part = group_parts.get(type_index as usize)?;
    // `base::StringToInt64`: an optional sign and decimal digits. Values that
    // do not fit in 64 bits fail. The parts are already trimmed.
    let ms = part.parse::<i64>().ok()?;
    Some(TimeDelta::from_millis(ms))
}

/// `GetTimeDeltaForConnectionTypeFromFieldTrialOrDefault`: the delay for
/// `connection_type` from a field trial whose group is a `:`-separated list of
/// milliseconds, one per connection type. Returns `default_delta` if that is not
/// available.
pub fn get_time_delta_for_connection_type_from_field_trial_or_default(
    find_full_name: &dyn Fn(&str) -> String,
    field_trial: &str,
    default_delta: TimeDelta,
    connection_type: ConnectionType,
) -> TimeDelta {
    get_time_delta_for_connection_type_from_field_trial(
        find_full_name,
        field_trial,
        connection_type,
    )
    .unwrap_or(default_delta)
}

/// `CreateNamePointer`: the 2-byte name pointer of RFC 1035 section 4.1.1 for
/// `offset`. `offset` must be less than 2^14, which the C++ checks with DCHECK.
pub fn create_name_pointer(offset: u16) -> [u8; 2] {
    debug_assert_eq!(offset & !dns_protocol::OFFSET_MASK, 0);
    let mut buf = offset.to_be_bytes();
    buf[0] |= dns_protocol::LABEL_POINTER;
    buf
}

/// `DnsQueryTypeToQtype`. Returns `None` for `Unspecified`, which is
/// `NOTREACHED()` in C++.
pub fn dns_query_type_to_qtype(dns_query_type: DnsQueryType) -> Option<u16> {
    match dns_query_type {
        DnsQueryType::Unspecified => None,
        DnsQueryType::A => Some(dns_protocol::TYPE_A),
        DnsQueryType::Aaaa => Some(dns_protocol::TYPE_AAAA),
        DnsQueryType::Txt => Some(dns_protocol::TYPE_TXT),
        DnsQueryType::Ptr => Some(dns_protocol::TYPE_PTR),
        DnsQueryType::Srv => Some(dns_protocol::TYPE_SRV),
        DnsQueryType::Https => Some(dns_protocol::TYPE_HTTPS),
    }
}

/// `AddressFamilyToDnsQueryType`.
pub fn address_family_to_dns_query_type(address_family: AddressFamily) -> DnsQueryType {
    match address_family {
        AddressFamily::Unspecified => DnsQueryType::Unspecified,
        AddressFamily::Ipv4 => DnsQueryType::A,
        AddressFamily::Ipv6 => DnsQueryType::Aaaa,
    }
}

/// `GetDohUpgradeServersFromDotHostname`: the DoH servers of the enabled
/// providers that have `dot_server` as a DoT hostname.
pub fn get_doh_upgrade_servers_from_dot_hostname(
    providers: &[DohProviderEntry],
    features: &FeatureList,
    dot_server: &str,
) -> Vec<DnsOverHttpsServerConfig> {
    let mut doh_servers = Vec::new();
    if dot_server.is_empty() {
        return doh_servers;
    }
    for entry in providers {
        // The provider is checked for being enabled *after* the hostnames
        // match, as in `GetDohProviderEntriesFromNameservers`.
        if entry.dns_over_tls_hostnames.contains(dot_server) && features.is_enabled(&entry.feature)
        {
            doh_servers.push(entry.doh_server_config.clone());
        }
    }
    doh_servers
}

/// `GetDohUpgradeServersFromNameservers`.
pub fn get_doh_upgrade_servers_from_nameservers(
    providers: &[DohProviderEntry],
    features: &FeatureList,
    dns_servers: &[IPEndPoint],
) -> Vec<DnsOverHttpsServerConfig> {
    get_doh_provider_entries_from_nameservers(providers, features, dns_servers)
        .into_iter()
        .map(|entry| entry.doh_server_config.clone())
        .collect()
}

/// `GetDohProviderIdForHistogramFromServerConfig`: the provider name for a
/// histogram, or "Other". The feature state is not checked.
pub fn get_doh_provider_id_for_histogram_from_server_config<'a>(
    providers: &'a [DohProviderEntry],
    doh_server: &DnsOverHttpsServerConfig,
) -> &'a str {
    providers
        .iter()
        .find(|entry| entry.doh_server_config == *doh_server)
        .map_or("Other", |entry| entry.provider)
}

/// `GetDohProviderIdForHistogramFromNameserver`: the provider name for a
/// histogram, or "Other".
pub fn get_doh_provider_id_for_histogram_from_nameserver<'a>(
    providers: &'a [DohProviderEntry],
    features: &FeatureList,
    nameserver: &IPEndPoint,
) -> &'a str {
    get_doh_provider_entries_from_nameservers(providers, features, std::slice::from_ref(nameserver))
        .first()
        .map_or("Other", |entry| entry.provider)
}

/// `SecureDnsModeToString`.
pub fn secure_dns_mode_to_string(secure_dns_mode: SecureDnsMode) -> &'static str {
    match secure_dns_mode {
        SecureDnsMode::Off => "Off",
        SecureDnsMode::Automatic => "Automatic",
        SecureDnsMode::Secure => "Secure",
    }
}

/// Port of `net/dns/dns_util_unittest.cc`.
///
/// The provider list holds the three entries of `DohProviderEntry::GetList()`
/// that the tests use, with the values of `doh_provider_entry.cc`.
#[cfg(test)]
mod tests {
    use chromium_base::feature::Feature;
    use net_base_s1::ip_address::IPAddress;

    use super::*;
    use crate::dns_over_https_config::DnsOverHttpsConfig;
    use crate::uri_template::test_support::SubsetExpander;

    const E: SubsetExpander = SubsetExpander;

    const CLEAN_BROWSING_FAMILY: Feature = Feature {
        name: "DohProviderCleanBrowsingFamily",
        enabled_by_default: true,
    };
    const CLEAN_BROWSING_SECURE: Feature = Feature {
        name: "DohProviderCleanBrowsingSecure",
        enabled_by_default: true,
    };
    const CLOUDFLARE: Feature = Feature {
        name: "DohProviderCloudflare",
        enabled_by_default: true,
    };

    fn ip(literal: &str) -> IPAddress {
        IPAddress::from_ip_literal(literal).unwrap_or_else(|| panic!("valid IP: {literal}"))
    }

    fn server(template: &str) -> DnsOverHttpsServerConfig {
        DnsOverHttpsServerConfig::from_string(&E, template.into(), Vec::new())
            .unwrap_or_else(|| panic!("valid template: {template}"))
    }

    fn entry(
        provider: &'static str,
        feature: Feature,
        ips: &[&str],
        dot_hostnames: &[&'static str],
        template: &str,
        ui: (&'static str, &'static str, bool),
    ) -> DohProviderEntry {
        DohProviderEntry {
            provider,
            feature,
            ip_addresses: ips.iter().map(|literal| ip(literal)).collect(),
            dns_over_tls_hostnames: dot_hostnames.iter().copied().collect(),
            doh_server_config: server(template),
            ui_name: ui.0,
            privacy_policy: ui.1,
            display_globally: ui.2,
            display_countries: Default::default(),
        }
    }

    fn providers() -> Vec<DohProviderEntry> {
        vec![
            entry(
                "CleanBrowsingFamily",
                CLEAN_BROWSING_FAMILY,
                &[
                    "185.228.168.168",
                    "185.228.169.168",
                    "2a0d:2a00:1::",
                    "2a0d:2a00:2::",
                ],
                &["family-filter-dns.cleanbrowsing.org"],
                "https://doh.cleanbrowsing.org/doh/family-filter{?dns}",
                (
                    "CleanBrowsing (Family Filter)",
                    "https://cleanbrowsing.org/privacy",
                    true,
                ),
            ),
            entry(
                "CleanBrowsingSecure",
                CLEAN_BROWSING_SECURE,
                &[
                    "185.228.168.9",
                    "185.228.169.9",
                    "2a0d:2a00:1::2",
                    "2a0d:2a00:2::2",
                ],
                &["security-filter-dns.cleanbrowsing.org"],
                "https://doh.cleanbrowsing.org/doh/security-filter{?dns}",
                ("", "", false),
            ),
            entry(
                "Cloudflare",
                CLOUDFLARE,
                &[
                    "1.1.1.1",
                    "1.0.0.1",
                    "2606:4700:4700::1111",
                    "2606:4700:4700::1001",
                ],
                &["one.one.one.one", "1dot1dot1dot1.cloudflare-dns.com"],
                "https://chrome.cloudflare-dns.com/dns-query",
                (
                    "Cloudflare (1.1.1.1)",
                    "https://developers.cloudflare.com/1.1.1.1/privacy/public-dns-resolver/",
                    true,
                ),
            ),
        ]
    }

    /// The expansion comes from the test stand-in for the template library.
    #[test]
    fn get_url_from_template_without_parameters() {
        assert_eq!(
            super::get_url_from_template_without_parameters(
                &E,
                "https://dnsserver.example.net/dns-query{?dns}"
            ),
            "https://dnsserver.example.net/dns-query"
        );
    }

    #[test]
    fn get_doh_upgrade_servers_from_dot_hostname() {
        let providers = providers();
        let mut features = FeatureList::default();
        let servers = |features: &FeatureList, hostname: &str| {
            super::get_doh_upgrade_servers_from_dot_hostname(&providers, features, hostname)
        };

        assert!(servers(&features, "").is_empty());
        assert!(servers(&features, "unrecognized").is_empty());

        let doh_servers = servers(&features, "family-filter-dns.cleanbrowsing.org");
        let templates: Vec<&str> = doh_servers.iter().map(|s| s.server_template()).collect();
        assert_eq!(
            templates,
            ["https://doh.cleanbrowsing.org/doh/family-filter{?dns}"]
        );

        features.set_enabled(&CLEAN_BROWSING_FAMILY, false);
        assert!(servers(&features, "family-filter-dns.cleanbrowsing.org").is_empty());
    }

    #[test]
    fn get_doh_upgrade_servers_from_nameservers() {
        let providers = providers();
        let mut features = FeatureList::default();
        let nameservers = [
            // Cloudflare upgradeable IPs
            IPEndPoint::new(ip("1.0.0.1"), dns_protocol::DEFAULT_PORT, None),
            IPEndPoint::new(ip("2606:4700:4700::1111"), dns_protocol::DEFAULT_PORT, None),
            // CleanBrowsing family filter upgradeable IP
            IPEndPoint::new(ip("2a0d:2a00:2::"), 54, None),
            // CleanBrowsing security filter upgradeable IP
            IPEndPoint::new(ip("185.228.169.9"), dns_protocol::DEFAULT_PORT, None),
            // None-upgradeable IP
            IPEndPoint::new(ip("1.2.3.4"), dns_protocol::DEFAULT_PORT, None),
        ];

        assert!(
            super::get_doh_upgrade_servers_from_nameservers(&providers, &features, &[]).is_empty()
        );

        let doh_servers =
            super::get_doh_upgrade_servers_from_nameservers(&providers, &features, &nameservers);
        let expected_config = DnsOverHttpsConfig::from_templates_for_testing(
            &E,
            vec![
                "https://chrome.cloudflare-dns.com/dns-query".into(),
                "https://doh.cleanbrowsing.org/doh/family-filter{?dns}".into(),
                "https://doh.cleanbrowsing.org/doh/security-filter{?dns}".into(),
            ],
        )
        .unwrap_or_else(|| panic!("valid templates"));
        assert_eq!(expected_config.servers(), doh_servers);

        features.set_enabled(&CLEAN_BROWSING_SECURE, false);
        features.set_enabled(&CLOUDFLARE, false);
        let doh_servers =
            super::get_doh_upgrade_servers_from_nameservers(&providers, &features, &nameservers);
        assert_eq!(
            doh_servers,
            [server(
                "https://doh.cleanbrowsing.org/doh/family-filter{?dns}"
            )]
        );
    }

    #[test]
    fn get_doh_provider_id_for_histogram_from_server_config() {
        let providers = providers();
        assert_eq!(
            super::get_doh_provider_id_for_histogram_from_server_config(
                &providers,
                &server("https://chrome.cloudflare-dns.com/dns-query")
            ),
            "Cloudflare"
        );
        assert_eq!(
            super::get_doh_provider_id_for_histogram_from_server_config(
                &providers,
                &server("https://unexpected.dohserver.com/dns-query")
            ),
            "Other"
        );
    }

    #[test]
    fn get_doh_provider_id_for_histogram_from_nameserver() {
        let providers = providers();
        let features = FeatureList::default();
        assert_eq!(
            super::get_doh_provider_id_for_histogram_from_nameserver(
                &providers,
                &features,
                &IPEndPoint::new(ip("185.228.169.9"), dns_protocol::DEFAULT_PORT, None)
            ),
            "CleanBrowsingSecure"
        );
        assert_eq!(
            super::get_doh_provider_id_for_histogram_from_nameserver(
                &providers,
                &features,
                &IPEndPoint::new(ip("1.2.3.4"), dns_protocol::DEFAULT_PORT, None)
            ),
            "Other"
        );
    }
}
