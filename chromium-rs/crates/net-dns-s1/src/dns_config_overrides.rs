// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/public/dns_config_overrides.h and dns_config_overrides.cc.
//!
//! `net::DnsConfig` (net/dns/dns_config.h) is not ported in this crate. The
//! overrides are generic over the `DnsConfig` trait below, which gives access
//! to the same fields. Its own methods, and the associated types for the
//! DNS-over-HTTPS config and the secure DNS mode, belong to that port.

use chromium_base::time::TimeDelta;
use net_base_s2::ip_endpoint::IPEndPoint;

/// The fields of `net::DnsConfig` that can be overridden, with the same names
/// and types as the C++ struct. `hosts` is not overridable except to clear it.
pub trait DnsConfig: Clone + Default + std::fmt::Debug + PartialEq {
    /// `DnsOverHttpsConfig` (the type of `doh_config`).
    type DnsOverHttpsConfig: Clone + std::fmt::Debug + PartialEq;
    /// `SecureDnsMode` (the type of `secure_dns_mode`).
    type SecureDnsMode: Copy + std::fmt::Debug + PartialEq;

    fn nameservers(&self) -> &Vec<IPEndPoint>;
    fn set_nameservers(&mut self, value: Vec<IPEndPoint>);
    fn dns_over_tls_active(&self) -> bool;
    fn set_dns_over_tls_active(&mut self, value: bool);
    fn dns_over_tls_hostname(&self) -> &String;
    fn set_dns_over_tls_hostname(&mut self, value: String);
    fn search(&self) -> &Vec<String>;
    fn set_search(&mut self, value: Vec<String>);
    fn append_to_multi_label_name(&self) -> bool;
    fn set_append_to_multi_label_name(&mut self, value: bool);
    fn ndots(&self) -> i32;
    fn set_ndots(&mut self, value: i32);
    fn fallback_period(&self) -> TimeDelta;
    fn set_fallback_period(&mut self, value: TimeDelta);
    fn attempts(&self) -> i32;
    fn set_attempts(&mut self, value: i32);
    fn doh_attempts(&self) -> i32;
    fn set_doh_attempts(&mut self, value: i32);
    fn rotate(&self) -> bool;
    fn set_rotate(&mut self, value: bool);
    fn use_local_ipv6(&self) -> bool;
    fn set_use_local_ipv6(&mut self, value: bool);
    /// The C++ field `doh_config`.
    fn doh_config(&self) -> &Self::DnsOverHttpsConfig;
    fn set_doh_config(&mut self, value: Self::DnsOverHttpsConfig);
    fn secure_dns_mode(&self) -> Self::SecureDnsMode;
    fn set_secure_dns_mode(&mut self, value: Self::SecureDnsMode);
    fn allow_dns_over_https_upgrade(&self) -> bool;
    fn set_allow_dns_over_https_upgrade(&mut self, value: bool);
    fn fallback_doh_nameservers(&self) -> &Vec<IPEndPoint>;
    fn set_fallback_doh_nameservers(&mut self, value: Vec<IPEndPoint>);
    /// `hosts.clear()`.
    fn clear_hosts(&mut self);
}

/// `net::DnsConfigOverrides`: overriding values to apply over a DnsConfig.
/// A field that is `None` keeps the value of the base config.
#[derive(Clone, Debug, PartialEq)]
pub struct DnsConfigOverrides<C: DnsConfig> {
    pub nameservers: Option<Vec<IPEndPoint>>,
    pub dns_over_tls_active: Option<bool>,
    pub dns_over_tls_hostname: Option<String>,
    pub search: Option<Vec<String>>,
    pub append_to_multi_label_name: Option<bool>,
    pub ndots: Option<i32>,
    pub fallback_period: Option<TimeDelta>,
    pub attempts: Option<i32>,
    pub doh_attempts: Option<i32>,
    pub rotate: Option<bool>,
    pub use_local_ipv6: Option<bool>,
    pub dns_over_https_config: Option<C::DnsOverHttpsConfig>,
    pub secure_dns_mode: Option<C::SecureDnsMode>,
    pub allow_dns_over_https_upgrade: Option<bool>,
    pub fallback_doh_nameservers: Option<Vec<IPEndPoint>>,
    /// `hosts` is not supported for overriding except to clear it.
    pub clear_hosts: bool,
}

impl<C: DnsConfig> Default for DnsConfigOverrides<C> {
    fn default() -> Self {
        Self {
            nameservers: None,
            dns_over_tls_active: None,
            dns_over_tls_hostname: None,
            search: None,
            append_to_multi_label_name: None,
            ndots: None,
            fallback_period: None,
            attempts: None,
            doh_attempts: None,
            rotate: None,
            use_local_ipv6: None,
            dns_over_https_config: None,
            secure_dns_mode: None,
            allow_dns_over_https_upgrade: None,
            fallback_doh_nameservers: None,
            clear_hosts: false,
        }
    }
}

impl<C: DnsConfig> DnsConfigOverrides<C> {
    /// `DnsConfigOverrides::CreateOverridingEverythingWithDefaults()`: sets
    /// every field to the default of `DnsConfig`, so that OverridesEverything()
    /// is true.
    pub fn create_overriding_everything_with_defaults() -> Self {
        let defaults = C::default();
        Self {
            nameservers: Some(defaults.nameservers().clone()),
            dns_over_tls_active: Some(defaults.dns_over_tls_active()),
            dns_over_tls_hostname: Some(defaults.dns_over_tls_hostname().clone()),
            search: Some(defaults.search().clone()),
            append_to_multi_label_name: Some(defaults.append_to_multi_label_name()),
            ndots: Some(defaults.ndots()),
            fallback_period: Some(defaults.fallback_period()),
            attempts: Some(defaults.attempts()),
            doh_attempts: Some(defaults.doh_attempts()),
            rotate: Some(defaults.rotate()),
            use_local_ipv6: Some(defaults.use_local_ipv6()),
            dns_over_https_config: Some(defaults.doh_config().clone()),
            secure_dns_mode: Some(defaults.secure_dns_mode()),
            allow_dns_over_https_upgrade: Some(defaults.allow_dns_over_https_upgrade()),
            fallback_doh_nameservers: Some(defaults.fallback_doh_nameservers().clone()),
            clear_hosts: true,
        }
    }

    /// `OverridesEverything()`: true iff every overridable field has a value.
    pub fn overrides_everything(&self) -> bool {
        self.nameservers.is_some()
            && self.dns_over_tls_active.is_some()
            && self.dns_over_tls_hostname.is_some()
            && self.search.is_some()
            && self.append_to_multi_label_name.is_some()
            && self.ndots.is_some()
            && self.fallback_period.is_some()
            && self.attempts.is_some()
            && self.doh_attempts.is_some()
            && self.rotate.is_some()
            && self.use_local_ipv6.is_some()
            && self.dns_over_https_config.is_some()
            && self.secure_dns_mode.is_some()
            && self.allow_dns_over_https_upgrade.is_some()
            && self.fallback_doh_nameservers.is_some()
            && self.clear_hosts
    }

    /// `ApplyOverrides(config)`: a new config where each overriding field
    /// replaces the value in `config`. Fields without an override are copied
    /// from `config`, unless every field is overridden.
    pub fn apply_overrides(&self, config: &C) -> C {
        let mut overridden = if self.overrides_everything() {
            C::default()
        } else {
            config.clone()
        };
        if let Some(value) = &self.nameservers {
            overridden.set_nameservers(value.clone());
        }
        if let Some(value) = self.dns_over_tls_active {
            overridden.set_dns_over_tls_active(value);
        }
        if let Some(value) = &self.dns_over_tls_hostname {
            overridden.set_dns_over_tls_hostname(value.clone());
        }
        if let Some(value) = &self.search {
            overridden.set_search(value.clone());
        }
        if let Some(value) = self.append_to_multi_label_name {
            overridden.set_append_to_multi_label_name(value);
        }
        if let Some(value) = self.ndots {
            overridden.set_ndots(value);
        }
        if let Some(value) = self.fallback_period {
            overridden.set_fallback_period(value);
        }
        if let Some(value) = self.attempts {
            overridden.set_attempts(value);
        }
        if let Some(value) = self.doh_attempts {
            overridden.set_doh_attempts(value);
        }
        if let Some(value) = self.rotate {
            overridden.set_rotate(value);
        }
        if let Some(value) = self.use_local_ipv6 {
            overridden.set_use_local_ipv6(value);
        }
        if let Some(value) = &self.dns_over_https_config {
            overridden.set_doh_config(value.clone());
        }
        if let Some(value) = self.secure_dns_mode {
            overridden.set_secure_dns_mode(value);
        }
        if let Some(value) = self.allow_dns_over_https_upgrade {
            overridden.set_allow_dns_over_https_upgrade(value);
        }
        if let Some(value) = &self.fallback_doh_nameservers {
            overridden.set_fallback_doh_nameservers(value.clone());
        }
        if self.clear_hosts {
            overridden.clear_hosts();
        }
        overridden
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::ip_address::IPAddress;

    /// A DnsConfig with the fields of the trait, for the tests.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct TestConfig {
        nameservers: Vec<IPEndPoint>,
        dns_over_tls_active: bool,
        dns_over_tls_hostname: String,
        search: Vec<String>,
        append_to_multi_label_name: bool,
        ndots: i32,
        fallback_period: TimeDelta,
        attempts: i32,
        doh_attempts: i32,
        rotate: bool,
        use_local_ipv6: bool,
        doh_config: String,
        secure_dns_mode: u8,
        allow_dns_over_https_upgrade: bool,
        fallback_doh_nameservers: Vec<IPEndPoint>,
        hosts: Vec<String>,
    }

    impl DnsConfig for TestConfig {
        type DnsOverHttpsConfig = String;
        type SecureDnsMode = u8;

        fn nameservers(&self) -> &Vec<IPEndPoint> {
            &self.nameservers
        }
        fn set_nameservers(&mut self, value: Vec<IPEndPoint>) {
            self.nameservers = value;
        }
        fn dns_over_tls_active(&self) -> bool {
            self.dns_over_tls_active
        }
        fn set_dns_over_tls_active(&mut self, value: bool) {
            self.dns_over_tls_active = value;
        }
        fn dns_over_tls_hostname(&self) -> &String {
            &self.dns_over_tls_hostname
        }
        fn set_dns_over_tls_hostname(&mut self, value: String) {
            self.dns_over_tls_hostname = value;
        }
        fn search(&self) -> &Vec<String> {
            &self.search
        }
        fn set_search(&mut self, value: Vec<String>) {
            self.search = value;
        }
        fn append_to_multi_label_name(&self) -> bool {
            self.append_to_multi_label_name
        }
        fn set_append_to_multi_label_name(&mut self, value: bool) {
            self.append_to_multi_label_name = value;
        }
        fn ndots(&self) -> i32 {
            self.ndots
        }
        fn set_ndots(&mut self, value: i32) {
            self.ndots = value;
        }
        fn fallback_period(&self) -> TimeDelta {
            self.fallback_period
        }
        fn set_fallback_period(&mut self, value: TimeDelta) {
            self.fallback_period = value;
        }
        fn attempts(&self) -> i32 {
            self.attempts
        }
        fn set_attempts(&mut self, value: i32) {
            self.attempts = value;
        }
        fn doh_attempts(&self) -> i32 {
            self.doh_attempts
        }
        fn set_doh_attempts(&mut self, value: i32) {
            self.doh_attempts = value;
        }
        fn rotate(&self) -> bool {
            self.rotate
        }
        fn set_rotate(&mut self, value: bool) {
            self.rotate = value;
        }
        fn use_local_ipv6(&self) -> bool {
            self.use_local_ipv6
        }
        fn set_use_local_ipv6(&mut self, value: bool) {
            self.use_local_ipv6 = value;
        }
        fn doh_config(&self) -> &String {
            &self.doh_config
        }
        fn set_doh_config(&mut self, value: String) {
            self.doh_config = value;
        }
        fn secure_dns_mode(&self) -> u8 {
            self.secure_dns_mode
        }
        fn set_secure_dns_mode(&mut self, value: u8) {
            self.secure_dns_mode = value;
        }
        fn allow_dns_over_https_upgrade(&self) -> bool {
            self.allow_dns_over_https_upgrade
        }
        fn set_allow_dns_over_https_upgrade(&mut self, value: bool) {
            self.allow_dns_over_https_upgrade = value;
        }
        fn fallback_doh_nameservers(&self) -> &Vec<IPEndPoint> {
            &self.fallback_doh_nameservers
        }
        fn set_fallback_doh_nameservers(&mut self, value: Vec<IPEndPoint>) {
            self.fallback_doh_nameservers = value;
        }
        fn clear_hosts(&mut self) {
            self.hosts.clear();
        }
    }

    fn endpoint(last: u8) -> IPEndPoint {
        IPEndPoint::new(IPAddress::from_ipv4(10, 0, 0, last), 53, None)
    }

    #[test]
    fn default_overrides_change_nothing() {
        let config = TestConfig {
            ndots: 3,
            hosts: vec!["a".to_string()],
            ..TestConfig::default()
        };
        let overrides = DnsConfigOverrides::<TestConfig>::default();
        assert!(!overrides.overrides_everything());
        assert_eq!(overrides.apply_overrides(&config), config);
    }

    #[test]
    fn partial_overrides_replace_only_their_fields() {
        let config = TestConfig {
            ndots: 3,
            attempts: 2,
            ..TestConfig::default()
        };
        let overrides = DnsConfigOverrides::<TestConfig> {
            ndots: Some(7),
            ..DnsConfigOverrides::default()
        };
        let applied = overrides.apply_overrides(&config);
        assert_eq!(applied.ndots, 7);
        assert_eq!(applied.attempts, 2);
    }

    #[test]
    fn clear_hosts_clears_only_hosts() {
        let config = TestConfig {
            ndots: 3,
            hosts: vec!["a".to_string()],
            ..TestConfig::default()
        };
        let overrides = DnsConfigOverrides::<TestConfig> {
            clear_hosts: true,
            ..DnsConfigOverrides::default()
        };
        let applied = overrides.apply_overrides(&config);
        assert!(applied.hosts.is_empty());
        assert_eq!(applied.ndots, 3);
    }

    #[test]
    fn everything_overridden_starts_from_default() {
        let config = TestConfig {
            ndots: 3,
            ..TestConfig::default()
        };
        let mut overrides =
            DnsConfigOverrides::<TestConfig>::create_overriding_everything_with_defaults();
        assert!(overrides.overrides_everything());
        overrides.ndots = Some(9);
        let applied = overrides.apply_overrides(&config);
        assert_eq!(applied.ndots, 9);
        assert_eq!(applied.attempts, TestConfig::default().attempts);
    }

    #[test]
    fn overrides_everything_needs_every_field() {
        let mut overrides =
            DnsConfigOverrides::<TestConfig>::create_overriding_everything_with_defaults();
        assert!(overrides.overrides_everything());
        overrides.clear_hosts = false;
        assert!(!overrides.overrides_everything());
        overrides.clear_hosts = true;
        overrides.nameservers = Some(vec![endpoint(1)]);
        assert_eq!(
            overrides
                .apply_overrides(&TestConfig::default())
                .nameservers,
            vec![endpoint(1)]
        );
    }
}
