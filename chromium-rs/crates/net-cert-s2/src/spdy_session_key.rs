// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/spdy/spdy_session_key.h` and `net/spdy/spdy_session_key.cc`.
//!
//! `NetworkAnonymizationKey::IsPartitioningEnabled()` reads the global feature
//! list in C++. Here the feature list is passed to [`SpdySessionKey::new`].

use std::cmp::Ordering;
use std::fmt;

use chromium_base::feature::FeatureList;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::privacy_mode::PrivacyMode;
use net_base_s5::session_usage::SessionUsage;
use net_socket_s1::socket_tag::SocketTag;
use net_ssl_s1::secure_dns_policy::SecureDnsPolicy;

/// The result of [`SpdySessionKey::compare_for_aliasing`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompareForAliasingResult {
    pub is_potentially_aliasable: bool,
    pub is_socket_tag_match: bool,
}

/// The key of a SPDY session, `SpdySessionKey`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpdySessionKey {
    host_port_pair: HostPortPair,
    privacy_mode: PrivacyMode,
    proxy_chain: ProxyChain,
    session_usage: SessionUsage,
    socket_tag: SocketTag,
    network_anonymization_key: NetworkAnonymizationKey,
    secure_dns_policy: SecureDnsPolicy,
    disable_cert_verification_network_fetches: bool,
    target_network: NetworkHandle,
}

impl Default for SpdySessionKey {
    /// The default key of the C++ class: a direct destination with no privacy
    /// mode and no target network.
    fn default() -> Self {
        SpdySessionKey {
            host_port_pair: HostPortPair::default(),
            privacy_mode: PrivacyMode::Disabled,
            proxy_chain: ProxyChain::default(),
            session_usage: SessionUsage::Destination,
            socket_tag: SocketTag,
            network_anonymization_key: NetworkAnonymizationKey::default(),
            secure_dns_policy: SecureDnsPolicy::Allow,
            disable_cert_verification_network_fetches: false,
            target_network: INVALID_NETWORK_HANDLE,
        }
    }
}

impl SpdySessionKey {
    /// Makes a key. The network anonymization key is kept only if partitioning
    /// is enabled in `features`, as in C++.
    ///
    /// The C++ DCHECKs are `debug_assert!`s here: a proxy session must have
    /// disabled certificate verification network fetches or it must be in
    /// no privacy mode.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        host_port_pair: HostPortPair,
        privacy_mode: PrivacyMode,
        proxy_chain: ProxyChain,
        session_usage: SessionUsage,
        socket_tag: SocketTag,
        network_anonymization_key: NetworkAnonymizationKey,
        secure_dns_policy: SecureDnsPolicy,
        disable_cert_verification_network_fetches: bool,
        target_network: NetworkHandle,
        features: &FeatureList,
    ) -> Self {
        debug_assert!(
            disable_cert_verification_network_fetches || session_usage != SessionUsage::Proxy
        );
        debug_assert!(
            privacy_mode == PrivacyMode::Disabled || session_usage != SessionUsage::Proxy
        );
        let network_anonymization_key =
            if NetworkAnonymizationKey::is_partitioning_enabled(features) {
                network_anonymization_key
            } else {
                NetworkAnonymizationKey::default()
            };
        SpdySessionKey {
            host_port_pair,
            privacy_mode,
            proxy_chain,
            session_usage,
            socket_tag,
            network_anonymization_key,
            secure_dns_policy,
            disable_cert_verification_network_fetches,
            target_network,
        }
    }

    /// The order of `operator<`. The fields are compared in the order of the
    /// C++ `std::tie`, which is not the order of the fields in the struct.
    /// `SecureDnsPolicy` has no `PartialOrd`, so its enum value is compared.
    fn sort_key(
        &self,
    ) -> (
        &HostPortPair,
        PrivacyMode,
        &ProxyChain,
        SessionUsage,
        &NetworkAnonymizationKey,
        i64,
        bool,
        SocketTag,
        NetworkHandle,
    ) {
        (
            &self.host_port_pair,
            self.privacy_mode,
            &self.proxy_chain,
            self.session_usage,
            &self.network_anonymization_key,
            self.secure_dns_policy as i64,
            self.disable_cert_verification_network_fetches,
            self.socket_tag,
            self.target_network,
        )
    }

    /// Compares two keys in the order of the C++ `operator<`.
    pub fn less_than(&self, other: &SpdySessionKey) -> bool {
        self.sort_key() < other.sort_key()
    }

    /// Tells whether two keys could share a session, `CompareForAliasing`.
    pub fn compare_for_aliasing(&self, other: &SpdySessionKey) -> CompareForAliasingResult {
        CompareForAliasingResult {
            is_potentially_aliasable: self.privacy_mode == other.privacy_mode
                && self.proxy_chain == other.proxy_chain
                && self.session_usage == other.session_usage
                && self.network_anonymization_key == other.network_anonymization_key
                && self.secure_dns_policy == other.secure_dns_policy
                && self.disable_cert_verification_network_fetches
                    == other.disable_cert_verification_network_fetches
                && self.target_network == other.target_network,
            is_socket_tag_match: self.socket_tag == other.socket_tag,
        }
    }

    pub fn host_port_pair(&self) -> &HostPortPair {
        &self.host_port_pair
    }

    pub fn privacy_mode(&self) -> PrivacyMode {
        self.privacy_mode
    }

    pub fn proxy_chain(&self) -> &ProxyChain {
        &self.proxy_chain
    }

    pub fn session_usage(&self) -> SessionUsage {
        self.session_usage
    }

    pub fn socket_tag(&self) -> &SocketTag {
        &self.socket_tag
    }

    pub fn network_anonymization_key(&self) -> &NetworkAnonymizationKey {
        &self.network_anonymization_key
    }

    pub fn secure_dns_policy(&self) -> SecureDnsPolicy {
        self.secure_dns_policy
    }

    pub fn disable_cert_verification_network_fetches(&self) -> bool {
        self.disable_cert_verification_network_fetches
    }

    pub fn target_network(&self) -> NetworkHandle {
        self.target_network
    }
}

impl PartialOrd for SpdySessionKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SpdySessionKey {
    /// The C++ `operator<`, as the order of a `std::set`.
    fn cmp(&self, other: &Self) -> Ordering {
        self.sort_key().cmp(&other.sort_key())
    }
}

/// The text of `operator<<`: the fields in the order of the C++ code. Enums are
/// written as their numbers, as the C++ `static_cast<int>` does.
impl fmt::Display for SpdySessionKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{host_port_pair: {}, privacy_mode: {}, proxy_chain: {}, session_usage: {}, socket_tag: {}, network_anonymization_key: {}, secure_dns_policy: {}, disable_cert_verification_network_fetches: {}, target_network: {}}}",
            self.host_port_pair,
            self.privacy_mode as i32,
            self.proxy_chain,
            self.session_usage as i32,
            self.socket_tag,
            self.network_anonymization_key,
            self.secure_dns_policy as i32,
            self.disable_cert_verification_network_fetches,
            self.target_network,
        )
    }
}

#[cfg(test)]
mod tests {
    use net_base_s2::host_port_pair::{Authority, UrlAuthority};
    use net_base_s2::proxy_server::{ProxyDeps, ProxyServer, Scheme};
    use third_party_api::icu::Idna;

    use super::*;

    /// Deps for the tests, as in `net-base-s2`: the authority parser is empty and
    /// the IDNA mapping leaves ASCII hosts as they are.
    struct TestDeps;

    impl UrlAuthority for TestDeps {
        fn parse_authority(&self, _spec: &str) -> Authority {
            Authority::default()
        }
    }

    impl Idna for TestDeps {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    impl ProxyDeps for TestDeps {
        fn idna(&self) -> &dyn Idna {
            self
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn make(
        host: &str,
        privacy_mode: PrivacyMode,
        proxy_chain: ProxyChain,
        session_usage: SessionUsage,
        nak: NetworkAnonymizationKey,
        secure_dns_policy: SecureDnsPolicy,
        disable_fetches: bool,
        target_network: NetworkHandle,
    ) -> SpdySessionKey {
        SpdySessionKey::new(
            HostPortPair::new(host, 80),
            privacy_mode,
            proxy_chain,
            session_usage,
            SocketTag,
            nak,
            secure_dns_policy,
            disable_fetches,
            target_network,
            &FeatureList::default(),
        )
    }

    /// The key of the C++ `Equality` test, with one field changed by `change`.
    fn base_key() -> SpdySessionKey {
        make(
            "www.example.org",
            PrivacyMode::Disabled,
            ProxyChain::direct(),
            SessionUsage::Destination,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Allow,
            true,
            INVALID_NETWORK_HANDLE,
        )
    }

    #[test]
    fn equality() {
        let key = base_key();
        assert_eq!(key, base_key());
        let other_host = SpdySessionKey::new(
            HostPortPair::new("otherproxy", 80),
            PrivacyMode::Disabled,
            ProxyChain::direct(),
            SessionUsage::Destination,
            SocketTag,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Allow,
            true,
            INVALID_NETWORK_HANDLE,
            &FeatureList::default(),
        );
        assert_ne!(key, other_host);
        let privacy = make(
            "www.example.org",
            PrivacyMode::Enabled,
            ProxyChain::direct(),
            SessionUsage::Destination,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Allow,
            true,
            INVALID_NETWORK_HANDLE,
        );
        assert_ne!(key, privacy);
        let proxy_chain = make(
            "www.example.org",
            PrivacyMode::Disabled,
            ProxyChain::from_scheme_host_and_port(
                &TestDeps,
                Scheme::Https,
                "otherproxy",
                Some(443),
            ),
            SessionUsage::Destination,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Allow,
            true,
            INVALID_NETWORK_HANDLE,
        );
        assert_ne!(key, proxy_chain);
        let proxy_usage = make(
            "www.example.org",
            PrivacyMode::Disabled,
            ProxyChain::direct(),
            SessionUsage::Proxy,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Allow,
            true,
            INVALID_NETWORK_HANDLE,
        );
        assert_ne!(key, proxy_usage);
        let dns_disabled = make(
            "www.example.org",
            PrivacyMode::Disabled,
            ProxyChain::direct(),
            SessionUsage::Destination,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Disable,
            true,
            INVALID_NETWORK_HANDLE,
        );
        assert_ne!(key, dns_disabled);
        let fetches = make(
            "www.example.org",
            PrivacyMode::Disabled,
            ProxyChain::direct(),
            SessionUsage::Destination,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Allow,
            false,
            INVALID_NETWORK_HANDLE,
        );
        assert_ne!(key, fetches);
        let network_1 = make(
            "www.example.org",
            PrivacyMode::Disabled,
            ProxyChain::direct(),
            SessionUsage::Destination,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Allow,
            true,
            1,
        );
        assert_ne!(key, network_1);
        let network_2 = make(
            "www.example.org",
            PrivacyMode::Disabled,
            ProxyChain::direct(),
            SessionUsage::Destination,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Allow,
            true,
            2,
        );
        assert_ne!(network_1, network_2);
    }

    #[test]
    fn network_anonymization_key_only_counts_when_partitioned() {
        let site = net_base_s1::schemeful_site::SchemefulSite::from_url(
            &url_parse_s1::Url::default(),
            &net_base_s1::registry_controlled_domain::RuleList::default(),
            &url_parse_s1::gurl("http://a.test/"),
        );
        let nak = NetworkAnonymizationKey::create_same_site(site);
        let key = make(
            "www.example.org",
            PrivacyMode::Disabled,
            ProxyChain::direct(),
            SessionUsage::Destination,
            nak,
            SecureDnsPolicy::Allow,
            true,
            INVALID_NETWORK_HANDLE,
        );
        let partitioned = NetworkAnonymizationKey::is_partitioning_enabled(&FeatureList::default());
        if partitioned {
            assert_ne!(key, base_key());
        } else {
            assert_eq!(key, base_key());
        }
    }

    #[test]
    fn set_has_one_entry_per_distinct_key() {
        let keys = [
            base_key(),
            make(
                "otherproxy",
                PrivacyMode::Disabled,
                ProxyChain::direct(),
                SessionUsage::Destination,
                NetworkAnonymizationKey::default(),
                SecureDnsPolicy::Allow,
                true,
                INVALID_NETWORK_HANDLE,
            ),
            make(
                "www.example.org",
                PrivacyMode::Enabled,
                ProxyChain::direct(),
                SessionUsage::Destination,
                NetworkAnonymizationKey::default(),
                SecureDnsPolicy::Allow,
                true,
                INVALID_NETWORK_HANDLE,
            ),
            make(
                "www.example.org",
                PrivacyMode::Disabled,
                ProxyChain::direct(),
                SessionUsage::Proxy,
                NetworkAnonymizationKey::default(),
                SecureDnsPolicy::Allow,
                true,
                INVALID_NETWORK_HANDLE,
            ),
            make(
                "www.example.org",
                PrivacyMode::Disabled,
                ProxyChain::direct(),
                SessionUsage::Destination,
                NetworkAnonymizationKey::default(),
                SecureDnsPolicy::Disable,
                true,
                INVALID_NETWORK_HANDLE,
            ),
            make(
                "www.example.org",
                PrivacyMode::Disabled,
                ProxyChain::direct(),
                SessionUsage::Destination,
                NetworkAnonymizationKey::default(),
                SecureDnsPolicy::Allow,
                false,
                INVALID_NETWORK_HANDLE,
            ),
            make(
                "www.example.org",
                PrivacyMode::Disabled,
                ProxyChain::direct(),
                SessionUsage::Destination,
                NetworkAnonymizationKey::default(),
                SecureDnsPolicy::Allow,
                true,
                1,
            ),
            make(
                "www.example.org",
                PrivacyMode::Disabled,
                ProxyChain::direct(),
                SessionUsage::Destination,
                NetworkAnonymizationKey::default(),
                SecureDnsPolicy::Allow,
                true,
                2,
            ),
            make(
                "www.example.org",
                PrivacyMode::Disabled,
                ProxyChain::from_scheme_host_and_port(
                    &TestDeps,
                    Scheme::Https,
                    "otherproxy",
                    Some(443),
                ),
                SessionUsage::Destination,
                NetworkAnonymizationKey::default(),
                SecureDnsPolicy::Allow,
                true,
                INVALID_NETWORK_HANDLE,
            ),
            make(
                "www.example.org",
                PrivacyMode::Disabled,
                ProxyChain::from_list(vec![
                    ProxyServer::from_scheme_host_and_port(
                        &TestDeps,
                        Scheme::Https,
                        "proxy1",
                        Some(443),
                    ),
                    ProxyServer::from_scheme_host_and_port(
                        &TestDeps,
                        Scheme::Https,
                        "proxy2",
                        Some(443),
                    ),
                ]),
                SessionUsage::Destination,
                NetworkAnonymizationKey::default(),
                SecureDnsPolicy::Allow,
                true,
                INVALID_NETWORK_HANDLE,
            ),
        ];
        // A BTreeSet is not used: the lint `mutable_key_type` rejects a key type
        // that holds a Cell, as the network anonymization key does through its
        // token. The order is the same, so the keys are sorted and deduplicated
        // in a Vec.
        let mut sorted = keys.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(keys.len(), sorted.len());
    }

    #[test]
    fn default_key_values() {
        let k = SpdySessionKey::default();
        assert_eq!(k.privacy_mode(), PrivacyMode::Disabled);
        assert_eq!(k.session_usage(), SessionUsage::Destination);
        assert_eq!(k.secure_dns_policy(), SecureDnsPolicy::Allow);
        assert!(!k.disable_cert_verification_network_fetches());
        assert_eq!(k.target_network(), INVALID_NETWORK_HANDLE);
    }

    #[test]
    fn less_than_orders_by_host_first() {
        let a = make(
            "a.test",
            PrivacyMode::Disabled,
            ProxyChain::direct(),
            SessionUsage::Destination,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Allow,
            true,
            INVALID_NETWORK_HANDLE,
        );
        let b = make(
            "b.test",
            PrivacyMode::Disabled,
            ProxyChain::direct(),
            SessionUsage::Destination,
            NetworkAnonymizationKey::default(),
            SecureDnsPolicy::Allow,
            true,
            INVALID_NETWORK_HANDLE,
        );
        assert!(a.less_than(&b));
        assert!(!b.less_than(&a));
        assert!(!a.less_than(&a));
        assert_eq!(a.cmp(&b), Ordering::Less);
    }

    #[test]
    fn aliasing_is_potential_and_socket_tag() {
        let a = base_key();
        let b = base_key();
        let result = a.compare_for_aliasing(&b);
        assert!(result.is_potentially_aliasable);
        assert!(result.is_socket_tag_match);
    }

    #[test]
    fn aliasing_differs_on_target_network() {
        let a = base_key();
        let mut b = base_key();
        b.target_network = 7;
        assert!(!a.compare_for_aliasing(&b).is_potentially_aliasable);
    }

    #[test]
    fn display_writes_numbers_for_enums() {
        let text = base_key().to_string();
        assert!(text.starts_with("{host_port_pair: "));
        assert!(text.contains("privacy_mode: 0"));
        assert!(text.contains("session_usage: 0"));
        assert!(text.contains("secure_dns_policy: 0"));
        assert!(text.ends_with("target_network: -1}"));
    }
}
