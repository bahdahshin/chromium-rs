// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/public/doh_provider_entry.{h,cc}`.
//!
//! The struct `DohProviderEntry` is in `net-dns-s2`. This module ports the
//! static list, `DohProviderEntry::GetList()`, and the constructor that the
//! C++ calls `ConstructForTesting`.
//!
//! The C++ builds each DoH server config with `DnsOverHttpsServerConfig::
//! FromString`, which needs the URI template library. That library is not in
//! any crate, so [`get_list`] takes it as the [`UriTemplateExpander`] trait.
//! The C++ `GetList()` takes no argument, and returns a list that is built once.
//! The Rust function builds a new list on each call and returns it by value.

use std::collections::BTreeSet;

use chromium_base::feature::Feature;
use net_base_s1::ip_address::{IPAddress, IPAddressList};
use net_dns_s2::dns_over_https_server_config::{DnsOverHttpsServerConfig, Endpoints};
use net_dns_s2::doh_provider_entry::DohProviderEntry;
use net_dns_s2::uri_template::UriTemplateExpander;

/// `ParseIPs`: parses each literal. Returns `None` if one is not an IP address
/// (the C++ `DCHECK(success)`).
fn parse_ips(ip_strs: &[&str]) -> Option<BTreeSet<IPAddress>> {
    let mut ip_addresses = BTreeSet::new();
    for ip_str in ip_strs {
        ip_addresses.insert(IPAddress::from_ip_literal(ip_str)?);
    }
    Some(ip_addresses)
}

/// `ParseValidDohTemplate`: the server config for `server_template`, with all
/// the endpoint IPs in one group. Returns `None` if the template is not valid
/// (the C++ `DCHECK(parsed_template.has_value())`).
fn parse_valid_doh_template(
    expander: &dyn UriTemplateExpander,
    server_template: &str,
    endpoint_ip_strs: &[&str],
) -> Option<DnsOverHttpsServerConfig> {
    let endpoint_ips = parse_ips(endpoint_ip_strs)?;

    // `DnsOverHttpsServerConfig` supports separate groups of endpoint IPs, but
    // only one combined group is used here, as in the C++.
    let mut endpoints: Endpoints = Vec::new();
    if !endpoint_ips.is_empty() {
        let group: IPAddressList = endpoint_ips.into_iter().collect();
        endpoints.push(group);
    }

    DnsOverHttpsServerConfig::from_string(expander, server_template.to_string(), endpoints)
}

/// The private constructor of `DohProviderEntry`. Its checks are the C++
/// `DCHECK`s, so they are `debug_assert!`s. The template is parsed with
/// `expander`, and `None` is returned if it or an IP literal is not valid.
#[allow(clippy::too_many_arguments)]
fn construct(
    expander: &dyn UriTemplateExpander,
    provider: &'static str,
    feature: Feature,
    dns_over_53_server_ip_strs: &[&str],
    dns_over_tls_hostnames: &[&'static str],
    dns_over_https_template: &str,
    ui_name: &'static str,
    privacy_policy: &'static str,
    display_globally: bool,
    display_countries: &[&str],
    dns_over_https_server_ip_strs: &[&str],
) -> Option<DohProviderEntry> {
    let display_countries: BTreeSet<String> = display_countries
        .iter()
        .map(|country| country.to_string())
        .collect();

    debug_assert!(!display_globally || display_countries.is_empty());
    if display_globally || !display_countries.is_empty() {
        debug_assert!(!ui_name.is_empty());
        debug_assert!(!privacy_policy.is_empty());
    }
    for display_country in &display_countries {
        debug_assert_eq!(display_country.len(), 2);
    }

    Some(DohProviderEntry {
        provider,
        feature,
        ip_addresses: parse_ips(dns_over_53_server_ip_strs)?,
        dns_over_tls_hostnames: dns_over_tls_hostnames.iter().copied().collect(),
        doh_server_config: parse_valid_doh_template(
            expander,
            dns_over_https_template,
            dns_over_https_server_ip_strs,
        )?,
        ui_name,
        privacy_policy,
        display_globally,
        display_countries,
    })
}

/// `DohProviderEntry::ConstructForTesting`.
///
/// Returns `None` if an IP literal or the template is not valid.
#[allow(clippy::too_many_arguments)]
pub fn construct_for_testing(
    expander: &dyn UriTemplateExpander,
    provider: &'static str,
    feature: Feature,
    dns_over_53_server_ip_strs: &[&str],
    dns_over_tls_hostnames: &[&'static str],
    dns_over_https_template: &str,
    ui_name: &'static str,
    privacy_policy: &'static str,
    display_globally: bool,
    display_countries: &[&str],
) -> Option<DohProviderEntry> {
    construct(
        expander,
        provider,
        feature,
        dns_over_53_server_ip_strs,
        dns_over_tls_hostnames,
        dns_over_https_template,
        ui_name,
        privacy_policy,
        display_globally,
        display_countries,
        &[],
    )
}

/// `DohProviderEntry::GetList()`: the full list of DoH providers, in the order
/// of the C++ table. Each feature is a `base::Feature` named after its C++
/// `k` name without the `k`.
///
/// Returns `None` if the template or an IP literal of an entry is not valid
/// for `expander`.
pub fn get_list(expander: &dyn UriTemplateExpander) -> Option<Vec<DohProviderEntry>> {
    let on = |name: &'static str| Feature {
        name,
        enabled_by_default: true,
    };
    let off = |name: &'static str| Feature {
        name,
        enabled_by_default: false,
    };

    // The `*_ip_strs` and the names are those of the C++ table. The first
    // IP list is `dns_over_53_server_ip_strs`, and `doh_ips` is
    // `dns_over_https_server_ip_strs` (empty unless the C++ gives it).
    let mut entries = Vec::new();
    let mut push = |entry: Option<DohProviderEntry>| -> Option<()> {
        entries.push(entry?);
        Some(())
    };

    push(construct(
        expander,
        "CleanBrowsingAdult",
        on("DohProviderCleanBrowsingAdult"),
        &[
            "185.228.168.10",
            "185.228.169.11",
            "2a0d:2a00:1::1",
            "2a0d:2a00:2::1",
        ],
        &["adult-filter-dns.cleanbrowsing.org"],
        "https://doh.cleanbrowsing.org/doh/adult-filter{?dns}",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "CleanBrowsingFamily",
        on("DohProviderCleanBrowsingFamily"),
        &[
            "185.228.168.168",
            "185.228.169.168",
            "2a0d:2a00:1::",
            "2a0d:2a00:2::",
        ],
        &["family-filter-dns.cleanbrowsing.org"],
        "https://doh.cleanbrowsing.org/doh/family-filter{?dns}",
        "CleanBrowsing (Family Filter)",
        "https://cleanbrowsing.org/privacy",
        true,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "CleanBrowsingSecure",
        on("DohProviderCleanBrowsingSecure"),
        &[
            "185.228.168.9",
            "185.228.169.9",
            "2a0d:2a00:1::2",
            "2a0d:2a00:2::2",
        ],
        &["security-filter-dns.cleanbrowsing.org"],
        "https://doh.cleanbrowsing.org/doh/security-filter{?dns}",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Cloudflare",
        on("DohProviderCloudflare"),
        &[
            "1.1.1.1",
            "1.0.0.1",
            "2606:4700:4700::1111",
            "2606:4700:4700::1001",
        ],
        &["one.one.one.one", "1dot1dot1dot1.cloudflare-dns.com"],
        "https://chrome.cloudflare-dns.com/dns-query",
        "Cloudflare (1.1.1.1)",
        "https://developers.cloudflare.com/1.1.1.1/privacy/public-dns-resolver/",
        true,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "CloudflareFamily",
        off("DohProviderCloudflareFamily"),
        &[
            "1.1.1.3",
            "1.0.0.3",
            "2606:4700:4700::1113",
            "2606:4700:4700::1003",
        ],
        &["family.cloudflare-dns.com"],
        "https://family.cloudflare-dns.com/dns-query",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "CloudflareSecurity",
        off("DohProviderCloudflareSecurity"),
        &[
            "1.1.1.2",
            "1.0.0.2",
            "2606:4700:4700::1112",
            "2606:4700:4700::1002",
        ],
        &["security.cloudflare-dns.com"],
        "https://security.cloudflare-dns.com/dns-query",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Comcast",
        on("DohProviderComcast"),
        &[
            "75.75.75.75",
            "75.75.76.76",
            "2001:558:feed::1",
            "2001:558:feed::2",
        ],
        &["dot.xfinity.com"],
        "https://doh.xfinity.com/dns-query{?dns}",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Cox",
        on("DohProviderCox"),
        &["68.105.28.11", "68.105.28.12", "2001:578:3f::30"],
        &["dot.cox.net"],
        "https://doh.cox.net/dns-query",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Cznic",
        on("DohProviderCznic"),
        &[
            "185.43.135.1",
            "193.17.47.1",
            "2001:148f:fffe::1",
            "2001:148f:ffff::1",
        ],
        &["odvr.nic.cz"],
        "https://odvr.nic.cz/doh",
        "CZ.NIC ODVR",
        "https://www.nic.cz/odvr/",
        false,
        &["CZ"],
        &[],
    ))?;
    push(construct(
        expander,
        "DNS4EU",
        on("DohProviderDns4eu"),
        &[],
        &[],
        "https://protective.joindns4.eu/dns-query{?dns}",
        "DNS4EU Public Service (Protective)",
        "https://app-eu1.hubspotdocuments.com/documents/142290803/view/1331719984?accessId=b505d9",
        false,
        &[
            "AT", "BE", "BG", "HR", "CY", "CZ", "DK", "EE", "FI", "FR", "DE", "GR", "HU", "IE",
            "IT", "LV", "LT", "LU", "MT", "NL", "PL", "PT", "RO", "SK", "SI", "ES", "SE",
        ],
        &[
            "86.54.11.1",
            "86.54.11.201",
            "2a13:1001::86:54:11:1",
            "2a13:1001::86:54:11:201",
        ],
    ))?;
    push(construct(
        expander,
        "Dnssb",
        on("DohProviderDnssb"),
        &["185.222.222.222", "45.11.45.11", "2a09::", "2a11::"],
        &["dns.sb"],
        "https://doh.dns.sb/dns-query{?dns}",
        "DNS.SB",
        "https://dns.sb/privacy/",
        false,
        &["EE", "DE"],
        &[],
    ))?;
    push(construct(
        expander,
        "Google",
        on("DohProviderGoogle"),
        &[
            "8.8.8.8",
            "8.8.4.4",
            "2001:4860:4860::8888",
            "2001:4860:4860::8844",
        ],
        &["dns.google", "dns.google.com", "8888.google"],
        "https://dns.google/dns-query{?dns}",
        "Google (Public DNS)",
        "https://developers.google.com/speed/public-dns/privacy",
        true,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "GoogleDns64",
        on("DohProviderGoogleDns64"),
        &["2001:4860:4860::64", "2001:4860:4860::6464"],
        &["dns64.dns.google"],
        "https://dns64.dns.google/dns-query{?dns}",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Iij",
        on("DohProviderIij"),
        &[],
        &[],
        "https://public.dns.iij.jp/dns-query",
        "IIJ (Public DNS)",
        "https://policy.public.dns.iij.jp/",
        false,
        &["JP"],
        &[],
    ))?;
    push(construct(
        expander,
        "Levonet",
        on("DohProviderLevonet"),
        &[
            "109.236.119.2",
            "109.236.120.2",
            "2a02:6ca3:0:1::2",
            "2a02:6ca3:0:2::2",
        ],
        &[],
        "https://dns.levonet.sk/dns-query{?dns}",
        "",
        "",
        false,
        &[],
        &[
            "109.236.119.2",
            "109.236.120.2",
            "2a02:6ca3:0:1::2",
            "2a02:6ca3:0:2::2",
        ],
    ))?;
    push(construct(
        expander,
        "NextDns",
        on("DohProviderNextDns"),
        &[],
        &[],
        "https://chromium.dns.nextdns.io",
        "NextDNS",
        "https://nextdns.io/privacy",
        false,
        &["US"],
        &[],
    ))?;
    push(construct(
        expander,
        "OpenDNS",
        on("DohProviderOpenDNS"),
        &[
            "208.67.222.222",
            "208.67.220.220",
            "2620:119:35::35",
            "2620:119:53::53",
        ],
        &[],
        "https://doh.opendns.com/dns-query{?dns}",
        "OpenDNS",
        "https://www.cisco.com/c/en/us/about/legal/privacy-full.html",
        true,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "OpenDNSFamily",
        on("DohProviderOpenDNSFamily"),
        &[
            "208.67.222.123",
            "208.67.220.123",
            "2620:119:35::123",
            "2620:119:53::123",
        ],
        &[],
        "https://doh.familyshield.opendns.com/dns-query{?dns}",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Quad9Cdn",
        on("DohProviderQuad9Cdn"),
        &[
            "9.9.9.11",
            "149.112.112.11",
            "2620:fe::11",
            "2620:fe::fe:11",
        ],
        &["dns11.quad9.net"],
        "https://dns11.quad9.net/dns-query",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Quad9Insecure",
        on("DohProviderQuad9Insecure"),
        &[
            "9.9.9.10",
            "149.112.112.10",
            "2620:fe::10",
            "2620:fe::fe:10",
        ],
        &["dns10.quad9.net"],
        "https://dns10.quad9.net/dns-query",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Quad9Secure",
        off("DohProviderQuad9Secure"),
        &["9.9.9.9", "149.112.112.112", "2620:fe::fe", "2620:fe::9"],
        &["dns.quad9.net", "dns9.quad9.net"],
        "https://dns.quad9.net/dns-query",
        "Quad9 (9.9.9.9)",
        "https://www.quad9.net/home/privacy/",
        true,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Quickline",
        on("DohProviderQuickline"),
        &[
            "212.60.61.246",
            "212.60.63.246",
            "2001:1a88:10:ffff::1",
            "2001:1a88:10:ffff::2",
        ],
        &["dot.quickline.ch"],
        "https://doh.quickline.ch/dns-query{?dns}",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Spectrum1",
        on("DohProviderSpectrum1"),
        &[
            "209.18.47.61",
            "209.18.47.62",
            "2001:1998:0f00:0001::1",
            "2001:1998:0f00:0002::1",
        ],
        &[],
        "https://doh-01.spectrum.com/dns-query{?dns}",
        "",
        "",
        false,
        &[],
        &[],
    ))?;
    push(construct(
        expander,
        "Spectrum2",
        on("DohProviderSpectrum2"),
        &[
            "209.18.47.61",
            "209.18.47.62",
            "2001:1998:0f00:0001::1",
            "2001:1998:0f00:0002::1",
        ],
        &[],
        "https://doh-02.spectrum.com/dns-query{?dns}",
        "",
        "",
        false,
        &[],
        &[],
    ))?;

    Some(entries)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    /// Expands the templates of the list. It knows the one variable that they
    /// use, `{?dns}`, and rejects any other brace or a space. It stands for the
    /// URI template library, which is not in any crate.
    struct TestExpander;

    impl UriTemplateExpander for TestExpander {
        fn expand(
            &self,
            template: &str,
            params: &BTreeMap<String, String>,
        ) -> (bool, String, BTreeSet<String>) {
            let invalid = (false, String::new(), BTreeSet::new());
            if template.contains(' ') {
                return invalid;
            }
            match template.strip_suffix("{?dns}") {
                Some(base) => {
                    if base.contains('{') || base.contains('}') {
                        return invalid;
                    }
                    let mut vars = BTreeSet::new();
                    vars.insert("dns".to_string());
                    let url = match params.get("dns") {
                        Some(value) => format!("{base}?dns={value}"),
                        None => base.to_string(),
                    };
                    (true, url, vars)
                }
                None if template.contains('{') || template.contains('}') => invalid,
                None => (true, template.to_string(), BTreeSet::new()),
            }
        }
    }

    fn list() -> Vec<DohProviderEntry> {
        get_list(&TestExpander).expect("every template of the list is valid")
    }

    #[test]
    fn get_doh_provider_list() {
        assert!(!list().is_empty());
    }

    #[test]
    fn provider_names_are_unique() {
        let mut names = BTreeSet::new();
        for entry in list() {
            assert!(!entry.provider.is_empty());
            assert!(names.insert(entry.provider), "duplicate {}", entry.provider);
        }
    }

    #[test]
    fn ui_names_are_unique_or_empty() {
        let mut ui_names = BTreeSet::new();
        for entry in list() {
            if entry.ui_name.is_empty() {
                continue;
            }
            assert!(
                ui_names.insert(entry.ui_name),
                "UI name was not unique: {}",
                entry.ui_name
            );
        }
    }

    #[test]
    fn dns_over_tls_hostnames_are_non_empty() {
        for entry in list() {
            for hostname in &entry.dns_over_tls_hostnames {
                assert!(!hostname.is_empty(), "{}", entry.provider);
            }
        }
    }

    #[test]
    fn invalid_template_gives_none() {
        let entry = construct_for_testing(
            &TestExpander,
            "Broken",
            Feature {
                name: "DohProviderBroken",
                enabled_by_default: true,
            },
            &[],
            &[],
            "https://broken.example/{?other}",
            "",
            "",
            false,
            &[],
        );
        assert!(entry.is_none());
    }
}
