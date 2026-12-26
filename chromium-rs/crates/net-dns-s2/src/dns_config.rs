// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_config.{h,cc}`.

use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, List, Value};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_cert_s2::secure_dns_mode::SecureDnsMode;

use crate::dns_hosts::DnsHosts;
use crate::dns_over_https_config::DnsOverHttpsConfig;

/// `kDnsDefaultFallbackPeriod`.
pub const DNS_DEFAULT_FALLBACK_PERIOD: TimeDelta = TimeDelta::from_secs(1);

/// `DnsConfig`: the configuration of the system resolver.
#[derive(Clone, Debug, PartialEq)]
pub struct DnsConfig {
    /// List of name server addresses.
    pub nameservers: Vec<IPEndPoint>,

    /// Status of system DNS-over-TLS (DoT).
    pub dns_over_tls_active: bool,
    pub dns_over_tls_hostname: String,

    /// Suffix search list. Used on the first lookup when the number of dots in
    /// the given name is less than `ndots`. Not applied to multi-label names on
    /// DoH transactions when `features::kDnsHttpsDontAppendToMultiLabelName` is
    /// enabled.
    pub search: Vec<String>,

    pub hosts: DnsHosts,

    /// True if there are options set in the system configuration that are not
    /// yet supported by DnsClient.
    pub unhandled_options: bool,

    /// AppendToMultiLabelName: is suffix search performed for multi-label
    /// names? True, except on Windows where it can be configured. Ignored for
    /// DoH transactions when `features::kDnsHttpsDontAppendToMultiLabelName` is
    /// enabled.
    pub append_to_multi_label_name: bool,

    /// Resolver options; see man resolv.conf. Minimum number of dots before
    /// global resolution precedes `search`.
    pub ndots: i32,

    /// Time between retransmissions, see res_state.retrans. Used by Chrome as
    /// the initial transaction attempt fallback period, before exponential
    /// backoff and dynamic period determination.
    pub fallback_period: TimeDelta,

    /// Maximum number of attempts, see res_state.retry.
    pub attempts: i32,

    /// Maximum number of times a DoH server is attempted per DNS transaction.
    /// This is separate from the global failure limit.
    pub doh_attempts: i32,

    /// Round robin entries in `nameservers` for subsequent requests.
    pub rotate: bool,

    /// Indicates system configuration uses local IPv6 connectivity, e.g.,
    /// DirectAccess. HostResolver skips IPv6 probes when this is set, as they
    /// may return incorrect results.
    pub use_local_ipv6: bool,

    /// DNS over HTTPS server configuration.
    pub doh_config: DnsOverHttpsConfig,

    /// The default SecureDnsMode to use when resolving queries. It can be
    /// overridden for individual requests.
    pub secure_dns_mode: SecureDnsMode,

    /// If true, the user's DNS configuration is upgraded to use DoH servers
    /// operated by the same provider(s) in AUTOMATIC mode, when the user has not
    /// pre-specified DoH servers.
    pub allow_dns_over_https_upgrade: bool,

    /// If non-empty, this may be used by Secure DNS in automatic mode instead
    /// of falling back to insecure DNS.
    pub fallback_doh_nameservers: Vec<IPEndPoint>,

    /// If true, the DoH fallback servers are copied into `doh_config` and used
    /// to send DNS queries over HTTPS.
    pub should_perform_doh_fallback_upgrade: bool,
}

impl Default for DnsConfig {
    /// `DnsConfig()`. Default values are taken from glibc resolv.h, except
    /// `fallback_period`, which is `kDnsDefaultFallbackPeriod`.
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl DnsConfig {
    /// `explicit DnsConfig(std::vector<IPEndPoint> nameservers)`.
    pub fn new(nameservers: Vec<IPEndPoint>) -> Self {
        Self {
            nameservers,
            dns_over_tls_active: false,
            dns_over_tls_hostname: String::new(),
            search: Vec::new(),
            hosts: DnsHosts::new(),
            unhandled_options: false,
            append_to_multi_label_name: true,
            ndots: 1,
            fallback_period: DNS_DEFAULT_FALLBACK_PERIOD,
            attempts: 2,
            doh_attempts: 1,
            rotate: false,
            use_local_ipv6: false,
            doh_config: DnsOverHttpsConfig::default(),
            secure_dns_mode: SecureDnsMode::Off,
            allow_dns_over_https_upgrade: false,
            fallback_doh_nameservers: Vec::new(),
            should_perform_doh_fallback_upgrade: false,
        }
    }

    /// `Equals`: all fields, including `hosts`.
    pub fn equals(&self, d: &DnsConfig) -> bool {
        self.equals_ignore_hosts(d) && self.hosts == d.hosts
    }

    /// `EqualsIgnoreHosts`: all fields except `hosts`.
    pub fn equals_ignore_hosts(&self, d: &DnsConfig) -> bool {
        self.nameservers == d.nameservers
            && self.dns_over_tls_active == d.dns_over_tls_active
            && self.dns_over_tls_hostname == d.dns_over_tls_hostname
            && self.search == d.search
            && self.unhandled_options == d.unhandled_options
            && self.append_to_multi_label_name == d.append_to_multi_label_name
            && self.ndots == d.ndots
            && self.fallback_period == d.fallback_period
            && self.attempts == d.attempts
            && self.doh_attempts == d.doh_attempts
            && self.rotate == d.rotate
            && self.use_local_ipv6 == d.use_local_ipv6
            && self.doh_config == d.doh_config
            && self.secure_dns_mode == d.secure_dns_mode
            && self.allow_dns_over_https_upgrade == d.allow_dns_over_https_upgrade
            && self.fallback_doh_nameservers == d.fallback_doh_nameservers
            && self.should_perform_doh_fallback_upgrade == d.should_perform_doh_fallback_upgrade
    }

    /// `CopyIgnoreHosts`: copies every field except `hosts`.
    pub fn copy_ignore_hosts(&mut self, src: &DnsConfig) {
        self.nameservers = src.nameservers.clone();
        self.dns_over_tls_active = src.dns_over_tls_active;
        self.dns_over_tls_hostname = src.dns_over_tls_hostname.clone();
        self.search = src.search.clone();
        self.unhandled_options = src.unhandled_options;
        self.append_to_multi_label_name = src.append_to_multi_label_name;
        self.ndots = src.ndots;
        self.fallback_period = src.fallback_period;
        self.attempts = src.attempts;
        self.doh_attempts = src.doh_attempts;
        self.rotate = src.rotate;
        self.use_local_ipv6 = src.use_local_ipv6;
        self.doh_config = src.doh_config.clone();
        self.secure_dns_mode = src.secure_dns_mode;
        self.allow_dns_over_https_upgrade = src.allow_dns_over_https_upgrade;
        self.fallback_doh_nameservers = src.fallback_doh_nameservers.clone();
        self.should_perform_doh_fallback_upgrade = src.should_perform_doh_fallback_upgrade;
    }

    /// `ToDict`: a dictionary of the configuration. For performance reasons it
    /// holds the number of hosts, not the full list.
    pub fn to_dict(&self) -> Dict {
        let mut dict = Dict::new();
        let nameserver_list: List = self
            .nameservers
            .iter()
            .map(|nameserver| Value::String(nameserver.to_string()))
            .collect();
        dict.insert("nameservers".to_string(), Value::List(nameserver_list));
        dict.insert(
            "dns_over_tls_active".to_string(),
            Value::Bool(self.dns_over_tls_active),
        );
        dict.insert(
            "dns_over_tls_hostname".to_string(),
            Value::String(self.dns_over_tls_hostname.clone()),
        );
        let suffix_list: List = self
            .search
            .iter()
            .map(|suffix| Value::String(suffix.clone()))
            .collect();
        dict.insert("search".to_string(), Value::List(suffix_list));
        dict.insert(
            "unhandled_options".to_string(),
            Value::Bool(self.unhandled_options),
        );
        dict.insert(
            "append_to_multi_label_name".to_string(),
            Value::Bool(self.append_to_multi_label_name),
        );
        dict.insert("ndots".to_string(), Value::Int(self.ndots));
        dict.insert(
            "timeout".to_string(),
            Value::Double(self.fallback_period.in_secs_f64()),
        );
        dict.insert("attempts".to_string(), Value::Int(self.attempts));
        dict.insert("doh_attempts".to_string(), Value::Int(self.doh_attempts));
        dict.insert("rotate".to_string(), Value::Bool(self.rotate));
        dict.insert(
            "use_local_ipv6".to_string(),
            Value::Bool(self.use_local_ipv6),
        );
        dict.insert(
            "num_hosts".to_string(),
            Value::Int(i32::try_from(self.hosts.len()).unwrap_or(i32::MAX)),
        );
        dict.insert(
            "doh_config".to_string(),
            Value::Dict(self.doh_config.to_value()),
        );
        dict.insert(
            "secure_dns_mode".to_string(),
            Value::Int(self.secure_dns_mode as i32),
        );
        dict.insert(
            "allow_dns_over_https_upgrade".to_string(),
            Value::Bool(self.allow_dns_over_https_upgrade),
        );
        let fallback_list: List = self
            .fallback_doh_nameservers
            .iter()
            .map(|nameserver| Value::String(nameserver.to_string()))
            .collect();
        dict.insert(
            "fallback_doh_nameservers".to_string(),
            Value::List(fallback_list),
        );
        dict.insert(
            "should_perform_doh_fallback_upgrade".to_string(),
            Value::Bool(self.should_perform_doh_fallback_upgrade),
        );
        dict
    }
}
