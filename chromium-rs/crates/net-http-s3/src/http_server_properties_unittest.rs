// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_server_properties_unittest.cc`.
//!
//! The C++ fixture runs on a mock tick clock and a simple test clock. Here
//! both are the `now` and `now_ticks` of [`Fixture`], passed to each call.
//! `FastForwardBy` moves only the tick clock, as in C++, and the expiration
//! timer of the broken alternative services is fired at its due times.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta, TimeTicks};
use net_base_s1::ip_address::IPAddress;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s3::features::CONFIGURE_QUIC_HINTS;
use net_base_s3::features::{
    INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE,
    PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY,
};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::privacy_mode::PrivacyMode;
use net_cert_s1::quic_context::default_supported_quic_versions;
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_config::SSLConfig;
use third_party_api::icu::Idna;
use third_party_api::quiche::QuicServerId;
use url_parse_s1::{gurl, Url};
use url_s3::scheme_host_port::SchemeHostPort;

use crate::alternative_service::{
    AlternativeService, AlternativeServiceInfo, AlternativeServiceInfoVector, Exploded,
    LocalExplode,
};
use crate::http_server_properties::{
    HttpServerProperties, QuicBandwidth, QuicServerInfoMap, QuicServerInfoMapKey, ServerInfo,
    ServerInfoMap, ServerInfoMapKey, ServerNetworkStats, MAX_SERVERS_REQUIRING_HTTP11_ENTRIES,
};

/// `BROKEN_ALT_SVC_EXPIRE_DELAYS`: 300 seconds, doubled each time.
const BROKEN_ALT_SVC_EXPIRE_DELAYS: [i64; 10] = [
    300, 600, 1200, 2400, 4800, 9600, 19200, 38400, 76800, 153600,
];

/// The ICU stand-in of the tests: ASCII hosts are unchanged.
struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        if host.iter().all(|&c| c < 0x80) {
            return Some(host.to_vec());
        }
        Some("xn--".encode_utf16().chain(host.iter().copied()).collect())
    }
}

fn secs(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

fn mins(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n * 60)
}

fn hours(n: i64) -> TimeDelta {
    TimeDelta::from_hours(n)
}

fn days(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n * 86400)
}

/// `url::SchemeHostPort(scheme, host, port)`.
fn origin(scheme: &str, host: &str, port: u16) -> SchemeHostPort {
    SchemeHostPort::new(&AsciiIdna, scheme.as_bytes(), host.as_bytes(), port)
}

/// `NetworkAnonymizationKey::CreateSameSite(SchemefulSite(GURL(url)))`.
fn same_site_key(url: &str) -> NetworkAnonymizationKey {
    let graph = RuleList::new(&["test"], &[]);
    let site = SchemefulSite::from_url(&Url::default(), &graph, &gurl(url));
    NetworkAnonymizationKey::create_same_site(site)
}

/// `CreateSimpleKey(server)`: a key without a network anonymization key.
fn create_simple_key(server: &SchemeHostPort) -> ServerInfoMapKey {
    ServerInfoMapKey::new(server.clone(), &NetworkAnonymizationKey::default(), false)
}

/// The features that the C++ fixture disables: network isolation keys and the
/// two delay experiments.
fn base_features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, false);
    features.set_enabled(&INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, false);
    features.set_enabled(&MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, false);
    features
}

fn new_impl(features: &FeatureList) -> HttpServerProperties {
    HttpServerProperties::new(
        Box::new(AsciiIdna),
        Histograms::default(),
        features,
        None,
        default_supported_quic_versions(),
    )
}

/// The `HttpServerPropertiesTest` fixture.
struct Fixture {
    features: FeatureList,
    /// The simple test clock (`test_clock_`).
    now: Time,
    /// The mock tick clock (`test_tick_clock_`).
    now_ticks: TimeTicks,
    impl_: HttpServerProperties,
    network_anonymization_key1: NetworkAnonymizationKey,
    network_anonymization_key2: NetworkAnonymizationKey,
}

impl Fixture {
    fn new() -> Self {
        let features = base_features();
        let impl_ = new_impl(&features);
        Self {
            features,
            // `test_clock_.Advance(base::Seconds(12345))`.
            now: Time::default() + secs(12345),
            now_ticks: TimeTicks::default(),
            impl_,
            network_anonymization_key1: same_site_key("https://foo.test/"),
            network_anonymization_key2: same_site_key("https://bar.test/"),
        }
    }

    /// `FastForwardBy` of the tick clock. The expiration timer of the broken
    /// alternative services fires at its due times, as in C++.
    fn fast_forward_by(&mut self, delta: TimeDelta) {
        let target = self.now_ticks + delta;
        while let Some(due) = self
            .impl_
            .broken_alternative_services_expiration_timer_due()
        {
            if due > target {
                break;
            }
            self.now_ticks = due;
            self.impl_.fire_broken_alternative_services_timer(due);
        }
        self.now_ticks = target;
    }

    /// `HttpServerPropertiesTest::HasAlternativeService`.
    fn has_alternative_service(
        &mut self,
        origin: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        !self
            .impl_
            .get_alternative_service_infos(self.now, origin, network_anonymization_key)
            .is_empty()
    }

    /// `HttpServerPropertiesTest::SetAlternativeService`.
    fn set_alternative_service(
        &mut self,
        origin: &SchemeHostPort,
        alternative_service: &AlternativeService,
    ) {
        let expiration = self.now + days(1);
        if alternative_service.protocol == NextProto::ProtoQUIC {
            self.impl_.set_quic_alternative_service(
                self.now_ticks,
                self.now,
                origin,
                &NetworkAnonymizationKey::default(),
                alternative_service.clone(),
                expiration,
                &default_supported_quic_versions(),
            );
        } else {
            self.impl_.set_http2_alternative_service(
                self.now_ticks,
                self.now,
                origin,
                &NetworkAnonymizationKey::default(),
                alternative_service.clone(),
                expiration,
            );
        }
    }
}

impl Fixture {
    /// `GetPendingMainThreadTaskCount()`: 1 while the expiration timer runs.
    fn pending_task_count(&self) -> usize {
        usize::from(
            self.impl_
                .broken_alternative_services_expiration_timer_due()
                .is_some(),
        )
    }

    /// `GetAlternativeServiceInfos(origin, nak)` at the current time.
    fn infos(
        &mut self,
        origin: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> Vec<AlternativeServiceInfo> {
        self.impl_
            .get_alternative_service_infos(self.now, origin, network_anonymization_key)
    }

    /// `MarkAlternativeServiceBroken(alt, nak)`.
    fn mark_broken(
        &mut self,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        self.impl_.mark_alternative_service_broken(
            &self.features,
            self.now_ticks,
            alternative_service,
            network_anonymization_key,
        );
    }

    /// `MarkAlternativeServiceBrokenUntilDefaultNetworkChanges(alt, nak)`.
    fn mark_broken_until_default_network_changes(
        &mut self,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        self.impl_
            .mark_alternative_service_broken_until_default_network_changes(
                &self.features,
                self.now_ticks,
                alternative_service,
                network_anonymization_key,
            );
    }

    /// `IsAlternativeServiceBroken(alt, nak)`.
    fn is_broken(
        &self,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        self.impl_
            .is_alternative_service_broken(alternative_service, network_anonymization_key)
    }
}

/// `ExpectHttp11Required`: HTTP/1.1 is required, and `MaybeForceHTTP11`
/// leaves only HTTP/1.1 in the ALPN list.
fn expect_http11_required(
    properties: &mut HttpServerProperties,
    server: &SchemeHostPort,
    nak: &NetworkAnonymizationKey,
) {
    assert!(properties.requires_http11(server, nak));
    let mut ssl_config = SSLConfig {
        alpn_protos: vec![NextProto::ProtoHTTP2, NextProto::ProtoHTTP11],
        ..SSLConfig::default()
    };
    properties.maybe_force_http11(server, nak, &mut ssl_config);
    assert_eq!(vec![NextProto::ProtoHTTP11], ssl_config.alpn_protos);
}

/// `ExpectHttp11NotRequired`: HTTP/1.1 is not required, and `MaybeForceHTTP11`
/// leaves the ALPN list alone.
fn expect_http11_not_required(
    properties: &mut HttpServerProperties,
    server: &SchemeHostPort,
    nak: &NetworkAnonymizationKey,
) {
    assert!(!properties.requires_http11(server, nak));
    let mut ssl_config = SSLConfig {
        alpn_protos: vec![NextProto::ProtoHTTP2, NextProto::ProtoHTTP11],
        ..SSLConfig::default()
    };
    properties.maybe_force_http11(server, nak, &mut ssl_config);
    assert_eq!(
        vec![NextProto::ProtoHTTP2, NextProto::ProtoHTTP11],
        ssl_config.alpn_protos
    );
}

#[test]
fn set_supports_spdy() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    // Servers are keyed by SchemeHostPort.
    let https_www_server = origin("https", "www.google.com", 443);
    let http_photo_server = origin("http", "photos.google.com", 80);
    let https_mail_server = origin("https", "mail.google.com", 443);
    // A default port of the scheme is dropped by Serialize(), but the port of
    // this server does not match its scheme.
    let http_google_server = origin("http", "www.google.com", 443);
    let https_photos_server = origin("https", "photos.google.com", 443);
    let valid_google_server = origin("https", "www.google.com", 443);

    fx.impl_
        .set_supports_spdy(fx.now_ticks, &https_www_server, &nak, true);
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &http_photo_server, &nak, true);
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &https_mail_server, &nak, false);
    assert!(fx.impl_.get_supports_spdy(&https_www_server, &nak));
    assert!(fx
        .impl_
        .supports_request_priority(fx.now, &https_www_server, &nak));
    assert!(fx.impl_.get_supports_spdy(&http_photo_server, &nak));
    assert!(fx
        .impl_
        .supports_request_priority(fx.now, &http_photo_server, &nak));
    assert!(!fx.impl_.get_supports_spdy(&https_mail_server, &nak));
    assert!(!fx
        .impl_
        .supports_request_priority(fx.now, &https_mail_server, &nak));
    assert!(!fx.impl_.get_supports_spdy(&http_google_server, &nak));
    assert!(!fx
        .impl_
        .supports_request_priority(fx.now, &http_google_server, &nak));
    assert!(!fx.impl_.get_supports_spdy(&https_photos_server, &nak));
    assert!(!fx
        .impl_
        .supports_request_priority(fx.now, &https_photos_server, &nak));
    assert!(fx.impl_.get_supports_spdy(&valid_google_server, &nak));
    assert!(fx
        .impl_
        .supports_request_priority(fx.now, &valid_google_server, &nak));

    // Flip the values of two servers.
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &https_www_server, &nak, false);
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &https_mail_server, &nak, true);
    assert!(!fx.impl_.get_supports_spdy(&https_www_server, &nak));
    assert!(!fx
        .impl_
        .supports_request_priority(fx.now, &https_www_server, &nak));
    assert!(fx.impl_.get_supports_spdy(&https_mail_server, &nak));
    assert!(fx
        .impl_
        .supports_request_priority(fx.now, &https_mail_server, &nak));
}

#[test]
fn set_supports_spdy_with_network_isolation_key() {
    let mut fx = Fixture::new();
    let server = origin("https", "foo.test", 443);
    let key1 = fx.network_anonymization_key1.clone();
    let empty = NetworkAnonymizationKey::default();
    let now = fx.now;
    assert!(!fx.impl_.get_supports_spdy(&server, &key1));
    assert!(!fx.impl_.supports_request_priority(now, &server, &key1));
    assert!(!fx.impl_.get_supports_spdy(&server, &empty));
    assert!(!fx.impl_.supports_request_priority(now, &server, &empty));

    // Without network isolation keys enabled for HttpServerProperties, passing
    // in a NetworkAnonymizationKey has no effect on the behavior.
    for key_to_set in [empty.clone(), key1.clone()] {
        fx.impl_
            .set_supports_spdy(fx.now_ticks, &server, &key_to_set, true);
        assert!(fx.impl_.get_supports_spdy(&server, &key1));
        assert!(fx.impl_.supports_request_priority(now, &server, &key1));
        assert!(fx.impl_.get_supports_spdy(&server, &empty));
        assert!(fx.impl_.supports_request_priority(now, &server, &empty));
        fx.impl_
            .set_supports_spdy(fx.now_ticks, &server, &key_to_set, false);
        assert!(!fx.impl_.get_supports_spdy(&server, &key1));
        assert!(!fx.impl_.supports_request_priority(now, &server, &key1));
        assert!(!fx.impl_.get_supports_spdy(&server, &empty));
        assert!(!fx.impl_.supports_request_priority(now, &server, &empty));
    }

    // With network isolation keys enabled, the key argument is respected.
    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    // HttpServerProperties caches the feature value, so a new one is needed.
    let mut properties = new_impl(&features);
    assert!(!properties.get_supports_spdy(&server, &key1));
    assert!(!properties.supports_request_priority(now, &server, &key1));
    assert!(!properties.get_supports_spdy(&server, &empty));
    assert!(!properties.supports_request_priority(now, &server, &empty));

    properties.set_supports_spdy(fx.now_ticks, &server, &key1, true);
    assert!(properties.get_supports_spdy(&server, &key1));
    assert!(properties.supports_request_priority(now, &server, &key1));
    assert!(!properties.get_supports_spdy(&server, &empty));
    assert!(!properties.supports_request_priority(now, &server, &empty));

    properties.set_supports_spdy(fx.now_ticks, &server, &empty, true);
    assert!(properties.get_supports_spdy(&server, &key1));
    assert!(properties.supports_request_priority(now, &server, &key1));
    assert!(properties.get_supports_spdy(&server, &empty));
    assert!(properties.supports_request_priority(now, &server, &empty));

    properties.set_supports_spdy(fx.now_ticks, &server, &key1, false);
    assert!(!properties.get_supports_spdy(&server, &key1));
    assert!(!properties.supports_request_priority(now, &server, &key1));
    assert!(properties.get_supports_spdy(&server, &empty));
    assert!(properties.supports_request_priority(now, &server, &empty));

    properties.set_supports_spdy(fx.now_ticks, &server, &empty, false);
    assert!(!properties.get_supports_spdy(&server, &key1));
    assert!(!properties.supports_request_priority(now, &server, &key1));
    assert!(!properties.get_supports_spdy(&server, &empty));
    assert!(!properties.supports_request_priority(now, &server, &empty));
}

/// The entries of the server info map, from the most recent to the least.
fn server_info_entries(map: &ServerInfoMap) -> Vec<(SchemeHostPort, bool, Option<bool>)> {
    map.iter()
        .map(|(key, info)| {
            (
                key.server.clone(),
                key.network_anonymization_key.is_empty(),
                info.supports_spdy,
            )
        })
        .collect()
}

#[test]
fn load_supports_spdy() {
    let mut fx = Fixture::new();
    let supports_spdy = ServerInfo {
        supports_spdy: Some(true),
        ..ServerInfo::default()
    };
    let no_spdy = ServerInfo {
        supports_spdy: Some(false),
        ..ServerInfo::default()
    };
    let spdy_server_google = origin("https", "www.google.com", 443);
    let spdy_server_photos = origin("https", "photos.google.com", 443);
    let spdy_server_docs = origin("https", "docs.google.com", 443);
    let spdy_server_mail = origin("https", "mail.google.com", 443);
    let empty_nak = NetworkAnonymizationKey::default();

    // Check by initializing empty spdy servers.
    fx.impl_
        .on_server_info_loaded_for_testing(ServerInfoMap::new());
    assert!(!fx.impl_.get_supports_spdy(&spdy_server_google, &empty_nak));

    // Initialize www.google.com:443 and photos.google.com:443 as spdy servers.
    let mut spdy_servers1 = ServerInfoMap::new();
    spdy_servers1.put(
        create_simple_key(&spdy_server_google),
        supports_spdy.clone(),
    );
    spdy_servers1.put(create_simple_key(&spdy_server_photos), no_spdy.clone());
    fx.impl_.on_server_info_loaded_for_testing(spdy_servers1);

    // Note: these calls affect the MRU order.
    assert!(fx.impl_.get_supports_spdy(&spdy_server_google, &empty_nak));
    assert!(!fx.impl_.get_supports_spdy(&spdy_server_photos, &empty_nak));

    // Google and photos are in the list in MRU order.
    assert_eq!(2, fx.impl_.server_info_map_for_testing().len());
    assert_eq!(
        vec![
            (spdy_server_photos.clone(), true, Some(false)),
            (spdy_server_google.clone(), true, Some(true)),
        ],
        server_info_entries(fx.impl_.server_info_map_for_testing())
    );

    // Initialize mail.google.com:443 and docs.google.com:443.
    let mut spdy_servers2 = ServerInfoMap::new();
    spdy_servers2.put(create_simple_key(&spdy_server_mail), supports_spdy.clone());
    spdy_servers2.put(create_simple_key(&spdy_server_docs), supports_spdy.clone());
    fx.impl_.on_server_info_loaded_for_testing(spdy_servers2);

    // All the servers are in the list in MRU order. Existing spdy server
    // entries go in front of the newly added entries.
    assert_eq!(4, fx.impl_.server_info_map_for_testing().len());
    assert_eq!(
        vec![
            (spdy_server_photos.clone(), true, Some(false)),
            (spdy_server_google.clone(), true, Some(true)),
            (spdy_server_docs.clone(), true, Some(true)),
            (spdy_server_mail.clone(), true, Some(true)),
        ],
        server_info_entries(fx.impl_.server_info_map_for_testing())
    );

    // Check these in reverse MRU order so that the MRU order stays the same.
    assert!(fx.impl_.get_supports_spdy(&spdy_server_mail, &empty_nak));
    assert!(fx.impl_.get_supports_spdy(&spdy_server_docs, &empty_nak));
    assert!(fx.impl_.get_supports_spdy(&spdy_server_google, &empty_nak));
    assert!(!fx.impl_.get_supports_spdy(&spdy_server_photos, &empty_nak));

    // Old values loaded from disk take precedence over newer learned values,
    // and the recency list order is unchanged.
    let mut spdy_servers3 = ServerInfoMap::new();
    spdy_servers3.put(create_simple_key(&spdy_server_mail), no_spdy.clone());
    spdy_servers3.put(
        create_simple_key(&spdy_server_photos),
        supports_spdy.clone(),
    );
    fx.impl_.on_server_info_loaded_for_testing(spdy_servers3);

    assert_eq!(4, fx.impl_.server_info_map_for_testing().len());
    assert_eq!(
        vec![
            (spdy_server_photos.clone(), true, Some(true)),
            (spdy_server_google.clone(), true, Some(true)),
            (spdy_server_docs.clone(), true, Some(true)),
            (spdy_server_mail.clone(), true, Some(false)),
        ],
        server_info_entries(fx.impl_.server_info_map_for_testing())
    );

    // The photos server does not support SPDY; the other servers do.
    assert!(!fx.impl_.get_supports_spdy(&spdy_server_mail, &empty_nak));
    assert!(fx.impl_.get_supports_spdy(&spdy_server_docs, &empty_nak));
    assert!(fx.impl_.get_supports_spdy(&spdy_server_google, &empty_nak));
    assert!(fx.impl_.get_supports_spdy(&spdy_server_photos, &empty_nak));
}

#[test]
fn supports_request_priority() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let now = fx.now;
    let spdy_server_empty = origin("https", "", 443);
    assert!(!fx
        .impl_
        .supports_request_priority(now, &spdy_server_empty, &nak));

    // Add www.google.com:443 as supporting SPDY.
    let spdy_server_google = origin("https", "www.google.com", 443);
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &spdy_server_google, &nak, true);
    assert!(fx
        .impl_
        .supports_request_priority(now, &spdy_server_google, &nak));

    // Add mail.google.com:443 as not supporting SPDY.
    let spdy_server_mail = origin("https", "mail.google.com", 443);
    assert!(!fx
        .impl_
        .supports_request_priority(now, &spdy_server_mail, &nak));

    // Add docs.google.com:443 as supporting SPDY.
    let spdy_server_docs = origin("https", "docs.google.com", 443);
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &spdy_server_docs, &nak, true);
    assert!(fx
        .impl_
        .supports_request_priority(now, &spdy_server_docs, &nak));

    // Add www.youtube.com:443 as supporting QUIC.
    let youtube_server = origin("https", "www.youtube.com", 443);
    let alternative_service1 =
        AlternativeService::new(NextProto::ProtoQUIC, "www.youtube.com", 443);
    fx.set_alternative_service(&youtube_server, &alternative_service1);
    assert!(fx
        .impl_
        .supports_request_priority(now, &youtube_server, &nak));

    // Add www.example.com:443 with two alternative services, one supporting QUIC.
    let example_server = origin("https", "www.example.com", 443);
    let alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "", 443);
    fx.set_alternative_service(&example_server, &alternative_service2);
    fx.set_alternative_service(&example_server, &alternative_service1);
    assert!(fx
        .impl_
        .supports_request_priority(now, &example_server, &nak));

    // All the entries are the same after the additions.
    assert!(fx
        .impl_
        .supports_request_priority(now, &spdy_server_google, &nak));
    assert!(!fx
        .impl_
        .supports_request_priority(now, &spdy_server_mail, &nak));
    assert!(fx
        .impl_
        .supports_request_priority(now, &spdy_server_docs, &nak));
    assert!(fx
        .impl_
        .supports_request_priority(now, &youtube_server, &nak));
    assert!(fx
        .impl_
        .supports_request_priority(now, &example_server, &nak));
}

#[test]
fn clear_supports_spdy() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    // Add www.google.com:443 and mail.google.com:443 as supporting SPDY.
    let spdy_server_google = origin("https", "www.google.com", 443);
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &spdy_server_google, &nak, true);
    let spdy_server_mail = origin("https", "mail.google.com", 443);
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &spdy_server_mail, &nak, true);
    assert!(fx.impl_.get_supports_spdy(&spdy_server_google, &nak));
    assert!(fx.impl_.get_supports_spdy(&spdy_server_mail, &nak));

    // The callback runs asynchronously: `clear` hands it back to the caller.
    let callback_invoked = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = callback_invoked.clone();
    let callback = fx
        .impl_
        .clear(Some(Box::new(move || flag.set(true))))
        .expect("the callback is returned");

    assert!(!fx.impl_.get_supports_spdy(&spdy_server_google, &nak));
    assert!(!fx.impl_.get_supports_spdy(&spdy_server_mail, &nak));
    assert!(!callback_invoked.get());
    callback();
    assert!(callback_invoked.get());
}

#[test]
fn mru_of_server_info_map() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let spdy_server_google = origin("https", "www.google.com", 443);
    let spdy_server_mail = origin("https", "mail.google.com", 443);

    // Add www.google.com:443 as supporting SPDY.
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &spdy_server_google, &nak, true);
    assert_eq!(1, fx.impl_.server_info_map_for_testing().len());
    assert_eq!(
        vec![(spdy_server_google.clone(), true, Some(true))],
        server_info_entries(fx.impl_.server_info_map_for_testing())
    );

    // Add mail.google.com:443. Both are in the list, mail first.
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &spdy_server_mail, &nak, true);
    assert_eq!(2, fx.impl_.server_info_map_for_testing().len());
    assert_eq!(
        vec![
            (spdy_server_mail.clone(), true, Some(true)),
            (spdy_server_google.clone(), true, Some(true)),
        ],
        server_info_entries(fx.impl_.server_info_map_for_testing())
    );

    // Getting www.google.com:443 makes it the most recently used.
    assert!(fx.impl_.get_supports_spdy(&spdy_server_google, &nak));
    assert_eq!(2, fx.impl_.server_info_map_for_testing().len());
    assert_eq!(
        vec![
            (spdy_server_google.clone(), true, Some(true)),
            (spdy_server_mail.clone(), true, Some(true)),
        ],
        server_info_entries(fx.impl_.server_info_map_for_testing())
    );
}

#[test]
fn basic() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server = origin("http", "foo", 80);
    assert!(!fx.has_alternative_service(&test_server, &nak));

    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    fx.set_alternative_service(&test_server, &alternative_service);
    let infos = fx
        .impl_
        .get_alternative_service_infos(fx.now, &test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service, infos[0].alternative_service());

    let _ = fx.impl_.clear(None);
    assert!(!fx.has_alternative_service(&test_server, &nak));
}

#[test]
fn exclude_origin() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let expiration = fx.now + days(1);
    let mut vector = Vec::new();

    // Same hostname, same port, TCP: should be ignored.
    let info1 = AlternativeServiceInfo::create_http2_alternative_service_info(
        AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443),
        expiration,
    );
    vector.push(info1);
    // Different hostname: returned.
    let info2 = AlternativeServiceInfo::create_http2_alternative_service_info(
        AlternativeService::new(NextProto::ProtoHTTP2, "bar", 443),
        expiration,
    );
    vector.push(info2.clone());
    // Different port: returned too.
    let info3 = AlternativeServiceInfo::create_http2_alternative_service_info(
        AlternativeService::new(NextProto::ProtoHTTP2, "foo", 80),
        expiration,
    );
    vector.push(info3.clone());
    // QUIC: returned too.
    let info4 = AlternativeServiceInfo::create_quic_alternative_service_info(
        AlternativeService::new(NextProto::ProtoQUIC, "foo", 443),
        expiration,
        &default_supported_quic_versions(),
    );
    vector.push(info4.clone());

    let test_server = origin("https", "foo", 443);
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &test_server, &nak, &vector);
    let infos = fx
        .impl_
        .get_alternative_service_infos(fx.now, &test_server, &nak);
    assert_eq!(vec![info2, info3, info4], infos);
}

/// Alternative services are not stored for origins whose hostname is not a
/// valid DNS name, or whose port is restricted.
#[test]
fn ignore_invalid_origins() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let invalid_origins = [
        // A hostname that SchemeHostPort accepts, but that is not a DNS name.
        origin("https", "a!b.test", 443),
        // A restricted port.
        origin("https", "foo.test", 25),
    ];
    let alternative_service = AlternativeService::new(NextProto::ProtoQUIC, "foo.test", 443);
    for origin in &invalid_origins {
        assert!(origin.is_valid());
        fx.set_alternative_service(origin, &alternative_service);
        assert!(!fx.has_alternative_service(origin, &nak));
    }
}

/// Alternative services with invalid hostnames or restricted ports are dropped,
/// keeping the order of the valid ones.
#[test]
fn ignore_invalid_destinations() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let origin = origin("https", "foo.test", 443);
    let expiration = fx.now + days(1);
    let quic = |host: &str, port: u16| {
        AlternativeServiceInfo::create_quic_alternative_service_info(
            AlternativeService::new(NextProto::ProtoQUIC, host, port),
            expiration,
            &default_supported_quic_versions(),
        )
    };
    let invalid_host_info = quic("a!b.test", 443);
    let valid_info = quic("bar.test", 443);
    let restricted_port_info = quic("bar.test", 25);
    let valid_ipv6_info = quic("[2001:db8::1]", 444);

    // Only the invalid entries are dropped.
    fx.impl_.set_alternative_services(
        fx.now_ticks,
        fx.now,
        &origin,
        &nak,
        &vec![
            invalid_host_info.clone(),
            valid_info.clone(),
            restricted_port_info.clone(),
            valid_ipv6_info.clone(),
        ],
    );
    assert_eq!(
        vec![valid_info, valid_ipv6_info],
        fx.impl_
            .get_alternative_service_infos(fx.now, &origin, &nak)
    );

    // If all entries are invalid, the existing alternative services are
    // cleared, as for an Alt-Svc header with no supported entries.
    fx.impl_.set_alternative_services(
        fx.now_ticks,
        fx.now,
        &origin,
        &nak,
        &vec![invalid_host_info, restricted_port_info],
    );
    assert!(!fx.has_alternative_service(&origin, &nak));
}

#[test]
fn set() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    // |test_server1| has an alternative service, which is not affected by the
    // loading below, because the loaded map has no entry for it.
    let test_server1 = origin("http", "foo1", 80);
    let alternative_service1 = AlternativeService::new(NextProto::ProtoHTTP2, "bar1", 443);
    let now = fx.now;
    let expiration1 = now + days(1);
    // 1st entry in the memory.
    fx.impl_.set_http2_alternative_service(
        fx.now_ticks,
        now,
        &test_server1,
        &nak,
        alternative_service1.clone(),
        expiration1,
    );

    // |test_server2| has an alternative service, which is overwritten by the
    // loading below, because the loaded map has an entry for it.
    let alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "bar2", 443);
    let expiration2 = now + days(2);
    let vector2 = vec![
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service2,
            expiration2,
        ),
    ];
    let test_server2 = origin("http", "foo2", 80);
    // 0th entry in the memory.
    fx.impl_
        .set_alternative_services(fx.now_ticks, now, &test_server2, &nak, &vector2);

    // Prepare the server info map to be loaded.
    let mut server_info_map = ServerInfoMap::new();
    let alternative_service3 = AlternativeService::new(NextProto::ProtoHTTP2, "bar3", 123);
    let expiration3 = now + days(3);
    let alternative_service_info1 = AlternativeServiceInfo::create_http2_alternative_service_info(
        alternative_service3.clone(),
        expiration3,
    );
    // Update the data of the 0th entry with data from preferences.
    server_info_map
        .get_or_put(create_simple_key(&test_server2))
        .expect("the entry is stored")
        .alternative_services = Some(vec![alternative_service_info1]);

    let test_server3 = origin("http", "foo3", 80);
    let alternative_service4 = AlternativeService::new(NextProto::ProtoHTTP2, "bar4", 1234);
    let expiration4 = now + days(4);
    let alternative_service_info2 = AlternativeServiceInfo::create_http2_alternative_service_info(
        alternative_service4.clone(),
        expiration4,
    );
    // An old entry from preferences: it goes to the end of the recency list.
    server_info_map
        .get_or_put(create_simple_key(&test_server3))
        .expect("the entry is stored")
        .alternative_services = Some(vec![alternative_service_info2]);

    // The MRU list is test_server2, test_server1, test_server3.
    fx.impl_.on_server_info_loaded_for_testing(server_info_map);

    let map = fx.impl_.server_info_map_for_testing();
    assert_eq!(3, map.len());
    let entries: Vec<_> = map.iter().collect();
    assert_eq!(test_server2, entries[0].0.server);
    assert!(entries[0].0.network_anonymization_key.is_empty());
    let service_info = entries[0].1.alternative_services.as_ref().expect("set");
    assert_eq!(1, service_info.len());
    assert_eq!(&alternative_service3, service_info[0].alternative_service());
    assert_eq!(expiration3, service_info[0].expiration());

    assert_eq!(test_server1, entries[1].0.server);
    assert!(entries[1].0.network_anonymization_key.is_empty());
    let service_info = entries[1].1.alternative_services.as_ref().expect("set");
    assert_eq!(1, service_info.len());
    assert_eq!(&alternative_service1, service_info[0].alternative_service());
    assert_eq!(expiration1, service_info[0].expiration());

    assert_eq!(test_server3, entries[2].0.server);
    assert!(entries[2].0.network_anonymization_key.is_empty());
    let service_info = entries[2].1.alternative_services.as_ref().expect("set");
    assert_eq!(1, service_info.len());
    assert_eq!(&alternative_service4, service_info[0].alternative_service());
    assert_eq!(expiration4, service_info[0].expiration());
}

#[test]
fn set_web_sockets() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    // The https and wss servers are the same server, as are http and ws.
    let https_server = origin("https", "www.test.com", 443);
    let wss_server = origin("wss", "www.test.com", 443);
    let http_server = origin("http", "www.test.com", 443);
    let ws_server = origin("ws", "www.test.com", 443);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "bar", 443);

    let count = |fx: &mut Fixture, server: &SchemeHostPort| {
        fx.impl_
            .get_alternative_service_infos(fx.now, server, &nak)
            .len()
    };
    assert_eq!(0, count(&mut fx, &https_server));
    assert_eq!(0, count(&mut fx, &wss_server));
    assert_eq!(0, count(&mut fx, &http_server));
    assert_eq!(0, count(&mut fx, &ws_server));

    fx.set_alternative_service(&wss_server, &alternative_service);
    assert_eq!(1, count(&mut fx, &https_server));
    assert_eq!(1, count(&mut fx, &wss_server));
    assert_eq!(0, count(&mut fx, &http_server));
    assert_eq!(0, count(&mut fx, &ws_server));

    fx.set_alternative_service(&http_server, &alternative_service);
    assert_eq!(1, count(&mut fx, &https_server));
    assert_eq!(1, count(&mut fx, &wss_server));
    assert_eq!(1, count(&mut fx, &http_server));
    assert_eq!(1, count(&mut fx, &ws_server));

    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &https_server, &nak, &Vec::new());
    assert_eq!(0, count(&mut fx, &https_server));
    assert_eq!(0, count(&mut fx, &wss_server));
    assert_eq!(1, count(&mut fx, &http_server));
    assert_eq!(1, count(&mut fx, &ws_server));

    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &ws_server, &nak, &Vec::new());
    assert_eq!(0, count(&mut fx, &https_server));
    assert_eq!(0, count(&mut fx, &wss_server));
    assert_eq!(0, count(&mut fx, &http_server));
    assert_eq!(0, count(&mut fx, &ws_server));
}

#[test]
fn set_with_network_isolation_key() {
    let mut fx = Fixture::new();
    let server = origin("https", "foo.test", 443);
    let key1 = fx.network_anonymization_key1.clone();
    let empty = NetworkAnonymizationKey::default();
    let services = vec![
        AlternativeServiceInfo::create_http2_alternative_service_info(
            AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443),
            fx.now + days(1),
        ),
    ];
    let now = fx.now;
    assert!(fx
        .impl_
        .get_alternative_service_infos(now, &server, &key1)
        .is_empty());
    assert!(fx
        .impl_
        .get_alternative_service_infos(now, &server, &empty)
        .is_empty());

    // Without network isolation keys, the key argument has no effect.
    for key_to_set in [empty.clone(), key1.clone()] {
        fx.impl_
            .set_alternative_services(fx.now_ticks, now, &server, &key_to_set, &services);
        assert_eq!(
            services,
            fx.impl_.get_alternative_service_infos(now, &server, &key1)
        );
        assert_eq!(
            services,
            fx.impl_.get_alternative_service_infos(now, &server, &empty)
        );
        fx.impl_
            .set_alternative_services(fx.now_ticks, now, &server, &key_to_set, &Vec::new());
        assert!(fx
            .impl_
            .get_alternative_service_infos(now, &server, &key1)
            .is_empty());
        assert!(fx
            .impl_
            .get_alternative_service_infos(now, &server, &empty)
            .is_empty());
    }

    // With network isolation keys enabled, the key argument is respected.
    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    let mut properties = new_impl(&features);
    properties.set_alternative_services(fx.now_ticks, now, &server, &key1, &services);
    assert_eq!(
        services,
        properties.get_alternative_service_infos(now, &server, &key1)
    );
    assert!(properties
        .get_alternative_service_infos(now, &server, &empty)
        .is_empty());

    properties.set_alternative_services(fx.now_ticks, now, &server, &empty, &services);
    assert_eq!(
        services,
        properties.get_alternative_service_infos(now, &server, &key1)
    );
    assert_eq!(
        services,
        properties.get_alternative_service_infos(now, &server, &empty)
    );

    properties.set_alternative_services(fx.now_ticks, now, &server, &key1, &Vec::new());
    assert!(properties
        .get_alternative_service_infos(now, &server, &key1)
        .is_empty());
    assert_eq!(
        services,
        properties.get_alternative_service_infos(now, &server, &empty)
    );

    properties.set_alternative_services(fx.now_ticks, now, &server, &empty, &Vec::new());
    assert!(properties
        .get_alternative_service_infos(now, &server, &key1)
        .is_empty());
    assert!(properties
        .get_alternative_service_infos(now, &server, &empty)
        .is_empty());
}

/// Regression test for https://crbug.com/504032: loading a map must not crash
/// when an entry has an empty hostname.
#[test]
fn set_with_empty_hostname() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server = origin("https", "foo", 443);
    let service_with_empty_hostname = AlternativeService::new(NextProto::ProtoHTTP2, "", 1234);
    let service_with_foo_hostname = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 1234);

    fx.set_alternative_service(&server, &service_with_empty_hostname);
    fx.impl_.mark_alternative_service_broken(
        &fx.features,
        fx.now_ticks,
        &service_with_foo_hostname,
        &nak,
    );

    fx.impl_
        .on_server_info_loaded_for_testing(ServerInfoMap::new());

    assert!(fx
        .impl_
        .is_alternative_service_broken(&service_with_foo_hostname, &nak));
    let infos = fx
        .impl_
        .get_alternative_service_infos(fx.now, &server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&service_with_foo_hostname, infos[0].alternative_service());
}

/// `GetAlternativeServiceInfos()` removes the entries of `server_info_map`
/// whose value is empty.
#[test]
fn empty_vector() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server = origin("https", "foo", 443);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "bar", 443);
    let expiration = fx.now - days(1);
    let info = AlternativeServiceInfo::create_http2_alternative_service_info(
        alternative_service,
        expiration,
    );

    let mut server_info_map = ServerInfoMap::new();
    server_info_map
        .get_or_put(create_simple_key(&server))
        .expect("the entry is stored")
        .alternative_services = Some(vec![info.clone()]);
    // A single key with a single entry with the same hostname and port.
    fx.impl_.on_server_info_loaded_for_testing(server_info_map);

    // The expired entry is removed, which empties the vector of `server`.
    assert!(fx
        .impl_
        .get_alternative_service_infos(fx.now, &server, &nak)
        .is_empty());

    // The key is removed, and setting the services does not crash.
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &server, &nak, &vec![info]);
    // There is still no alternative service for `server`.
    assert!(fx
        .impl_
        .get_alternative_service_infos(fx.now, &server, &nak)
        .is_empty());
}

/// Regression test for https://crbug.com/516486, for the canonical host case.
#[test]
fn empty_vector_for_canonical() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server = origin("https", "foo.c.youtube.com", 443);
    let canonical_server = origin("https", "bar.c.youtube.com", 443);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "", 443);
    let expiration = fx.now - days(1);
    let info = AlternativeServiceInfo::create_http2_alternative_service_info(
        alternative_service,
        expiration,
    );

    let mut server_info_map = ServerInfoMap::new();
    server_info_map
        .get_or_put(create_simple_key(&canonical_server))
        .expect("the entry is stored")
        .alternative_services = Some(vec![info.clone()]);
    fx.impl_.on_server_info_loaded_for_testing(server_info_map);

    // The expired entry is removed from the canonical server, even when the
    // lookup is for `server`.
    assert!(fx
        .impl_
        .get_alternative_service_infos(fx.now, &server, &nak)
        .is_empty());

    // The key is removed, and setting the services does not crash.
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &canonical_server, &nak, &vec![info]);
    assert!(fx
        .impl_
        .get_alternative_service_infos(fx.now, &canonical_server, &nak)
        .is_empty());
}

#[test]
fn clear_server_with_canonical() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server = origin("https", "foo.c.youtube.com", 443);
    let canonical_server = origin("https", "bar.c.youtube.com", 443);
    let alternative_service = AlternativeService::new(NextProto::ProtoQUIC, "", 443);
    let expiration = fx.now + days(1);
    let info = AlternativeServiceInfo::create_quic_alternative_service_info(
        alternative_service,
        expiration,
        &default_supported_quic_versions(),
    );
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &canonical_server, &nak, &vec![info]);

    // The canonical service is returned for the other server.
    let infos = fx.infos(&server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(
        NextProto::ProtoQUIC,
        infos[0].alternative_service().protocol
    );
    assert_eq!(443, infos[0].alternative_service().port);

    // Clearing the alternatives of the other server keeps them cleared.
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &server, &nak, &Vec::new());
    assert!(fx.infos(&server, &nak).is_empty());
}

#[test]
fn mru_of_get_alternative_service_infos() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server1 = origin("http", "foo1", 80);
    let alternative_service1 = AlternativeService::new(NextProto::ProtoHTTP2, "foo1", 443);
    fx.set_alternative_service(&test_server1, &alternative_service1);

    let test_server2 = origin("http", "foo2", 80);
    let alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "foo2", 1234);
    fx.set_alternative_service(&test_server2, &alternative_service2);

    {
        let map = fx.impl_.server_info_map_for_testing();
        let first = map.iter().next().expect("an entry");
        assert_eq!(test_server2, first.0.server);
        assert!(first.0.network_anonymization_key.is_empty());
        let services = first.1.alternative_services.as_ref().expect("set");
        assert_eq!(1, services.len());
        assert_eq!(&alternative_service2, services[0].alternative_service());
    }

    let infos = fx.infos(&test_server1, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service1, infos[0].alternative_service());

    // Getting the alternative services makes test_server1 the most recent.
    let map = fx.impl_.server_info_map_for_testing();
    let first = map.iter().next().expect("an entry");
    assert_eq!(test_server1, first.0.server);
    assert!(first.0.network_anonymization_key.is_empty());
    let services = first.1.alternative_services.as_ref().expect("set");
    assert_eq!(1, services.len());
    assert_eq!(&alternative_service1, services[0].alternative_service());
}

#[test]
fn set_broken() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server = origin("http", "foo", 80);
    let alternative_service1 = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    fx.set_alternative_service(&test_server, &alternative_service1);

    let mut infos = fx.infos(&test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service1, infos[0].alternative_service());
    assert!(!fx.is_broken(&alternative_service1, &nak));

    // GetAlternativeServiceInfos returns the broken alternative service.
    fx.mark_broken(&alternative_service1, &nak);
    infos = fx.infos(&test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service1, infos[0].alternative_service());
    assert!(fx.is_broken(&alternative_service1, &nak));

    // SetAlternativeServices adds a broken alternative service to the map.
    let expiration = fx.now + days(1);
    let alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 1234);
    let vector2 = vec![
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service1.clone(),
            expiration,
        ),
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service2.clone(),
            expiration,
        ),
    ];
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &test_server, &nak, &vector2);
    infos = fx.infos(&test_server, &nak);
    assert_eq!(2, infos.len());
    assert_eq!(&alternative_service1, infos[0].alternative_service());
    assert_eq!(&alternative_service2, infos[1].alternative_service());
    assert!(fx.is_broken(&alternative_service1, &nak));
    assert!(!fx.is_broken(&alternative_service2, &nak));

    // SetAlternativeService adds a broken alternative service to the map.
    fx.set_alternative_service(&test_server, &alternative_service1);
    infos = fx.infos(&test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service1, infos[0].alternative_service());
    assert!(fx.is_broken(&alternative_service1, &nak));
}

#[test]
fn set_broken_until_default_network_changes() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server = origin("http", "foo", 80);
    let alternative_service1 = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    fx.set_alternative_service(&test_server, &alternative_service1);

    let infos = fx.infos(&test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service1, infos[0].alternative_service());
    assert!(!fx.is_broken(&alternative_service1, &nak));

    // Mark the alternative service broken until the default network changes.
    fx.mark_broken_until_default_network_changes(&alternative_service1, &nak);

    // It is persisted and marked as broken.
    let infos = fx.infos(&test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service1, infos[0].alternative_service());
    assert!(fx.is_broken(&alternative_service1, &nak));

    // SetAlternativeServices adds a broken alternative service to the map.
    let expiration = fx.now + days(1);
    let alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 1234);
    let vector2 = vec![
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service1.clone(),
            expiration,
        ),
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service2.clone(),
            expiration,
        ),
    ];
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &test_server, &nak, &vector2);
    let infos = fx.infos(&test_server, &nak);
    assert_eq!(2, infos.len());
    assert_eq!(&alternative_service1, infos[0].alternative_service());
    assert_eq!(&alternative_service2, infos[1].alternative_service());
    assert!(fx.is_broken(&alternative_service1, &nak));
    assert!(!fx.is_broken(&alternative_service2, &nak));

    // SetAlternativeService adds a broken alternative service to the map.
    fx.set_alternative_service(&test_server, &alternative_service1);
    let infos = fx.infos(&test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service1, infos[0].alternative_service());
    assert!(fx.is_broken(&alternative_service1, &nak));
}

#[test]
fn max_age() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let now = fx.now;
    let one_day = days(1);
    let mut vector = Vec::new();
    let alternative_service1 = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    vector.push(
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service1,
            now - one_day,
        ),
    );
    let alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "bar", 1234);
    vector.push(
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service2.clone(),
            now + one_day,
        ),
    );

    let test_server = origin("http", "foo", 80);
    fx.impl_
        .set_alternative_services(fx.now_ticks, now, &test_server, &nak, &vector);
    // The entry that is already expired is not returned.
    let infos = fx.infos(&test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service2, infos[0].alternative_service());
}

#[test]
fn max_age_canonical() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let now = fx.now;
    let one_day = days(1);
    let mut vector = Vec::new();
    let alternative_service1 = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    vector.push(
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service1,
            now - one_day,
        ),
    );
    let alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "bar", 1234);
    vector.push(
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service2.clone(),
            now + one_day,
        ),
    );

    let canonical_server = origin("https", "bar.c.youtube.com", 443);
    fx.impl_
        .set_alternative_services(fx.now_ticks, now, &canonical_server, &nak, &vector);
    let test_server = origin("https", "foo.c.youtube.com", 443);
    let infos = fx.infos(&test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service2, infos[0].alternative_service());
}

#[test]
fn alternative_service_with_scheme() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let expiration = fx.now + days(1);
    let alternative_service1 = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    let alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "bar", 1234);
    let vector = vec![
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service1.clone(),
            expiration,
        ),
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service2.clone(),
            expiration,
        ),
    ];

    let http_server = origin("http", "foo", 80);
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &http_server, &nak, &vector);
    {
        let map = fx.impl_.server_info_map_for_testing();
        let first = map.iter().next().expect("an entry");
        assert_eq!(http_server, first.0.server);
        assert!(first.0.network_anonymization_key.is_empty());
        let services = first.1.alternative_services.as_ref().expect("set");
        assert_eq!(2, services.len());
        assert_eq!(&alternative_service1, services[0].alternative_service());
        assert_eq!(&alternative_service2, services[1].alternative_service());
    }

    // The https origin with the same host has no entry yet.
    let https_server = origin("https", "foo", 80);
    assert_eq!(0, fx.infos(&https_server, &nak).len());
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &https_server, &nak, &vector);
    assert_eq!(2, fx.infos(&https_server, &nak).len());
    assert_eq!(2, fx.infos(&http_server, &nak).len());

    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &http_server, &nak, &Vec::new());
    assert_eq!(0, fx.infos(&http_server, &nak).len());
    assert_eq!(2, fx.infos(&https_server, &nak).len());
}

#[test]
fn clear_alternative_services() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let expiration = fx.now + days(1);
    let alternative_service1 = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    let alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "bar", 1234);
    let vector = vec![
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service1.clone(),
            expiration,
        ),
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service2.clone(),
            expiration,
        ),
    ];

    let test_server = origin("http", "foo", 80);
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &test_server, &nak, &vector);
    {
        let map = fx.impl_.server_info_map_for_testing();
        let first = map.iter().next().expect("an entry");
        assert_eq!(test_server, first.0.server);
        assert!(first.0.network_anonymization_key.is_empty());
        let services = first.1.alternative_services.as_ref().expect("set");
        assert_eq!(2, services.len());
        assert_eq!(&alternative_service1, services[0].alternative_service());
        assert_eq!(&alternative_service2, services[1].alternative_service());
    }

    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &test_server, &nak, &Vec::new());
    assert!(fx.impl_.server_info_map_for_testing().is_empty());
}

#[test]
fn broken_shadows_canonical() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server = origin("https", "foo.c.youtube.com", 443);
    let canonical_server = origin("https", "bar.c.youtube.com", 443);
    let canonical_alternative_service =
        AlternativeService::new(NextProto::ProtoQUIC, "bar.c.youtube.com", 1234);
    fx.set_alternative_service(&canonical_server, &canonical_alternative_service);

    let infos = fx.infos(&test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(
        &canonical_alternative_service,
        infos[0].alternative_service()
    );

    let broken_alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    fx.mark_broken(&broken_alternative_service, &nak);
    assert!(fx.is_broken(&broken_alternative_service, &nak));

    fx.set_alternative_service(&test_server, &broken_alternative_service);
    let infos = fx.infos(&test_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&broken_alternative_service, infos[0].alternative_service());
    assert!(fx.is_broken(&broken_alternative_service, &nak));
}

#[test]
fn clear_broken() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server = origin("http", "foo", 80);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    fx.set_alternative_service(&test_server, &alternative_service);
    fx.mark_broken(&alternative_service, &nak);
    assert!(fx.has_alternative_service(&test_server, &nak));
    assert!(fx.is_broken(&alternative_service, &nak));

    // Clearing the services keeps the broken state of the service.
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &test_server, &nak, &Vec::new());
    assert!(fx.is_broken(&alternative_service, &nak));
}

#[test]
fn mark_broken_with_network_isolation_key() {
    let mut fx = Fixture::new();
    let key1 = fx.network_anonymization_key1.clone();
    let key2 = fx.network_anonymization_key2.clone();
    let server = origin("http", "foo", 80);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    let expiration = fx.now + days(1);
    fx.impl_.set_http2_alternative_service(
        fx.now_ticks,
        fx.now,
        &server,
        &key1,
        alternative_service.clone(),
        expiration,
    );
    assert!(!fx.is_broken(&alternative_service, &key1));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!fx.is_broken(&alternative_service, &key2));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key2));

    fx.mark_broken(&alternative_service, &key1);
    assert!(fx.is_broken(&alternative_service, &key1));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(fx.is_broken(&alternative_service, &key2));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key2));

    fx.impl_
        .confirm_alternative_service(fx.now_ticks, &alternative_service, &key2);
    assert!(!fx.is_broken(&alternative_service, &key1));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!fx.is_broken(&alternative_service, &key2));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key2));

    // With network isolation keys enabled, each key is separate.
    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    let mut properties = new_impl(&features);
    let now_ticks = fx.now_ticks;
    properties.set_http2_alternative_service(
        now_ticks,
        fx.now,
        &server,
        &key1,
        alternative_service.clone(),
        expiration,
    );
    properties.set_http2_alternative_service(
        now_ticks,
        fx.now,
        &server,
        &key2,
        alternative_service.clone(),
        expiration,
    );
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.mark_alternative_service_broken(&features, now_ticks, &alternative_service, &key1);
    assert!(properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.mark_alternative_service_broken(&features, now_ticks, &alternative_service, &key2);
    assert!(properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.confirm_alternative_service(now_ticks, &alternative_service, &key1);
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.confirm_alternative_service(now_ticks, &alternative_service, &key2);
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));
}

#[test]
fn mark_recently_broken() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server = origin("http", "foo", 80);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    fx.set_alternative_service(&server, &alternative_service);
    assert!(!fx.is_broken(&alternative_service, &nak));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.impl_
        .mark_alternative_service_recently_broken(fx.now_ticks, &alternative_service, &nak);
    assert!(!fx.is_broken(&alternative_service, &nak));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.impl_
        .confirm_alternative_service(fx.now_ticks, &alternative_service, &nak);
    assert!(!fx.is_broken(&alternative_service, &nak));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));
}

#[test]
fn mark_recently_broken_with_network_isolation_key() {
    let mut fx = Fixture::new();
    let key1 = fx.network_anonymization_key1.clone();
    let key2 = fx.network_anonymization_key2.clone();
    let server = origin("http", "foo", 80);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    let expiration = fx.now + days(1);
    fx.impl_.set_http2_alternative_service(
        fx.now_ticks,
        fx.now,
        &server,
        &key1,
        alternative_service.clone(),
        expiration,
    );
    assert!(!fx.is_broken(&alternative_service, &key1));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!fx.is_broken(&alternative_service, &key2));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key2));

    fx.impl_
        .mark_alternative_service_recently_broken(fx.now_ticks, &alternative_service, &key1);
    assert!(!fx.is_broken(&alternative_service, &key1));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!fx.is_broken(&alternative_service, &key2));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key2));

    fx.impl_
        .confirm_alternative_service(fx.now_ticks, &alternative_service, &key2);
    assert!(!fx.is_broken(&alternative_service, &key1));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!fx.is_broken(&alternative_service, &key2));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key2));

    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    let mut properties = new_impl(&features);
    let now_ticks = fx.now_ticks;
    properties.set_http2_alternative_service(
        now_ticks,
        fx.now,
        &server,
        &key1,
        alternative_service.clone(),
        expiration,
    );
    properties.set_http2_alternative_service(
        now_ticks,
        fx.now,
        &server,
        &key2,
        alternative_service.clone(),
        expiration,
    );
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.mark_alternative_service_recently_broken(now_ticks, &alternative_service, &key1);
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.mark_alternative_service_recently_broken(now_ticks, &alternative_service, &key2);
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.confirm_alternative_service(now_ticks, &alternative_service, &key1);
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.confirm_alternative_service(now_ticks, &alternative_service, &key2);
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));
}

#[test]
fn mark_broken_until_default_network_changes() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server = origin("http", "foo", 80);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    fx.set_alternative_service(&server, &alternative_service);
    assert!(!fx.is_broken(&alternative_service, &nak));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.mark_broken_until_default_network_changes(&alternative_service, &nak);
    assert!(fx.is_broken(&alternative_service, &nak));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.impl_
        .confirm_alternative_service(fx.now_ticks, &alternative_service, &nak);
    assert!(!fx.is_broken(&alternative_service, &nak));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));
}

#[test]
fn mark_broken_until_default_network_changes_with_network_isolation_key() {
    let mut fx = Fixture::new();
    let key1 = fx.network_anonymization_key1.clone();
    let key2 = fx.network_anonymization_key2.clone();
    let server = origin("http", "foo", 80);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    let expiration = fx.now + days(1);
    fx.impl_.set_http2_alternative_service(
        fx.now_ticks,
        fx.now,
        &server,
        &key1,
        alternative_service.clone(),
        expiration,
    );
    assert!(!fx.is_broken(&alternative_service, &key1));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!fx.is_broken(&alternative_service, &key2));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key2));

    fx.mark_broken_until_default_network_changes(&alternative_service, &key1);
    assert!(fx.is_broken(&alternative_service, &key1));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(fx.is_broken(&alternative_service, &key2));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key2));

    fx.impl_
        .confirm_alternative_service(fx.now_ticks, &alternative_service, &key2);
    assert!(!fx.is_broken(&alternative_service, &key1));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!fx.is_broken(&alternative_service, &key2));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &key2));

    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    let mut properties = new_impl(&features);
    let now_ticks = fx.now_ticks;
    properties.set_http2_alternative_service(
        now_ticks,
        fx.now,
        &server,
        &key1,
        alternative_service.clone(),
        expiration,
    );
    properties.set_http2_alternative_service(
        now_ticks,
        fx.now,
        &server,
        &key2,
        alternative_service.clone(),
        expiration,
    );
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.mark_alternative_service_broken_until_default_network_changes(
        &features,
        now_ticks,
        &alternative_service,
        &key1,
    );
    assert!(properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.mark_alternative_service_broken_until_default_network_changes(
        &features,
        now_ticks,
        &alternative_service,
        &key2,
    );
    assert!(properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.confirm_alternative_service(now_ticks, &alternative_service, &key1);
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.confirm_alternative_service(now_ticks, &alternative_service, &key2);
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));
}

#[test]
fn on_default_network_changed() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server = origin("http", "foo", 80);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    fx.set_alternative_service(&server, &alternative_service);
    assert!(!fx.is_broken(&alternative_service, &nak));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.mark_broken_until_default_network_changes(&alternative_service, &nak);
    assert!(fx.is_broken(&alternative_service, &nak));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.impl_
        .on_default_network_changed(&fx.features, fx.now_ticks);
    assert!(!fx.is_broken(&alternative_service, &nak));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.mark_broken_until_default_network_changes(&alternative_service, &nak);
    assert!(fx.is_broken(&alternative_service, &nak));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    // A plain broken service is not affected by the default network change.
    fx.mark_broken(&alternative_service, &nak);
    assert!(fx.is_broken(&alternative_service, &nak));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.impl_
        .on_default_network_changed(&fx.features, fx.now_ticks);
    assert!(fx.is_broken(&alternative_service, &nak));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.mark_broken_until_default_network_changes(&alternative_service, &nak);
    assert!(fx.is_broken(&alternative_service, &nak));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.impl_
        .on_default_network_changed(&fx.features, fx.now_ticks);
    assert!(!fx.is_broken(&alternative_service, &nak));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));
}

#[test]
fn on_default_network_changed_with_network_isolation_key() {
    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    let now = TimeTicks::default() + secs(12345);
    let key1 = same_site_key("https://foo.test/");
    let key2 = same_site_key("https://bar.test/");
    let server = origin("http", "foo", 80);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443);
    let expiration = Time::default() + secs(12345) + days(1);
    let mut properties = new_impl(&features);
    let now_ticks = TimeTicks::default();
    properties.set_http2_alternative_service(
        now_ticks,
        Time::default() + secs(12345),
        &server,
        &key1,
        alternative_service.clone(),
        expiration,
    );
    properties.set_http2_alternative_service(
        now_ticks,
        Time::default() + secs(12345),
        &server,
        &key2,
        alternative_service.clone(),
        expiration,
    );
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));

    properties.mark_alternative_service_broken_until_default_network_changes(
        &features,
        now_ticks,
        &alternative_service,
        &key1,
    );
    properties.mark_alternative_service_broken_until_default_network_changes(
        &features,
        now_ticks,
        &alternative_service,
        &key2,
    );
    assert!(properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.on_default_network_changed(&features, now_ticks);
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));
    let _ = now;
}

#[test]
fn canonical() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server = origin("https", "foo.c.youtube.com", 443);
    assert!(!fx.has_alternative_service(&test_server, &nak));
    let canonical_server = origin("https", "bar.c.youtube.com", 443);
    assert!(!fx.has_alternative_service(&canonical_server, &nak));

    let expiration = fx.now + days(1);
    let canonical_alternative_service1 =
        AlternativeService::new(NextProto::ProtoQUIC, "bar.c.youtube.com", 1234);
    let canonical_alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "", 443);
    let vector = vec![
        AlternativeServiceInfo::create_quic_alternative_service_info(
            canonical_alternative_service1.clone(),
            expiration,
            &default_supported_quic_versions(),
        ),
        AlternativeServiceInfo::create_http2_alternative_service_info(
            canonical_alternative_service2.clone(),
            expiration,
        ),
    ];
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &canonical_server, &nak, &vector);

    let infos = fx.infos(&test_server, &nak);
    assert_eq!(2, infos.len());
    assert_eq!(
        &canonical_alternative_service1,
        infos[0].alternative_service()
    );
    assert_eq!("foo.c.youtube.com", infos[1].alternative_service().host);
    assert_eq!(
        canonical_alternative_service2.protocol,
        infos[1].alternative_service().protocol
    );
    assert_eq!(
        canonical_alternative_service2.port,
        infos[1].alternative_service().port
    );
    assert_eq!(
        Some(".c.youtube.com".to_string()),
        fx.impl_
            .get_canonical_suffix_for_testing("foo.c.youtube.com")
    );
    assert_eq!(
        Some(".c.youtube.com".to_string()),
        fx.impl_
            .get_canonical_suffix_for_testing("bar.c.youtube.com")
    );
}

#[test]
fn clear_canonical() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server = origin("https", "foo.c.youtube.com", 443);
    let canonical_server = origin("https", "bar.c.youtube.com", 443);
    let canonical_alternative_service =
        AlternativeService::new(NextProto::ProtoQUIC, "bar.c.youtube.com", 1234);
    fx.set_alternative_service(&canonical_server, &canonical_alternative_service);
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &canonical_server, &nak, &Vec::new());
    assert!(!fx.has_alternative_service(&test_server, &nak));
}

#[test]
fn canonical_with_network_isolation_key() {
    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    let key1 = same_site_key("https://foo.test/");
    let key2 = same_site_key("https://bar.test/");
    let empty = NetworkAnonymizationKey::default();
    let now = Time::default() + secs(12345);
    let now_ticks = TimeTicks::default();
    let mut properties = new_impl(&features);

    let test_server = origin("https", "foo.c.youtube.com", 443);
    assert!(properties
        .get_alternative_service_infos(now, &test_server, &key1)
        .is_empty());
    let canonical_server1 = origin("https", "bar.c.youtube.com", 443);
    assert!(properties
        .get_alternative_service_infos(now, &canonical_server1, &key1)
        .is_empty());

    let expiration = now + days(1);
    let canonical_alternative_service1 =
        AlternativeService::new(NextProto::ProtoQUIC, "bar.c.youtube.com", 1234);
    let canonical_alternative_service2 = AlternativeService::new(NextProto::ProtoHTTP2, "", 443);
    let vector = vec![
        AlternativeServiceInfo::create_quic_alternative_service_info(
            canonical_alternative_service1,
            expiration,
            &default_supported_quic_versions(),
        ),
        AlternativeServiceInfo::create_http2_alternative_service_info(
            canonical_alternative_service2,
            expiration,
        ),
    ];
    properties.set_alternative_services(now_ticks, now, &canonical_server1, &key1, &vector);
    let infos = properties.get_alternative_service_infos(now, &test_server, &key1);
    assert_eq!(2, infos.len());
    assert_eq!(
        &vector[0].alternative_service().clone(),
        infos[0].alternative_service()
    );
    assert!(properties
        .get_alternative_service_infos(now, &test_server, &key2)
        .is_empty());
    assert!(properties
        .get_alternative_service_infos(now, &test_server, &empty)
        .is_empty());

    let canonical_server2 = origin("https", "shrimp.c.youtube.com", 443);
    properties.set_alternative_services(
        now_ticks,
        now,
        &canonical_server2,
        &key2,
        &vec![vector[0].clone()],
    );
    assert_eq!(
        1,
        properties
            .get_alternative_service_infos(now, &test_server, &key2)
            .len()
    );
    assert_eq!(
        2,
        properties
            .get_alternative_service_infos(now, &test_server, &key1)
            .len()
    );
    assert!(properties
        .get_alternative_service_infos(now, &test_server, &empty)
        .is_empty());

    properties.set_alternative_services(now_ticks, now, &canonical_server1, &key1, &Vec::new());
    assert_eq!(
        1,
        properties
            .get_alternative_service_infos(now, &test_server, &key2)
            .len()
    );
    assert!(properties
        .get_alternative_service_infos(now, &test_server, &key1)
        .is_empty());
    assert!(properties
        .get_alternative_service_infos(now, &test_server, &empty)
        .is_empty());
}

#[test]
fn canonical_broken() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server = origin("https", "foo.c.youtube.com", 443);
    let canonical_server = origin("https", "bar.c.youtube.com", 443);
    let canonical_alternative_service =
        AlternativeService::new(NextProto::ProtoQUIC, "bar.c.youtube.com", 1234);
    fx.set_alternative_service(&canonical_server, &canonical_alternative_service);
    assert!(fx.has_alternative_service(&test_server, &nak));

    fx.mark_broken(&canonical_alternative_service, &nak);
    assert!(!fx.has_alternative_service(&test_server, &nak));
}

#[test]
fn canonical_broken_until_default_network_changes() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server = origin("https", "foo.c.youtube.com", 443);
    let canonical_server = origin("https", "bar.c.youtube.com", 443);
    let canonical_alternative_service =
        AlternativeService::new(NextProto::ProtoQUIC, "bar.c.youtube.com", 1234);
    fx.set_alternative_service(&canonical_server, &canonical_alternative_service);
    assert!(fx.has_alternative_service(&test_server, &nak));

    fx.mark_broken_until_default_network_changes(&canonical_alternative_service, &nak);
    assert!(!fx.has_alternative_service(&test_server, &nak));
}

#[test]
fn canonical_override() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let foo_server = origin("https", "foo.c.youtube.com", 443);
    let bar_server = origin("https", "bar.c.youtube.com", 443);
    let bar_alternative_service =
        AlternativeService::new(NextProto::ProtoQUIC, "bar.c.youtube.com", 1234);
    fx.set_alternative_service(&bar_server, &bar_alternative_service);
    let infos = fx.infos(&foo_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&bar_alternative_service, infos[0].alternative_service());

    let qux_server = origin("https", "qux.c.youtube.com", 443);
    let qux_alternative_service =
        AlternativeService::new(NextProto::ProtoQUIC, "qux.c.youtube.com", 443);
    fx.set_alternative_service(&qux_server, &qux_alternative_service);
    let infos = fx.infos(&foo_server, &nak);
    assert_eq!(1, infos.len());
    assert_eq!(&qux_alternative_service, infos[0].alternative_service());
}

#[test]
fn clear_with_canonical() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let test_server = origin("https", "foo.c.youtube.com", 443);
    let canonical_server = origin("https", "bar.c.youtube.com", 443);
    let canonical_alternative_service =
        AlternativeService::new(NextProto::ProtoQUIC, "bar.c.youtube.com", 1234);
    fx.set_alternative_service(&canonical_server, &canonical_alternative_service);
    let _ = fx.impl_.clear(None);
    assert!(!fx.has_alternative_service(&test_server, &nak));
}

#[test]
fn expire_broken_alternate_protocol_mappings() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server = origin("https", "foo", 443);
    let alternative_service = AlternativeService::new(NextProto::ProtoQUIC, "foo", 443);
    fx.set_alternative_service(&server, &alternative_service);
    assert!(fx.has_alternative_service(&server, &nak));
    assert!(!fx.is_broken(&alternative_service, &nak));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    let past = fx.now_ticks - secs(42);
    fx.impl_
        .add_broken_alternative_service_with_expiration_time_for_testing(
            &alternative_service,
            past,
            &nak,
        );
    assert!(fx.is_broken(&alternative_service, &nak));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));

    fx.impl_
        .fire_broken_alternative_services_timer(fx.now_ticks);
    assert!(!fx.has_alternative_service(&server, &nak));
    assert!(!fx.is_broken(&alternative_service, &nak));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&alternative_service, &nak));
}

#[test]
fn expire_broken_alternate_protocol_mappings_with_network_isolation_key() {
    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    let fx = Fixture::new();
    let key1 = fx.network_anonymization_key1.clone();
    let key2 = fx.network_anonymization_key2.clone();
    let server = origin("https", "foo", 443);
    let alternative_service = AlternativeService::new(NextProto::ProtoHTTP2, "foo", 444);
    let past = fx.now_ticks - secs(42);
    let future = fx.now_ticks + secs(42);
    let expiration = fx.now + days(1);
    let mut properties = new_impl(&features);
    properties.set_http2_alternative_service(
        fx.now_ticks,
        fx.now,
        &server,
        &key1,
        alternative_service.clone(),
        expiration,
    );
    properties.set_http2_alternative_service(
        fx.now_ticks,
        fx.now,
        &server,
        &key2,
        alternative_service.clone(),
        expiration,
    );
    assert!(!properties
        .get_alternative_service_infos(fx.now, &server, &key1)
        .is_empty());
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties
        .get_alternative_service_infos(fx.now, &server, &key2)
        .is_empty());
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.add_broken_alternative_service_with_expiration_time_for_testing(
        &alternative_service,
        past,
        &key1,
    );
    assert!(properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(!properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.add_broken_alternative_service_with_expiration_time_for_testing(
        &alternative_service,
        future,
        &key2,
    );
    assert!(properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key2));

    properties.fire_broken_alternative_services_timer(fx.now_ticks);
    assert!(properties
        .get_alternative_service_infos(fx.now, &server, &key1)
        .is_empty());
    assert!(!properties.is_alternative_service_broken(&alternative_service, &key1));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key1));
    assert!(!properties
        .get_alternative_service_infos(fx.now, &server, &key2)
        .is_empty());
    assert!(properties.is_alternative_service_broken(&alternative_service, &key2));
    assert!(properties.was_alternative_service_recently_broken(&alternative_service, &key2));
}

#[test]
fn remove_expired_broken_alt_svc() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let foo_server = origin("https", "foo", 443);
    let bar_alternative_service = AlternativeService::new(NextProto::ProtoQUIC, "bar", 443);
    fx.set_alternative_service(&foo_server, &bar_alternative_service);
    assert!(fx.has_alternative_service(&foo_server, &nak));

    let bar_server1 = origin("http", "bar", 80);
    let nohost_alternative_service = AlternativeService::new(NextProto::ProtoQUIC, "", 443);
    fx.set_alternative_service(&bar_server1, &nohost_alternative_service);
    assert!(fx.has_alternative_service(&bar_server1, &nak));

    let bar_server2 = origin("https", "bar", 443);
    let baz_alternative_service = AlternativeService::new(NextProto::ProtoQUIC, "baz", 1234);
    fx.set_alternative_service(&bar_server2, &baz_alternative_service);
    assert!(fx.has_alternative_service(&bar_server2, &nak));

    let past = fx.now_ticks - secs(42);
    fx.impl_
        .add_broken_alternative_service_with_expiration_time_for_testing(
            &bar_alternative_service,
            past,
            &nak,
        );
    fx.impl_
        .fire_broken_alternative_services_timer(fx.now_ticks);
    assert!(!fx.has_alternative_service(&foo_server, &nak));
    assert!(!fx.has_alternative_service(&bar_server1, &nak));
    assert!(fx.has_alternative_service(&bar_server2, &nak));
    assert!(fx
        .impl_
        .was_alternative_service_recently_broken(&bar_alternative_service, &nak));
    assert!(!fx
        .impl_
        .was_alternative_service_recently_broken(&baz_alternative_service, &nak));
}

#[test]
fn set_broken_alternative_services_delay_params1() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server = origin("https", "foo", 443);
    let alternative_service = AlternativeService::new(NextProto::ProtoQUIC, "foo", 443);
    fx.set_alternative_service(&server, &alternative_service);

    let initial_delay = secs(1);
    fx.impl_.set_broken_alternative_services_delay_params(
        &fx.features,
        Some(initial_delay),
        Some(true),
    );
    for i in 0..10 {
        fx.mark_broken(&alternative_service, &nak);
        assert_eq!(1, fx.pending_task_count());
        assert!(fx.is_broken(&alternative_service, &nak));
        fx.fast_forward_by(initial_delay.mul(1i64 << i));
        assert_eq!(0, fx.pending_task_count());
        assert!(!fx.is_broken(&alternative_service, &nak));
    }
}

#[test]
fn set_broken_alternative_services_delay_params2() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server = origin("https", "foo", 443);
    let alternative_service = AlternativeService::new(NextProto::ProtoQUIC, "foo", 443);
    fx.set_alternative_service(&server, &alternative_service);

    let initial_delay = secs(5);
    fx.impl_.set_broken_alternative_services_delay_params(
        &fx.features,
        Some(initial_delay),
        Some(false),
    );
    for i in 0..10i64 {
        fx.mark_broken(&alternative_service, &nak);
        assert_eq!(1, fx.pending_task_count());
        assert!(fx.is_broken(&alternative_service, &nak));
        if i == 0 {
            fx.fast_forward_by(initial_delay);
        } else {
            fx.fast_forward_by(secs(300).mul(1i64 << (i - 1)));
        }
        assert_eq!(0, fx.pending_task_count());
        assert!(!fx.is_broken(&alternative_service, &nak));
    }
}

#[test]
fn remove_expired_broken_alt_svc2() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server1 = origin("https", "foo", 443);
    let alternative_service1 = AlternativeService::new(NextProto::ProtoQUIC, "foo", 443);
    fx.set_alternative_service(&server1, &alternative_service1);
    let server2 = origin("https", "bar", 443);
    let alternative_service2 = AlternativeService::new(NextProto::ProtoQUIC, "bar", 443);
    fx.set_alternative_service(&server2, &alternative_service2);

    for delay in BROKEN_ALT_SVC_EXPIRE_DELAYS.iter().take(3) {
        fx.mark_broken(&alternative_service1, &nak);
        assert_eq!(1, fx.pending_task_count());
        assert!(fx.is_broken(&alternative_service1, &nak));
        fx.fast_forward_by(secs(*delay));
        assert_eq!(0, fx.pending_task_count());
        assert!(!fx.is_broken(&alternative_service1, &nak));
    }

    fx.mark_broken(&alternative_service1, &nak);
    fx.mark_broken(&alternative_service2, &nak);
    assert!(fx.is_broken(&alternative_service2, &nak));

    fx.fast_forward_by(secs(BROKEN_ALT_SVC_EXPIRE_DELAYS[0]));
    assert!(fx.is_broken(&alternative_service1, &nak));
    assert!(!fx.is_broken(&alternative_service2, &nak));

    fx.fast_forward_by(secs(
        BROKEN_ALT_SVC_EXPIRE_DELAYS[3] - BROKEN_ALT_SVC_EXPIRE_DELAYS[0],
    ));
    assert!(!fx.is_broken(&alternative_service1, &nak));
    assert!(!fx.is_broken(&alternative_service2, &nak));
}

#[test]
fn remove_expired_broken_alt_svc3() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let server1 = origin("https", "foo", 443);
    let alt_service = AlternativeService::new(NextProto::ProtoQUIC, "bar", 443);
    fx.set_alternative_service(&server1, &alt_service);
    assert!(fx.has_alternative_service(&server1, &nak));

    let server2 = origin("http", "bar", 80);
    fx.impl_
        .set_supports_spdy(fx.now_ticks, &server2, &nak, false);

    let past = fx.now_ticks - secs(42);
    fx.impl_
        .add_broken_alternative_service_with_expiration_time_for_testing(&alt_service, past, &nak);
    fx.impl_
        .fire_broken_alternative_services_timer(fx.now_ticks);
    assert!(!fx.has_alternative_service(&server1, &nak));
}

fn ip_empty() -> IPAddress {
    IPAddress::default()
}

#[test]
fn load_last_local_address_when_quic_worked() {
    let mut fx = Fixture::new();
    let empty = ip_empty();
    let valid1 = IPAddress::ipv4_localhost();
    let valid2 = IPAddress::ipv6_localhost();

    fx.impl_
        .on_last_local_address_when_quic_worked_for_testing(empty);
    assert!(!fx.impl_.has_last_local_address_when_quic_worked());
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&empty));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid1));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid2));

    fx.impl_
        .on_last_local_address_when_quic_worked_for_testing(valid1);
    assert!(fx.impl_.has_last_local_address_when_quic_worked());
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&empty));
    assert!(fx.impl_.was_last_local_address_when_quic_worked(&valid1));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid2));

    fx.impl_
        .on_last_local_address_when_quic_worked_for_testing(valid2);
    assert!(fx.impl_.has_last_local_address_when_quic_worked());
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&empty));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid1));
    assert!(fx.impl_.was_last_local_address_when_quic_worked(&valid2));

    fx.impl_
        .on_last_local_address_when_quic_worked_for_testing(empty);
    assert!(!fx.impl_.has_last_local_address_when_quic_worked());
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&empty));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid1));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid2));
}

#[test]
fn set_last_local_address_when_quic_worked() {
    let mut fx = Fixture::new();
    let empty = ip_empty();
    let valid1 = IPAddress::ipv4_localhost();
    let valid2 = IPAddress::ipv6_localhost();
    let now = fx.now_ticks;

    assert!(!fx.impl_.has_last_local_address_when_quic_worked());
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&empty));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid1));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid2));

    fx.impl_
        .set_last_local_address_when_quic_worked(now, valid1);
    assert!(fx.impl_.has_last_local_address_when_quic_worked());
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&empty));
    assert!(fx.impl_.was_last_local_address_when_quic_worked(&valid1));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid2));

    fx.impl_.clear_last_local_address_when_quic_worked(now);
    assert!(!fx.impl_.has_last_local_address_when_quic_worked());
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&empty));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid1));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid2));

    fx.impl_
        .set_last_local_address_when_quic_worked(now, valid2);
    assert!(fx.impl_.has_last_local_address_when_quic_worked());
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&empty));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid1));
    assert!(fx.impl_.was_last_local_address_when_quic_worked(&valid2));

    fx.impl_.clear(None);
    assert!(!fx.impl_.has_last_local_address_when_quic_worked());
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&empty));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid1));
    assert!(!fx.impl_.was_last_local_address_when_quic_worked(&valid2));
}

fn stats(srtt_micros: i64, bits_per_second: i64) -> ServerNetworkStats {
    ServerNetworkStats {
        srtt: TimeDelta::from_micros(srtt_micros),
        bandwidth_estimate: QuicBandwidth::from_bits_per_second(bits_per_second),
    }
}

#[test]
fn load_server_network_stats() {
    let mut fx = Fixture::new();
    let now = fx.now_ticks;
    let google_server = origin("https", "www.google.com", 443);
    let nak = NetworkAnonymizationKey::default();

    fx.impl_
        .on_server_info_loaded_for_testing(ServerInfoMap::new());
    assert!(fx
        .impl_
        .get_server_network_stats(&google_server, &nak)
        .is_none());

    let stats_google = stats(10, 100);
    let mut loaded = ServerInfoMap::new();
    loaded
        .get_or_put(create_simple_key(&google_server))
        .expect("entry")
        .server_network_stats = Some(stats_google.clone());
    fx.impl_.on_server_info_loaded_for_testing(loaded);
    assert_eq!(1, fx.impl_.server_info_map_for_testing().len());
    assert_eq!(
        Some(stats_google.clone()),
        fx.impl_
            .get_server_network_stats(&google_server, &nak)
            .cloned()
    );

    let docs_server = origin("https", "docs.google.com", 443);
    let stats_docs = stats(20, 200);
    fx.impl_
        .set_server_network_stats(now, &docs_server, &nak, stats_docs);

    let new_stats_docs = stats(25, 250);
    let mut loaded = ServerInfoMap::new();
    loaded
        .get_or_put(create_simple_key(&docs_server))
        .expect("entry")
        .server_network_stats = Some(new_stats_docs.clone());
    let mail_server = origin("https", "mail.google.com", 443);
    let stats_mail = stats(30, 300);
    loaded
        .get_or_put(create_simple_key(&mail_server))
        .expect("entry")
        .server_network_stats = Some(stats_mail.clone());
    fx.impl_.on_server_info_loaded_for_testing(loaded);

    let map = fx.impl_.server_info_map_for_testing();
    assert_eq!(3, map.len());
    let entries: Vec<_> = map
        .iter()
        .map(|(key, info)| {
            (
                key.server.clone(),
                key.network_anonymization_key.is_empty(),
                info.server_network_stats.clone(),
            )
        })
        .collect();
    assert_eq!(docs_server, entries[0].0);
    assert!(entries[0].1);
    assert_eq!(Some(new_stats_docs), entries[0].2);
    assert_eq!(google_server, entries[1].0);
    assert!(entries[1].1);
    assert_eq!(Some(stats_google), entries[1].2);
    assert_eq!(mail_server, entries[2].0);
    assert!(entries[2].1);
    assert_eq!(Some(stats_mail), entries[2].2);
}

#[test]
fn set_server_network_stats() {
    let mut fx = Fixture::new();
    let now = fx.now_ticks;
    let nak = NetworkAnonymizationKey::default();
    let foo_http_server = origin("http", "foo", 443);
    let foo_https_server = origin("https", "foo", 443);

    assert!(fx
        .impl_
        .get_server_network_stats(&foo_http_server, &nak)
        .is_none());
    assert!(fx
        .impl_
        .get_server_network_stats(&foo_https_server, &nak)
        .is_none());

    fx.impl_
        .set_server_network_stats(now, &foo_http_server, &nak, stats(10, 100));
    let stats2 = fx
        .impl_
        .get_server_network_stats(&foo_http_server, &nak)
        .cloned()
        .expect("stats");
    assert_eq!(10, stats2.srtt.in_micros());
    assert_eq!(100, stats2.bandwidth_estimate.to_bits_per_second());
    assert!(fx
        .impl_
        .get_server_network_stats(&foo_https_server, &nak)
        .is_none());

    fx.impl_.clear(None);
    assert!(fx
        .impl_
        .get_server_network_stats(&foo_http_server, &nak)
        .is_none());
    assert!(fx
        .impl_
        .get_server_network_stats(&foo_https_server, &nak)
        .is_none());
}

#[test]
fn clear_server_network_stats() {
    let mut fx = Fixture::new();
    let now = fx.now_ticks;
    let nak = NetworkAnonymizationKey::default();
    let foo_https_server = origin("https", "foo", 443);

    fx.impl_
        .set_server_network_stats(now, &foo_https_server, &nak, stats(10, 100));
    fx.impl_
        .clear_server_network_stats(now, &foo_https_server, &nak);
    assert!(fx
        .impl_
        .get_server_network_stats(&foo_https_server, &nak)
        .is_none());
}

fn quic_key(server: &QuicServerId, privacy_mode: PrivacyMode) -> QuicServerInfoMapKey {
    QuicServerInfoMapKey {
        server_id: server.clone(),
        privacy_mode,
        network_anonymization_key: NetworkAnonymizationKey::default(),
    }
}

#[test]
fn on_quic_server_info_map_loaded() {
    let mut fx = Fixture::new();
    let google_quic_server_id = QuicServerId::new("www.google.com", 443);
    let google_key = quic_key(&google_quic_server_id, PrivacyMode::Enabled);
    const MAX_QUIC_SERVER_ENTRIES: usize = 10;
    fx.impl_
        .set_max_server_configs_stored_in_properties(MAX_QUIC_SERVER_ENTRIES);
    assert_eq!(Some(10), fx.impl_.quic_server_info_map().max_size());

    fx.impl_
        .on_quic_server_info_map_loaded_for_testing(QuicServerInfoMap::new(Some(
            MAX_QUIC_SERVER_ENTRIES,
        )));
    assert_eq!(0, fx.impl_.quic_server_info_map().len());

    let google_server_info = "google_quic_server_info".to_string();
    let mut loaded = QuicServerInfoMap::new(Some(MAX_QUIC_SERVER_ENTRIES));
    loaded.put(google_key.clone(), google_server_info.clone());
    fx.impl_.on_quic_server_info_map_loaded_for_testing(loaded);
    assert_eq!(1, fx.impl_.quic_server_info_map().len());
    let nak = NetworkAnonymizationKey::default();
    assert_eq!(
        Some(google_server_info.clone()),
        fx.impl_
            .get_quic_server_info(&google_quic_server_id, PrivacyMode::Enabled, &nak)
            .cloned()
    );

    let docs_quic_server_id = QuicServerId::new("docs.google.com", 443);
    let docs_key = quic_key(&docs_quic_server_id, PrivacyMode::Enabled);
    let docs_server_info = "docs_quic_server_info".to_string();
    fx.impl_.set_quic_server_info(
        fx.now_ticks,
        &docs_quic_server_id,
        PrivacyMode::Enabled,
        &nak,
        &docs_server_info,
    );
    {
        let map = fx.impl_.quic_server_info_map();
        assert_eq!(2, map.len());
        let entries: Vec<_> = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        assert_eq!(docs_key, entries[0].0);
        assert_eq!(docs_server_info, entries[0].1);
        assert_eq!(google_key, entries[1].0);
        assert_eq!(google_server_info, entries[1].1);
    }

    let mut loaded = QuicServerInfoMap::new(Some(MAX_QUIC_SERVER_ENTRIES));
    let new_docs_server_info = "new_docs_quic_server_info".to_string();
    loaded.put(docs_key.clone(), new_docs_server_info.clone());
    let mail_quic_server_id = QuicServerId::new("mail.google.com", 443);
    let mail_key = quic_key(&mail_quic_server_id, PrivacyMode::Enabled);
    let mail_server_info = "mail_quic_server_info".to_string();
    loaded.put(mail_key.clone(), mail_server_info.clone());
    fx.impl_.on_quic_server_info_map_loaded_for_testing(loaded);
    {
        let map = fx.impl_.quic_server_info_map();
        assert_eq!(3, map.len());
        let entries: Vec<_> = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        assert_eq!(docs_key, entries[0].0);
        assert_eq!(new_docs_server_info, entries[0].1);
        assert_eq!(google_key, entries[1].0);
        assert_eq!(google_server_info, entries[1].1);
        assert_eq!(mail_key, entries[2].0);
        assert_eq!(mail_server_info, entries[2].1);
    }

    fx.impl_.set_max_server_configs_stored_in_properties(2);
    assert_eq!(Some(2), fx.impl_.quic_server_info_map().max_size());
    {
        let map = fx.impl_.quic_server_info_map();
        assert_eq!(2, map.len());
        let entries: Vec<_> = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        assert_eq!(docs_key, entries[0].0);
        assert_eq!(new_docs_server_info, entries[0].1);
        assert_eq!(google_key, entries[1].0);
        assert_eq!(google_server_info, entries[1].1);
    }
    assert!(fx
        .impl_
        .get_quic_server_info(&mail_quic_server_id, PrivacyMode::Enabled, &nak)
        .is_none());
}

#[test]
fn set_quic_server_info() {
    let mut fx = Fixture::new();
    let now = fx.now_ticks;
    let server1 = QuicServerId::new("foo", 80);
    let server2 = QuicServerId::new("foo", 80);
    let nak = NetworkAnonymizationKey::default();
    let key1 = fx.network_anonymization_key1.clone();
    let info1 = "quic_server_info1".to_string();
    let info2 = "quic_server_info2".to_string();
    let info3 = "quic_server_info3".to_string();
    let get =
        |p: &mut HttpServerProperties,
         s: &QuicServerId,
         m: PrivacyMode,
         n: &NetworkAnonymizationKey| { p.get_quic_server_info(s, m, n).cloned() };

    fx.impl_
        .set_quic_server_info(now, &server1, PrivacyMode::Disabled, &nak, &info1);
    assert_eq!(
        Some(info1.clone()),
        get(&mut fx.impl_, &server1, PrivacyMode::Disabled, &nak)
    );
    assert_eq!(
        None,
        get(&mut fx.impl_, &server2, PrivacyMode::Enabled, &nak)
    );
    assert_eq!(
        Some(info1.clone()),
        get(&mut fx.impl_, &server1, PrivacyMode::Disabled, &key1)
    );
    assert_eq!(
        None,
        get(&mut fx.impl_, &server2, PrivacyMode::Enabled, &key1)
    );

    fx.impl_
        .set_quic_server_info(now, &server2, PrivacyMode::Enabled, &key1, &info2);
    assert_eq!(
        Some(info1.clone()),
        get(&mut fx.impl_, &server1, PrivacyMode::Disabled, &nak)
    );
    assert_eq!(
        Some(info2.clone()),
        get(&mut fx.impl_, &server2, PrivacyMode::Enabled, &nak)
    );
    assert_eq!(
        Some(info1.clone()),
        get(&mut fx.impl_, &server1, PrivacyMode::Disabled, &key1)
    );
    assert_eq!(
        Some(info2.clone()),
        get(&mut fx.impl_, &server2, PrivacyMode::Enabled, &key1)
    );

    fx.impl_
        .set_quic_server_info(now, &server1, PrivacyMode::Disabled, &key1, &info3);
    // Partitioning is disabled, so the key is ignored and the entries are shared.
    assert_eq!(
        Some(info3.clone()),
        get(&mut fx.impl_, &server1, PrivacyMode::Disabled, &key1)
    );
    assert_eq!(
        Some(info2.clone()),
        get(&mut fx.impl_, &server2, PrivacyMode::Enabled, &key1)
    );
    assert_eq!(
        Some(info3.clone()),
        get(&mut fx.impl_, &server1, PrivacyMode::Disabled, &nak)
    );
    assert_eq!(
        Some(info2.clone()),
        get(&mut fx.impl_, &server2, PrivacyMode::Enabled, &nak)
    );

    fx.impl_.clear(None);
    assert_eq!(
        None,
        get(&mut fx.impl_, &server1, PrivacyMode::Disabled, &nak)
    );
    assert_eq!(
        None,
        get(&mut fx.impl_, &server2, PrivacyMode::Enabled, &nak)
    );
    assert_eq!(
        None,
        get(&mut fx.impl_, &server1, PrivacyMode::Disabled, &key1)
    );
    assert_eq!(
        None,
        get(&mut fx.impl_, &server2, PrivacyMode::Enabled, &key1)
    );

    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    let mut p = new_impl(&features);
    p.set_quic_server_info(now, &server1, PrivacyMode::Disabled, &nak, &info1);
    assert_eq!(
        Some(info1.clone()),
        get(&mut p, &server1, PrivacyMode::Disabled, &nak)
    );
    assert_eq!(None, get(&mut p, &server2, PrivacyMode::Enabled, &nak));
    assert_eq!(None, get(&mut p, &server1, PrivacyMode::Disabled, &key1));
    assert_eq!(None, get(&mut p, &server2, PrivacyMode::Enabled, &key1));

    p.set_quic_server_info(now, &server1, PrivacyMode::Disabled, &key1, &info2);
    assert_eq!(
        Some(info1.clone()),
        get(&mut p, &server1, PrivacyMode::Disabled, &nak)
    );
    assert_eq!(None, get(&mut p, &server2, PrivacyMode::Enabled, &nak));
    assert_eq!(
        Some(info2.clone()),
        get(&mut p, &server1, PrivacyMode::Disabled, &key1)
    );
    assert_eq!(None, get(&mut p, &server2, PrivacyMode::Enabled, &key1));

    p.set_quic_server_info(now, &server2, PrivacyMode::Enabled, &key1, &info3);
    assert_eq!(
        Some(info1.clone()),
        get(&mut p, &server1, PrivacyMode::Disabled, &nak)
    );
    assert_eq!(None, get(&mut p, &server2, PrivacyMode::Enabled, &nak));
    assert_eq!(
        Some(info2.clone()),
        get(&mut p, &server1, PrivacyMode::Disabled, &key1)
    );
    assert_eq!(
        Some(info3.clone()),
        get(&mut p, &server2, PrivacyMode::Enabled, &key1)
    );

    p.clear(None);
    assert_eq!(None, get(&mut p, &server1, PrivacyMode::Disabled, &nak));
    assert_eq!(None, get(&mut p, &server2, PrivacyMode::Enabled, &nak));
    assert_eq!(None, get(&mut p, &server1, PrivacyMode::Disabled, &key1));
    assert_eq!(None, get(&mut p, &server2, PrivacyMode::Enabled, &key1));
}

#[test]
fn quic_server_info_canonical_suffix_match() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let now = fx.now_ticks;
    let foo_server_id = QuicServerId::new("foo.googlevideo.com", 443);
    let foo_server_info = "foo_server_info".to_string();
    fx.impl_.set_quic_server_info(
        now,
        &foo_server_id,
        PrivacyMode::Disabled,
        &nak,
        &foo_server_info,
    );
    let baz_server_id = QuicServerId::new("baz.video.com", 443);
    fx.impl_.set_quic_server_info(
        now,
        &baz_server_id,
        PrivacyMode::Disabled,
        &nak,
        "baz_server_info",
    );
    let bar_server_id = QuicServerId::new("bar.googlevideo.com", 443);
    let bar_server_info = fx
        .impl_
        .get_quic_server_info(&bar_server_id, PrivacyMode::Disabled, &nak)
        .cloned();
    assert_eq!(Some(foo_server_info), bar_server_info);
}

#[test]
fn quic_server_info_canonical_suffix_match_with_network_isolation_key() {
    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    let mut p = new_impl(&features);
    let now = TimeTicks::default();
    let key1 = same_site_key("https://foo.test/");
    let key2 = same_site_key("https://bar.test/");
    let nak = NetworkAnonymizationKey::default();
    let server1 = QuicServerId::new("foo.googlevideo.com", 80);
    let server2 = QuicServerId::new("bar.googlevideo.com", 80);
    let server_info1 = "server_info1".to_string();
    let server_info2 = "server_info2".to_string();

    p.set_quic_server_info(now, &server1, PrivacyMode::Disabled, &key1, &server_info1);
    assert_eq!(
        Some(server_info1.clone()),
        p.get_quic_server_info(&server1, PrivacyMode::Disabled, &key1)
            .cloned()
    );
    assert_eq!(
        Some(server_info1.clone()),
        p.get_quic_server_info(&server2, PrivacyMode::Disabled, &key1)
            .cloned()
    );
    assert!(p
        .get_quic_server_info(&server1, PrivacyMode::Disabled, &key2)
        .is_none());
    assert!(p
        .get_quic_server_info(&server2, PrivacyMode::Disabled, &key2)
        .is_none());
    assert!(p
        .get_quic_server_info(&server1, PrivacyMode::Disabled, &nak)
        .is_none());
    assert!(p
        .get_quic_server_info(&server2, PrivacyMode::Disabled, &nak)
        .is_none());

    p.set_quic_server_info(now, &server1, PrivacyMode::Disabled, &key2, &server_info2);
    assert_eq!(
        Some(server_info1.clone()),
        p.get_quic_server_info(&server1, PrivacyMode::Disabled, &key1)
            .cloned()
    );
    assert_eq!(
        Some(server_info1.clone()),
        p.get_quic_server_info(&server2, PrivacyMode::Disabled, &key1)
            .cloned()
    );
    assert_eq!(
        Some(server_info2.clone()),
        p.get_quic_server_info(&server1, PrivacyMode::Disabled, &key2)
            .cloned()
    );
    assert_eq!(
        Some(server_info2.clone()),
        p.get_quic_server_info(&server2, PrivacyMode::Disabled, &key2)
            .cloned()
    );
    assert!(p
        .get_quic_server_info(&server1, PrivacyMode::Disabled, &nak)
        .is_none());
    assert!(p
        .get_quic_server_info(&server2, PrivacyMode::Disabled, &nak)
        .is_none());

    p.clear(None);
    assert!(p
        .get_quic_server_info(&server1, PrivacyMode::Disabled, &key1)
        .is_none());
    assert!(p
        .get_quic_server_info(&server2, PrivacyMode::Disabled, &key1)
        .is_none());
    assert!(p
        .get_quic_server_info(&server1, PrivacyMode::Disabled, &key2)
        .is_none());
    assert!(p
        .get_quic_server_info(&server2, PrivacyMode::Disabled, &key2)
        .is_none());
    assert!(p
        .get_quic_server_info(&server1, PrivacyMode::Disabled, &nak)
        .is_none());
    assert!(p
        .get_quic_server_info(&server2, PrivacyMode::Disabled, &nak)
        .is_none());
}

#[test]
fn quic_server_info_canonical_suffix_match_returns_mru_entry() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let now = fx.now_ticks;
    let h1_server_id = QuicServerId::new("h1.googlevideo.com", 443);
    let h1_server_info = "h1_server_info".to_string();
    fx.impl_.set_quic_server_info(
        now,
        &h1_server_id,
        PrivacyMode::Disabled,
        &nak,
        &h1_server_info,
    );
    let h2_server_id = QuicServerId::new("h2.googlevideo.com", 443);
    let h2_server_info = "h2_server_info".to_string();
    fx.impl_.set_quic_server_info(
        now,
        &h2_server_id,
        PrivacyMode::Disabled,
        &nak,
        &h2_server_info,
    );

    let foo_server_id = QuicServerId::new("foo.googlevideo.com", 443);
    assert_eq!(
        Some(h2_server_info.clone()),
        fx.impl_
            .get_quic_server_info(&foo_server_id, PrivacyMode::Disabled, &nak)
            .cloned()
    );
    let _ = fx
        .impl_
        .get_quic_server_info(&h1_server_id, PrivacyMode::Disabled, &nak);
    assert_eq!(
        Some(h1_server_info),
        fx.impl_
            .get_quic_server_info(&foo_server_id, PrivacyMode::Disabled, &nak)
            .cloned()
    );
}

fn first_quic_key(p: &HttpServerProperties) -> Option<QuicServerInfoMapKey> {
    p.quic_server_info_map()
        .iter()
        .next()
        .map(|(k, _)| k.clone())
}

#[test]
fn quic_server_info_canonical_suffix_match_does_not_change_order() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let now = fx.now_ticks;
    let h1_server_id = QuicServerId::new("h1.googlevideo.com", 443);
    let h1_key = quic_key(&h1_server_id, PrivacyMode::Disabled);
    let h1_server_info = "h1_server_info".to_string();
    fx.impl_.set_quic_server_info(
        now,
        &h1_server_id,
        PrivacyMode::Disabled,
        &nak,
        &h1_server_info,
    );
    let h2_server_id = QuicServerId::new("h2.video.com", 443);
    let h2_key = quic_key(&h2_server_id, PrivacyMode::Disabled);
    let h2_server_info = "h2_server_info".to_string();
    fx.impl_.set_quic_server_info(
        now,
        &h2_server_id,
        PrivacyMode::Disabled,
        &nak,
        &h2_server_info,
    );
    assert_eq!(Some(h2_key.clone()), first_quic_key(&fx.impl_));

    let foo_server_id = QuicServerId::new("foo.googlevideo.com", 443);
    assert!(fx
        .impl_
        .get_quic_server_info(&foo_server_id, PrivacyMode::Disabled, &nak)
        .is_some());
    assert_eq!(Some(h2_key), first_quic_key(&fx.impl_));

    let _ = fx
        .impl_
        .get_quic_server_info(&h1_server_id, PrivacyMode::Disabled, &nak);
    assert_eq!(Some(h1_key), first_quic_key(&fx.impl_));
}

#[test]
fn quic_server_info_canonical_suffix_match_set_info_map() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let now = fx.now_ticks;
    let h1_server_id = QuicServerId::new("h1.googlevideo.com", 443);
    let h1_server_info = "h1_server_info_memory_cache".to_string();
    fx.impl_.set_quic_server_info(
        now,
        &h1_server_id,
        PrivacyMode::Disabled,
        &nak,
        &h1_server_info,
    );
    let h2_key = quic_key(
        &QuicServerId::new("h2.googlevideo.com", 443),
        PrivacyMode::Disabled,
    );
    let h2_server_info = "h2_server_info_from_disk".to_string();
    let h3_key = quic_key(
        &QuicServerId::new("h3.ggpht.com", 443),
        PrivacyMode::Disabled,
    );
    let h3_server_info = "h3_server_info_from_disk".to_string();

    const MAX_QUIC_SERVER_ENTRIES: usize = 10;
    fx.impl_
        .set_max_server_configs_stored_in_properties(MAX_QUIC_SERVER_ENTRIES);
    let mut loaded = QuicServerInfoMap::new(Some(MAX_QUIC_SERVER_ENTRIES));
    loaded.put(h2_key, h2_server_info);
    loaded.put(h3_key, h3_server_info.clone());
    fx.impl_.on_quic_server_info_map_loaded_for_testing(loaded);

    let foo_server_id = QuicServerId::new("foo.googlevideo.com", 443);
    assert_eq!(
        Some(h1_server_info),
        fx.impl_
            .get_quic_server_info(&foo_server_id, PrivacyMode::Disabled, &nak)
            .cloned()
    );
    let foo_ggpht = QuicServerId::new("foo.ggpht.com", 443);
    assert_eq!(
        Some(h3_server_info),
        fx.impl_
            .get_quic_server_info(&foo_ggpht, PrivacyMode::Disabled, &nak)
            .cloned()
    );
}

const TEST_QUIC_HINTS: &str = "www.example.test,443,443,\
www.example.com,443,8443,\
.example.test,443,443,\
www.example.org,www.example.org,443,\
www.example.net,443,www.example.net,\
www.broken-example.test,443,443";

const TEST_WILDCARD_QUIC_HINTS: &str = ".example1.test,443,443,\
.example2.test,443,8443,\
www.example3.test,443,443,\
.broken-example1.test,443,443";

/// The `HttpServerPropertiesQuicHintsTest` fixture: the quic hints feature is
/// either enabled with the test hints or disabled.
fn quic_hints_features(enabled: bool) -> FeatureList {
    let mut features = base_features();
    features.set_enabled(&CONFIGURE_QUIC_HINTS, enabled);
    if enabled {
        features.set_param(&CONFIGURE_QUIC_HINTS, "quic_hints", TEST_QUIC_HINTS);
        features.set_param(
            &CONFIGURE_QUIC_HINTS,
            "wildcard_quic_hints",
            TEST_WILDCARD_QUIC_HINTS,
        );
    }
    features
}

fn assert_quic_hint(infos: &AlternativeServiceInfoVector, host: &str, port: u16) {
    assert_eq!(1, infos.len());
    let first = &infos[0];
    assert_eq!(host, first.alternative_service().host);
    assert_eq!(port, first.alternative_service().port);
    assert_eq!(Time::MAX, first.expiration());
    assert_eq!(
        &default_supported_quic_versions(),
        first.advertised_versions()
    );
}

fn quic_hint_infos(
    p: &mut HttpServerProperties,
    host: &str,
    port: u16,
) -> AlternativeServiceInfoVector {
    p.get_alternative_service_infos(
        Time::default(),
        &origin("https", host, port),
        &NetworkAnonymizationKey::default(),
    )
}

#[test]
fn same_port() {
    for enabled in [false, true] {
        let features = quic_hints_features(enabled);
        let mut p = new_impl(&features);
        let infos = quic_hint_infos(&mut p, "www.example.test", 443);
        if enabled {
            assert_quic_hint(&infos, "www.example.test", 443);
        } else {
            assert!(infos.is_empty());
        }
    }
}

#[test]
fn different_port() {
    for enabled in [false, true] {
        let features = quic_hints_features(enabled);
        let mut p = new_impl(&features);
        let infos = quic_hint_infos(&mut p, "www.example.com", 443);
        if enabled {
            assert_quic_hint(&infos, "www.example.com", 8443);
        } else {
            assert!(infos.is_empty());
        }
    }
}

#[test]
fn invalid_host() {
    for enabled in [false, true] {
        let features = quic_hints_features(enabled);
        let mut p = new_impl(&features);
        assert!(quic_hint_infos(&mut p, ".example.test", 443).is_empty());
    }
}

#[test]
fn invalid_port() {
    for enabled in [false, true] {
        let features = quic_hints_features(enabled);
        let mut p = new_impl(&features);
        assert!(quic_hint_infos(&mut p, "www.example.org", 443).is_empty());
    }
}

#[test]
fn invalid_alternate_port() {
    for enabled in [false, true] {
        let features = quic_hints_features(enabled);
        let mut p = new_impl(&features);
        assert!(quic_hint_infos(&mut p, "www.example.net", 443).is_empty());
    }
}

#[test]
fn broken_alternative_service() {
    for enabled in [false, true] {
        let features = quic_hints_features(enabled);
        let mut p = new_impl(&features);
        let nak = NetworkAnonymizationKey::default();
        let now = TimeTicks::default();
        let host = "www.broken-example.test";
        let infos = quic_hint_infos(&mut p, host, 443);
        assert_eq!(enabled, infos.len() == 1);
        let alt = AlternativeService::new(NextProto::ProtoQUIC, host, 443);
        p.mark_alternative_service_broken(&features, now, &alt, &nak);
        assert!(quic_hint_infos(&mut p, host, 443).is_empty());
    }
}

#[test]
fn wildcard_same_port() {
    for enabled in [false, true] {
        let features = quic_hints_features(enabled);
        let mut p = new_impl(&features);
        let infos = quic_hint_infos(&mut p, "www.example1.test", 443);
        if enabled {
            assert_quic_hint(&infos, "www.example1.test", 443);
        } else {
            assert!(infos.is_empty());
        }
    }
}

#[test]
fn wildcard_different_port() {
    for enabled in [false, true] {
        let features = quic_hints_features(enabled);
        let mut p = new_impl(&features);
        let infos = quic_hint_infos(&mut p, "www.example2.test", 443);
        if enabled {
            assert_quic_hint(&infos, "www.example2.test", 8443);
        } else {
            assert!(infos.is_empty());
        }
    }
}

#[test]
fn wildcard_missing_dot_prefix() {
    for enabled in [false, true] {
        let features = quic_hints_features(enabled);
        let mut p = new_impl(&features);
        assert!(quic_hint_infos(&mut p, "www.example3.test", 443).is_empty());
    }
}

#[test]
fn wildcard_broken_alternative_service() {
    for enabled in [false, true] {
        let features = quic_hints_features(enabled);
        let mut p = new_impl(&features);
        let nak = NetworkAnonymizationKey::default();
        let now = TimeTicks::default();
        let host = "www.broken-example1.test";
        let infos = quic_hint_infos(&mut p, host, 443);
        assert_eq!(enabled, infos.len() == 1);
        let alt = AlternativeService::new(NextProto::ProtoQUIC, host, 443);
        p.mark_alternative_service_broken(&features, now, &alt, &nak);
        assert!(quic_hint_infos(&mut p, host, 443).is_empty());

        let infos2 = quic_hint_infos(&mut p, "test.broken-example1.test", 443);
        if enabled {
            assert_quic_hint(&infos2, "test.broken-example1.test", 443);
        } else {
            assert!(infos2.is_empty());
        }
    }
}

fn partitioned_features() -> FeatureList {
    let mut features = base_features();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
    features
}

#[test]
fn requires_http11() {
    let features = partitioned_features();
    let mut p = new_impl(&features);
    let key1 = same_site_key("https://foo.test/");
    let key2 = same_site_key("https://bar.test/");
    let server1 = origin("https", "foo.test", 443);
    let server2 = origin("https", "bar.test", 443);
    let server1_wss = origin("wss", "foo.test", 443);
    let server2_wss = origin("wss", "bar.test", 443);

    expect_http11_not_required(&mut p, &server1, &key1);
    expect_http11_not_required(&mut p, &server1, &key2);
    expect_http11_not_required(&mut p, &server2, &key1);
    expect_http11_not_required(&mut p, &server2, &key2);
    expect_http11_not_required(&mut p, &server1_wss, &key1);
    expect_http11_not_required(&mut p, &server2_wss, &key1);

    p.set_http11_required(&server1, &key1);
    expect_http11_required(&mut p, &server1, &key1);
    expect_http11_not_required(&mut p, &server1, &key2);
    expect_http11_not_required(&mut p, &server2, &key1);
    expect_http11_not_required(&mut p, &server2, &key2);
    expect_http11_required(&mut p, &server1_wss, &key1);
    expect_http11_not_required(&mut p, &server2_wss, &key1);

    p.set_http11_required(&server2_wss, &key1);
    expect_http11_required(&mut p, &server1, &key1);
    expect_http11_not_required(&mut p, &server1, &key2);
    expect_http11_required(&mut p, &server2, &key1);
    expect_http11_not_required(&mut p, &server2, &key2);
    expect_http11_required(&mut p, &server1_wss, &key1);
    expect_http11_required(&mut p, &server2_wss, &key1);

    p.set_http11_required(&server1, &key2);
    expect_http11_required(&mut p, &server1, &key1);
    expect_http11_required(&mut p, &server1, &key2);
    expect_http11_required(&mut p, &server2, &key1);
    expect_http11_not_required(&mut p, &server2, &key2);
    expect_http11_required(&mut p, &server1_wss, &key1);
    expect_http11_required(&mut p, &server2_wss, &key1);

    for i in 0..MAX_SERVERS_REQUIRING_HTTP11_ENTRIES {
        let server = origin("https", "foo.test", (i + 1) as u16);
        p.set_http11_required(&server, &key1);
        expect_http11_required(&mut p, &server, &key1);
        expect_http11_required(&mut p, &server1, &key1);
        expect_http11_required(&mut p, &server1, &key2);
        expect_http11_required(&mut p, &server2, &key1);
        expect_http11_not_required(&mut p, &server2, &key2);
    }

    // The oldest entries were evicted: only the most recent ones remain.
    for i in 0..MAX_SERVERS_REQUIRING_HTTP11_ENTRIES {
        let server = origin("https", "foo.test", (i + 1) as u16);
        if i < 3 {
            expect_http11_not_required(&mut p, &server, &key1);
        } else {
            expect_http11_required(&mut p, &server, &key1);
        }
    }
}

#[test]
fn clear_requires_http11() {
    let features = partitioned_features();
    let mut p = new_impl(&features);
    let key1 = same_site_key("https://foo.test/");
    let key2 = same_site_key("https://bar.test/");
    let server1 = origin("https", "foo.test", 443);
    let server2 = origin("https", "bar.test", 443);
    let server2_wss = origin("wss", "bar.test", 443);

    p.set_http11_required(&server1, &key1);
    p.set_http11_required(&server1, &key2);
    p.set_http11_required(&server2_wss, &key1);
    expect_http11_required(&mut p, &server1, &key1);
    expect_http11_required(&mut p, &server1, &key2);
    expect_http11_required(&mut p, &server2, &key1);
    expect_http11_required(&mut p, &server2_wss, &key1);

    let ran = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = ran.clone();
    let callback = p
        .clear(Some(Box::new(move || flag.set(true))))
        .expect("the callback is returned");
    callback();
    assert!(ran.get());

    expect_http11_not_required(&mut p, &server1, &key1);
    expect_http11_not_required(&mut p, &server1, &key2);
    expect_http11_not_required(&mut p, &server2, &key1);
    expect_http11_not_required(&mut p, &server2_wss, &key1);

    p.set_http11_required(&server1, &key1);
    expect_http11_required(&mut p, &server1, &key1);
}

#[test]
fn try_quic_by_default() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let https_server1 = origin("https", "foo.test", 443);
    let https_server2 = origin("https", "bar.test", 8443);
    let http_server = origin("http", "foo.test", 80);

    assert!(!fx.impl_.try_quic_by_default_for_testing());
    assert!(fx.infos(&https_server1, &nak).is_empty());

    fx.impl_.set_try_quic_by_default(true);
    assert!(fx.impl_.try_quic_by_default_for_testing());
    let alt_svc1 = fx.infos(&https_server1, &nak);
    assert_eq!(1, alt_svc1.len());
    assert_eq!(NextProto::ProtoQUIC, alt_svc1[0].protocol());
    assert_eq!("foo.test", alt_svc1[0].alternative_service().host);
    assert_eq!(443, alt_svc1[0].alternative_service().port);
    assert_eq!(Time::MAX, alt_svc1[0].expiration());
    assert_eq!(
        &default_supported_quic_versions(),
        alt_svc1[0].advertised_versions()
    );

    let alt_svc2 = fx.infos(&https_server2, &nak);
    assert_eq!(1, alt_svc2.len());
    assert_eq!(NextProto::ProtoQUIC, alt_svc2[0].protocol());
    assert_eq!("bar.test", alt_svc2[0].alternative_service().host);
    assert_eq!(8443, alt_svc2[0].alternative_service().port);

    assert!(fx.infos(&http_server, &nak).is_empty());

    fx.mark_broken(&alt_svc1[0].alternative_service().clone(), &nak);
    assert!(fx.infos(&https_server1, &nak).is_empty());
    assert_eq!(1, fx.infos(&https_server2, &nak).len());

    fx.fast_forward_by(mins(5));
    assert_eq!(1, fx.infos(&https_server1, &nak).len());

    fx.mark_broken_until_default_network_changes(&alt_svc1[0].alternative_service().clone(), &nak);
    assert!(fx.infos(&https_server1, &nak).is_empty());

    fx.impl_
        .on_default_network_changed(&fx.features, fx.now_ticks);
    assert_eq!(1, fx.infos(&https_server1, &nak).len());

    fx.impl_.set_try_quic_by_default(false);
    assert!(!fx.impl_.try_quic_by_default_for_testing());
    assert!(fx.infos(&https_server1, &nak).is_empty());
}

#[test]
fn try_quic_by_default_with_network_isolation_key() {
    let features = partitioned_features();
    let mut p = new_impl(&features);
    let key1 = same_site_key("https://foo.test/");
    let key2 = same_site_key("https://bar.test/");
    let now = Time::default() + secs(12345);
    let now_ticks = TimeTicks::default();
    p.set_try_quic_by_default(true);
    let https_server = origin("https", "foo.test", 443);
    let alt_svc = p.get_alternative_service_infos(now, &https_server, &key1);
    assert_eq!(1, alt_svc.len());
    p.mark_alternative_service_broken(
        &features,
        now_ticks,
        &alt_svc[0].alternative_service().clone(),
        &key1,
    );
    assert!(p
        .get_alternative_service_infos(now, &https_server, &key1)
        .is_empty());
    assert_eq!(
        1,
        p.get_alternative_service_infos(now, &https_server, &key2)
            .len()
    );
}

#[test]
fn dynamic_wildcard_quic_hints() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let subdomain1 = origin("https", "mail.example.test", 443);
    let subdomain2 = origin("https", "docs.example.test", 443);
    let other_domain = origin("https", "notexample.test", 443);
    assert!(fx.infos(&subdomain1, &nak).is_empty());

    fx.impl_
        .set_known_quic_alternative_service(".example.test", 443, 443, true);
    let alt_svc1 = fx.infos(&subdomain1, &nak);
    assert_eq!(1, alt_svc1.len());
    assert_eq!(NextProto::ProtoQUIC, alt_svc1[0].protocol());
    assert_eq!("mail.example.test", alt_svc1[0].alternative_service().host);
    assert_eq!(443, alt_svc1[0].alternative_service().port);
    let alt_svc2 = fx.infos(&subdomain2, &nak);
    assert_eq!(1, alt_svc2.len());
    assert_eq!(NextProto::ProtoQUIC, alt_svc2[0].protocol());
    assert_eq!("docs.example.test", alt_svc2[0].alternative_service().host);
    assert!(fx.infos(&other_domain, &nak).is_empty());

    fx.mark_broken(&alt_svc1[0].alternative_service().clone(), &nak);
    assert!(fx.infos(&subdomain1, &nak).is_empty());
    assert_eq!(1, fx.infos(&subdomain2, &nak).len());
}

#[test]
fn nested_wildcard_quic_hints() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    fx.impl_
        .set_known_quic_alternative_service(".google.com", 443, 443, true);
    fx.impl_
        .set_known_quic_alternative_service(".subdomaina.google.com", 443, 8443, true);
    fx.impl_
        .set_known_quic_alternative_service(".subdomainb.google.com", 443, 9443, true);

    let specific_a = origin("https", "test.subdomaina.google.com", 443);
    let infos_a = fx.infos(&specific_a, &nak);
    assert_eq!(1, infos_a.len());
    assert_eq!(8443, infos_a[0].alternative_service().port);

    let specific_b = origin("https", "test.subdomainb.google.com", 443);
    let infos_b = fx.infos(&specific_b, &nak);
    assert_eq!(1, infos_b.len());
    assert_eq!(9443, infos_b[0].alternative_service().port);

    for host in [
        "api.google.com",
        "mail.google.com",
        "video.google.com",
        "zoo.google.com",
    ] {
        let infos = fx.infos(&origin("https", host, 443), &nak);
        assert_eq!(1, infos.len(), "{host}");
        assert_eq!(443, infos[0].alternative_service().port, "{host}");
    }

    let apex = origin("https", "subdomaina.google.com", 443);
    let apex_infos = fx.infos(&apex, &nak);
    assert_eq!(1, apex_infos.len());
    assert_eq!(443, apex_infos[0].alternative_service().port);

    let apex_server = origin("https", "google.com", 443);
    assert!(fx.infos(&apex_server, &nak).is_empty());
}

#[test]
fn try_quic_by_default_precedence() {
    let mut fx = Fixture::new();
    let nak = NetworkAnonymizationKey::default();
    let exact_server = origin("https", "exact.test", 443);
    let wildcard_subdomain = origin("https", "sub.wildcard.test", 443);
    let fallback_server = origin("https", "fallback.test", 443);

    fx.impl_.set_try_quic_by_default(true);
    fx.impl_
        .set_known_quic_alternative_service("exact.test", 443, 8443, false);
    fx.impl_
        .set_known_quic_alternative_service(".wildcard.test", 443, 9443, true);

    let exact_infos = fx.infos(&exact_server, &nak);
    assert_eq!(1, exact_infos.len());
    assert_eq!(8443, exact_infos[0].alternative_service().port);

    let wildcard_infos = fx.infos(&wildcard_subdomain, &nak);
    assert_eq!(1, wildcard_infos.len());
    assert_eq!(9443, wildcard_infos[0].alternative_service().port);

    let fallback_infos = fx.infos(&fallback_server, &nak);
    assert_eq!(1, fallback_infos.len());
    assert_eq!(443, fallback_infos[0].alternative_service().port);

    fx.mark_broken(&exact_infos[0].alternative_service().clone(), &nak);
    assert!(fx.infos(&exact_server, &nak).is_empty());

    let canonical_alt_svc = AlternativeService::new(NextProto::ProtoQUIC, "canonical.test", 443);
    let canonical_infos = vec![
        AlternativeServiceInfo::create_quic_alternative_service_info(
            canonical_alt_svc.clone(),
            fx.now + days(1),
            &default_supported_quic_versions(),
        ),
    ];
    let canonical_server = origin("https", "bar.c.youtube.com", 443);
    fx.impl_.set_alternative_services(
        fx.now_ticks,
        fx.now,
        &canonical_server,
        &nak,
        &canonical_infos,
    );
    let canonical_match_server = origin("https", "foo.c.youtube.com", 443);
    let match_infos = fx.infos(&canonical_match_server, &nak);
    assert_eq!(1, match_infos.len());
    assert_eq!(&canonical_alt_svc, match_infos[0].alternative_service());

    fx.mark_broken(&canonical_alt_svc, &nak);
    assert!(fx.infos(&canonical_match_server, &nak).is_empty());

    fx.now = fx.now + days(2);
    let canonical_expired = fx.infos(&canonical_match_server, &nak);
    assert_eq!(1, canonical_expired.len());
    assert_eq!(443, canonical_expired[0].alternative_service().port);

    let dynamic_server = origin("https", "dynamic.test", 443);
    let dynamic_infos = vec![
        AlternativeServiceInfo::create_quic_alternative_service_info(
            AlternativeService::new(NextProto::ProtoQUIC, "dynamic.test", 8443),
            fx.now + hours(1),
            &default_supported_quic_versions(),
        ),
    ];
    fx.impl_
        .set_alternative_services(fx.now_ticks, fx.now, &dynamic_server, &nak, &dynamic_infos);
    let pre_expire = fx.infos(&dynamic_server, &nak);
    assert_eq!(1, pre_expire.len());
    assert_eq!(8443, pre_expire[0].alternative_service().port);

    fx.now = fx.now + hours(2);
    let post_expire_1 = fx.infos(&dynamic_server, &nak);
    assert_eq!(1, post_expire_1.len());
    assert_eq!(443, post_expire_1[0].alternative_service().port);
    let post_expire_2 = fx.infos(&dynamic_server, &nak);
    assert_eq!(1, post_expire_2.len());
    assert_eq!(443, post_expire_2[0].alternative_service().port);
}

/// The local time of the tests: UTC, as the expected strings are written for
/// the same zone.
struct UtcLocal;

impl LocalExplode for UtcLocal {
    fn local_explode(&self, time: Time) -> Exploded {
        let secs = time.to_time_t();
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        // Civil-from-days (Howard Hinnant's algorithm).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Exploded {
            year: year as i32,
            month: month as i32,
            day_of_month: day as i32,
            hour: (rem / 3600) as i32,
            minute: ((rem % 3600) / 60) as i32,
            second: (rem % 60) as i32,
        }
    }
}

#[test]
fn get_alternative_service_info_as_value() {
    let mut fx = Fixture::new();
    // 2018-01-24 15:12:53 UTC.
    fx.now = Time::from_time_t(1_516_806_773);
    let now = fx.now;
    let now_ticks = fx.now_ticks;
    let nak = NetworkAnonymizationKey::default();

    let mut vector = vec![
        AlternativeServiceInfo::create_http2_alternative_service_info(
            AlternativeService::new(NextProto::ProtoHTTP2, "foo", 443),
            now + mins(1),
        ),
        AlternativeServiceInfo::create_quic_alternative_service_info(
            AlternativeService::new(NextProto::ProtoQUIC, "bar", 443),
            now + hours(1),
            &default_supported_quic_versions(),
        ),
        AlternativeServiceInfo::create_quic_alternative_service_info(
            AlternativeService::new(NextProto::ProtoQUIC, "baz", 443),
            now + hours(1),
            &default_supported_quic_versions(),
        ),
    ];
    fx.impl_.set_alternative_services(
        now_ticks,
        now,
        &origin("https", "youtube.com", 443),
        &nak,
        &vector,
    );
    fx.impl_.mark_alternative_service_broken(
        &fx.features,
        now_ticks,
        &AlternativeService::new(NextProto::ProtoQUIC, "bar", 443),
        &nak,
    );
    fx.impl_
        .mark_alternative_service_broken_until_default_network_changes(
            &fx.features,
            now_ticks,
            &AlternativeService::new(NextProto::ProtoQUIC, "baz", 443),
            &nak,
        );

    vector.clear();
    vector.push(
        AlternativeServiceInfo::create_http2_alternative_service_info(
            AlternativeService::new(NextProto::ProtoHTTP2, "foo2", 443),
            now + days(1),
        ),
    );
    fx.impl_.set_alternative_services(
        now_ticks,
        now,
        &origin("http", "test.com", 80),
        &nak,
        &vector,
    );

    let expected = concat!(
        "[",
        "{",
        "\"alternative_service\":",
        "[\"h2 foo2:443, expires 2018-01-25 15:12:53\"],",
        "\"network_anonymization_key\":\"null\",",
        "\"server\":\"http://test.com\"",
        "},",
        "{",
        "\"alternative_service\":",
        "[\"h2 foo:443, expires 2018-01-24 15:13:53\",",
        "\"quic bar:443, expires 2018-01-24 16:12:53",
        " (broken until 2018-01-24 15:17:53)\",",
        "\"quic baz:443, expires 2018-01-24 16:12:53",
        " (broken until 2018-01-24 15:17:53)\"],",
        "\"network_anonymization_key\":\"null\",",
        "\"server\":\"https://youtube.com\"",
        "}",
        "]"
    );
    let value = fx
        .impl_
        .get_alternative_service_info_as_value(now, now_ticks, &UtcLocal);
    assert_eq!(expected, value.to_json());
}
