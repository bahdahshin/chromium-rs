// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/host_resolver_mojom_traits.h` and
//! `.cc`: conversions between the `network::mojom` DNS types and the `net`
//! DNS types.
//!
//! The C++ `StructTraits::Read` functions take the mojom message view and
//! write into an out parameter. Here each `*_from_mojom` function takes the
//! mojom struct and returns `None` where the C++ returns `false`. The C++
//! `StructTraits` getters are the `*_to_mojom` functions, which build the
//! whole mojom struct. The C++ `DnsOverHttpsServerConfig::FromString` uses
//! the built-in URI template library, which this crate does not have, so
//! every function that reads a DoH template takes a
//! `UriTemplateExpander` as its first argument.

use chromium_mojom::services::network::public::mojom::host_resolver as mojom;
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIpAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as MojomIpEndPoint;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_cert_s2::secure_dns_mode::SecureDnsMode;
use net_dns_s1::dns_config_overrides::{DnsConfig, DnsConfigOverrides};
use net_dns_s1::dns_query_type::DnsQueryType;
use net_dns_s1::host_resolver_source::HostResolverSource;
use net_dns_s1::insecure_dns_mode::InsecureDnsMode;
use net_dns_s1::mdns_listener_update_type::MdnsListenerUpdateType;
use net_dns_s2::dns_over_https_config::DnsOverHttpsConfig;
use net_dns_s2::dns_over_https_server_config::{DnsOverHttpsServerConfig, Endpoints};
use net_dns_s2::uri_template::UriTemplateExpander;
use net_ssl_s1::secure_dns_policy::SecureDnsPolicy;
use services_network_s10::network_interface_mojom_traits::{
    ip_address_from_mojom, ip_address_to_mojom,
};

/// The `DnsConfig` types that the overrides of the mojom message are made for.
pub trait OverridesConfig:
    DnsConfig<DnsOverHttpsConfig = DnsOverHttpsConfig, SecureDnsMode = SecureDnsMode>
{
}

impl<C> OverridesConfig for C where
    C: DnsConfig<DnsOverHttpsConfig = DnsOverHttpsConfig, SecureDnsMode = SecureDnsMode>
{
}

/// `ToTristate`: `None` is `NO_OVERRIDE`.
fn to_tristate(optional: Option<bool>) -> mojom::DnsConfigOverrides_Tristate {
    match optional {
        None => mojom::DnsConfigOverrides_Tristate::NO_OVERRIDE,
        Some(true) => mojom::DnsConfigOverrides_Tristate::TRISTATE_TRUE,
        Some(false) => mojom::DnsConfigOverrides_Tristate::TRISTATE_FALSE,
    }
}

/// `FromTristate`.
fn from_tristate(tristate: mojom::DnsConfigOverrides_Tristate) -> Option<bool> {
    match tristate {
        mojom::DnsConfigOverrides_Tristate::NO_OVERRIDE => None,
        mojom::DnsConfigOverrides_Tristate::TRISTATE_TRUE => Some(true),
        mojom::DnsConfigOverrides_Tristate::TRISTATE_FALSE => Some(false),
    }
}

/// `ToOptionalSecureDnsMode`.
fn to_optional_secure_dns_mode(optional: Option<SecureDnsMode>) -> mojom::OptionalSecureDnsMode {
    match optional {
        None => mojom::OptionalSecureDnsMode::NO_OVERRIDE,
        Some(SecureDnsMode::Off) => mojom::OptionalSecureDnsMode::OFF,
        Some(SecureDnsMode::Automatic) => mojom::OptionalSecureDnsMode::AUTOMATIC,
        Some(SecureDnsMode::Secure) => mojom::OptionalSecureDnsMode::SECURE,
    }
}

/// `FromOptionalSecureDnsMode`.
fn from_optional_secure_dns_mode(mode: mojom::OptionalSecureDnsMode) -> Option<SecureDnsMode> {
    match mode {
        mojom::OptionalSecureDnsMode::NO_OVERRIDE => None,
        mojom::OptionalSecureDnsMode::OFF => Some(SecureDnsMode::Off),
        mojom::OptionalSecureDnsMode::AUTOMATIC => Some(SecureDnsMode::Automatic),
        mojom::OptionalSecureDnsMode::SECURE => Some(SecureDnsMode::Secure),
    }
}

/// `StructTraits<IPEndPointDataView, IPEndPoint>::Read` (from
/// `ip_endpoint_mojom_traits`): the address must be read first, and it fails
/// with the address.
fn ip_endpoint_from_mojom(input: &MojomIpEndPoint) -> Option<IPEndPoint> {
    let address = ip_address_from_mojom(&input.address)?;
    Some(IPEndPoint::new(address, input.port, None))
}

/// The getters of `StructTraits<IPEndPointDataView, IPEndPoint>`.
fn ip_endpoint_to_mojom(endpoint: &IPEndPoint) -> MojomIpEndPoint {
    MojomIpEndPoint {
        address: ip_address_to_mojom(endpoint.address()),
        port: endpoint.port(),
    }
}

/// Reads a mojom array of IP endpoints. Fails if any element fails.
fn ip_endpoints_from_mojom(input: &[MojomIpEndPoint]) -> Option<Vec<IPEndPoint>> {
    input.iter().map(ip_endpoint_from_mojom).collect()
}

/// Reads the endpoints of a DoH server: an array of arrays of IP addresses.
/// Fails if any address fails.
fn endpoints_from_mojom(input: &[Vec<MojomIpAddress>]) -> Option<Endpoints> {
    input
        .iter()
        .map(|list| {
            list.iter()
                .map(ip_address_from_mojom)
                .collect::<Option<Vec<IPAddress>>>()
        })
        .collect()
}

/// `StructTraits<DnsOverHttpsServerConfigDataView, DnsOverHttpsServerConfig>::
/// Read`. The expander stands for the URI template library of the C++
/// `FromString`. Returns `None` if the template is not valid.
pub fn dns_over_https_server_config_from_mojom(
    expander: &dyn UriTemplateExpander,
    data: &mojom::DnsOverHttpsServerConfig,
) -> Option<DnsOverHttpsServerConfig> {
    let endpoints = endpoints_from_mojom(&data.endpoints)?;
    DnsOverHttpsServerConfig::from_string(expander, data.server_template.clone(), endpoints)
}

/// The getters of `StructTraits<DnsOverHttpsServerConfigDataView, ...>`.
pub fn dns_over_https_server_config_to_mojom(
    server: &DnsOverHttpsServerConfig,
) -> mojom::DnsOverHttpsServerConfig {
    mojom::DnsOverHttpsServerConfig {
        server_template: server.server_template().to_string(),
        endpoints: server
            .endpoints()
            .iter()
            .map(|list| list.iter().map(ip_address_to_mojom).collect())
            .collect(),
    }
}

/// `StructTraits<DnsOverHttpsConfigDataView, DnsOverHttpsConfig>::Read`.
pub fn dns_over_https_config_from_mojom(
    expander: &dyn UriTemplateExpander,
    data: &mojom::DnsOverHttpsConfig,
) -> Option<DnsOverHttpsConfig> {
    let servers = data
        .servers
        .iter()
        .map(|server| dns_over_https_server_config_from_mojom(expander, server))
        .collect::<Option<Vec<DnsOverHttpsServerConfig>>>()?;
    Some(DnsOverHttpsConfig::new(servers))
}

/// The getters of `StructTraits<DnsOverHttpsConfigDataView, ...>`.
pub fn dns_over_https_config_to_mojom(config: &DnsOverHttpsConfig) -> mojom::DnsOverHttpsConfig {
    mojom::DnsOverHttpsConfig {
        servers: config
            .servers()
            .iter()
            .map(dns_over_https_server_config_to_mojom)
            .collect(),
    }
}

/// `StructTraits<DnsConfigOverridesDataView, DnsConfigOverrides>::Read`.
///
/// Returns `None` where the C++ returns `false`. The C++ writes the fields to
/// `out` as it reads them, so after a failure `out` can hold some fields. Here
/// the whole value is dropped.
pub fn dns_config_overrides_from_mojom<C: OverridesConfig>(
    expander: &dyn UriTemplateExpander,
    data: &mojom::DnsConfigOverrides,
) -> Option<DnsConfigOverrides<C>> {
    let nameservers = match &data.nameservers {
        Some(list) => Some(ip_endpoints_from_mojom(list)?),
        None => None,
    };
    let search = data.search.clone();

    // `ndots` and `attempts` are -1 for "no override". Other negative
    // values are not valid.
    if data.ndots < -1 {
        return None;
    }
    let ndots = (data.ndots >= 0).then_some(i32::from(data.ndots));

    let fallback_period = data.fallback_period;

    if data.attempts < -1 {
        return None;
    }
    let attempts = (data.attempts >= 0).then_some(data.attempts);

    let dns_over_https_config = match &data.dns_over_https_config {
        Some(config) => Some(dns_over_https_config_from_mojom(expander, config)?),
        None => None,
    };

    let fallback_doh_nameservers = match &data.fallback_doh_nameservers {
        Some(list) => Some(ip_endpoints_from_mojom(list)?),
        None => None,
    };

    Some(DnsConfigOverrides {
        nameservers,
        search,
        append_to_multi_label_name: from_tristate(data.append_to_multi_label_name),
        ndots,
        fallback_period,
        attempts,
        rotate: from_tristate(data.rotate),
        use_local_ipv6: from_tristate(data.use_local_ipv6),
        dns_over_https_config,
        secure_dns_mode: from_optional_secure_dns_mode(data.secure_dns_mode),
        allow_dns_over_https_upgrade: from_tristate(data.allow_dns_over_https_upgrade),
        fallback_doh_nameservers,
        clear_hosts: data.clear_hosts,
        ..DnsConfigOverrides::default()
    })
}

/// The getters of `StructTraits<DnsConfigOverridesDataView, DnsConfigOverrides>`.
///
/// The C++ `ndots` and `attempts` getters return `-1` for no override. The
/// mojom `ndots` is an `int8`, so the value is cut to 8 bits, as the C++
/// implicit conversion does.
pub fn dns_config_overrides_to_mojom<C: OverridesConfig>(
    overrides: &DnsConfigOverrides<C>,
) -> mojom::DnsConfigOverrides {
    mojom::DnsConfigOverrides {
        nameservers: overrides
            .nameservers
            .as_ref()
            .map(|list| list.iter().map(ip_endpoint_to_mojom).collect()),
        search: overrides.search.clone(),
        append_to_multi_label_name: to_tristate(overrides.append_to_multi_label_name),
        ndots: overrides.ndots.unwrap_or(-1) as i8,
        fallback_period: overrides.fallback_period,
        attempts: overrides.attempts.unwrap_or(-1),
        rotate: to_tristate(overrides.rotate),
        use_local_ipv6: to_tristate(overrides.use_local_ipv6),
        dns_over_https_config: overrides
            .dns_over_https_config
            .as_ref()
            .map(dns_over_https_config_to_mojom),
        secure_dns_mode: to_optional_secure_dns_mode(overrides.secure_dns_mode),
        allow_dns_over_https_upgrade: to_tristate(overrides.allow_dns_over_https_upgrade),
        fallback_doh_nameservers: overrides
            .fallback_doh_nameservers
            .as_ref()
            .map(|list| list.iter().map(ip_endpoint_to_mojom).collect()),
        clear_hosts: overrides.clear_hosts,
    }
}

/// `EnumTraits<DnsQueryType, net::DnsQueryType>::ToMojom`.
pub fn dns_query_type_to_mojom(input: DnsQueryType) -> mojom::DnsQueryType {
    match input {
        DnsQueryType::Unspecified => mojom::DnsQueryType::UNSPECIFIED,
        DnsQueryType::A => mojom::DnsQueryType::A,
        DnsQueryType::Aaaa => mojom::DnsQueryType::AAAA,
        DnsQueryType::Txt => mojom::DnsQueryType::TXT,
        DnsQueryType::Ptr => mojom::DnsQueryType::PTR,
        DnsQueryType::Srv => mojom::DnsQueryType::SRV,
        DnsQueryType::Https => mojom::DnsQueryType::HTTPS,
    }
}

/// `EnumTraits<DnsQueryType, net::DnsQueryType>::FromMojom`.
pub fn dns_query_type_from_mojom(input: mojom::DnsQueryType) -> DnsQueryType {
    match input {
        mojom::DnsQueryType::UNSPECIFIED => DnsQueryType::Unspecified,
        mojom::DnsQueryType::A => DnsQueryType::A,
        mojom::DnsQueryType::AAAA => DnsQueryType::Aaaa,
        mojom::DnsQueryType::TXT => DnsQueryType::Txt,
        mojom::DnsQueryType::PTR => DnsQueryType::Ptr,
        mojom::DnsQueryType::SRV => DnsQueryType::Srv,
        mojom::DnsQueryType::HTTPS => DnsQueryType::Https,
    }
}

/// `EnumTraits<ResolveHostParameters_Source, net::HostResolverSource>::ToMojom`.
pub fn host_resolver_source_to_mojom(
    input: HostResolverSource,
) -> mojom::ResolveHostParameters_Source {
    match input {
        HostResolverSource::Any => mojom::ResolveHostParameters_Source::ANY,
        HostResolverSource::System => mojom::ResolveHostParameters_Source::SYSTEM,
        HostResolverSource::Dns => mojom::ResolveHostParameters_Source::DNS,
        HostResolverSource::MulticastDns => mojom::ResolveHostParameters_Source::MULTICAST_DNS,
        HostResolverSource::LocalOnly => mojom::ResolveHostParameters_Source::LOCAL_ONLY,
    }
}

/// `EnumTraits<ResolveHostParameters_Source, net::HostResolverSource>::FromMojom`.
pub fn host_resolver_source_from_mojom(
    input: mojom::ResolveHostParameters_Source,
) -> HostResolverSource {
    match input {
        mojom::ResolveHostParameters_Source::ANY => HostResolverSource::Any,
        mojom::ResolveHostParameters_Source::SYSTEM => HostResolverSource::System,
        mojom::ResolveHostParameters_Source::DNS => HostResolverSource::Dns,
        mojom::ResolveHostParameters_Source::MULTICAST_DNS => HostResolverSource::MulticastDns,
        mojom::ResolveHostParameters_Source::LOCAL_ONLY => HostResolverSource::LocalOnly,
    }
}

/// `EnumTraits<MdnsListenClient_UpdateType, net::MdnsListenerUpdateType>::ToMojom`.
pub fn mdns_listener_update_type_to_mojom(
    input: MdnsListenerUpdateType,
) -> mojom::MdnsListenClient_UpdateType {
    match input {
        MdnsListenerUpdateType::Added => mojom::MdnsListenClient_UpdateType::ADDED,
        MdnsListenerUpdateType::Changed => mojom::MdnsListenClient_UpdateType::CHANGED,
        MdnsListenerUpdateType::Removed => mojom::MdnsListenClient_UpdateType::REMOVED,
    }
}

/// `EnumTraits<MdnsListenClient_UpdateType, net::MdnsListenerUpdateType>::FromMojom`.
pub fn mdns_listener_update_type_from_mojom(
    input: mojom::MdnsListenClient_UpdateType,
) -> MdnsListenerUpdateType {
    match input {
        mojom::MdnsListenClient_UpdateType::ADDED => MdnsListenerUpdateType::Added,
        mojom::MdnsListenClient_UpdateType::CHANGED => MdnsListenerUpdateType::Changed,
        mojom::MdnsListenClient_UpdateType::REMOVED => MdnsListenerUpdateType::Removed,
    }
}

/// `EnumTraits<network::mojom::SecureDnsMode, net::SecureDnsMode>::ToMojom`.
pub fn secure_dns_mode_to_mojom(secure_dns_mode: SecureDnsMode) -> mojom::SecureDnsMode {
    match secure_dns_mode {
        SecureDnsMode::Off => mojom::SecureDnsMode::OFF,
        SecureDnsMode::Automatic => mojom::SecureDnsMode::AUTOMATIC,
        SecureDnsMode::Secure => mojom::SecureDnsMode::SECURE,
    }
}

/// `EnumTraits<network::mojom::SecureDnsMode, net::SecureDnsMode>::FromMojom`.
pub fn secure_dns_mode_from_mojom(input: mojom::SecureDnsMode) -> SecureDnsMode {
    match input {
        mojom::SecureDnsMode::OFF => SecureDnsMode::Off,
        mojom::SecureDnsMode::AUTOMATIC => SecureDnsMode::Automatic,
        mojom::SecureDnsMode::SECURE => SecureDnsMode::Secure,
    }
}

/// `EnumTraits<network::mojom::InsecureDnsMode, net::InsecureDnsMode>::ToMojom`.
pub fn insecure_dns_mode_to_mojom(insecure_dns_mode: InsecureDnsMode) -> mojom::InsecureDnsMode {
    match insecure_dns_mode {
        InsecureDnsMode::Disabled => mojom::InsecureDnsMode::DISABLED,
        InsecureDnsMode::EnabledBuiltIn => mojom::InsecureDnsMode::ENABLED_BUILT_IN,
        InsecureDnsMode::EnabledPlatform => mojom::InsecureDnsMode::ENABLED_PLATFORM,
        InsecureDnsMode::EnabledPlatformNoSystem => {
            mojom::InsecureDnsMode::ENABLED_PLATFORM_NO_SYSTEM
        }
    }
}

/// `EnumTraits<network::mojom::InsecureDnsMode, net::InsecureDnsMode>::FromMojom`.
pub fn insecure_dns_mode_from_mojom(input: mojom::InsecureDnsMode) -> InsecureDnsMode {
    match input {
        mojom::InsecureDnsMode::DISABLED => InsecureDnsMode::Disabled,
        mojom::InsecureDnsMode::ENABLED_BUILT_IN => InsecureDnsMode::EnabledBuiltIn,
        mojom::InsecureDnsMode::ENABLED_PLATFORM => InsecureDnsMode::EnabledPlatform,
        mojom::InsecureDnsMode::ENABLED_PLATFORM_NO_SYSTEM => {
            InsecureDnsMode::EnabledPlatformNoSystem
        }
    }
}

/// `EnumTraits<network::mojom::SecureDnsPolicy, net::SecureDnsPolicy>::ToMojom`.
///
/// # Panics
///
/// Panics on `SecureDnsPolicy::Bootstrap`, as the C++ `NOTREACHED()` does: the
/// bootstrap policy is only for use within the net component.
pub fn secure_dns_policy_to_mojom(secure_dns_policy: SecureDnsPolicy) -> mojom::SecureDnsPolicy {
    match secure_dns_policy {
        SecureDnsPolicy::Allow => mojom::SecureDnsPolicy::ALLOW,
        SecureDnsPolicy::Disable => mojom::SecureDnsPolicy::DISABLE,
        SecureDnsPolicy::Bootstrap => {
            panic!("the bootstrap policy is only for use within the net component")
        }
    }
}

/// `EnumTraits<network::mojom::SecureDnsPolicy, net::SecureDnsPolicy>::FromMojom`.
pub fn secure_dns_policy_from_mojom(input: mojom::SecureDnsPolicy) -> SecureDnsPolicy {
    match input {
        mojom::SecureDnsPolicy::ALLOW => SecureDnsPolicy::Allow,
        mojom::SecureDnsPolicy::DISABLE => SecureDnsPolicy::Disable,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use chromium_base::time::TimeDelta;
    use net_cert_s2::dns_protocol;

    use super::*;

    /// A stand-in for the URI template library: templates without variables
    /// expand to themselves, and a template with a variable is malformed.
    struct NoVariableExpander;

    impl UriTemplateExpander for NoVariableExpander {
        fn expand(
            &self,
            template: &str,
            _params: &BTreeMap<String, String>,
        ) -> (bool, String, BTreeSet<String>) {
            (
                !template.contains('{'),
                template.to_string(),
                BTreeSet::new(),
            )
        }
    }

    /// A `DnsConfig` with plain fields, for the overrides to apply to.
    #[derive(Clone, Debug, PartialEq)]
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
        doh_config: DnsOverHttpsConfig,
        secure_dns_mode: SecureDnsMode,
        allow_dns_over_https_upgrade: bool,
        fallback_doh_nameservers: Vec<IPEndPoint>,
        hosts_cleared: bool,
    }

    impl Default for TestConfig {
        fn default() -> Self {
            Self {
                nameservers: Vec::new(),
                dns_over_tls_active: false,
                dns_over_tls_hostname: String::new(),
                search: Vec::new(),
                append_to_multi_label_name: false,
                ndots: 1,
                fallback_period: TimeDelta::from_secs(1),
                attempts: 2,
                doh_attempts: 1,
                rotate: false,
                use_local_ipv6: false,
                doh_config: DnsOverHttpsConfig::default(),
                secure_dns_mode: SecureDnsMode::Automatic,
                allow_dns_over_https_upgrade: false,
                fallback_doh_nameservers: Vec::new(),
                hosts_cleared: false,
            }
        }
    }

    impl DnsConfig for TestConfig {
        type DnsOverHttpsConfig = DnsOverHttpsConfig;
        type SecureDnsMode = SecureDnsMode;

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
        fn doh_config(&self) -> &DnsOverHttpsConfig {
            &self.doh_config
        }
        fn set_doh_config(&mut self, value: DnsOverHttpsConfig) {
            self.doh_config = value;
        }
        fn secure_dns_mode(&self) -> SecureDnsMode {
            self.secure_dns_mode
        }
        fn set_secure_dns_mode(&mut self, value: SecureDnsMode) {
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
            self.hosts_cleared = true;
        }
    }

    type Overrides = DnsConfigOverrides<TestConfig>;

    /// The mojom round trip of `SerializeAndDeserialize`: the conversion to
    /// the mojom struct and back. The wire encoding is not part of this crate.
    fn overrides_round_trip(original: &Overrides) -> Option<Overrides> {
        let mojom = dns_config_overrides_to_mojom(original);
        dns_config_overrides_from_mojom::<TestConfig>(&NoVariableExpander, &mojom)
    }

    fn ip_endpoint(a: u8, b: u8, c: u8, d: u8, port: u16) -> IPEndPoint {
        IPEndPoint::new(IPAddress::from_ipv4(a, b, c, d), port, None)
    }

    #[test]
    fn dns_config_overrides_roundtrip_empty() {
        let original = Overrides::default();

        let deserialized = overrides_round_trip(&original);

        assert_eq!(deserialized, Some(original));
    }

    #[test]
    fn dns_config_overrides_roundtrip_fully_specified() {
        let original = Overrides {
            nameservers: Some(vec![ip_endpoint(1, 2, 3, 4, 80)]),
            search: Some(vec!["str".to_string()]),
            append_to_multi_label_name: Some(true),
            ndots: Some(2),
            fallback_period: Some(TimeDelta::from_hours(4)),
            attempts: Some(1),
            rotate: Some(true),
            use_local_ipv6: Some(false),
            dns_over_https_config: Some(
                DnsOverHttpsConfig::from_string(&NoVariableExpander, "https://example.com/")
                    .expect("the template is valid"),
            ),
            secure_dns_mode: Some(SecureDnsMode::Secure),
            allow_dns_over_https_upgrade: Some(true),
            fallback_doh_nameservers: Some(vec![ip_endpoint(
                8,
                8,
                8,
                8,
                dns_protocol::DEFAULT_PORT,
            )]),
            clear_hosts: true,
            ..Overrides::default()
        };

        let deserialized = overrides_round_trip(&original);

        assert_eq!(deserialized, Some(original));
    }

    #[test]
    fn dns_config_overrides_bad_int() {
        let mut mojom = dns_config_overrides_to_mojom(&Overrides::default());
        mojom.ndots = -10;

        let deserialized =
            dns_config_overrides_from_mojom::<TestConfig>(&NoVariableExpander, &mojom);

        assert_eq!(deserialized, None);
    }

    #[test]
    fn dns_config_overrides_only_dns_over_https_servers() {
        let original = Overrides {
            dns_over_https_config: Some(
                DnsOverHttpsConfig::from_string(&NoVariableExpander, "https://example.com/")
                    .expect("the template is valid"),
            ),
            ..Overrides::default()
        };

        let deserialized = overrides_round_trip(&original);

        assert_eq!(deserialized, Some(original));
    }

    #[test]
    fn dns_over_https_server_config_roundtrip() {
        let endpoints: Endpoints = vec![
            vec![
                IPAddress::from_ipv4(192, 0, 2, 1),
                IPAddress::from_ipv6([0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]),
            ],
            vec![
                IPAddress::from_ipv4(192, 0, 2, 2),
                IPAddress::from_ipv6([0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]),
            ],
        ];
        let original = DnsOverHttpsServerConfig::from_string(
            &NoVariableExpander,
            "https://example.com/".to_string(),
            endpoints,
        )
        .expect("the template is valid");

        let mojom = dns_over_https_server_config_to_mojom(&original);
        let deserialized = dns_over_https_server_config_from_mojom(&NoVariableExpander, &mojom);

        assert_eq!(deserialized, Some(original));
    }
}
