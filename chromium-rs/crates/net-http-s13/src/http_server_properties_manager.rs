// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_server_properties_manager.h` and
//! `net/http/http_server_properties_manager.cc`: reads and writes the
//! `HttpServerProperties` through a [`PrefDelegate`].
//!
//! Differences from the C++:
//! - The C++ class reads `base::Time::Now()` and `clock_->NowTicks()`. Here both
//!   come from one [`Clock`], which the owner supplies.
//! - The C++ reads the process-wide `features`, the IDNA library and the public
//!   suffix list. They are passed to the constructor and kept with the manager.
//! - `ReadPrefs` returns a [`LoadedPrefs`] value instead of writing through
//!   out-parameters. Its fields are `None` where the C++ leaves a null
//!   `unique_ptr`.
//! - The manager is shared with the pref delegate through an `Rc`, so the
//!   callback of `WaitForPrefLoad` holds a `Weak`. This is the C++
//!   `WeakPtrFactory`.
//! - `NetLog` must be `'static` (see [`HttpServerPropertiesManager::new`]).
//! - The `DVLOG` messages are not written.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::string_to_int;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use net_base_s1::ip_address::IPAddress;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s3::features::PERSIST_BROKEN_ALTERNATIVE_SERVICES;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::privacy_mode::PrivacyMode;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s3::alternative_service::{
    is_alternate_protocol_valid, is_valid_alternative_service_destination,
    is_valid_alternative_service_origin, AlternativeService, AlternativeServiceInfo,
    AlternativeServiceInfoVector,
};
use net_http_s3::broken_alternative_services::{
    BrokenAlternativeService, BrokenAlternativeServiceList, RecentlyBrokenAlternativeServices,
};
use net_http_s3::http_server_properties::{
    HttpServerPropertiesManager as HttpServerPropertiesManagerTrait, PrefDelegate,
    QuicServerInfoMap, QuicServerInfoMapKey, ServerInfo, ServerInfoMap, ServerInfoMapKey,
    ServerNetworkStats, MAX_RECENTLY_BROKEN_ALTERNATIVE_SERVICE_ENTRIES,
};
use net_http_s8::port_util::is_port_valid;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_ssl_s1::next_proto::{next_proto_from_string, next_proto_to_string};
use third_party_api::icu::Idna;
use third_party_api::quiche::{
    alpn_for_version, parse_quic_version_string, ParsedQuicVersion, ParsedQuicVersionVector,
    QuicServerId,
};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

/// `kVersionNumber`: the version of the persisted properties.
const VERSION_NUMBER: i32 = 5;

/// `kMaxBrokenAlternativeServicesToPersist`: at most 200 currently-broken
/// alternative services are written to disk.
const MAX_BROKEN_ALTERNATIVE_SERVICES_TO_PERSIST: usize = 200;

const SERVER_KEY: &str = "server";
const QUIC_SERVER_ID_KEY: &str = "server_id";
const NETWORK_ANONYMIZATION_KEY: &str = "anonymization";
const VERSION_KEY: &str = "version";
const SERVERS_KEY: &str = "servers";
const SUPPORTS_SPDY_KEY: &str = "supports_spdy";
const SUPPORTS_QUIC_KEY: &str = "supports_quic";
const QUIC_SERVERS: &str = "quic_servers";
const SERVER_INFO_KEY: &str = "server_info";
const USED_QUIC_KEY: &str = "used_quic";
const ADDRESS_KEY: &str = "address";
const ALTERNATIVE_SERVICE_KEY: &str = "alternative_service";
const PROTOCOL_KEY: &str = "protocol_str";
const HOST_KEY: &str = "host";
const PORT_KEY: &str = "port";
const EXPIRATION_KEY: &str = "expiration";
const ADVERTISED_ALPNS_KEY: &str = "advertised_alpns";
const NETWORK_STATS_KEY: &str = "network_stats";
const SRTT_KEY: &str = "srtt";
const BROKEN_ALTERNATIVE_SERVICES_KEY: &str = "broken_alternative_services";
const BROKEN_UNTIL_KEY: &str = "broken_until";
const BROKEN_COUNT_KEY: &str = "broken_count";

const PRIVACY_MODE_DISABLED_PATH: &[u8] = b"/";
const PRIVACY_MODE_ENABLED_PATH: &[u8] = b"/private";
const PRIVACY_MODE_ENABLED_WITHOUT_CLIENT_CERTS_PATH: &[u8] = b"/private_without_client_certs";
const PRIVACY_MODE_ENABLED_PARTITIONED_STATE_ALLOWED_PATH: &[u8] =
    b"/private_partitioned_state_allowed";

/// `OnPrefsLoadedCallback`. Called with the loaded values. If the prefs failed
/// to load, everything is `None`, and the broken-service lists may be `None`.
pub type OnPrefsLoadedCallback = Box<
    dyn FnOnce(
        Option<ServerInfoMap>,
        IPAddress,
        Option<QuicServerInfoMap>,
        Option<BrokenAlternativeServiceList>,
        Option<RecentlyBrokenAlternativeServices>,
    ),
>;

/// The values that [`HttpServerPropertiesManager::read_prefs`] reads. `None`
/// is a null `unique_ptr` of the C++ `ReadPrefs`.
#[derive(Debug, Default)]
pub struct LoadedPrefs {
    pub server_info_map: Option<ServerInfoMap>,
    pub last_local_address_when_quic_worked: IPAddress,
    pub quic_server_info_map: Option<QuicServerInfoMap>,
    pub broken_alternative_service_list: Option<BrokenAlternativeServiceList>,
    pub recently_broken_alternative_services: Option<RecentlyBrokenAlternativeServices>,
}

/// The state that the parsing and writing functions read.
struct Env {
    idna: Box<dyn Idna>,
    features: FeatureList,
    histograms: Histograms,
    /// The public suffix list, for `NetworkAnonymizationKey::FromValue`.
    graph: RuleList,
    clock: Rc<dyn Clock>,
}

struct Inner {
    env: Env,
    pref_delegate: Box<dyn PrefDelegate>,
    on_prefs_loaded_callback: Option<OnPrefsLoadedCallback>,
    max_server_configs_stored_in_properties: usize,
    net_log: NetLogWithSource<'static>,
}

/// `HttpServerPropertiesManager`: reads and writes the properties in the
/// prefs.
pub struct HttpServerPropertiesManager {
    inner: Rc<RefCell<Inner>>,
}

impl HttpServerPropertiesManager {
    /// The C++ constructor. `on_prefs_loaded_callback` is called with the
    /// values loaded from `pref_delegate` once the prefs are loaded. If
    /// `write_to_prefs` is called before that, the callback is never called.
    ///
    /// `clock` gives the times of the expiration of alternative services and
    /// broken services. `net_log` may be `None`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        pref_delegate: Box<dyn PrefDelegate>,
        on_prefs_loaded_callback: OnPrefsLoadedCallback,
        max_server_configs_stored_in_properties: usize,
        net_log: Option<&'static NetLog>,
        clock: Rc<dyn Clock>,
        idna: Box<dyn Idna>,
        features: FeatureList,
        histograms: Histograms,
        graph: RuleList,
    ) -> Self {
        let inner = Rc::new(RefCell::new(Inner {
            env: Env {
                idna,
                features,
                histograms,
                graph,
                clock,
            },
            pref_delegate,
            on_prefs_loaded_callback: Some(on_prefs_loaded_callback),
            max_server_configs_stored_in_properties,
            net_log: NetLogWithSource::make(net_log, NetLogSourceType::HttpServerProperties),
        }));
        // The delegate may run the callback before `wait_for_pref_load`
        // returns. Then the `RefCell` is borrowed, so the callback sets
        // `loaded_now` and the loaded values are read below.
        let loaded_now = Rc::new(std::cell::Cell::new(false));
        let weak = Rc::downgrade(&inner);
        let loaded_flag = Rc::clone(&loaded_now);
        {
            let mut guard = inner.borrow_mut();
            guard.pref_delegate.wait_for_pref_load(Box::new(move || {
                loaded_flag.set(true);
                run_on_prefs_loaded_if_possible(&weak);
            }));
            guard
                .net_log
                .begin_event(NetLogEventType::HttpServerPropertiesInitialization);
        }
        if loaded_now.get() {
            run_on_prefs_loaded_if_possible(&Rc::downgrade(&inner));
        }
        Self { inner }
    }

    /// `ReadPrefs`. Reads the stored properties. If the stored version is not
    /// the current one, or there is no servers list, nothing is read, and the
    /// returned value has `None` for the maps. Corrupted data is ignored.
    pub fn read_prefs(&self) -> LoadedPrefs {
        read_prefs_from(&self.inner.borrow())
    }

    /// Whether the callback of the constructor is still waiting to run.
    pub fn is_waiting_for_prefs(&self) -> bool {
        self.inner.borrow().on_prefs_loaded_callback.is_some()
    }

    /// `set_max_server_configs_stored_in_properties`, also in the trait.
    pub fn set_max_server_configs_stored_in_properties(&mut self, max: usize) {
        self.inner
            .borrow_mut()
            .max_server_configs_stored_in_properties = max;
    }
}

/// `OnHttpServerPropertiesLoaded`. The callback is taken out and the `RefCell`
/// is released before it runs, since it may call back into the manager.
fn run_on_prefs_loaded_if_possible(weak: &Weak<RefCell<Inner>>) {
    let Some(rc) = weak.upgrade() else {
        return;
    };
    let Ok(mut inner) = rc.try_borrow_mut() else {
        return;
    };
    let Some(callback) = inner.on_prefs_loaded_callback.take() else {
        return;
    };
    let loaded = read_prefs_from(&inner);
    drop(inner);
    callback(
        loaded.server_info_map,
        loaded.last_local_address_when_quic_worked,
        loaded.quic_server_info_map,
        loaded.broken_alternative_service_list,
        loaded.recently_broken_alternative_services,
    );
}

impl HttpServerPropertiesManagerTrait for HttpServerPropertiesManager {
    /// `WriteToPrefs`. Stops the callback of the constructor from ever running,
    /// since the written prefs take precedence over the stored ones.
    fn write_to_prefs(
        &mut self,
        server_info_map: &ServerInfoMap,
        canonical_suffix: &dyn Fn(&str) -> Option<String>,
        last_local_address_when_quic_worked: &IPAddress,
        quic_server_info_map: &QuicServerInfoMap,
        broken_alternative_service_list: &BrokenAlternativeServiceList,
        recently_broken_alternative_services: &RecentlyBrokenAlternativeServices,
        callback: Option<Box<dyn FnOnce()>>,
    ) {
        let mut inner = self.inner.borrow_mut();
        // If loading prefs hasn't completed, don't call it, since this will
        // overwrite existing prefs.
        inner.on_prefs_loaded_callback = None;
        let env = &inner.env;

        let mut persisted_canonical_suffix_set = Vec::new();
        let now = env.clock.now();
        let mut http_server_properties_dict = Dict::new();

        // Convert `server_info_map` to a list and add it to the dictionary.
        let mut servers_list: List = Vec::new();
        for (key, server_info) in server_info_map.iter() {
            // If the NetworkAnonymizationKey can't be converted to a value, it
            // is not saved. This happens for unique origins.
            let Some(network_anonymization_key_value) = key.network_anonymization_key.to_value()
            else {
                continue;
            };

            let mut server_dict = Dict::new();

            let supports_spdy = server_info.supports_spdy.unwrap_or(false);
            if supports_spdy {
                server_dict.insert(SUPPORTS_SPDY_KEY.to_string(), Value::Bool(supports_spdy));
            }

            let alternative_services = get_alternative_service_to_persist(
                &server_info.alternative_services,
                key,
                now,
                canonical_suffix,
                &mut persisted_canonical_suffix_set,
            );
            if !alternative_services.is_empty() {
                save_alternative_service_to_server_prefs(&alternative_services, &mut server_dict);
            }

            if let Some(stats) = &server_info.server_network_stats {
                save_network_stats_to_server_prefs(stats, &mut server_dict);
            }

            // Empty entries are not added, for example when all alternative
            // services are empty and `supports_spdy` is false.
            if server_dict.is_empty() {
                continue;
            }
            // A serialized origin is ASCII. An entry that is not UTF-8 is
            // skipped.
            let Some(server_str) = serialized_str(&key.server) else {
                continue;
            };
            server_dict.insert(SERVER_KEY.to_string(), Value::String(server_str));
            server_dict.insert(
                NETWORK_ANONYMIZATION_KEY.to_string(),
                network_anonymization_key_value,
            );
            servers_list.push(Value::Dict(server_dict));
        }
        // The least recently used item is in the front.
        servers_list.reverse();

        http_server_properties_dict.insert(SERVERS_KEY.to_string(), Value::List(servers_list));
        http_server_properties_dict.insert(VERSION_KEY.to_string(), Value::Int(VERSION_NUMBER));

        save_last_local_address_when_quic_worked_to_prefs(
            last_local_address_when_quic_worked,
            &mut http_server_properties_dict,
        );
        save_quic_server_info_map_to_server_prefs(
            quic_server_info_map,
            &mut http_server_properties_dict,
        );
        save_broken_alternative_services_to_prefs(
            &env.features,
            broken_alternative_service_list,
            MAX_BROKEN_ALTERNATIVE_SERVICES_TO_PERSIST,
            recently_broken_alternative_services,
            &mut http_server_properties_dict,
            &env.clock,
        );

        let dict_for_log = http_server_properties_dict.clone();
        inner.net_log.add_event_with_params(
            NetLogEventType::HttpServerPropertiesUpdatePrefs,
            move || dict_for_log,
        );

        inner
            .pref_delegate
            .set_server_properties(http_server_properties_dict, callback);
    }

    fn set_max_server_configs_stored_in_properties(&mut self, max_server_configs: usize) {
        self.inner
            .borrow_mut()
            .max_server_configs_stored_in_properties = max_server_configs;
    }
}

/// `ReadPrefs` on the state of `inner`.
fn read_prefs_from(inner: &Inner) -> LoadedPrefs {
    let env = &inner.env;
    let mut loaded = LoadedPrefs::default();

    inner
        .net_log
        .end_event(NetLogEventType::HttpServerPropertiesInitialization);

    let http_server_properties_dict = inner.pref_delegate.get_server_properties();

    let dict_for_log = http_server_properties_dict.clone();
    inner.net_log.add_event_with_params(
        NetLogEventType::HttpServerPropertiesUpdateCache,
        move || dict_for_log,
    );

    // A missing or unsupported version clears all properties.
    if find_int(http_server_properties_dict, VERSION_KEY) != Some(VERSION_NUMBER) {
        return loaded;
    }

    // Version 5: `servers` are saved in LRU order, least recently used first.
    // Each entry is a server, with "server" and "anonymization" fields.
    let Some(servers_list) = find_list(http_server_properties_dict, SERVERS_KEY) else {
        return loaded;
    };

    read_last_local_address_when_quic_worked(
        http_server_properties_dict,
        &mut loaded.last_local_address_when_quic_worked,
    );

    let mut server_info_map = ServerInfoMap::new();
    let mut quic_server_info_map =
        QuicServerInfoMap::new(Some(inner.max_server_configs_stored_in_properties));

    let use_network_anonymization_key =
        NetworkAnonymizationKey::is_partitioning_enabled(&env.features);

    // Iterate the list from the least recently used item, so that entries are
    // inserted from oldest to newest.
    for server_dict_value in servers_list {
        let Value::Dict(server_dict) = server_dict_value else {
            continue;
        };
        add_server_data(
            env,
            server_dict,
            &mut server_info_map,
            use_network_anonymization_key,
        );
    }

    add_to_quic_server_info_map(
        env,
        http_server_properties_dict,
        use_network_anonymization_key,
        &mut quic_server_info_map,
    );

    // The list of broken and recently-broken alternative services, if it
    // exists.
    let broken_alt_svc_list =
        find_list(http_server_properties_dict, BROKEN_ALTERNATIVE_SERVICES_KEY);
    if let Some(broken_alt_svc_list) = broken_alt_svc_list {
        if env
            .features
            .is_enabled(&PERSIST_BROKEN_ALTERNATIVE_SERVICES)
        {
            let mut broken_list: BrokenAlternativeServiceList = Vec::new();
            let mut recently_broken = RecentlyBrokenAlternativeServices::new(
                MAX_RECENTLY_BROKEN_ALTERNATIVE_SERVICE_ENTRIES,
            );
            // Least recently used first, so that entries are inserted from the
            // oldest to the newest.
            for entry in broken_alt_svc_list {
                let Value::Dict(entry_dict) = entry else {
                    continue;
                };
                add_to_broken_alternative_services(
                    env,
                    entry_dict,
                    use_network_anonymization_key,
                    &mut broken_list,
                    &mut recently_broken,
                );
            }
            loaded.broken_alternative_service_list = Some(broken_list);
            loaded.recently_broken_alternative_services = Some(recently_broken);
        }
    }

    env.histograms.record(
        "Net.CountOfQuicServerInfos",
        quic_server_info_map.len() as i64,
    );
    if let (Some(list), Some(recently)) = (
        &loaded.broken_alternative_service_list,
        &loaded.recently_broken_alternative_services,
    ) {
        env.histograms
            .record("Net.CountOfBrokenAlternativeServices", list.len() as i64);
        env.histograms.record(
            "Net.CountOfRecentlyBrokenAlternativeServices",
            recently.len() as i64,
        );
    }

    loaded.server_info_map = Some(server_info_map);
    loaded.quic_server_info_map = Some(quic_server_info_map);
    loaded
}

/// `AddToBrokenAlternativeServices`.
fn add_to_broken_alternative_services(
    env: &Env,
    broken_alt_svc_entry_dict: &Dict,
    use_network_anonymization_key: bool,
    broken_alternative_service_list: &mut BrokenAlternativeServiceList,
    recently_broken_alternative_services: &mut RecentlyBrokenAlternativeServices,
) {
    let mut alt_service = AlternativeService::default();
    if !parse_alternative_service_dict(
        broken_alt_svc_entry_dict,
        false,
        "broken alternative services",
        &mut alt_service,
    ) {
        return;
    }

    let Some(network_anonymization_key) = get_network_anonymization_key_from_dict(
        env,
        broken_alt_svc_entry_dict,
        use_network_anonymization_key,
    ) else {
        return;
    };

    // Each entry must contain a broken-count, a broken-until, or both. An entry
    // with neither is ignored.
    // The broken count gives the entry in `recently_broken_alternative_services`.
    if broken_alt_svc_entry_dict.contains_key(BROKEN_COUNT_KEY) {
        let Some(broken_count) = find_int(broken_alt_svc_entry_dict, BROKEN_COUNT_KEY) else {
            return;
        };
        if broken_count < 0 {
            return;
        }
        recently_broken_alternative_services.put(
            BrokenAlternativeService::new(
                alt_service.clone(),
                network_anonymization_key.clone(),
                use_network_anonymization_key,
            ),
            broken_count,
        );
    }

    // The broken-until gives the entry in `broken_alternative_service_list`.
    if broken_alt_svc_entry_dict.contains_key(BROKEN_UNTIL_KEY) {
        let Some(expiration_string) = find_string(broken_alt_svc_entry_dict, BROKEN_UNTIL_KEY)
        else {
            return;
        };
        let Some(expiration_int64) = string_to_int::<i64>(expiration_string) else {
            return;
        };

        // The time is converted from `time_t` to `Time` to `TimeTicks`.
        let expiration_time = Time::from_time_t(expiration_int64);
        let expiration_time_ticks = env.clock.now_ticks() + (expiration_time - env.clock.now());
        broken_alternative_service_list.push((
            BrokenAlternativeService::new(
                alt_service,
                network_anonymization_key,
                use_network_anonymization_key,
            ),
            expiration_time_ticks,
        ));
    }
}

/// `AddServerData`.
fn add_server_data(
    env: &Env,
    server_dict: &Dict,
    server_info_map: &mut ServerInfoMap,
    use_network_anonymization_key: bool,
) {
    // The server's scheme, host and port. The entry can't be loaded without the
    // name, or without a valid NetworkAnonymizationKey.
    let Some(server_str) = find_string(server_dict, SERVER_KEY) else {
        return;
    };
    let Some(network_anonymization_key) =
        get_network_anonymization_key_from_dict(env, server_dict, use_network_anonymization_key)
    else {
        return;
    };

    let spdy_server = SchemeHostPort::from_gurl(&Url::default(), &gurl(server_str));
    if spdy_server.host().is_empty() {
        return;
    }

    let mut server_info = ServerInfo {
        supports_spdy: find_bool(server_dict, SUPPORTS_SPDY_KEY),
        ..ServerInfo::default()
    };

    if parse_alternative_service_info_in(env, &spdy_server, server_dict, &mut server_info) {
        parse_network_stats(&spdy_server, server_dict, &mut server_info);
    }

    if !server_info.empty() {
        server_info_map.put(
            ServerInfoMapKey::new(
                spdy_server,
                &network_anonymization_key,
                use_network_anonymization_key,
            ),
            server_info,
        );
    }
}

/// `ParseAlternativeServiceDict`. Returns `false` if the dictionary is not a
/// valid alternative service.
fn parse_alternative_service_dict(
    dict: &Dict,
    host_optional: bool,
    _parsing_under: &str,
    alternative_service: &mut AlternativeService,
) -> bool {
    // The protocol is mandatory.
    let Some(protocol_str) = find_string(dict, PROTOCOL_KEY) else {
        return false;
    };
    let protocol = next_proto_from_string(protocol_str);
    if !is_alternate_protocol_valid(protocol) {
        return false;
    }
    alternative_service.protocol = protocol;

    // If the host is optional, it defaults to "".
    let mut host = String::new();
    if dict.contains_key(HOST_KEY) {
        let Some(hostp) = find_string(dict, HOST_KEY) else {
            return false;
        };
        host = hostp.to_string();
    } else if !host_optional {
        return false;
    }
    alternative_service.host = host;

    // The port is mandatory.
    let Some(port) = find_int(dict, PORT_KEY) else {
        return false;
    };
    if !is_port_valid(port) {
        return false;
    }
    // A valid port is at most 65535.
    alternative_service.port = port as u16;

    true
}

/// `ParseAlternativeServiceInfoDictOfServer`.
fn parse_alternative_service_info_dict_of_server(
    env: &Env,
    dict: &Dict,
    server_str: &str,
    alternative_service_info: &mut AlternativeServiceInfo,
) -> bool {
    let mut alternative_service = AlternativeService::default();
    if !parse_alternative_service_dict(
        dict,
        true,
        &format!("server {server_str}"),
        &mut alternative_service,
    ) {
        return false;
    }
    alternative_service_info.set_alternative_service(alternative_service);

    // The expiration is optional, and defaults to one day.
    if !dict.contains_key(EXPIRATION_KEY) {
        alternative_service_info.set_expiration(env.clock.now() + TimeDelta::from_days(1));
    } else if let Some(expiration_string) = find_string(dict, EXPIRATION_KEY) {
        let Some(expiration_int64) = string_to_int::<i64>(expiration_string) else {
            return false;
        };
        alternative_service_info.set_expiration(time_from_internal_value(expiration_int64));
    } else {
        return false;
    }

    // The advertised versions list is optional.
    if dict.contains_key(ADVERTISED_ALPNS_KEY) {
        let Some(versions_list) = find_list(dict, ADVERTISED_ALPNS_KEY) else {
            return false;
        };
        let mut advertised_versions: ParsedQuicVersionVector = Vec::new();
        for value in versions_list {
            let Value::String(version_string) = value else {
                return false;
            };
            let version = parse_quic_version_string(version_string);
            if version != ParsedQuicVersion::unsupported() {
                advertised_versions.push(version);
            }
        }
        alternative_service_info.set_advertised_versions(&advertised_versions);
    }

    true
}

/// `ParseAlternativeServiceInfo`. Sets `server_info.alternative_services` if
/// the data is valid. Returns `false` if the data is corrupted. Lack of data is
/// not corruption.
/// `HttpServerPropertiesManager::ParseAlternativeServiceInfo`, the static
/// function of the C++ class. The idna, the features, the histograms and the
/// clock that it reads are given here, since there is no manager to read
/// them from.
pub fn parse_alternative_service_info(
    idna: Box<dyn Idna>,
    features: FeatureList,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    server: &SchemeHostPort,
    server_pref_dict: &Dict,
    server_info: &mut ServerInfo,
) -> bool {
    let env = Env {
        idna,
        features,
        histograms,
        graph: RuleList::new(&[], &[]),
        clock,
    };
    parse_alternative_service_info_in(&env, server, server_pref_dict, server_info)
}

fn parse_alternative_service_info_in(
    env: &Env,
    server: &SchemeHostPort,
    server_pref_dict: &Dict,
    server_info: &mut ServerInfo,
) -> bool {
    let Some(alternative_service_list) = find_list(server_pref_dict, ALTERNATIVE_SERVICE_KEY)
    else {
        return true;
    };
    if server.scheme() != b"https" {
        return false;
    }
    // Ignore alternative services for origins with invalid hostnames or
    // restricted ports. `SetAlternativeServices()` never stores these, but the
    // prefs file may have been corrupted.
    if !is_valid_alternative_service_origin(
        env.idna.as_ref(),
        &env.features,
        &env.histograms,
        server,
    ) {
        return false;
    }

    let server_str = serialized_str(server).unwrap_or_default();
    let mut alternative_service_info_vector: AlternativeServiceInfoVector = Vec::new();
    for item in alternative_service_list {
        let Value::Dict(item_dict) = item else {
            return false;
        };
        let mut alternative_service_info = AlternativeServiceInfo::default();
        if !parse_alternative_service_info_dict_of_server(
            env,
            item_dict,
            &server_str,
            &mut alternative_service_info,
        ) {
            return false;
        }
        // As above, drop alternative services with invalid hostnames or
        // restricted ports.
        if !is_valid_alternative_service_destination(
            env.idna.as_ref(),
            &env.features,
            &env.histograms,
            alternative_service_info.alternative_service(),
        ) {
            continue;
        }
        if env.clock.now() < alternative_service_info.expiration() {
            alternative_service_info_vector.push(alternative_service_info);
        }
    }

    if alternative_service_info_vector.is_empty() {
        return false;
    }

    server_info.alternative_services = Some(alternative_service_info_vector);
    true
}

/// `ReadLastLocalAddressWhenQuicWorked`. Sets the address only if QUIC worked
/// on it and the stored address is valid.
fn read_last_local_address_when_quic_worked(
    http_server_properties_dict: &Dict,
    last_local_address_when_quic_worked: &mut IPAddress,
) {
    let Some(supports_quic_dict) = find_dict(http_server_properties_dict, SUPPORTS_QUIC_KEY) else {
        return;
    };
    let Some(Value::Bool(used_quic)) = supports_quic_dict.get(USED_QUIC_KEY) else {
        return;
    };
    if !used_quic {
        return;
    }

    let Some(address) = find_string(supports_quic_dict, ADDRESS_KEY) else {
        return;
    };
    let mut parsed = IPAddress::default();
    if parsed.assign_from_ip_literal(address) {
        *last_local_address_when_quic_worked = parsed;
    }
}

/// `ParseNetworkStats`.
fn parse_network_stats(
    _server: &SchemeHostPort,
    server_pref_dict: &Dict,
    server_info: &mut ServerInfo,
) {
    let Some(server_network_stats_dict) = find_dict(server_pref_dict, NETWORK_STATS_KEY) else {
        return;
    };
    let Some(srtt) = find_int(server_network_stats_dict, SRTT_KEY) else {
        return;
    };
    let mut server_network_stats = ServerNetworkStats::new();
    server_network_stats.srtt = TimeDelta::from_micros(i64::from(srtt));
    // The bandwidth estimate is not persisted yet.
    server_info.server_network_stats = Some(server_network_stats);
}

/// `AddToQuicServerInfoMap`.
fn add_to_quic_server_info_map(
    env: &Env,
    http_server_properties_dict: &Dict,
    use_network_anonymization_key: bool,
    quic_server_info_map: &mut QuicServerInfoMap,
) {
    let Some(quic_server_info_list) = find_list(http_server_properties_dict, QUIC_SERVERS) else {
        return;
    };

    for quic_server_info_value in quic_server_info_list {
        let Value::Dict(quic_server_info_dict) = quic_server_info_value else {
            continue;
        };

        let Some(quic_server_id_str) = find_string(quic_server_info_dict, QUIC_SERVER_ID_KEY)
        else {
            continue;
        };
        if quic_server_id_str.is_empty() {
            continue;
        }

        let Some((quic_server_id, privacy_mode)) = quic_server_id_from_string(quic_server_id_str)
        else {
            continue;
        };

        let Some(network_anonymization_key) = get_network_anonymization_key_from_dict(
            env,
            quic_server_info_dict,
            use_network_anonymization_key,
        ) else {
            continue;
        };

        let Some(quic_server_info) = find_string(quic_server_info_dict, SERVER_INFO_KEY) else {
            continue;
        };
        quic_server_info_map.put(
            QuicServerInfoMapKey::new(
                quic_server_id,
                privacy_mode,
                &network_anonymization_key,
                use_network_anonymization_key,
            ),
            quic_server_info.to_string(),
        );
    }
}

/// `GetNetworkAnonymizationKeyFromDict`. `None` if the key can't be loaded, or
/// if it is not empty and `use_network_anonymization_key` is false.
fn get_network_anonymization_key_from_dict(
    env: &Env,
    dict: &Dict,
    use_network_anonymization_key: bool,
) -> Option<NetworkAnonymizationKey> {
    let value = dict.get(NETWORK_ANONYMIZATION_KEY)?;
    let network_anonymization_key =
        NetworkAnonymizationKey::from_value(&Url::default(), &env.graph, &env.features, value)?;

    // Fail if NetworkAnonymizationKeys are disabled, but the entry has a
    // non-empty key.
    if !use_network_anonymization_key && !network_anonymization_key.is_empty() {
        return None;
    }
    Some(network_anonymization_key)
}

/// `GetAlternativeServiceToPersist`. Returns the alternative services to
/// persist: the ones that are valid and not expired. If the canonical suffix
/// has already been saved for the same NetworkAnonymizationKey, returns an
/// empty list.
fn get_alternative_service_to_persist(
    alternative_services: &Option<AlternativeServiceInfoVector>,
    server_info_key: &ServerInfoMapKey,
    now: Time,
    get_canonical_suffix: &dyn Fn(&str) -> Option<String>,
    persisted_canonical_suffix_set: &mut Vec<(String, NetworkAnonymizationKey)>,
) -> AlternativeServiceInfoVector {
    let Some(alternative_services) = alternative_services else {
        return Vec::new();
    };
    // Separate out the valid, non-expired entries.
    let notbroken: AlternativeServiceInfoVector = alternative_services
        .iter()
        .filter(|info| {
            info.expiration() >= now
                && is_alternate_protocol_valid(info.alternative_service().protocol)
        })
        .cloned()
        .collect();
    if notbroken.is_empty() {
        return notbroken;
    }
    let host = std::str::from_utf8(server_info_key.server.host()).unwrap_or_default();
    if let Some(canonical_suffix) = get_canonical_suffix(host) {
        // Don't save when information with the same canonical suffix has
        // already been saved.
        let already_saved = persisted_canonical_suffix_set.iter().any(|(suffix, key)| {
            *suffix == canonical_suffix && *key == server_info_key.network_anonymization_key
        });
        if already_saved {
            return Vec::new();
        }
        persisted_canonical_suffix_set.push((
            canonical_suffix,
            server_info_key.network_anonymization_key.clone(),
        ));
    }
    notbroken
}

/// `AddAlternativeServiceFieldsToDictionaryValue`.
fn add_alternative_service_fields_to_dictionary_value(
    alternative_service: &AlternativeService,
    dict: &mut Dict,
) {
    dict.insert(
        PORT_KEY.to_string(),
        Value::Int(i32::from(alternative_service.port)),
    );
    if !alternative_service.host.is_empty() {
        dict.insert(
            HOST_KEY.to_string(),
            Value::String(alternative_service.host.clone()),
        );
    }
    dict.insert(
        PROTOCOL_KEY.to_string(),
        Value::String(next_proto_to_string(alternative_service.protocol).to_string()),
    );
}

/// `TryAddBrokenAlternativeServiceFieldsToDictionaryValue`. Fails for
/// NetworkAnonymizationKeys that can't be persisted, like unique origins.
fn try_add_broken_alternative_service_fields_to_dictionary_value(
    broken_alt_service: &BrokenAlternativeService,
    dict: &mut Dict,
) -> bool {
    let Some(network_anonymization_key_value) =
        broken_alt_service.network_anonymization_key.to_value()
    else {
        return false;
    };

    dict.insert(
        NETWORK_ANONYMIZATION_KEY.to_string(),
        network_anonymization_key_value,
    );
    add_alternative_service_fields_to_dictionary_value(
        &broken_alt_service.alternative_service,
        dict,
    );
    true
}

/// `PrivacyModeToPathString`. The path of the privacy mode in the stored
/// server ID. `PRIVACY_MODE_DISABLED` has no path: `QuicServerIdToString`
/// doesn't call this for it, and the empty string is given here.
fn privacy_mode_to_path_string(privacy_mode: PrivacyMode) -> &'static [u8] {
    match privacy_mode {
        PrivacyMode::Disabled => b"",
        PrivacyMode::Enabled => PRIVACY_MODE_ENABLED_PATH,
        PrivacyMode::EnabledWithoutClientCerts => PRIVACY_MODE_ENABLED_WITHOUT_CLIENT_CERTS_PATH,
        PrivacyMode::EnabledPartitionedStateAllowed => {
            PRIVACY_MODE_ENABLED_PARTITIONED_STATE_ALLOWED_PATH
        }
    }
}

/// `PrivacyModeFromPathString`.
fn privacy_mode_from_path_string(path: &[u8]) -> Option<PrivacyMode> {
    if path == PRIVACY_MODE_DISABLED_PATH {
        Some(PrivacyMode::Disabled)
    } else if path == PRIVACY_MODE_ENABLED_PATH {
        Some(PrivacyMode::Enabled)
    } else if path == PRIVACY_MODE_ENABLED_WITHOUT_CLIENT_CERTS_PATH {
        Some(PrivacyMode::EnabledWithoutClientCerts)
    } else if path == PRIVACY_MODE_ENABLED_PARTITIONED_STATE_ALLOWED_PATH {
        Some(PrivacyMode::EnabledPartitionedStateAllowed)
    } else {
        None
    }
}

/// `QuicServerIdFromString`. Parses the URL that stores a server ID and its
/// privacy mode.
fn quic_server_id_from_string(text: &str) -> Option<(QuicServerId, PrivacyMode)> {
    let url: GURL = gurl(text);
    if !url.is_valid() {
        return None;
    }
    let privacy_mode = privacy_mode_from_path_string(url.path())?;

    let host_port_pair = HostPortPair::from_url(&Url::default(), &url);
    Some((
        QuicServerId::new(host_port_pair.host(), host_port_pair.port()),
        privacy_mode,
    ))
}

/// `QuicServerIdToString`.
fn quic_server_id_to_string(server_id: &QuicServerId, privacy_mode: PrivacyMode) -> String {
    let path = if privacy_mode == PrivacyMode::Disabled {
        ""
    } else {
        std::str::from_utf8(privacy_mode_to_path_string(privacy_mode)).unwrap_or_default()
    };
    format!("https://{}{}", server_id.to_host_port_string(), path)
}

/// `Time::FromInternalValue`: microseconds since the Windows epoch.
fn time_from_internal_value(value: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(value))
}

/// `Time::ToInternalValue`.
fn time_to_internal_value(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// The text of a serialized origin. `None` if it is not UTF-8.
fn serialized_str(server: &SchemeHostPort) -> Option<String> {
    String::from_utf8(server.serialize()).ok()
}

fn find_string<'d>(dict: &'d Dict, key: &str) -> Option<&'d str> {
    match dict.get(key) {
        Some(Value::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    match dict.get(key) {
        Some(Value::Int(number)) => Some(*number),
        _ => None,
    }
}

fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    match dict.get(key) {
        Some(Value::Bool(flag)) => Some(*flag),
        _ => None,
    }
}

fn find_list<'d>(dict: &'d Dict, key: &str) -> Option<&'d List> {
    match dict.get(key) {
        Some(Value::List(list)) => Some(list),
        _ => None,
    }
}

fn find_dict<'d>(dict: &'d Dict, key: &str) -> Option<&'d Dict> {
    match dict.get(key) {
        Some(Value::Dict(inner)) => Some(inner),
        _ => None,
    }
}

/// `SaveAlternativeServiceToServerPrefs`.
fn save_alternative_service_to_server_prefs(
    alternative_service_info_vector: &AlternativeServiceInfoVector,
    server_pref_dict: &mut Dict,
) {
    if alternative_service_info_vector.is_empty() {
        return;
    }
    let mut alternative_service_list: List = Vec::new();
    for alternative_service_info in alternative_service_info_vector {
        let alternative_service = alternative_service_info.alternative_service();
        let mut alternative_service_dict = Dict::new();
        add_alternative_service_fields_to_dictionary_value(
            alternative_service,
            &mut alternative_service_dict,
        );
        // JSON can't store a 64-bit integer, so the expiration is a string.
        alternative_service_dict.insert(
            EXPIRATION_KEY.to_string(),
            Value::String(
                time_to_internal_value(alternative_service_info.expiration()).to_string(),
            ),
        );
        let advertised_versions_list: List = alternative_service_info
            .advertised_versions()
            .iter()
            .map(|version| Value::String(alpn_for_version(*version).to_string()))
            .collect();
        alternative_service_dict.insert(
            ADVERTISED_ALPNS_KEY.to_string(),
            Value::List(advertised_versions_list),
        );
        alternative_service_list.push(Value::Dict(alternative_service_dict));
    }
    if alternative_service_list.is_empty() {
        return;
    }
    server_pref_dict.insert(
        ALTERNATIVE_SERVICE_KEY.to_string(),
        Value::List(alternative_service_list),
    );
}

/// `SaveLastLocalAddressWhenQuicWorkedToPrefs`.
fn save_last_local_address_when_quic_worked_to_prefs(
    last_local_address_when_quic_worked: &IPAddress,
    http_server_properties_dict: &mut Dict,
) {
    if !last_local_address_when_quic_worked.is_valid() {
        return;
    }

    let mut supports_quic_dict = Dict::new();
    supports_quic_dict.insert(USED_QUIC_KEY.to_string(), Value::Bool(true));
    supports_quic_dict.insert(
        ADDRESS_KEY.to_string(),
        Value::String(last_local_address_when_quic_worked.to_string()),
    );
    http_server_properties_dict.insert(
        SUPPORTS_QUIC_KEY.to_string(),
        Value::Dict(supports_quic_dict),
    );
}

/// `SaveNetworkStatsToServerPrefs`. The bandwidth estimate is not persisted.
fn save_network_stats_to_server_prefs(
    server_network_stats: &ServerNetworkStats,
    server_pref_dict: &mut Dict,
) {
    let mut server_network_stats_dict = Dict::new();
    // JSON has no 64-bit integers, so the value is cast to `int`, as the C++
    // `static_cast<int>` does.
    server_network_stats_dict.insert(
        SRTT_KEY.to_string(),
        Value::Int(server_network_stats.srtt.in_micros() as i32),
    );
    server_pref_dict.insert(
        NETWORK_STATS_KEY.to_string(),
        Value::Dict(server_network_stats_dict),
    );
}

/// `SaveQuicServerInfoMapToServerPrefs`.
fn save_quic_server_info_map_to_server_prefs(
    quic_server_info_map: &QuicServerInfoMap,
    http_server_properties_dict: &mut Dict,
) {
    if quic_server_info_map.is_empty() {
        return;
    }
    let mut quic_servers_list: List = Vec::new();
    // The least recently used item first.
    for (key, server_info) in quic_server_info_map.iter_back_to_front() {
        // Entries with ephemeral keys are not saved.
        let Some(network_anonymization_key_value) = key.network_anonymization_key.to_value() else {
            continue;
        };

        let mut quic_server_pref_dict = Dict::new();
        quic_server_pref_dict.insert(
            QUIC_SERVER_ID_KEY.to_string(),
            Value::String(quic_server_id_to_string(&key.server_id, key.privacy_mode)),
        );
        quic_server_pref_dict.insert(
            NETWORK_ANONYMIZATION_KEY.to_string(),
            network_anonymization_key_value,
        );
        quic_server_pref_dict.insert(
            SERVER_INFO_KEY.to_string(),
            Value::String(server_info.clone()),
        );

        quic_servers_list.push(Value::Dict(quic_server_pref_dict));
    }
    http_server_properties_dict.insert(QUIC_SERVERS.to_string(), Value::List(quic_servers_list));
}

/// `SaveBrokenAlternativeServicesToPrefs`.
fn save_broken_alternative_services_to_prefs(
    features: &FeatureList,
    broken_alternative_service_list: &BrokenAlternativeServiceList,
    max_broken_alternative_services: usize,
    recently_broken_alternative_services: &RecentlyBrokenAlternativeServices,
    http_server_properties_dict: &mut Dict,
    clock: &Rc<dyn Clock>,
) {
    if !features.is_enabled(&PERSIST_BROKEN_ALTERNATIVE_SERVICES) {
        return;
    }

    if broken_alternative_service_list.is_empty() && recently_broken_alternative_services.is_empty()
    {
        return;
    }

    // The JSON list is in LRU order, least recently used first, according to
    // `recently_broken_alternative_services`.
    let mut json_list: List = Vec::new();

    // Maps a recently-broken alternative service to its index in `json_list`.
    let mut json_list_index_map: Vec<(BrokenAlternativeService, usize)> = Vec::new();

    for (broken_alt_service, broken_count) in
        recently_broken_alternative_services.iter_back_to_front()
    {
        let mut entry_dict = Dict::new();
        if !try_add_broken_alternative_service_fields_to_dictionary_value(
            broken_alt_service,
            &mut entry_dict,
        ) {
            continue;
        }
        entry_dict.insert(BROKEN_COUNT_KEY.to_string(), Value::Int(*broken_count));
        json_list_index_map.push((broken_alt_service.clone(), json_list.len()));
        json_list.push(Value::Dict(entry_dict));
    }

    // Add the expiration times from `broken_alternative_service_list`.
    for (broken_alt_service, expiration_time_ticks) in broken_alternative_service_list
        .iter()
        .take(max_broken_alternative_services)
    {
        // Convert the expiration from `TimeTicks` to `Time` to `time_t`.
        let expiration_int64 =
            (clock.now() + (*expiration_time_ticks - clock.now_ticks())).to_time_t();
        let expiration_string = expiration_int64.to_string();

        let index_in_json = json_list_index_map
            .iter()
            .find(|(service, _)| service == broken_alt_service)
            .map(|(_, index)| *index);
        if let Some(json_list_index) = index_in_json {
            if let Some(Value::Dict(entry_dict)) = json_list.get_mut(json_list_index) {
                entry_dict.insert(
                    BROKEN_UNTIL_KEY.to_string(),
                    Value::String(expiration_string),
                );
            }
        } else {
            let mut entry_dict = Dict::new();
            if !try_add_broken_alternative_service_fields_to_dictionary_value(
                broken_alt_service,
                &mut entry_dict,
            ) {
                continue;
            }
            entry_dict.insert(
                BROKEN_UNTIL_KEY.to_string(),
                Value::String(expiration_string),
            );
            json_list.push(Value::Dict(entry_dict));
        }
    }

    // This happens when all entries are for NetworkAnonymizationKeys of opaque
    // origins.
    if json_list.is_empty() {
        return;
    }

    http_server_properties_dict.insert(
        BROKEN_ALTERNATIVE_SERVICES_KEY.to_string(),
        Value::List(json_list),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use net_base_s3::features::PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY;
    use net_http_s3::http_server_properties::{
        QuicServerInfoMapKey, DEFAULT_MAX_QUIC_SERVER_ENTRIES,
    };

    /// An IDNA that only lowers nothing: ASCII hosts are valid as they are.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    /// A pref delegate that keeps the dictionary that it was given. The
    /// callback of `wait_for_pref_load` is kept, and never run by these tests.
    struct FakePrefDelegate {
        dict: Dict,
        written: Rc<RefCell<Option<Dict>>>,
        pref_loaded: Option<Box<dyn FnOnce()>>,
    }

    impl PrefDelegate for FakePrefDelegate {
        fn get_server_properties(&self) -> &Dict {
            &self.dict
        }

        fn set_server_properties(&mut self, dict: Dict, callback: Option<Box<dyn FnOnce()>>) {
            *self.written.borrow_mut() = Some(dict.clone());
            self.dict = dict;
            if let Some(callback) = callback {
                callback();
            }
        }

        fn wait_for_pref_load(&mut self, pref_loaded_callback: Box<dyn FnOnce()>) {
            self.pref_loaded = Some(pref_loaded_callback);
        }
    }

    fn features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);
        features
    }

    fn manager_with(dict: Dict, written: Rc<RefCell<Option<Dict>>>) -> HttpServerPropertiesManager {
        HttpServerPropertiesManager::new(
            Box::new(FakePrefDelegate {
                dict,
                written,
                pref_loaded: None,
            }),
            Box::new(|_, _, _, _, _| {}),
            DEFAULT_MAX_QUIC_SERVER_ENTRIES,
            None,
            Rc::new(TestClock::default()),
            Box::new(AsciiIdna),
            features(),
            Histograms::default(),
            RuleList::new(&[], &[]),
        )
    }

    #[test]
    fn privacy_mode_round_trips_through_the_server_id_string() {
        let server_id = QuicServerId::new("quic.example", 443);
        for mode in [
            PrivacyMode::Disabled,
            PrivacyMode::Enabled,
            PrivacyMode::EnabledWithoutClientCerts,
            PrivacyMode::EnabledPartitionedStateAllowed,
        ] {
            let text = quic_server_id_to_string(&server_id, mode);
            let (parsed_id, parsed_mode) =
                quic_server_id_from_string(&text).expect("the stored form parses");
            assert_eq!(parsed_id.host(), "quic.example");
            assert_eq!(parsed_id.port(), 443);
            assert_eq!(parsed_mode, mode);
        }
        assert_eq!(
            quic_server_id_to_string(&server_id, PrivacyMode::Disabled),
            "https://quic.example:443"
        );
        assert_eq!(
            quic_server_id_to_string(&server_id, PrivacyMode::Enabled),
            "https://quic.example:443/private"
        );
    }

    #[test]
    fn privacy_mode_path_rejects_unknown_paths() {
        assert_eq!(privacy_mode_from_path_string(b"/other"), None);
        assert_eq!(privacy_mode_from_path_string(b""), None);
        assert_eq!(
            privacy_mode_from_path_string(b"/"),
            Some(PrivacyMode::Disabled)
        );
    }

    #[test]
    fn a_stored_version_other_than_the_current_one_loads_nothing() {
        let mut dict = Dict::new();
        dict.insert(VERSION_KEY.to_string(), Value::Int(4));
        dict.insert(SERVERS_KEY.to_string(), Value::List(Vec::new()));
        let manager = manager_with(dict, Rc::new(RefCell::new(None)));
        let loaded = manager.read_prefs();
        assert!(loaded.server_info_map.is_none());
        assert!(loaded.quic_server_info_map.is_none());
        assert!(loaded.broken_alternative_service_list.is_none());
    }

    #[test]
    fn a_current_version_without_a_servers_list_loads_nothing() {
        let mut dict = Dict::new();
        dict.insert(VERSION_KEY.to_string(), Value::Int(VERSION_NUMBER));
        let manager = manager_with(dict, Rc::new(RefCell::new(None)));
        assert!(manager.read_prefs().server_info_map.is_none());
    }

    #[test]
    fn quic_server_info_and_last_local_address_survive_a_write_and_a_read() {
        let written = Rc::new(RefCell::new(None));
        let mut manager = manager_with(Dict::new(), Rc::clone(&written));

        let mut quic_map = QuicServerInfoMap::new(Some(DEFAULT_MAX_QUIC_SERVER_ENTRIES));
        quic_map.put(
            QuicServerInfoMapKey::new(
                QuicServerId::new("quic.example", 443),
                PrivacyMode::Enabled,
                &NetworkAnonymizationKey::default(),
                true,
            ),
            "info".to_string(),
        );
        let local_address = IPAddress::from_ipv4(192, 168, 0, 7);
        manager.write_to_prefs(
            &ServerInfoMap::new(),
            &|_| None,
            &local_address,
            &quic_map,
            &Vec::new(),
            &RecentlyBrokenAlternativeServices::new(
                MAX_RECENTLY_BROKEN_ALTERNATIVE_SERVICE_ENTRIES,
            ),
            None,
        );

        let stored = written.borrow().clone().expect("the prefs were written");
        let reader = manager_with(stored, Rc::new(RefCell::new(None)));
        let loaded = reader.read_prefs();
        assert_eq!(loaded.last_local_address_when_quic_worked, local_address);
        let quic = loaded
            .quic_server_info_map
            .expect("the servers list is there");
        assert_eq!(quic.len(), 1);
        let (key, value) = quic.iter().next().expect("one entry");
        assert_eq!(key.server_id.host(), "quic.example");
        assert_eq!(key.server_id.port(), 443);
        assert_eq!(key.privacy_mode, PrivacyMode::Enabled);
        assert_eq!(value, "info");
    }
}
