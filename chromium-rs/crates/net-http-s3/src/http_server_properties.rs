// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_server_properties.h` and
//! `net/http/http_server_properties.cc`.
//!
//! Differences from the C++:
//! - `HttpServerPropertiesManager` is a trait ([`HttpServerPropertiesManager`])
//!   that the caller supplies. `HttpServerProperties::PrefDelegate` is a trait
//!   too. Both are kept as the C++ declares them.
//! - Clocks and timers: the C++ reads `clock_` and `tick_clock_`. Here `now`
//!   (`base::Time`) and `now_ticks` (`base::TimeTicks`) are parameters. The
//!   prefs timer is reported by [`HttpServerProperties::prefs_update_due`]; the
//!   owner calls [`HttpServerProperties::on_prefs_update_timer_fired`].
//! - Feature flags are read from the [`FeatureList`] passed in.
//! - The C++ uses `base::ScopedSingleThreadTaskRunner`/`PostTask` for
//!   `callback`s when there is no manager: the callback is returned to the
//!   caller, who runs it.
//! - `Delegate` for the broken alternative services: expirations are first
//!   collected, then the `OnExpireBrokenAlternativeService` logic runs. The
//!   result is the same, since that logic does not touch the broken list.
//! - `base::flat_map` is `BTreeMap`. `base::LRUCache` is the private
//!   `crate::lru_cache::LruCache`.
//! - The result of `DefaultSupportedQuicVersions()`, which is in `net-cert-s1`,
//!   is passed to [`HttpServerProperties::new`].
//! - `quic::QuicBandwidth` is not ported. [`QuicBandwidth`] is a small stand-in.
//! - The `DLOG` messages are not written.
//! - `Net.AlternateProtocolUsage` is recorded with
//!   [`AlternateProtocolUsage::MappingMissing`] from `net-http-s4`.

use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, List, Value};
use net_base_s1::ip_address::IPAddress;
use net_base_s1::url_util::{canonicalize_host, is_canonicalized_host_compliant, is_google_host};
use net_base_s3::features::{
    CONFIGURE_QUIC_HINTS, QUIC_HINT_HOST_PORT_PAIRS, WILDCARD_QUIC_HINT_HOST_PORT_PAIRS,
};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::privacy_mode::PrivacyMode;
use net_http_s4::alternate_protocol_usage::AlternateProtocolUsage;
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_config::SSLConfig;
use third_party_api::icu::Idna;
use third_party_api::quiche::{ParsedQuicVersionVector, QuicServerId};
use url_s1::url_canon::CanonHostInfo;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::alternative_service::{
    histogram_alternate_protocol_usage, is_valid_alternative_service_destination,
    is_valid_alternative_service_origin, AlternativeService, AlternativeServiceInfo,
    AlternativeServiceInfoVector, LocalExplode,
};
use crate::broken_alternative_services::{
    BrokenAlternativeService, BrokenAlternativeServiceList, BrokenAlternativeServices, Delegate,
    RecentlyBrokenAlternativeServices,
};
use crate::lru_cache::LruCache;

/// `kMaxRecentlyBrokenAlternativeServiceEntries`.
pub const MAX_RECENTLY_BROKEN_ALTERNATIVE_SERVICE_ENTRIES: i32 = 200;
/// `kDefaultMaxQuicServerEntries`.
pub const DEFAULT_MAX_QUIC_SERVER_ENTRIES: usize = 5;
/// `HttpServerProperties::kMaxServerInfoEntries`.
pub const MAX_SERVER_INFO_ENTRIES: usize = 500;
/// `HttpServerProperties::kMaxServersRequiringHttp11Entries`.
pub const MAX_SERVERS_REQUIRING_HTTP11_ENTRIES: usize = 100;
/// `kUpdatePrefsDelay`.
const UPDATE_PREFS_DELAY: TimeDelta = TimeDelta::from_secs(60);

/// The canonical suffixes of the `ServerInfo` canonical maps, in order.
const CANONICAL_SUFFIXES: [&str; 5] = [
    ".ggpht.com",
    ".c.youtube.com",
    ".googlevideo.com",
    ".googleusercontent.com",
    ".gvt1.com",
];

/// `quic::QuicBandwidth`, as far as this file uses it: bits per second. Quiche
/// is not in this tree, so this is a stand-in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuicBandwidth {
    bits_per_second: i64,
}

impl QuicBandwidth {
    /// `QuicBandwidth::Zero()`.
    pub const fn zero() -> Self {
        Self { bits_per_second: 0 }
    }

    /// `QuicBandwidth::FromBitsPerSecond()`.
    pub const fn from_bits_per_second(bits_per_second: i64) -> Self {
        Self { bits_per_second }
    }

    /// `ToBitsPerSecond()`.
    pub const fn to_bits_per_second(self) -> i64 {
        self.bits_per_second
    }
}

/// `net::SupportsQuic`: whether the server was used with QUIC, and its address.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SupportsQuic {
    pub used_quic: bool,
    pub address: String,
}

impl SupportsQuic {
    /// `SupportsQuic(used_quic, address)`.
    pub fn new(used_quic: bool, address: impl Into<String>) -> Self {
        Self {
            used_quic,
            address: address.into(),
        }
    }

    /// `Equals`.
    pub fn equals(&self, other: &SupportsQuic) -> bool {
        self == other
    }
}

/// `net::ServerNetworkStats`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerNetworkStats {
    pub srtt: TimeDelta,
    pub bandwidth_estimate: QuicBandwidth,
}

impl ServerNetworkStats {
    /// `ServerNetworkStats()`: the bandwidth estimate is zero.
    pub fn new() -> Self {
        Self {
            srtt: TimeDelta::default(),
            bandwidth_estimate: QuicBandwidth::zero(),
        }
    }
}

/// `HttpServerProperties::PrefDelegate`: where the properties are stored.
pub trait PrefDelegate {
    /// `GetServerProperties`.
    fn get_server_properties(&self) -> &Dict;

    /// `SetServerProperties`: the callback runs when the prefs are written.
    fn set_server_properties(&mut self, dict: Dict, callback: Option<Box<dyn FnOnce()>>);

    /// `WaitForPrefLoad`: the callback runs when the prefs are loaded.
    fn wait_for_pref_load(&mut self, pref_loaded_callback: Box<dyn FnOnce()>);
}

/// `HttpServerPropertiesManager`: loads and writes the properties in the prefs.
/// The C++ class is not ported. The owner supplies an implementation.
pub trait HttpServerPropertiesManager {
    /// `WriteToPrefs`. `canonical_suffix` is `GetCanonicalSuffix`.
    #[allow(clippy::too_many_arguments)]
    fn write_to_prefs(
        &mut self,
        server_info_map: &ServerInfoMap,
        canonical_suffix: &dyn Fn(&str) -> Option<String>,
        last_local_address_when_quic_worked: &IPAddress,
        quic_server_info_map: &QuicServerInfoMap,
        broken_alternative_service_list: &BrokenAlternativeServiceList,
        recently_broken_alternative_services: &RecentlyBrokenAlternativeServices,
        callback: Option<Box<dyn FnOnce()>>,
    );

    /// `set_max_server_configs_stored_in_properties`.
    fn set_max_server_configs_stored_in_properties(&mut self, max_server_configs: usize);
}

/// `HttpServerProperties::ServerInfo`: what is known about one server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerInfo {
    pub supports_spdy: Option<bool>,
    pub alternative_services: Option<AlternativeServiceInfoVector>,
    pub server_network_stats: Option<ServerNetworkStats>,
}

impl ServerInfo {
    /// `empty()`: nothing is known.
    pub fn empty(&self) -> bool {
        self.supports_spdy.is_none()
            && self.alternative_services.is_none()
            && self.server_network_stats.is_none()
    }
}

/// `ServerInfoMapKey`: a server and the network anonymization key it is for.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ServerInfoMapKey {
    pub server: SchemeHostPort,
    pub network_anonymization_key: NetworkAnonymizationKey,
}

impl ServerInfoMapKey {
    /// `ServerInfoMapKey(server, nak, use_network_anonymization_key)`. If
    /// `use_network_anonymization_key` is false, the key is empty.
    pub fn new(
        server: SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        use_network_anonymization_key: bool,
    ) -> Self {
        Self {
            server,
            network_anonymization_key: if use_network_anonymization_key {
                network_anonymization_key.clone()
            } else {
                NetworkAnonymizationKey::default()
            },
        }
    }
}

/// `ServerInfoMap`: a recency-ordered map of [`ServerInfoMapKey`] to
/// [`ServerInfo`], with at most [`MAX_SERVER_INFO_ENTRIES`] entries.
#[derive(Debug, Clone)]
pub struct ServerInfoMap(LruCache<ServerInfoMapKey, ServerInfo>);

impl Default for ServerInfoMap {
    fn default() -> Self {
        Self::new()
    }
}

impl std::ops::Deref for ServerInfoMap {
    type Target = LruCache<ServerInfoMapKey, ServerInfo>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for ServerInfoMap {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl ServerInfoMap {
    /// `ServerInfoMap()`.
    pub fn new() -> Self {
        Self(LruCache::new(Some(MAX_SERVER_INFO_ENTRIES)))
    }

    /// `GetOrPut(key)`: the entry, made the most recent. A new entry is added
    /// when there is none. `None` only if the map can hold no entry, which
    /// does not happen for the size used here.
    pub fn get_or_put(&mut self, key: ServerInfoMapKey) -> Option<&mut ServerInfo> {
        if self.0.get(&key).is_some() {
            return self.0.peek_mut(&key);
        }
        self.0.put(key.clone(), ServerInfo::default());
        self.0.peek_mut(&key)
    }

    /// `EraseIfEmpty(server_info_it)`: removes the entry if it has nothing in
    /// it. Returns true if it was removed.
    pub fn erase_if_empty(&mut self, key: &ServerInfoMapKey) -> bool {
        let empty = self.0.peek(key).is_some_and(ServerInfo::empty);
        if empty {
            self.0.erase(key);
        }
        empty
    }
}

/// `QuicServerInfoMapKey`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct QuicServerInfoMapKey {
    pub server_id: QuicServerId,
    pub privacy_mode: PrivacyMode,
    pub network_anonymization_key: NetworkAnonymizationKey,
}

impl QuicServerInfoMapKey {
    /// `QuicServerInfoMapKey(server_id, privacy_mode, nak,
    /// use_network_anonymization_key)`.
    pub fn new(
        server_id: QuicServerId,
        privacy_mode: PrivacyMode,
        network_anonymization_key: &NetworkAnonymizationKey,
        use_network_anonymization_key: bool,
    ) -> Self {
        Self {
            server_id,
            privacy_mode,
            network_anonymization_key: if use_network_anonymization_key {
                network_anonymization_key.clone()
            } else {
                NetworkAnonymizationKey::default()
            },
        }
    }
}

/// `HttpServerProperties::QuicServerInfoMap`.
pub type QuicServerInfoMap = LruCache<QuicServerInfoMapKey, String>;

/// `HttpServerProperties::WildcardAlternativeServiceKeyRef`: a borrowed host
/// suffix and a port. Ordered by the suffix, then the port.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct WildcardAlternativeServiceKeyRef<'a> {
    pub host_suffix: &'a str,
    pub port: u16,
}

/// `HttpServerProperties::WildcardAlternativeServiceKey`: an owned host suffix
/// and a port. Ordered by the suffix, then the port.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct WildcardAlternativeServiceKey {
    pub host_suffix: String,
    pub port: u16,
}

impl WildcardAlternativeServiceKey {
    /// `AsRef()`: the borrowed form of this key.
    pub fn as_ref(&self) -> WildcardAlternativeServiceKeyRef<'_> {
        WildcardAlternativeServiceKeyRef {
            host_suffix: &self.host_suffix,
            port: self.port,
        }
    }
}

/// `NormalizeSchemeHostPort`: `wss` becomes `https` and `ws` becomes `http`.
fn normalize_scheme_host_port(
    idna: &dyn Idna,
    scheme_host_port: &SchemeHostPort,
) -> SchemeHostPort {
    let scheme = scheme_host_port.scheme();
    if scheme == b"wss" {
        return SchemeHostPort::new(
            idna,
            b"https",
            scheme_host_port.host(),
            scheme_host_port.port(),
        );
    }
    if scheme == b"ws" {
        return SchemeHostPort::new(
            idna,
            b"http",
            scheme_host_port.host(),
            scheme_host_port.port(),
        );
    }
    scheme_host_port.clone()
}

/// `base::EndsWith(text, suffix, INSENSITIVE_ASCII)`.
fn ends_with_ignore_ascii_case(text: &str, suffix: &str) -> bool {
    text.len() >= suffix.len()
        && text.is_char_boundary(text.len() - suffix.len())
        && text[text.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

/// `base::SplitStringPiece(text, ",", KEEP_WHITESPACE, SPLIT_WANT_ALL)`. An
/// empty text gives no pieces.
fn split_comma_separated(text: &str) -> Vec<&str> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.split(',').collect()
    }
}

/// `net::HttpServerProperties`.
pub struct HttpServerProperties {
    idna: Box<dyn Idna>,
    /// The features, read by the port checks and the broken services.
    features: FeatureList,
    histograms: Histograms,
    use_network_anonymization_key: bool,
    is_initialized: bool,
    queue_write_on_load: bool,
    properties_manager: Option<Box<dyn HttpServerPropertiesManager>>,
    server_info_map: ServerInfoMap,
    servers_requiring_http_11: LruCache<ServerInfoMapKey, ()>,
    broken_alternative_services: BrokenAlternativeServices,
    last_local_address_when_quic_worked: IPAddress,
    known_alternative_service_map: BTreeMap<SchemeHostPort, AlternativeService>,
    wildcard_known_alternative_service_map:
        BTreeMap<WildcardAlternativeServiceKey, AlternativeService>,
    try_quic_by_default: bool,
    canonical_alt_svc_map: BTreeMap<ServerInfoMapKey, SchemeHostPort>,
    canonical_suffixes: Vec<String>,
    quic_server_info_map: QuicServerInfoMap,
    canonical_server_info_map: BTreeMap<QuicServerInfoMapKey, QuicServerId>,
    max_server_configs_stored_in_properties: usize,
    default_supported_quic_versions: ParsedQuicVersionVector,
    /// When the prefs write timer fires, if it is running.
    prefs_update_due: Option<TimeTicks>,
}

impl HttpServerProperties {
    /// `HttpServerProperties(pref_delegate, net_log, tick_clock, clock)`.
    ///
    /// The manager loads and writes the prefs; the C++ builds it from the pref
    /// delegate. Without a manager, the properties are initialized at once.
    /// The port checks of `net/base/port_util` read `features`, and `histograms`
    /// receives `Net.RestrictedPorts` and `Net.AlternateProtocolUsage`, and `default_supported_quic_versions` is
    /// the value of `DefaultSupportedQuicVersions()`.
    pub fn new(
        idna: Box<dyn Idna>,
        histograms: Histograms,
        features: &FeatureList,
        properties_manager: Option<Box<dyn HttpServerPropertiesManager>>,
        default_supported_quic_versions: ParsedQuicVersionVector,
    ) -> Self {
        let use_network_anonymization_key =
            NetworkAnonymizationKey::is_partitioning_enabled(features);
        let is_initialized = properties_manager.is_none();
        let mut this = Self {
            idna,
            features: features.clone(),
            histograms,
            use_network_anonymization_key,
            is_initialized,
            queue_write_on_load: false,
            properties_manager,
            server_info_map: ServerInfoMap::new(),
            servers_requiring_http_11: LruCache::new(Some(MAX_SERVERS_REQUIRING_HTTP11_ENTRIES)),
            broken_alternative_services: BrokenAlternativeServices::new(
                features,
                MAX_RECENTLY_BROKEN_ALTERNATIVE_SERVICE_ENTRIES,
            ),
            last_local_address_when_quic_worked: IPAddress::default(),
            known_alternative_service_map: BTreeMap::new(),
            wildcard_known_alternative_service_map: BTreeMap::new(),
            try_quic_by_default: false,
            canonical_alt_svc_map: BTreeMap::new(),
            canonical_suffixes: CANONICAL_SUFFIXES.iter().map(|s| s.to_string()).collect(),
            quic_server_info_map: LruCache::new(Some(DEFAULT_MAX_QUIC_SERVER_ENTRIES)),
            canonical_server_info_map: BTreeMap::new(),
            max_server_configs_stored_in_properties: DEFAULT_MAX_QUIC_SERVER_ENTRIES,
            default_supported_quic_versions,
            prefs_update_due: None,
        };
        this.maybe_process_quic_hints(features);
        this
    }

    /// The histograms that this writes to.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// `Clear(callback)`: forgets everything. Without a manager, `callback` is
    /// returned for the caller to run; the C++ posts it to the task runner.
    pub fn clear(&mut self, callback: Option<Box<dyn FnOnce()>>) -> Option<Box<dyn FnOnce()>> {
        self.server_info_map.0.clear();
        self.servers_requiring_http_11.clear();
        self.broken_alternative_services.clear();
        self.canonical_alt_svc_map.clear();
        self.last_local_address_when_quic_worked = IPAddress::default();
        self.quic_server_info_map.clear();
        self.canonical_server_info_map.clear();
        if self.properties_manager.is_some() {
            self.is_initialized = true;
            self.queue_write_on_load = false;
            self.prefs_update_due = None;
            self.write_properties(callback);
            None
        } else {
            callback
        }
    }

    /// `SupportsRequestPriority`: true if the server supports request
    /// priorities, by SPDY or by QUIC.
    pub fn supports_request_priority(
        &mut self,
        now: Time,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        if server.host().is_empty() {
            return false;
        }
        if is_http_or_https(server) && self.get_supports_spdy(server, network_anonymization_key) {
            return true;
        }
        self.get_alternative_service_infos(now, server, network_anonymization_key)
            .iter()
            .any(|info| info.protocol() == NextProto::ProtoQUIC)
    }

    /// `GetSupportsSpdy`.
    ///
    /// # Panics
    ///
    /// Panics if the scheme is not http or https, as the C++ `CHECK` does.
    /// This includes an invalid `server`, whose scheme is empty.
    pub fn get_supports_spdy(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        assert!(is_http_or_https(server), "GetSupportsSpdy: wrong scheme");
        if server.host().is_empty() {
            return false;
        }
        let key = self.create_server_info_key(server, network_anonymization_key);
        self.server_info_map
            .0
            .get(&key)
            .is_some_and(|info| info.supports_spdy.unwrap_or(false))
    }

    /// `SetSupportsSpdy`.
    ///
    /// # Panics
    ///
    /// Panics if the scheme is not http or https, as the C++ `CHECK` does.
    pub fn set_supports_spdy(
        &mut self,
        now_ticks: TimeTicks,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        supports_spdy: bool,
    ) {
        assert!(is_http_or_https(server), "SetSupportsSpdy: wrong scheme");
        if server.host().is_empty() {
            return;
        }
        let key = self.create_server_info_key(server, network_anonymization_key);
        let Some(info) = self.server_info_map.get_or_put(key) else {
            return;
        };
        let queue_write = info.supports_spdy.unwrap_or(false) != supports_spdy;
        info.supports_spdy = Some(supports_spdy);
        if queue_write {
            self.maybe_queue_write_properties(now_ticks);
        }
    }

    /// `RequiresHTTP11`.
    pub fn requires_http11(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        if self.servers_requiring_http_11.is_empty() {
            return false;
        }
        let normalized = normalize_scheme_host_port(&*self.idna, server);
        self.requires_http11_internal(normalized, network_anonymization_key)
    }

    /// `SetHTTP11Required`.
    pub fn set_http11_required(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let normalized = normalize_scheme_host_port(&*self.idna, server);
        self.set_http11_required_internal(normalized, network_anonymization_key);
    }

    /// `MaybeForceHTTP11`: if HTTP/1.1 is required, only HTTP/1.1 is offered.
    pub fn maybe_force_http11(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        ssl_config: &mut SSLConfig,
    ) {
        if self.requires_http11(server, network_anonymization_key) {
            ssl_config.alpn_protos.clear();
            ssl_config.alpn_protos.push(NextProto::ProtoHTTP11);
        }
    }

    /// `GetAlternativeServiceInfos`. `now` is `clock_->Now()`.
    pub fn get_alternative_service_infos(
        &mut self,
        now: Time,
        origin: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> AlternativeServiceInfoVector {
        let normalized = normalize_scheme_host_port(&*self.idna, origin);
        self.get_alternative_service_infos_internal(now, &normalized, network_anonymization_key)
    }

    /// `SetHttp2AlternativeService`.
    #[allow(clippy::too_many_arguments)]
    pub fn set_http2_alternative_service(
        &mut self,
        now_ticks: TimeTicks,
        now: Time,
        origin: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        alternative_service: AlternativeService,
        expiration: Time,
    ) {
        let info = AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service,
            expiration,
        );
        self.set_alternative_services(
            now_ticks,
            now,
            origin,
            network_anonymization_key,
            &vec![info],
        );
    }

    /// `SetQuicAlternativeService`.
    #[allow(clippy::too_many_arguments)]
    pub fn set_quic_alternative_service(
        &mut self,
        now_ticks: TimeTicks,
        now: Time,
        origin: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        alternative_service: AlternativeService,
        expiration: Time,
        advertised_versions: &ParsedQuicVersionVector,
    ) {
        let info = AlternativeServiceInfo::create_quic_alternative_service_info(
            alternative_service,
            expiration,
            advertised_versions,
        );
        self.set_alternative_services(
            now_ticks,
            now,
            origin,
            network_anonymization_key,
            &vec![info],
        );
    }

    /// `SetAlternativeServices`.
    pub fn set_alternative_services(
        &mut self,
        now_ticks: TimeTicks,
        now: Time,
        origin: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        alternative_service_info_vector: &AlternativeServiceInfoVector,
    ) {
        let normalized = normalize_scheme_host_port(&*self.idna, origin);
        self.set_alternative_services_internal(
            now_ticks,
            now,
            &normalized,
            network_anonymization_key,
            alternative_service_info_vector,
        );
    }

    /// `MaybeProcessQuicHints`: adds the QUIC hints of the feature parameters,
    /// if `ConfigureQuicHints` is on.
    pub fn maybe_process_quic_hints(&mut self, features: &FeatureList) {
        if !features.is_enabled(&CONFIGURE_QUIC_HINTS) {
            return;
        }
        let comma_separated = QUIC_HINT_HOST_PORT_PAIRS.get_string(features);
        let split = split_comma_separated(&comma_separated);
        if !split.is_empty() && split.len().is_multiple_of(3) {
            for triple in split.chunks_exact(3) {
                self.validate_and_maybe_add_quic_hint(triple[0], triple[1], triple[2], false);
            }
        }
        let wildcards = WILDCARD_QUIC_HINT_HOST_PORT_PAIRS.get_string(features);
        let wildcards_split = split_comma_separated(&wildcards);
        if !wildcards_split.is_empty() && wildcards_split.len().is_multiple_of(3) {
            for triple in wildcards_split.chunks_exact(3) {
                self.validate_and_maybe_add_quic_hint(triple[0], triple[1], triple[2], true);
            }
        }
    }

    /// `ValidateAndMaybeAddQuicHint`.
    pub fn validate_and_maybe_add_quic_hint(
        &mut self,
        host: &str,
        port_string: &str,
        alternate_port_string: &str,
        is_suffix: bool,
    ) {
        let mut host_info = CanonHostInfo::default();
        let canon_host = canonicalize_host(&*self.idna, host, &mut host_info);
        if is_suffix {
            if !canon_host.starts_with('.') {
                return;
            }
        } else if !host_info.is_ip_address() && !is_canonicalized_host_compliant(&canon_host) {
            return;
        }
        let Some(port) = parse_c_int(port_string) else {
            return;
        };
        if port <= 0 || port > i32::from(u16::MAX) {
            return;
        }
        let Some(alternate_port) = parse_c_int(alternate_port_string) else {
            return;
        };
        if alternate_port <= 0 || alternate_port > i32::from(u16::MAX) {
            return;
        }
        self.set_known_quic_alternative_service(&canon_host, port, alternate_port, is_suffix);
    }

    /// `SetKnownQuicAlternativeService`. The ports are narrowed to `uint16_t`,
    /// as in C++.
    pub fn set_known_quic_alternative_service(
        &mut self,
        canon_host: &str,
        port: i32,
        alternate_port: i32,
        is_suffix: bool,
    ) {
        let alternate_port = alternate_port as u16;
        let alternative_service =
            AlternativeService::new(NextProto::ProtoQUIC, canon_host, alternate_port);
        if !is_suffix {
            let quic_server =
                SchemeHostPort::new(&*self.idna, b"https", canon_host.as_bytes(), port as u16);
            self.known_alternative_service_map
                .insert(quic_server, alternative_service);
            return;
        }
        let key = WildcardAlternativeServiceKey {
            host_suffix: canon_host.to_string(),
            port: port as u16,
        };
        self.wildcard_known_alternative_service_map
            .insert(key, alternative_service);
    }

    /// `SetTryQuicByDefault`.
    pub fn set_try_quic_by_default(&mut self, enable: bool) {
        self.try_quic_by_default = enable;
    }

    /// `MarkAlternativeServiceBroken`.
    pub fn mark_alternative_service_broken(
        &mut self,
        features: &FeatureList,
        now_ticks: TimeTicks,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let broken = self.broken_service(alternative_service, network_anonymization_key);
        self.broken_alternative_services
            .mark_broken(features, now_ticks, &broken);
        self.maybe_queue_write_properties(now_ticks);
    }

    /// `MarkAlternativeServiceBrokenUntilDefaultNetworkChanges`.
    pub fn mark_alternative_service_broken_until_default_network_changes(
        &mut self,
        features: &FeatureList,
        now_ticks: TimeTicks,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let broken = self.broken_service(alternative_service, network_anonymization_key);
        self.broken_alternative_services
            .mark_broken_until_default_network_changes(features, now_ticks, &broken);
        self.maybe_queue_write_properties(now_ticks);
    }

    /// `MarkAlternativeServiceRecentlyBroken`.
    pub fn mark_alternative_service_recently_broken(
        &mut self,
        now_ticks: TimeTicks,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let broken = self.broken_service(alternative_service, network_anonymization_key);
        self.broken_alternative_services
            .mark_recently_broken(&broken);
        self.maybe_queue_write_properties(now_ticks);
    }

    /// `IsAlternativeServiceBroken`.
    pub fn is_alternative_service_broken(
        &self,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        let broken = self.broken_service(alternative_service, network_anonymization_key);
        self.broken_alternative_services.is_broken(&broken)
    }

    /// `WasAlternativeServiceRecentlyBroken`.
    pub fn was_alternative_service_recently_broken(
        &mut self,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        let broken = self.broken_service(alternative_service, network_anonymization_key);
        self.broken_alternative_services
            .was_recently_broken(&broken)
    }

    /// `ConfirmAlternativeService`.
    pub fn confirm_alternative_service(
        &mut self,
        now_ticks: TimeTicks,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let old_value =
            self.is_alternative_service_broken(alternative_service, network_anonymization_key);
        let broken = self.broken_service(alternative_service, network_anonymization_key);
        self.broken_alternative_services.confirm(&broken);
        let new_value =
            self.is_alternative_service_broken(alternative_service, network_anonymization_key);
        if old_value != new_value {
            self.maybe_queue_write_properties(now_ticks);
        }
    }

    /// `OnDefaultNetworkChanged`.
    pub fn on_default_network_changed(&mut self, features: &FeatureList, now_ticks: TimeTicks) {
        self.broken_alternative_services
            .on_default_network_changed(features);
        self.maybe_queue_write_properties(now_ticks);
    }

    /// `GetAlternativeServiceInfoAsValue`: a list with one dictionary per
    /// server that has alternative services. `now` is `clock_->Now()`,
    /// `now_ticks` is `tick_clock_->NowTicks()`, and `local` gives the local
    /// time of a time.
    pub fn get_alternative_service_info_as_value(
        &self,
        now: Time,
        now_ticks: TimeTicks,
        local: &dyn LocalExplode,
    ) -> Value {
        let mut dict_list: List = Vec::new();
        for (key, info) in self.server_info_map.0.iter() {
            let Some(alternative_services) = info.alternative_services.as_ref() else {
                continue;
            };
            let mut alternative_service_list: List = Vec::new();
            for alternative_service_info in alternative_services {
                let mut text = alternative_service_info.to_string_with_local_time(local);
                let mut alternative_service =
                    alternative_service_info.alternative_service().clone();
                if alternative_service.host.is_empty() {
                    alternative_service.host = host_str(&key.server);
                }
                let broken = BrokenAlternativeService::new(
                    alternative_service,
                    key.network_anonymization_key.clone(),
                    self.use_network_anonymization_key,
                );
                if let Some(brokenness_expiration_ticks) = self
                    .broken_alternative_services
                    .brokenness_expiration(&broken)
                {
                    let brokenness_expiration = now + (brokenness_expiration_ticks - now_ticks);
                    let e = local.local_explode(brokenness_expiration);
                    // The C++ format "%0d" is "%d": there is no padding.
                    text.push_str(&format!(
                        " (broken until {:04}-{:02}-{:02} {}:{}:{})",
                        e.year, e.month, e.day_of_month, e.hour, e.minute, e.second
                    ));
                }
                alternative_service_list.push(Value::String(text));
            }
            if alternative_service_list.is_empty() {
                continue;
            }
            let mut dict: Dict = Dict::new();
            dict.insert(
                "server".to_string(),
                Value::String(serialize_str(&key.server)),
            );
            dict.insert(
                "network_anonymization_key".to_string(),
                Value::String(key.network_anonymization_key.to_debug_string()),
            );
            dict.insert(
                "alternative_service".to_string(),
                Value::List(alternative_service_list),
            );
            dict_list.push(Value::Dict(dict));
        }
        Value::List(dict_list)
    }

    /// `WasLastLocalAddressWhenQuicWorked`.
    pub fn was_last_local_address_when_quic_worked(&self, local_address: &IPAddress) -> bool {
        !self.last_local_address_when_quic_worked.empty()
            && self.last_local_address_when_quic_worked == *local_address
    }

    /// `HasLastLocalAddressWhenQuicWorked`.
    pub fn has_last_local_address_when_quic_worked(&self) -> bool {
        !self.last_local_address_when_quic_worked.empty()
    }

    /// `SetLastLocalAddressWhenQuicWorked`. The C++ DCHECKs that the address is
    /// not empty.
    pub fn set_last_local_address_when_quic_worked(
        &mut self,
        now_ticks: TimeTicks,
        last_local_address_when_quic_worked: IPAddress,
    ) {
        if self.last_local_address_when_quic_worked == last_local_address_when_quic_worked {
            return;
        }
        self.last_local_address_when_quic_worked = last_local_address_when_quic_worked;
        self.maybe_queue_write_properties(now_ticks);
    }

    /// `ClearLastLocalAddressWhenQuicWorked`.
    pub fn clear_last_local_address_when_quic_worked(&mut self, now_ticks: TimeTicks) {
        if self.last_local_address_when_quic_worked.empty() {
            return;
        }
        self.last_local_address_when_quic_worked = IPAddress::default();
        self.maybe_queue_write_properties(now_ticks);
    }

    /// `SetServerNetworkStats`.
    pub fn set_server_network_stats(
        &mut self,
        now_ticks: TimeTicks,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        stats: ServerNetworkStats,
    ) {
        let normalized = normalize_scheme_host_port(&*self.idna, server);
        self.set_server_network_stats_internal(
            now_ticks,
            &normalized,
            network_anonymization_key,
            stats,
        );
    }

    /// `ClearServerNetworkStats`.
    pub fn clear_server_network_stats(
        &mut self,
        now_ticks: TimeTicks,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let normalized = normalize_scheme_host_port(&*self.idna, server);
        self.clear_server_network_stats_internal(now_ticks, &normalized, network_anonymization_key);
    }

    /// `GetServerNetworkStats`.
    pub fn get_server_network_stats(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> Option<&ServerNetworkStats> {
        let normalized = normalize_scheme_host_port(&*self.idna, server);
        let key = self.create_server_info_key(&normalized, network_anonymization_key);
        self.server_info_map
            .0
            .get(&key)
            .and_then(|info| info.server_network_stats.as_ref())
    }

    /// `SetQuicServerInfo`.
    pub fn set_quic_server_info(
        &mut self,
        now_ticks: TimeTicks,
        server_id: &QuicServerId,
        privacy_mode: PrivacyMode,
        network_anonymization_key: &NetworkAnonymizationKey,
        server_info: &str,
    ) {
        let key =
            self.create_quic_server_info_key(server_id, privacy_mode, network_anonymization_key);
        let changed = match self.quic_server_info_map.peek(&key) {
            None => true,
            Some(existing) => existing != server_info,
        };
        self.quic_server_info_map
            .put(key.clone(), server_info.to_string());
        self.update_canonical_server_info_map(&key);
        if changed {
            self.maybe_queue_write_properties(now_ticks);
        }
    }

    /// `GetQuicServerInfo`. When this server has no entry, the entry of its
    /// canonical host is used.
    pub fn get_quic_server_info(
        &mut self,
        server_id: &QuicServerId,
        privacy_mode: PrivacyMode,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> Option<&String> {
        let key =
            self.create_quic_server_info_key(server_id, privacy_mode, network_anonymization_key);
        if self.quic_server_info_map.get(&key).is_some() {
            self.update_canonical_server_info_map(&key);
            return self.quic_server_info_map.peek(&key);
        }
        let canonical_server_id = self.get_canonical_server_info_host(&key)?;
        let canonical_key = self.create_quic_server_info_key(
            &canonical_server_id,
            privacy_mode,
            network_anonymization_key,
        );
        self.quic_server_info_map.peek(&canonical_key)
    }

    /// `quic_server_info_map()`.
    pub fn quic_server_info_map(&self) -> &QuicServerInfoMap {
        &self.quic_server_info_map
    }

    /// `max_server_configs_stored_in_properties()`.
    pub fn max_server_configs_stored_in_properties(&self) -> usize {
        self.max_server_configs_stored_in_properties
    }

    /// `SetMaxServerConfigsStoredInProperties`.
    pub fn set_max_server_configs_stored_in_properties(
        &mut self,
        max_server_configs_stored_in_properties: usize,
    ) {
        if self.max_server_configs_stored_in_properties == max_server_configs_stored_in_properties {
            return;
        }
        self.max_server_configs_stored_in_properties = max_server_configs_stored_in_properties;
        self.quic_server_info_map
            .shrink_to_size(self.max_server_configs_stored_in_properties);
        let mut temp_map: QuicServerInfoMap =
            LruCache::new(Some(self.max_server_configs_stored_in_properties));
        self.canonical_server_info_map = BTreeMap::new();
        // The C++ walks the map from the least recent entry.
        let entries: Vec<(QuicServerInfoMapKey, String)> = self
            .quic_server_info_map
            .iter_back_to_front()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (key, server_info) in entries {
            temp_map.put(key.clone(), server_info);
            self.update_canonical_server_info_map(&key);
        }
        self.quic_server_info_map.swap(&mut temp_map);
        if let Some(manager) = self.properties_manager.as_mut() {
            manager.set_max_server_configs_stored_in_properties(
                max_server_configs_stored_in_properties,
            );
        }
    }

    /// `SetBrokenAlternativeServicesDelayParams`.
    pub fn set_broken_alternative_services_delay_params(
        &mut self,
        features: &FeatureList,
        initial_delay: Option<TimeDelta>,
        exponential_backoff_on_initial_delay: Option<bool>,
    ) {
        self.broken_alternative_services.set_delay_params(
            features,
            initial_delay,
            exponential_backoff_on_initial_delay,
        );
    }

    /// `IsInitialized`.
    pub fn is_initialized(&self) -> bool {
        self.is_initialized
    }

    /// `GetUpdatePrefsDelayForTesting`.
    pub fn get_update_prefs_delay_for_testing() -> TimeDelta {
        UPDATE_PREFS_DELAY
    }

    /// The time at which the expiration timer of the broken alternative
    /// services fires, if it is running. The owner must call
    /// [`Self::fire_broken_alternative_services_timer`] at that time.
    pub fn broken_alternative_services_expiration_timer_due(&self) -> Option<TimeTicks> {
        self.broken_alternative_services.expiration_timer_due()
    }

    /// Test hook of `HttpServerPropertiesPeer::AddBrokenAlternativeServiceWithExpirationTime`.
    pub fn add_broken_alternative_service_with_expiration_time_for_testing(
        &mut self,
        alternative_service: &AlternativeService,
        when: TimeTicks,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let broken = BrokenAlternativeService::new(
            alternative_service.clone(),
            network_anonymization_key.clone(),
            true,
        );
        self.broken_alternative_services
            .add_broken_alternative_service_with_expiration_time_for_testing(&broken, when);
    }

    /// Fires the expiration timer of the broken alternative services at
    /// `now_ticks`, as the timer task does in C++. The owner calls it at the
    /// time that [`Self::broken_alternative_services_expiration_timer_due`]
    /// gives, because this crate has no timers.
    pub fn fire_broken_alternative_services_timer(&mut self, now_ticks: TimeTicks) {
        let mut expired = ExpiredCollector::default();
        self.broken_alternative_services
            .on_expiration_timer_fired(now_ticks, &mut expired);
        for (alternative_service, network_anonymization_key) in expired.0 {
            self.on_expire_broken_alternative_service(
                &alternative_service,
                &network_anonymization_key,
            );
        }
    }

    /// The time when the prefs write timer fires, if it is running.
    pub fn prefs_update_due(&self) -> Option<TimeTicks> {
        self.prefs_update_due
    }

    /// The prefs write timer fired: the properties are written.
    pub fn on_prefs_update_timer_fired(&mut self) {
        self.prefs_update_due = None;
        self.write_properties(None);
    }

    /// `OnServerInfoLoadedForTesting`.
    pub fn on_server_info_loaded_for_testing(&mut self, server_info_map: ServerInfoMap) {
        self.on_server_info_loaded(server_info_map);
    }

    /// `OnLastLocalAddressWhenQuicWorkedForTesting`.
    pub fn on_last_local_address_when_quic_worked_for_testing(
        &mut self,
        last_local_address_when_quic_worked: IPAddress,
    ) {
        self.on_last_local_address_when_quic_worked_loaded(last_local_address_when_quic_worked);
    }

    /// `OnQuicServerInfoMapLoadedForTesting`.
    pub fn on_quic_server_info_map_loaded_for_testing(
        &mut self,
        quic_server_info_map: QuicServerInfoMap,
    ) {
        self.on_quic_server_info_map_loaded(quic_server_info_map);
    }

    /// `OnBrokenAndRecentlyBrokenAlternativeServicesLoadedForTesting`.
    pub fn on_broken_and_recently_broken_alternative_services_loaded_for_testing(
        &mut self,
        now_ticks: TimeTicks,
        broken_alternative_service_list: BrokenAlternativeServiceList,
        recently_broken_alternative_services: RecentlyBrokenAlternativeServices,
    ) {
        self.on_broken_and_recently_broken_alternative_services_loaded(
            now_ticks,
            broken_alternative_service_list,
            recently_broken_alternative_services,
        );
    }

    /// `GetCanonicalSuffixForTesting`.
    pub fn get_canonical_suffix_for_testing(&self, host: &str) -> Option<String> {
        self.get_canonical_suffix(host)
    }

    /// `FlushWritePropertiesForTesting`. Without a manager nothing happens, and
    /// the callback is dropped, as in C++.
    pub fn flush_write_properties_for_testing(&mut self, callback: Option<Box<dyn FnOnce()>>) {
        if self.properties_manager.is_none() {
            return;
        }
        self.is_initialized = true;
        self.prefs_update_due = None;
        self.write_properties(callback);
    }

    /// `server_info_map_for_testing()`.
    pub fn server_info_map_for_testing(&self) -> &ServerInfoMap {
        &self.server_info_map
    }

    /// `broken_alternative_services_for_testing()`.
    pub fn broken_alternative_services_for_testing(&self) -> &BrokenAlternativeServices {
        &self.broken_alternative_services
    }

    /// `quic_server_info_map_for_testing()`.
    pub fn quic_server_info_map_for_testing(&self) -> &QuicServerInfoMap {
        &self.quic_server_info_map
    }

    /// `properties_manager_for_testing()`.
    pub fn properties_manager_for_testing(
        &mut self,
    ) -> Option<&mut (dyn HttpServerPropertiesManager + 'static)> {
        self.properties_manager.as_deref_mut()
    }

    /// `try_quic_by_default_for_testing()`.
    pub fn try_quic_by_default_for_testing(&self) -> bool {
        self.try_quic_by_default
    }

    /// `RequiresHTTP11Internal`. `server` is already normalized.
    fn requires_http11_internal(
        &mut self,
        server: SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        if server.host().is_empty() {
            return false;
        }
        let key = self.create_server_info_key(&server, network_anonymization_key);
        self.servers_requiring_http_11.get(&key).is_some()
    }

    /// `SetHTTP11RequiredInternal`. `server` is already normalized.
    fn set_http11_required_internal(
        &mut self,
        server: SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        if server.host().is_empty() {
            return;
        }
        let key = self.create_server_info_key(&server, network_anonymization_key);
        self.servers_requiring_http_11.put(key, ());
    }

    /// `GetAlternativeServiceInfosInternal`. `origin` is already normalized.
    fn get_alternative_service_infos_internal(
        &mut self,
        now: Time,
        origin: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> AlternativeServiceInfoVector {
        let mut valid: AlternativeServiceInfoVector = Vec::new();
        let key = self.create_server_info_key(origin, network_anonymization_key);
        let services = self
            .server_info_map
            .0
            .get(&key)
            .and_then(|info| info.alternative_services.clone());
        if let Some(mut services) = services {
            let host_port_pair = origin_host_port(origin);
            let origin_host = host_str(origin);
            services.retain(|it| it.expiration() >= now);
            for it in &services {
                let mut alternative_service = it.alternative_service().clone();
                if alternative_service.host.is_empty() {
                    alternative_service.host = origin_host.clone();
                }
                if host_port_pair == alternative_service.get_host_port_pair()
                    && alternative_service.protocol == NextProto::ProtoHTTP2
                {
                    continue;
                }
                push_info(&mut valid, alternative_service, it);
            }
            if services.is_empty() {
                self.clear_alternative_services_and_erase(&key);
            } else {
                if let Some(info) = self.server_info_map.0.peek_mut(&key) {
                    info.alternative_services = Some(services);
                }
                return valid;
            }
        }

        if let Some(known) = self.get_known_alt_svc_host(origin) {
            let mut known = known;
            known.host = host_str(origin);
            if known.protocol == NextProto::ProtoQUIC
                && !self.is_alternative_service_broken(&known, network_anonymization_key)
            {
                valid.push(
                    AlternativeServiceInfo::create_quic_alternative_service_info(
                        known,
                        Time::MAX,
                        &self.default_supported_quic_versions,
                    ),
                );
            }
            return valid;
        }

        if let Some((_, canonical_server)) =
            self.get_canonical_alt_svc_host(origin, network_anonymization_key)
        {
            let canonical_key =
                self.create_server_info_key(&canonical_server, network_anonymization_key);
            let services = self
                .server_info_map
                .0
                .get(&canonical_key)
                .and_then(|info| info.alternative_services.clone());
            if let Some(mut services) = services {
                let canonical_host = host_str(&canonical_server);
                let origin_host = host_str(origin);
                services.retain(|it| it.expiration() >= now);
                for it in &services {
                    let mut alternative_service = it.alternative_service().clone();
                    if alternative_service.host.is_empty() {
                        alternative_service.host = canonical_host.clone();
                        if self.is_alternative_service_broken(
                            &alternative_service,
                            network_anonymization_key,
                        ) {
                            continue;
                        }
                        alternative_service.host = origin_host.clone();
                    } else if self.is_alternative_service_broken(
                        &alternative_service,
                        network_anonymization_key,
                    ) {
                        continue;
                    }
                    push_info(&mut valid, alternative_service, it);
                }
                if services.is_empty() {
                    self.clear_alternative_services_and_erase(&canonical_key);
                } else {
                    if let Some(info) = self.server_info_map.0.peek_mut(&canonical_key) {
                        info.alternative_services = Some(services);
                    }
                    return valid;
                }
            }
        }

        if self.try_quic_by_default
            && origin.scheme() == b"https"
            && origin.port() != 0
            && !origin.host().is_empty()
        {
            let default_alternative_service =
                AlternativeService::new(NextProto::ProtoQUIC, host_str(origin), origin.port());
            if !self.is_alternative_service_broken(
                &default_alternative_service,
                network_anonymization_key,
            ) {
                valid.push(
                    AlternativeServiceInfo::create_quic_alternative_service_info(
                        default_alternative_service,
                        Time::MAX,
                        &self.default_supported_quic_versions,
                    ),
                );
            }
        }
        valid
    }

    /// The `reset` of `alternative_services` followed by `EraseIfEmpty`, as the
    /// C++ does for an emptied list.
    fn clear_alternative_services_and_erase(&mut self, key: &ServerInfoMapKey) {
        if let Some(info) = self.server_info_map.0.peek_mut(key) {
            info.alternative_services = None;
        }
        self.server_info_map.erase_if_empty(key);
    }

    /// `SetAlternativeServicesInternal`. `origin` is already normalized.
    fn set_alternative_services_internal(
        &mut self,
        now_ticks: TimeTicks,
        now: Time,
        origin: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        alternative_service_info_vector: &AlternativeServiceInfoVector,
    ) {
        if !is_valid_alternative_service_origin(
            &*self.idna,
            &self.features,
            &self.histograms,
            origin,
        ) {
            return;
        }
        let valid: AlternativeServiceInfoVector = alternative_service_info_vector
            .iter()
            .filter(|info| {
                is_valid_alternative_service_destination(
                    &*self.idna,
                    &self.features,
                    &self.histograms,
                    info.alternative_service(),
                )
            })
            .cloned()
            .collect();
        let key = self.create_server_info_key(origin, network_anonymization_key);
        if valid.is_empty() {
            self.remove_alt_svc_canonical_host(origin, network_anonymization_key);
            let has_services = self
                .server_info_map
                .0
                .peek(&key)
                .is_some_and(|info| info.alternative_services.is_some());
            if !has_services {
                return;
            }
            self.clear_alternative_services_and_erase(&key);
            self.maybe_queue_write_properties(now_ticks);
            return;
        }

        // The entry is created if it is not there, as `GetOrPut` does.
        let mut need_update_pref = true;
        if let Some(existing) = self.server_info_map.get_or_put(key.clone()) {
            if let Some(old_services) = existing.alternative_services.as_ref() {
                if old_services.len() == valid.len() {
                    need_update_pref = false;
                    for (old, new) in old_services.iter().zip(valid.iter()) {
                        if old.alternative_service() != new.alternative_service() {
                            need_update_pref = true;
                            break;
                        }
                        let old_time = old.expiration() - now;
                        let new_time = new.expiration() - now;
                        if new_time > old_time.mul(2) || new_time.mul(2) < old_time {
                            need_update_pref = true;
                            break;
                        }
                        if old.advertised_versions() != new.advertised_versions() {
                            need_update_pref = true;
                            break;
                        }
                    }
                }
            }
        }

        let previously_no_alternative_services = self
            .get_iterator_with_alternative_service_info(origin, network_anonymization_key)
            .is_none();
        if let Some(info) = self.server_info_map.0.peek_mut(&key) {
            info.alternative_services = Some(valid);
        }
        if previously_no_alternative_services
            && !self
                .get_alternative_service_infos(now, origin, network_anonymization_key)
                .is_empty()
        {
            histogram_alternate_protocol_usage(
                &self.histograms,
                AlternateProtocolUsage::MappingMissing as i64,
                is_google_host(&host_str(origin)),
            );
        }

        if origin.scheme() == b"https" {
            if let Some(canonical_suffix) = self.get_canonical_suffix(&host_str(origin)) {
                let canonical_server = SchemeHostPort::new(
                    &*self.idna,
                    b"https",
                    canonical_suffix.as_bytes(),
                    origin.port(),
                );
                let canonical_key =
                    self.create_server_info_key(&canonical_server, network_anonymization_key);
                self.canonical_alt_svc_map
                    .insert(canonical_key, origin.clone());
            }
        }
        if need_update_pref {
            self.maybe_queue_write_properties(now_ticks);
        }
    }

    /// `SetServerNetworkStatsInternal`. `server` is already normalized.
    fn set_server_network_stats_internal(
        &mut self,
        now_ticks: TimeTicks,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        stats: ServerNetworkStats,
    ) {
        let key = self.create_server_info_key(server, network_anonymization_key);
        let Some(info) = self.server_info_map.get_or_put(key) else {
            return;
        };
        let changed = match info.server_network_stats.as_ref() {
            None => true,
            Some(existing) => *existing != stats,
        };
        if changed {
            info.server_network_stats = Some(stats);
            self.maybe_queue_write_properties(now_ticks);
        }
    }

    /// `ClearServerNetworkStatsInternal`. `server` is already normalized.
    fn clear_server_network_stats_internal(
        &mut self,
        now_ticks: TimeTicks,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let key = self.create_server_info_key(server, network_anonymization_key);
        let has_stats = self
            .server_info_map
            .0
            .peek(&key)
            .is_some_and(|info| info.server_network_stats.is_some());
        if !has_stats {
            return;
        }
        if let Some(info) = self.server_info_map.0.peek_mut(&key) {
            info.server_network_stats = None;
        }
        self.server_info_map.erase_if_empty(&key);
        self.maybe_queue_write_properties(now_ticks);
    }

    /// `CreateQuicServerInfoKey`.
    fn create_quic_server_info_key(
        &self,
        server_id: &QuicServerId,
        privacy_mode: PrivacyMode,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> QuicServerInfoMapKey {
        QuicServerInfoMapKey::new(
            server_id.clone(),
            privacy_mode,
            network_anonymization_key,
            self.use_network_anonymization_key,
        )
    }

    /// `CreateServerInfoKey`.
    fn create_server_info_key(
        &self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> ServerInfoMapKey {
        ServerInfoMapKey::new(
            server.clone(),
            network_anonymization_key,
            self.use_network_anonymization_key,
        )
    }

    /// The `BrokenAlternativeService` of a service in a key.
    fn broken_service(
        &self,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> BrokenAlternativeService {
        BrokenAlternativeService::new(
            alternative_service.clone(),
            network_anonymization_key.clone(),
            self.use_network_anonymization_key,
        )
    }

    /// `GetIteratorWithAlternativeServiceInfo`. Returns the key of the entry
    /// that has alternative services for `server`, directly or through its
    /// canonical host, or `None` (the C++ `end()`).
    fn get_iterator_with_alternative_service_info(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> Option<ServerInfoMapKey> {
        let key = self.create_server_info_key(server, network_anonymization_key);
        if self
            .server_info_map
            .0
            .get(&key)
            .is_some_and(|info| info.alternative_services.is_some())
        {
            return Some(key);
        }
        let (_, canonical_server) =
            self.get_canonical_alt_svc_host(server, network_anonymization_key)?;
        let canonical_key =
            self.create_server_info_key(&canonical_server, network_anonymization_key);
        let services = self
            .server_info_map
            .0
            .get(&canonical_key)
            .and_then(|info| info.alternative_services.clone())?;
        let canonical_host = host_str(&canonical_server);
        for alternative_service_info in &services {
            let mut alternative_service = alternative_service_info.alternative_service().clone();
            if alternative_service.host.is_empty() {
                alternative_service.host = canonical_host.clone();
            }
            if !self.is_alternative_service_broken(&alternative_service, network_anonymization_key)
            {
                return Some(canonical_key);
            }
        }
        self.remove_alt_svc_canonical_host(&canonical_server, network_anonymization_key);
        None
    }

    /// `GetKnownAltSvcHost`. `server` is already normalized.
    fn get_known_alt_svc_host(&self, server: &SchemeHostPort) -> Option<AlternativeService> {
        if server.scheme() != b"https" {
            return None;
        }
        if let Some(service) = self.known_alternative_service_map.get(server) {
            return Some(service.clone());
        }
        if self.wildcard_known_alternative_service_map.is_empty() {
            return None;
        }
        let host = host_str(server);
        let mut dot_pos = host.find('.');
        while let Some(pos) = dot_pos {
            let key = WildcardAlternativeServiceKey {
                host_suffix: host[pos..].to_string(),
                port: server.port(),
            };
            if let Some(service) = self.wildcard_known_alternative_service_map.get(&key) {
                return Some(service.clone());
            }
            dot_pos = host[pos + 1..].find('.').map(|p| p + pos + 1);
        }
        None
    }

    /// `GetCanonicalAltSvcHost`: the entry of `canonical_alt_svc_map` for
    /// `server`, as its key and its value (the origin that has the services).
    fn get_canonical_alt_svc_host(
        &self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> Option<(ServerInfoMapKey, SchemeHostPort)> {
        if server.scheme() != b"https" {
            return None;
        }
        let canonical_suffix = self.get_canonical_suffix(&host_str(server))?;
        let canonical_server = SchemeHostPort::new(
            &*self.idna,
            b"https",
            canonical_suffix.as_bytes(),
            server.port(),
        );
        let key = self.create_server_info_key(&canonical_server, network_anonymization_key);
        let value = self.canonical_alt_svc_map.get(&key)?.clone();
        Some((key, value))
    }

    /// `GetCanonicalServerInfoHost`: the canonical server id of `key`, if any.
    fn get_canonical_server_info_host(&self, key: &QuicServerInfoMapKey) -> Option<QuicServerId> {
        let canonical_suffix = self.get_canonical_suffix(key.server_id.host())?;
        let canonical_server_id = QuicServerId::new(canonical_suffix, key.server_id.port());
        let canonical_key = self.create_quic_server_info_key(
            &canonical_server_id,
            key.privacy_mode,
            &key.network_anonymization_key,
        );
        self.canonical_server_info_map.get(&canonical_key).cloned()
    }

    /// `RemoveAltSvcCanonicalHost`.
    fn remove_alt_svc_canonical_host(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        if let Some((key, _)) = self.get_canonical_alt_svc_host(server, network_anonymization_key) {
            self.canonical_alt_svc_map.remove(&key);
        }
    }

    /// `UpdateCanonicalServerInfoMap`.
    fn update_canonical_server_info_map(&mut self, key: &QuicServerInfoMapKey) {
        let Some(suffix) = self.get_canonical_suffix(key.server_id.host()) else {
            return;
        };
        let canonical_server = QuicServerId::new(suffix, key.server_id.port());
        let canonical_key = self.create_quic_server_info_key(
            &canonical_server,
            key.privacy_mode,
            &key.network_anonymization_key,
        );
        self.canonical_server_info_map
            .insert(canonical_key, key.server_id.clone());
    }

    /// `GetCanonicalSuffix`: the first canonical suffix that `host` ends with,
    /// ignoring ASCII case.
    fn get_canonical_suffix(&self, host: &str) -> Option<String> {
        self.canonical_suffixes
            .iter()
            .find(|suffix| ends_with_ignore_ascii_case(host, suffix))
            .cloned()
    }

    /// `OnPrefsLoaded`. `None` for the maps means that nothing was loaded for
    /// them. `now_ticks` is the time of the call.
    pub fn on_prefs_loaded(
        &mut self,
        now_ticks: TimeTicks,
        server_info_map: Option<ServerInfoMap>,
        last_local_address_when_quic_worked: IPAddress,
        quic_server_info_map: Option<QuicServerInfoMap>,
        broken_and_recently_broken: Option<(
            BrokenAlternativeServiceList,
            RecentlyBrokenAlternativeServices,
        )>,
    ) {
        if let Some(server_info_map) = server_info_map {
            self.on_server_info_loaded(server_info_map);
            self.on_last_local_address_when_quic_worked_loaded(last_local_address_when_quic_worked);
            if let Some(quic_server_info_map) = quic_server_info_map {
                self.on_quic_server_info_map_loaded(quic_server_info_map);
            }
            if let Some((list, recently)) = broken_and_recently_broken {
                self.on_broken_and_recently_broken_alternative_services_loaded(
                    now_ticks, list, recently,
                );
            }
        }
        self.is_initialized = true;
        if self.queue_write_on_load {
            self.queue_write_on_load = false;
            self.maybe_queue_write_properties(now_ticks);
        }
    }

    /// `OnServerInfoLoaded`. The entries that were in memory are merged in, and
    /// a field that the loaded entry has is kept.
    fn on_server_info_loaded(&mut self, mut server_info_map: ServerInfoMap) {
        std::mem::swap(&mut self.server_info_map, &mut server_info_map);
        // `server_info_map` now holds the earlier entries, merged from the least
        // recent to the most recent.
        let entries: Vec<(ServerInfoMapKey, ServerInfo)> = server_info_map
            .0
            .iter_back_to_front()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (key, server_info) in entries {
            match self.server_info_map.0.get(&key) {
                None => {
                    self.server_info_map.0.put(key, server_info);
                }
                Some(old_entry) => {
                    if old_entry.supports_spdy.is_none() {
                        old_entry.supports_spdy = server_info.supports_spdy;
                    }
                    if old_entry.alternative_services.is_none() {
                        old_entry.alternative_services = server_info.alternative_services;
                    }
                    if old_entry.server_network_stats.is_none() {
                        old_entry.server_network_stats = server_info.server_network_stats;
                    }
                }
            }
        }

        let canonical_port: u16 = 443;
        let entries: Vec<(ServerInfoMapKey, bool)> = self
            .server_info_map
            .0
            .iter()
            .map(|(k, v)| (k.clone(), v.alternative_services.is_some()))
            .collect();
        for (key, has_alternative_services) in entries {
            if !has_alternative_services || key.server.scheme() != b"https" {
                continue;
            }
            let Some(canonical_suffix) = self.get_canonical_suffix(&host_str(&key.server)) else {
                continue;
            };
            let canonical_server = SchemeHostPort::new(
                &*self.idna,
                b"https",
                canonical_suffix.as_bytes(),
                canonical_port,
            );
            let canonical_key =
                self.create_server_info_key(&canonical_server, &key.network_anonymization_key);
            if self.canonical_alt_svc_map.contains_key(&canonical_key) {
                let has_services = self
                    .server_info_map
                    .0
                    .peek(&canonical_key)
                    .is_some_and(|info| info.alternative_services.is_some());
                if has_services {
                    continue;
                }
            }
            self.canonical_alt_svc_map
                .insert(canonical_key, key.server.clone());
        }
    }

    /// `OnLastLocalAddressWhenQuicWorkedLoaded`.
    fn on_last_local_address_when_quic_worked_loaded(
        &mut self,
        last_local_address_when_quic_worked: IPAddress,
    ) {
        self.last_local_address_when_quic_worked = last_local_address_when_quic_worked;
    }

    /// `OnQuicServerInfoMapLoaded`.
    fn on_quic_server_info_map_loaded(&mut self, mut quic_server_info_map: QuicServerInfoMap) {
        std::mem::swap(&mut self.quic_server_info_map, &mut quic_server_info_map);
        let entries: Vec<(QuicServerInfoMapKey, String)> = quic_server_info_map
            .iter_back_to_front()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (key, server_info) in entries {
            if self.quic_server_info_map.get(&key).is_none() {
                self.quic_server_info_map.put(key, server_info);
            }
        }
        self.canonical_server_info_map.clear();
        let keys: Vec<QuicServerInfoMapKey> = self
            .quic_server_info_map
            .iter_back_to_front()
            .map(|(k, _)| k.clone())
            .collect();
        for key in keys {
            self.update_canonical_server_info_map(&key);
        }
    }

    /// `OnBrokenAndRecentlyBrokenAlternativeServicesLoaded`.
    fn on_broken_and_recently_broken_alternative_services_loaded(
        &mut self,
        now_ticks: TimeTicks,
        broken_alternative_service_list: BrokenAlternativeServiceList,
        recently_broken_alternative_services: RecentlyBrokenAlternativeServices,
    ) {
        self.broken_alternative_services
            .set_broken_and_recently_broken_alternative_services(
                now_ticks,
                broken_alternative_service_list,
                recently_broken_alternative_services,
            );
    }

    /// `MaybeQueueWriteProperties`. Starts the prefs timer, unless it runs
    /// already, there is no manager, or the properties are not loaded yet.
    fn maybe_queue_write_properties(&mut self, now_ticks: TimeTicks) {
        if self.prefs_update_due.is_some() || self.properties_manager.is_none() {
            return;
        }
        if !self.is_initialized {
            self.queue_write_on_load = true;
            return;
        }
        self.prefs_update_due = Some(now_ticks + UPDATE_PREFS_DELAY);
    }

    /// `WriteProperties`. The manager gets the callback. Without a manager
    /// nothing is written, and the callback is dropped.
    fn write_properties(&mut self, callback: Option<Box<dyn FnOnce()>>) {
        let canonical_suffixes = self.canonical_suffixes.clone();
        let suffix_of = move |host: &str| -> Option<String> {
            canonical_suffixes
                .iter()
                .find(|suffix| ends_with_ignore_ascii_case(host, suffix))
                .cloned()
        };
        let Some(manager) = self.properties_manager.as_mut() else {
            return;
        };
        manager.write_to_prefs(
            &self.server_info_map,
            &suffix_of,
            &self.last_local_address_when_quic_worked,
            &self.quic_server_info_map,
            self.broken_alternative_services
                .broken_alternative_service_list(),
            self.broken_alternative_services
                .recently_broken_alternative_services(),
            callback,
        );
    }

    /// `OnExpireBrokenAlternativeService`: the expired service is removed from
    /// the alternative services of every server with `network_anonymization_key`.
    fn on_expire_broken_alternative_service_internal(
        &mut self,
        expired_alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let keys: Vec<ServerInfoMapKey> = self
            .server_info_map
            .0
            .iter()
            .map(|(k, _)| k.clone())
            .collect();
        for key in keys {
            let emptied = {
                let Some(info) = self.server_info_map.0.peek_mut(&key) else {
                    continue;
                };
                if key.network_anonymization_key != *network_anonymization_key {
                    continue;
                }
                let Some(service_info) = info.alternative_services.as_mut() else {
                    continue;
                };
                let origin_host = host_str(&key.server);
                service_info.retain(|it| {
                    let mut alternative_service = it.alternative_service().clone();
                    if alternative_service.host.is_empty() {
                        alternative_service.host = origin_host.clone();
                    }
                    alternative_service != *expired_alternative_service
                });
                if service_info.is_empty() {
                    info.alternative_services = None;
                    true
                } else {
                    false
                }
            };
            if emptied {
                self.remove_alt_svc_canonical_host(&key.server, network_anonymization_key);
                self.server_info_map.erase_if_empty(&key);
            }
        }
    }
}

impl Drop for HttpServerProperties {
    /// `~HttpServerProperties`: the properties are written when there is a
    /// manager.
    fn drop(&mut self) {
        if self.properties_manager.is_some() {
            self.is_initialized = true;
            self.prefs_update_due = None;
            self.write_properties(None);
        }
    }
}

/// Collects the services that expire, so that the owner can handle them after
/// the timer has run.
#[derive(Default)]
struct ExpiredCollector(Vec<(AlternativeService, NetworkAnonymizationKey)>);

impl Delegate for ExpiredCollector {
    fn on_expire_broken_alternative_service(
        &mut self,
        expired_alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        self.0.push((
            expired_alternative_service.clone(),
            network_anonymization_key.clone(),
        ));
    }
}

impl Delegate for HttpServerProperties {
    /// `OnExpireBrokenAlternativeService`.
    fn on_expire_broken_alternative_service(
        &mut self,
        expired_alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        self.on_expire_broken_alternative_service_internal(
            expired_alternative_service,
            network_anonymization_key,
        );
    }
}

/// `origin.host()` and `origin.port()` as a `HostPortPair`.
fn origin_host_port(origin: &SchemeHostPort) -> net_base_s2::host_port_pair::HostPortPair {
    net_base_s2::host_port_pair::HostPortPair::new(host_str(origin), origin.port())
}

/// Adds the service of `info` with the expiration of `it` to `valid`, as a
/// QUIC or HTTP/2 entry.
fn push_info(
    valid: &mut AlternativeServiceInfoVector,
    alternative_service: AlternativeService,
    it: &AlternativeServiceInfo,
) {
    if alternative_service.protocol == NextProto::ProtoQUIC {
        valid.push(
            AlternativeServiceInfo::create_quic_alternative_service_info(
                alternative_service,
                it.expiration(),
                it.advertised_versions(),
            ),
        );
    } else {
        valid.push(
            AlternativeServiceInfo::create_http2_alternative_service_info(
                alternative_service,
                it.expiration(),
            ),
        );
    }
}

/// `base::StringToInt`: an optional sign and decimal digits, no spaces.
fn parse_c_int(text: &str) -> Option<i32> {
    text.parse::<i32>().ok()
}

/// The host of a server, as text. A `SchemeHostPort` holds a canonical host, so
/// its bytes are ASCII.
fn host_str(server: &SchemeHostPort) -> String {
    String::from_utf8_lossy(server.host()).into_owned()
}

/// `Serialize()` of a server, as text. It is canonical ASCII.
fn serialize_str(server: &SchemeHostPort) -> String {
    String::from_utf8_lossy(&server.serialize()).into_owned()
}

/// Whether the scheme is `url::kHttpScheme` or `url::kHttpsScheme`.
fn is_http_or_https(server: &SchemeHostPort) -> bool {
    server.scheme() == b"http" || server.scheme() == b"https"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ASCII hosts only: the ICU stand-in of the tests.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    fn new_properties(features: &FeatureList) -> HttpServerProperties {
        HttpServerProperties::new(
            Box::new(AsciiIdna),
            Histograms::default(),
            features,
            None,
            Vec::new(),
        )
    }

    fn server(scheme: &[u8], host: &str, port: u16) -> SchemeHostPort {
        SchemeHostPort::new(&AsciiIdna, scheme, host.as_bytes(), port)
    }

    fn now() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_secs(1_000)
    }

    fn ticks() -> TimeTicks {
        TimeTicks::default()
    }

    #[test]
    fn supports_spdy_is_stored_per_server() {
        let features = FeatureList::default();
        let mut props = new_properties(&features);
        let nak = NetworkAnonymizationKey::default();
        let origin = server(b"https", "example.com", 443);

        assert!(!props.get_supports_spdy(&origin, &nak));
        props.set_supports_spdy(ticks(), &origin, &nak, true);
        assert!(props.get_supports_spdy(&origin, &nak));
        props.set_supports_spdy(ticks(), &origin, &nak, false);
        assert!(!props.get_supports_spdy(&origin, &nak));
    }

    /// An empty host makes the whole server invalid, with an empty scheme. The
    /// C++ `CHECK` fails for it. `SupportsRequestPriority` allows it.
    #[test]
    fn supports_spdy_panics_for_other_schemes() {
        let nak = NetworkAnonymizationKey::default();
        for bad in [server(b"https", "", 443), server(b"wss", "a.test", 443)] {
            let set = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut props = new_properties(&FeatureList::default());
                props.set_supports_spdy(ticks(), &bad, &nak, true);
            }));
            assert!(set.is_err());
            let get = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                new_properties(&FeatureList::default()).get_supports_spdy(&bad, &nak)
            }));
            assert!(get.is_err());
        }
    }

    #[test]
    fn http11_required_forces_alpn() {
        let features = FeatureList::default();
        let mut props = new_properties(&features);
        let nak = NetworkAnonymizationKey::default();
        let origin = server(b"https", "example.com", 443);

        let mut config = SSLConfig::default();
        props.maybe_force_http11(&origin, &nak, &mut config);
        assert!(config.alpn_protos.len() != 1);

        props.set_http11_required(&origin, &nak);
        assert!(props.requires_http11(&origin, &nak));
        props.maybe_force_http11(&origin, &nak, &mut config);
        assert_eq!(config.alpn_protos, vec![NextProto::ProtoHTTP11]);
    }

    #[test]
    fn http2_alternative_service_round_trips_and_expires() {
        let features = FeatureList::default();
        let mut props = new_properties(&features);
        let nak = NetworkAnonymizationKey::default();
        let origin = server(b"https", "example.com", 443);
        let alt = AlternativeService::new(NextProto::ProtoHTTP2, "", 8443);
        let expiration = now() + TimeDelta::from_secs(3_600);

        props.set_http2_alternative_service(ticks(), now(), &origin, &nak, alt.clone(), expiration);
        let infos = props.get_alternative_service_infos(now(), &origin, &nak);
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].alternative_service().port, 8443);
        assert_eq!(infos[0].alternative_service().host, "example.com");

        // Past the expiration nothing is returned, and the entry is removed.
        let later = expiration + TimeDelta::from_secs(1);
        assert!(props
            .get_alternative_service_infos(later, &origin, &nak)
            .is_empty());
        assert!(props.server_info_map_for_testing().0.is_empty());
    }

    #[test]
    fn http2_alternative_service_on_the_origin_port_is_dropped() {
        let features = FeatureList::default();
        let mut props = new_properties(&features);
        let nak = NetworkAnonymizationKey::default();
        let origin = server(b"https", "example.com", 443);
        let same = AlternativeService::new(NextProto::ProtoHTTP2, "", 443);
        let expiration = now() + TimeDelta::from_secs(3_600);

        props.set_http2_alternative_service(ticks(), now(), &origin, &nak, same, expiration);
        assert!(props
            .get_alternative_service_infos(now(), &origin, &nak)
            .is_empty());
    }

    #[test]
    fn quic_alternative_service_is_reported_by_supports_request_priority() {
        let features = FeatureList::default();
        let mut props = new_properties(&features);
        let nak = NetworkAnonymizationKey::default();
        let origin = server(b"https", "example.com", 443);
        let quic = AlternativeService::new(NextProto::ProtoQUIC, "", 443);
        let expiration = now() + TimeDelta::from_secs(3_600);

        assert!(!props.supports_request_priority(now(), &origin, &nak));
        props.set_quic_alternative_service(
            ticks(),
            now(),
            &origin,
            &nak,
            quic,
            expiration,
            &Vec::new(),
        );
        assert!(props.supports_request_priority(now(), &origin, &nak));
    }

    #[test]
    fn broken_quic_service_is_still_listed_from_the_stored_entry() {
        let features = FeatureList::default();
        let mut props = new_properties(&features);
        let nak = NetworkAnonymizationKey::default();
        let origin = server(b"https", "example.com", 443);
        let quic = AlternativeService::new(NextProto::ProtoQUIC, "", 443);
        let expiration = now() + TimeDelta::from_secs(3_600);

        props.set_quic_alternative_service(
            ticks(),
            now(),
            &origin,
            &nak,
            quic.clone(),
            expiration,
            &Vec::new(),
        );
        props.mark_alternative_service_broken(&features, ticks(), &quic, &nak);
        assert!(props.is_alternative_service_broken(&quic, &nak));
        // C++ GetAlternativeServiceInfosInternal does not check brokenness for
        // the stored entry, so the service is still listed.
        assert!(props.supports_request_priority(now(), &origin, &nak));
    }

    #[test]
    fn canonical_suffixes_match_ignoring_ascii_case() {
        let features = FeatureList::default();
        let props = new_properties(&features);

        assert_eq!(
            props.get_canonical_suffix_for_testing("r1.GOOGLEVIDEO.com"),
            Some(".googlevideo.com".to_string())
        );
        assert_eq!(
            props.get_canonical_suffix_for_testing("r1.googlevideo.com.evil"),
            None
        );
        assert_eq!(
            props.get_canonical_suffix_for_testing("r1.googlevideo.com"),
            Some(".googlevideo.com".to_string())
        );
        assert_eq!(props.get_canonical_suffix_for_testing("example.com"), None);
    }

    #[test]
    fn server_network_stats_set_get_and_clear() {
        let features = FeatureList::default();
        let mut props = new_properties(&features);
        let nak = NetworkAnonymizationKey::default();
        let origin = server(b"https", "example.com", 443);
        let stats = ServerNetworkStats {
            srtt: TimeDelta::from_secs(1),
            bandwidth_estimate: QuicBandwidth::from_bits_per_second(8_000),
        };

        props.set_server_network_stats(ticks(), &origin, &nak, stats.clone());
        assert_eq!(props.get_server_network_stats(&origin, &nak), Some(&stats));
        props.clear_server_network_stats(ticks(), &origin, &nak);
        assert!(props.get_server_network_stats(&origin, &nak).is_none());
        assert!(props.server_info_map_for_testing().0.is_empty());
    }

    #[test]
    fn last_local_address_round_trips() {
        let features = FeatureList::default();
        let mut props = new_properties(&features);
        let address = IPAddress::new(&[192, 168, 0, 1]);

        assert!(!props.has_last_local_address_when_quic_worked());
        props.set_last_local_address_when_quic_worked(ticks(), address);
        assert!(props.was_last_local_address_when_quic_worked(&address));
        props.clear_last_local_address_when_quic_worked(ticks());
        assert!(!props.has_last_local_address_when_quic_worked());
    }

    #[test]
    fn quic_server_info_is_shrunk_to_the_configured_size() {
        let features = FeatureList::default();
        let mut props = new_properties(&features);
        let nak = NetworkAnonymizationKey::default();
        for port in 1..=3u16 {
            let id = QuicServerId::new("example.com", port);
            props.set_quic_server_info(ticks(), &id, PrivacyMode::default(), &nak, "info");
        }
        assert_eq!(props.quic_server_info_map().len(), 3);

        props.set_max_server_configs_stored_in_properties(2);
        assert_eq!(props.max_server_configs_stored_in_properties(), 2);
        assert_eq!(props.quic_server_info_map().len(), 2);
        // The most recently set entries are the ones kept.
        let kept = QuicServerId::new("example.com", 3);
        assert!(props
            .get_quic_server_info(&kept, PrivacyMode::default(), &nak)
            .is_some());
        let dropped = QuicServerId::new("example.com", 1);
        assert!(props
            .get_quic_server_info(&dropped, PrivacyMode::default(), &nak)
            .is_none());
    }

    #[test]
    fn server_info_map_is_capped_at_500_entries() {
        let mut map = ServerInfoMap::new();
        let nak = NetworkAnonymizationKey::default();
        for i in 0..(MAX_SERVER_INFO_ENTRIES + 10) {
            let host = format!("h{i}.example.com");
            let key = ServerInfoMapKey::new(server(b"https", &host, 443), &nak, false);
            if let Some(info) = map.get_or_put(key) {
                info.supports_spdy = Some(true);
            }
        }
        assert_eq!(map.0.len(), MAX_SERVER_INFO_ENTRIES);
    }

    #[test]
    fn update_prefs_delay_is_one_minute() {
        assert_eq!(
            HttpServerProperties::get_update_prefs_delay_for_testing(),
            TimeDelta::from_secs(60)
        );
    }

    #[test]
    fn no_manager_means_no_prefs_timer() {
        let features = FeatureList::default();
        let mut props = new_properties(&features);
        let nak = NetworkAnonymizationKey::default();
        props.set_supports_spdy(ticks(), &server(b"https", "example.com", 443), &nak, true);
        assert!(props.prefs_update_due().is_none());
        assert!(props.is_initialized());
    }
}
