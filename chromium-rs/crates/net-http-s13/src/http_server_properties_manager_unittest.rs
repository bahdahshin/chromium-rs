// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_server_properties_manager_unittest.cc`.
//!
//! The C++ fixture runs on a mock task environment. Here the tasks that are
//! pending in that environment are the due times of the prefs write timer and
//! of the expiration timer of the broken alternative services. The fixture
//! fires them in time order, as `FastForwardBy` and
//! `FastForwardUntilNoTasksRemain` do.
//!
//! The pref delegate is a fake with a shared state, so that the test can read
//! the counters and run the callbacks of `SetServerProperties`. The manager
//! passes the values it loads to a callback, which the fixture gives to
//! [`HttpServerProperties::on_prefs_loaded`], as the owner of the properties
//! does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use net_base_s1::ip_address::IPAddress;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s2::host_port_pair::{Authority, HostPortPair, UrlAuthority};
use net_base_s3::features::{
    INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE,
    PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, PERSIST_BROKEN_ALTERNATIVE_SERVICES,
};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::privacy_mode::PrivacyMode;
use net_cert_s1::quic_context::default_supported_quic_versions;
use net_http_s3::alternative_service::{
    AlternativeService, AlternativeServiceInfo, AlternativeServiceInfoVector,
};
use net_http_s3::broken_alternative_services::RecentlyBrokenAlternativeServices;
use net_http_s3::http_server_properties::{
    HttpServerProperties, HttpServerPropertiesManager as ManagerTrait, PrefDelegate,
    QuicServerInfoMap, ServerInfo, ServerInfoMap, ServerInfoMapKey, ServerNetworkStats,
};
use net_ssl_s1::next_proto::NextProto;
use third_party_api::icu::Idna;
use third_party_api::quiche::{
    all_supported_versions, ParsedQuicVersion, ParsedQuicVersionVector, QuicServerId,
};
use url_4::component::Component;
use url_parse_s1::url_parse::{parse_authority, ParserMode};
use url_parse_s1::{gurl, Url};
use url_s3::scheme_host_port::SchemeHostPort;

use crate::http_server_properties_manager::{
    parse_alternative_service_info, HttpServerPropertiesManager, OnPrefsLoadedCallback,
};

/// The ICU stand-in: ASCII hosts are unchanged.
struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        Some(host.to_vec())
    }
}

/// The URL parser of `HostPortPair::FromString`, for the tests.
struct TestAuthority;

impl UrlAuthority for TestAuthority {
    fn parse_authority(&self, spec: &str) -> Authority {
        let whole = Component {
            begin: 0,
            len: spec.len() as i32,
        };
        let [username, password, hostname, port] =
            parse_authority(spec.as_bytes(), &whole, ParserMode::SpecialUrl);
        Authority {
            username,
            password,
            hostname,
            port,
        }
    }
}

/// `url::SchemeHostPort(scheme, host, port)`.
fn origin(scheme: &str, host: &str, port: u16) -> SchemeHostPort {
    SchemeHostPort::new(&AsciiIdna, scheme.as_bytes(), host.as_bytes(), port)
}

/// `NetworkAnonymizationKey()`.
fn nak() -> NetworkAnonymizationKey {
    NetworkAnonymizationKey::default()
}

/// `AlternativeService(protocol, host, port)`.
fn alt(protocol: NextProto, host: &str, port: u16) -> AlternativeService {
    AlternativeService::new(protocol, host, port)
}

fn set(dict: &mut Dict, key: &str, value: impl Into<Value>) {
    dict.insert(key.to_owned(), value.into());
}

/// `base::ListValue` of dictionaries.
fn dict_list(items: Vec<Dict>) -> Value {
    Value::List(items.into_iter().map(Value::Dict).collect())
}

/// The `version` field of `DictWithVersion()`.
fn dict_with_version() -> Dict {
    let mut dict = Dict::new();
    set(&mut dict, "version", 5);
    dict
}

/// The value that the pref delegate keeps. The dictionary is kept for as long
/// as the program runs, since `PrefDelegate::get_server_properties` returns a
/// reference. The tests store only a few dictionaries.
fn leak(dict: Dict) -> &'static Dict {
    Box::leak(Box::new(dict))
}

/// The state of the `MockPrefDelegate` that the fixture also reads.
struct PrefState {
    prefs: RefCell<&'static Dict>,
    /// The callback of `WaitForPrefLoad`, run by the next write or by the
    /// fixture's `InitializePrefs`.
    prefs_changed_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    /// Run after each update, to check the prefs on destruction.
    extra_prefs_changed_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    num_pref_updates: Cell<i32>,
    /// The callback of the last `SetServerProperties`.
    set_properties_callback: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl PrefState {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            prefs: RefCell::new(leak(Dict::new())),
            prefs_changed_callback: RefCell::new(None),
            extra_prefs_changed_callback: RefCell::new(None),
            num_pref_updates: Cell::new(0),
            set_properties_callback: RefCell::new(None),
        })
    }

    fn set_prefs(&self, dict: Dict) {
        *self.prefs.borrow_mut() = leak(dict);
    }

    fn get_and_clear_num_pref_updates(&self) -> i32 {
        self.num_pref_updates.replace(0)
    }

    /// `GetSetPropertiesCallback()`: the callback of the last write.
    fn take_set_properties_callback(&self) -> Option<Box<dyn FnOnce()>> {
        self.set_properties_callback.borrow_mut().take()
    }

    /// Runs the callback of `WaitForPrefLoad`, if it is still pending. The
    /// borrow is released first, since the callback calls back into the
    /// manager.
    fn run_prefs_changed_callback(&self) {
        let callback = self.prefs_changed_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// `MockPrefDelegate`.
struct MockPrefDelegate {
    state: Rc<PrefState>,
}

impl PrefDelegate for MockPrefDelegate {
    fn get_server_properties(&self) -> &Dict {
        let prefs: &'static Dict = *self.state.prefs.borrow();
        prefs
    }

    fn set_server_properties(&mut self, dict: Dict, callback: Option<Box<dyn FnOnce()>>) {
        self.state.set_prefs(dict);
        self.state
            .num_pref_updates
            .set(self.state.num_pref_updates.get() + 1);
        self.state.run_prefs_changed_callback();
        let extra = self.state.extra_prefs_changed_callback.borrow_mut().take();
        if let Some(extra) = extra {
            extra();
        }
        *self.state.set_properties_callback.borrow_mut() = callback;
    }

    fn wait_for_pref_load(&mut self, pref_loaded_callback: Box<dyn FnOnce()>) {
        assert!(self.state.prefs_changed_callback.borrow().is_none());
        *self.state.prefs_changed_callback.borrow_mut() = Some(pref_loaded_callback);
    }
}

/// The values that the manager passes to its `OnPrefsLoadedCallback`.
struct Loaded {
    server_info_map: Option<ServerInfoMap>,
    last_local_address_when_quic_worked: IPAddress,
    quic_server_info_map: Option<QuicServerInfoMap>,
    broken: Option<(
        net_http_s3::broken_alternative_services::BrokenAlternativeServiceList,
        net_http_s3::broken_alternative_services::RecentlyBrokenAlternativeServices,
    )>,
}

/// The task of the mock task environment that is due next.
#[derive(Clone, Copy, PartialEq)]
enum Due {
    PrefsUpdate,
    BrokenExpiration,
}

/// The properties with their pref delegate, as `HttpServerProperties` builds
/// them. The manager keeps the values that it loads in `loaded`.
struct Built {
    props: HttpServerProperties,
    state: Rc<PrefState>,
    loaded: Rc<RefCell<Option<Loaded>>>,
}

/// The manager with a pref delegate that keeps `state`. The values that it
/// loads go to `loaded`.
fn build_manager(
    features: &FeatureList,
    clock: &TestClock,
    state: &Rc<PrefState>,
    loaded: &Rc<RefCell<Option<Loaded>>>,
) -> HttpServerPropertiesManager {
    let captured = Rc::clone(loaded);
    let on_prefs_loaded: OnPrefsLoadedCallback = Box::new(
        move |server_info_map,
              last_local_address_when_quic_worked,
              quic_server_info_map,
              broken,
              recently_broken| {
            let broken = match (broken, recently_broken) {
                (Some(broken), Some(recently)) => Some((broken, recently)),
                _ => None,
            };
            *captured.borrow_mut() = Some(Loaded {
                server_info_map,
                last_local_address_when_quic_worked,
                quic_server_info_map,
                broken,
            });
        },
    );
    HttpServerPropertiesManager::new(
        Box::new(MockPrefDelegate {
            state: Rc::clone(state),
        }),
        on_prefs_loaded,
        10, // max_server_configs_stored_in_properties
        None,
        Rc::new(clock.clone()),
        Box::new(AsciiIdna),
        features.clone(),
        Histograms::default(),
        RuleList::new(&["test"], &[]),
    )
}

/// The properties with their pref delegate, as `HttpServerProperties` builds
/// them.
fn build_properties(features: &FeatureList, clock: &TestClock) -> Built {
    let state = PrefState::new();
    let loaded: Rc<RefCell<Option<Loaded>>> = Rc::new(RefCell::new(None));
    let manager = build_manager(features, clock, &state, &loaded);
    let props = HttpServerProperties::new(
        Box::new(AsciiIdna),
        Histograms::default(),
        features,
        Some(Box::new(manager)),
        default_supported_quic_versions(),
    );
    Built {
        props,
        state,
        loaded,
    }
}

/// `HttpServerPropertiesManagerTest`.
struct Fixture {
    features: FeatureList,
    clock: TestClock,
    state: Rc<PrefState>,
    loaded: Rc<RefCell<Option<Loaded>>>,
    props: HttpServerProperties,
    one_day_from_now: Time,
    advertised_versions: ParsedQuicVersionVector,
}

impl Fixture {
    fn new() -> Self {
        // The C++ fixture disables the two delay experiments of broken
        // alternative services.
        Self::with_features(FeatureList::default())
    }

    /// A fixture whose properties use `features`. As in the C++ fixture, the
    /// two delay experiments of broken alternative services are disabled.
    fn with_features(mut features: FeatureList) -> Self {
        features.set_enabled(&INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, false);
        features.set_enabled(&MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, false);
        let clock = TestClock::default();
        let built = build_properties(&features, &clock);
        let mut fixture = Self {
            features,
            clock,
            state: built.state,
            loaded: built.loaded,
            props: built.props,
            one_day_from_now: Time::default(),
            advertised_versions: default_supported_quic_versions(),
        };
        fixture.one_day_from_now = fixture.clock.now() + TimeDelta::from_days(1);
        assert!(!fixture.props.is_initialized());
        assert_eq!(0, fixture.pending_task_count());
        assert_eq!(0, fixture.state.get_and_clear_num_pref_updates());
        fixture
    }

    fn now(&self) -> Time {
        self.clock.now()
    }

    fn now_ticks(&self) -> TimeTicks {
        self.clock.now_ticks()
    }

    /// `GetPendingMainThreadTaskCount()`: the prefs write timer and the
    /// expiration timer of the broken alternative services, when they run.
    fn pending_task_count(&self) -> usize {
        usize::from(self.props.prefs_update_due().is_some())
            + usize::from(
                self.props
                    .broken_alternative_services_expiration_timer_due()
                    .is_some(),
            )
    }

    /// The task that is due first, and when.
    fn next_due(&self) -> Option<(TimeTicks, Due)> {
        let prefs = self
            .props
            .prefs_update_due()
            .map(|when| (when, Due::PrefsUpdate));
        let expiration = self
            .props
            .broken_alternative_services_expiration_timer_due()
            .map(|when| (when, Due::BrokenExpiration));
        match (prefs, expiration) {
            (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
            (a, b) => a.or(b),
        }
    }

    /// Moves both clocks to `when`, if it is later than now.
    fn advance_to(&mut self, when: TimeTicks) {
        let now_ticks = self.now_ticks();
        if when > now_ticks {
            self.clock.advance(when - now_ticks);
        }
    }

    /// Runs the task that is due first, if it is due by `limit`. Returns
    /// whether a task ran.
    fn run_next_due(&mut self, limit: Option<TimeTicks>) -> bool {
        let Some((when, due)) = self.next_due() else {
            return false;
        };
        if limit.is_some_and(|limit| when > limit) {
            return false;
        }
        self.advance_to(when);
        match due {
            Due::PrefsUpdate => self.props.on_prefs_update_timer_fired(),
            Due::BrokenExpiration => self.props.fire_broken_alternative_services_timer(when),
        }
        true
    }

    /// `FastForwardBy(delta)`.
    fn fast_forward_by(&mut self, delta: TimeDelta) {
        let target = self.now_ticks() + delta;
        while self.run_next_due(Some(target)) {}
        self.advance_to(target);
    }

    /// `FastForwardUntilNoTasksRemain()`.
    fn fast_forward_until_no_tasks_remain(&mut self) {
        let mut runs = 0;
        while self.run_next_due(None) {
            runs += 1;
            assert!(runs < 1000, "the tasks do not stop");
        }
    }

    /// `InitializePrefs(dict, expect_pref_update)`: loads `dict` through the
    /// pref delegate and passes the values to the properties.
    /// Loads `dict` through the pref delegate, and passes the values to the
    /// properties, without checking the tasks.
    fn load_prefs(&mut self, dict: Dict) {
        assert!(!self.props.is_initialized());
        self.state.set_prefs(dict);
        self.state.run_prefs_changed_callback();
        let loaded = self
            .loaded
            .borrow_mut()
            .take()
            .expect("the prefs were loaded");
        let now_ticks = self.now_ticks();
        self.props.on_prefs_loaded(
            now_ticks,
            loaded.server_info_map,
            loaded.last_local_address_when_quic_worked,
            loaded.quic_server_info_map,
            loaded.broken,
        );
        assert!(self.props.is_initialized());
    }

    /// `InitializePrefs(dict, expect_pref_update)`.
    fn initialize_prefs(&mut self, dict: Dict, expect_pref_update: bool) {
        self.load_prefs(dict);
        if !expect_pref_update {
            assert_eq!(0, self.pending_task_count());
            assert_eq!(0, self.state.get_and_clear_num_pref_updates());
        } else {
            assert_eq!(1, self.pending_task_count());
            assert_eq!(0, self.state.get_and_clear_num_pref_updates());
            self.fast_forward_until_no_tasks_remain();
            assert_eq!(1, self.state.get_and_clear_num_pref_updates());
        }
    }

    fn initialize_prefs_default(&mut self) {
        self.initialize_prefs(Dict::new(), false);
    }

    /// `HasAlternativeService(server, nak)`.
    fn has_alternative_service(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        let now = self.now();
        !self
            .props
            .get_alternative_service_infos(now, server, network_anonymization_key)
            .is_empty()
    }

    /// `GetAlternativeServiceInfos(server, nak)` at the current time.
    fn alternative_service_infos(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> AlternativeServiceInfoVector {
        let now = self.now();
        self.props
            .get_alternative_service_infos(now, server, network_anonymization_key)
    }

    /// `SetHttp2AlternativeService(server, nak, alt, expiration)`.
    fn set_http2(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        alternative_service: AlternativeService,
        expiration: Time,
    ) {
        let now = self.now();
        let now_ticks = self.now_ticks();
        self.props.set_http2_alternative_service(
            now_ticks,
            now,
            server,
            network_anonymization_key,
            alternative_service,
            expiration,
        );
    }

    /// `SetAlternativeServices(server, nak, vector)`.
    fn set_alternative_services(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        vector: &AlternativeServiceInfoVector,
    ) {
        let now = self.now();
        let now_ticks = self.now_ticks();
        self.props.set_alternative_services(
            now_ticks,
            now,
            server,
            network_anonymization_key,
            vector,
        );
    }

    /// `SetSupportsSpdy(server, nak, value)`.
    fn set_supports_spdy(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
        supports_spdy: bool,
    ) {
        let now_ticks = self.now_ticks();
        self.props
            .set_supports_spdy(now_ticks, server, network_anonymization_key, supports_spdy);
    }

    /// `SupportsRequestPriority(server, nak)` at the current time.
    fn supports_request_priority(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        let now = self.now();
        self.props
            .supports_request_priority(now, server, network_anonymization_key)
    }

    /// `MarkAlternativeServiceBroken(alt, nak)`.
    fn mark_broken(
        &mut self,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let now_ticks = self.now_ticks();
        self.props.mark_alternative_service_broken(
            &self.features,
            now_ticks,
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
        let now_ticks = self.now_ticks();
        self.props
            .mark_alternative_service_broken_until_default_network_changes(
                &self.features,
                now_ticks,
                alternative_service,
                network_anonymization_key,
            );
    }

    /// `ConfirmAlternativeService(alt, nak)`.
    fn confirm(
        &mut self,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let now_ticks = self.now_ticks();
        self.props.confirm_alternative_service(
            now_ticks,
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
        self.props
            .is_alternative_service_broken(alternative_service, network_anonymization_key)
    }

    /// `WasAlternativeServiceRecentlyBroken(alt, nak)`.
    fn was_recently_broken(
        &mut self,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        self.props
            .was_alternative_service_recently_broken(alternative_service, network_anonymization_key)
    }

    /// `Clear(callback)`.
    fn clear(&mut self, callback: Option<Box<dyn FnOnce()>>) {
        let pending = self.props.clear(callback);
        assert!(pending.is_none());
    }
}

/// `BadCachedHostPortPair`: a server whose port is out of range is ignored.
#[test]
fn bad_cached_host_port_pair() {
    let mut server_pref_dict = Dict::new();

    // Set supports_spdy for www.google.com:65536.
    set(&mut server_pref_dict, "supports_spdy", true);

    // Set up alternative_service for www.google.com:65536.
    let mut alternative_service_dict = Dict::new();
    set(&mut alternative_service_dict, "protocol_str", "h2");
    set(&mut alternative_service_dict, "port", 80);
    set(
        &mut server_pref_dict,
        "alternative_service",
        dict_list(vec![alternative_service_dict]),
    );

    // Set up ServerNetworkStats for www.google.com:65536.
    let mut stats = Dict::new();
    set(&mut stats, "srtt", 10);
    set(&mut server_pref_dict, "network_stats", stats);

    // Set the server preference for www.google.com:65536.
    let mut servers_dict = Dict::new();
    servers_dict.insert(
        "www.google.com:65536".to_owned(),
        Value::Dict(server_pref_dict),
    );
    let mut http_server_properties_dict = dict_with_version();
    set(
        &mut http_server_properties_dict,
        "servers",
        dict_list(vec![servers_dict]),
    );

    // Set quic_server_info for www.google.com:65536.
    let mut quic_server_pref_dict1 = Dict::new();
    set(
        &mut quic_server_pref_dict1,
        "server_info",
        "quic_server_info1",
    );
    let mut quic_servers_dict = Dict::new();
    quic_servers_dict.insert(
        "http://mail.google.com:65536".to_owned(),
        Value::Dict(quic_server_pref_dict1),
    );
    set(
        &mut http_server_properties_dict,
        "quic_servers",
        Value::Dict(quic_servers_dict),
    );

    // Set up the pref.
    let mut f = Fixture::new();
    f.initialize_prefs(http_server_properties_dict, false);

    // Verify that nothing is set.
    let google_host_port_pair = HostPortPair::from_string("www.google.com:65536", &TestAuthority);
    let gooler_server = origin(
        "http",
        google_host_port_pair.host(),
        google_host_port_pair.port(),
    );

    assert!(!f.supports_request_priority(&gooler_server, &nak()));
    assert!(!f.has_alternative_service(&gooler_server, &nak()));
    assert!(f
        .props
        .get_server_network_stats(&gooler_server, &nak())
        .is_none());
    assert_eq!(0, f.props.quic_server_info_map().len());
}

/// `BadCachedAltProtocolPort`: an alternative service with a bad port is
/// ignored.
#[test]
fn bad_cached_alt_protocol_port() {
    let mut server_pref_dict = Dict::new();

    // Set supports_spdy for www.google.com:80.
    set(&mut server_pref_dict, "supports_spdy", true);

    // Set up alternative_service for www.google.com:80.
    let mut alternative_service_dict = Dict::new();
    set(&mut alternative_service_dict, "protocol_str", "h2");
    set(&mut alternative_service_dict, "port", 65536);
    set(
        &mut server_pref_dict,
        "alternative_service",
        dict_list(vec![alternative_service_dict]),
    );

    // Set the server preference for www.google.com:80.
    let mut servers_dict = Dict::new();
    servers_dict.insert(
        "www.google.com:80".to_owned(),
        Value::Dict(server_pref_dict),
    );
    let mut http_server_properties_dict = dict_with_version();
    set(
        &mut http_server_properties_dict,
        "servers",
        dict_list(vec![servers_dict]),
    );

    // Set up the pref.
    let mut f = Fixture::new();
    f.initialize_prefs(http_server_properties_dict, false);

    // Verify alternative service is not set.
    assert!(!f.has_alternative_service(&origin("http", "www.google.com", 80), &nak()));
}

/// `SupportsSpdy`: the value is written once, and the prefs follow.
#[test]
fn supports_spdy() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    // Add mail.google.com:443 as a supporting spdy server.
    let spdy_server = origin("https", "mail.google.com", 443);
    assert!(!f.supports_request_priority(&spdy_server, &nak()));
    f.set_supports_spdy(&spdy_server, &nak(), true);
    // Setting the value to the same thing again should not trigger another pref
    // update.
    f.set_supports_spdy(&spdy_server, &nak(), true);

    // Run the task.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    // Setting the value to the same thing again should not trigger another pref
    // update.
    f.set_supports_spdy(&spdy_server, &nak(), true);
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_eq!(0, f.pending_task_count());

    assert!(f.supports_request_priority(&spdy_server, &nak()));
}

/// Regression test for crbug.com/670519. Only one pref update is scheduled if
/// several updates happen in a given time period. A later one is scheduled
/// once the earlier one has run.
#[test]
fn single_pref_update_for_two_spdy_server_cache_changes() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    // Post an update task. SetSupportsSpdy calls ScheduleUpdatePrefs with a delay
    // of 60ms.
    let spdy_server = origin("https", "mail.google.com", 443);
    assert!(!f.supports_request_priority(&spdy_server, &nak()));
    f.set_supports_spdy(&spdy_server, &nak(), true);
    // The pref update task should be scheduled.
    assert_eq!(1, f.pending_task_count());

    // Move forward the task runner short by 20ms.
    f.fast_forward_by(
        HttpServerProperties::get_update_prefs_delay_for_testing() - TimeDelta::from_millis(20),
    );

    // Set another spdy server to trigger another call to
    // ScheduleUpdatePrefs. There should be no new update posted.
    let spdy_server2 = origin("https", "drive.google.com", 443);
    f.set_supports_spdy(&spdy_server2, &nak(), true);
    assert_eq!(1, f.pending_task_count());

    // Move forward the extra 20ms. The pref update should be executed.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    f.fast_forward_by(TimeDelta::from_millis(20));
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());
    assert_eq!(0, f.pending_task_count());

    assert!(f.supports_request_priority(&spdy_server, &nak()));
    assert!(f.supports_request_priority(&spdy_server2, &nak()));
    // Set the third spdy server to trigger one more call to
    // ScheduleUpdatePrefs. A new update task should be posted now since the
    // previous one is completed.
    let spdy_server3 = origin("https", "maps.google.com", 443);
    f.set_supports_spdy(&spdy_server3, &nak(), true);
    assert_eq!(1, f.pending_task_count());

    // Run the task.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());
}

/// `GetAlternativeServiceInfos`.
#[test]
fn get_alternative_service_infos() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let spdy_server_mail = origin("http", "mail.google.com", 80);
    assert!(!f.has_alternative_service(&spdy_server_mail, &nak()));
    let alternative_service = alt(NextProto::ProtoHTTP2, "mail.google.com", 443);
    let expiration = f.one_day_from_now;
    f.set_http2(
        &spdy_server_mail,
        &nak(),
        alternative_service.clone(),
        expiration,
    );
    // ExpectScheduleUpdatePrefs() should be called only once.
    f.set_http2(
        &spdy_server_mail,
        &nak(),
        alternative_service.clone(),
        expiration,
    );

    // Run the task.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    let infos = f.alternative_service_infos(&spdy_server_mail, &nak());
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service, infos[0].alternative_service());
}

/// `SetAlternativeServices`.
#[test]
fn set_alternative_services() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let spdy_server_mail = origin("http", "mail.google.com", 80);
    assert!(!f.has_alternative_service(&spdy_server_mail, &nak()));
    let alternative_service1 = alt(NextProto::ProtoHTTP2, "mail.google.com", 443);
    let alternative_service2 = alt(NextProto::ProtoQUIC, "mail.google.com", 1234);
    let advertised = f.advertised_versions.clone();
    let expiration = f.one_day_from_now;
    let alternative_service_info_vector: AlternativeServiceInfoVector = vec![
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service1.clone(),
            expiration,
        ),
        AlternativeServiceInfo::create_quic_alternative_service_info(
            alternative_service2.clone(),
            expiration,
            &advertised,
        ),
    ];
    f.set_alternative_services(&spdy_server_mail, &nak(), &alternative_service_info_vector);
    // ExpectScheduleUpdatePrefs() should be called only once.
    f.set_alternative_services(&spdy_server_mail, &nak(), &alternative_service_info_vector);

    // Run the task.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    let infos = f.alternative_service_infos(&spdy_server_mail, &nak());
    assert_eq!(2, infos.len());
    assert_eq!(&alternative_service1, infos[0].alternative_service());
    assert_eq!(&alternative_service2, infos[1].alternative_service());
}

/// `SetAlternativeServicesEmpty`: an empty vector writes nothing.
#[test]
fn set_alternative_services_empty() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let spdy_server_mail = origin("http", "mail.google.com", 80);
    assert!(!f.has_alternative_service(&spdy_server_mail, &nak()));
    let _alternative_service = alt(NextProto::ProtoHTTP2, "mail.google.com", 443);
    f.set_alternative_services(&spdy_server_mail, &nak(), &Vec::new());

    assert_eq!(0, f.pending_task_count());
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());

    assert!(!f.has_alternative_service(&spdy_server_mail, &nak()));
}

/// `ConfirmAlternativeService`.
#[test]
fn confirm_alternative_service() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let spdy_server_mail = origin("http", "mail.google.com", 80);
    assert!(!f.has_alternative_service(&spdy_server_mail, &nak()));
    let alternative_service = alt(NextProto::ProtoHTTP2, "mail.google.com", 443);

    let expiration = f.one_day_from_now;
    f.set_http2(
        &spdy_server_mail,
        &nak(),
        alternative_service.clone(),
        expiration,
    );
    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(!f.was_recently_broken(&alternative_service, &nak()));

    assert_eq!(1, f.pending_task_count());

    f.mark_broken(&alternative_service, &nak());
    assert!(f.is_broken(&alternative_service, &nak()));
    assert!(f.was_recently_broken(&alternative_service, &nak()));

    // In addition to the pref update task, there's now a task to mark the
    // alternative service as no longer broken.
    assert_eq!(2, f.pending_task_count());

    f.confirm(&alternative_service, &nak());
    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(!f.was_recently_broken(&alternative_service, &nak()));

    assert_eq!(2, f.pending_task_count());

    // Run the task.
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(!f.was_recently_broken(&alternative_service, &nak()));
}

/// Prefs that are loaded only after an alternative service was set. Prefs are
/// not written until the load happens.
#[test]
fn late_load_alternative_service_info() {
    let mut f = Fixture::new();

    let spdy_server_mail = origin("http", "mail.google.com", 80);
    assert!(!f.has_alternative_service(&spdy_server_mail, &nak()));
    let alternative_service = alt(NextProto::ProtoHTTP2, "mail.google.com", 443);
    let expiration = f.one_day_from_now;
    f.set_http2(
        &spdy_server_mail,
        &nak(),
        alternative_service.clone(),
        expiration,
    );

    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_eq!(0, f.pending_task_count());
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());

    let infos = f.alternative_service_infos(&spdy_server_mail, &nak());
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service, infos[0].alternative_service());

    // Initializing prefs does not result in a task to write the prefs.
    f.initialize_prefs(Dict::new(), true);
    let infos = f.alternative_service_infos(&spdy_server_mail, &nak());
    assert_eq!(1, infos.len());

    // Updating the entry should result in a task to save prefs. Have to at least
    // double (or half) the lifetime, to ensure the change triggers a save to
    // prefs.
    let later = f.one_day_from_now + TimeDelta::from_days(2);
    f.set_http2(
        &spdy_server_mail,
        &nak(),
        alternative_service.clone(),
        later,
    );
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_eq!(1, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());
    let infos = f.alternative_service_infos(&spdy_server_mail, &nak());
    assert_eq!(1, infos.len());
}

/// Prefs that are cleared before they are loaded.
#[test]
fn clear_prefs_before_load_alternative_service_info() {
    let mut f = Fixture::new();

    let spdy_server_mail = origin("http", "mail.google.com", 80);
    assert!(!f.has_alternative_service(&spdy_server_mail, &nak()));
    let alternative_service = alt(NextProto::ProtoHTTP2, "mail.google.com", 443);
    let expiration = f.one_day_from_now;
    f.set_http2(
        &spdy_server_mail,
        &nak(),
        alternative_service.clone(),
        expiration,
    );

    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_eq!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());

    let infos = f.alternative_service_infos(&spdy_server_mail, &nak());
    assert_eq!(1, infos.len());
    assert_eq!(&alternative_service, infos[0].alternative_service());

    // Clearing prefs should result in a task to write the prefs.
    let callback_invoked = Rc::new(Cell::new(false));
    let flag = Rc::clone(&callback_invoked);
    f.clear(Some(Box::new(move || {
        assert!(!flag.get());
        flag.set(true);
    })));
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());
    assert!(!callback_invoked.get());
    let callback = f
        .state
        .take_set_properties_callback()
        .expect("the write has a callback");
    callback();
    assert!(callback_invoked.get());
    let infos = f.alternative_service_infos(&spdy_server_mail, &nak());
    assert_eq!(0, infos.len());

    // Re-creating the entry should result in a task to save prefs.
    let expiration = f.one_day_from_now;
    f.set_http2(
        &spdy_server_mail,
        &nak(),
        alternative_service.clone(),
        expiration,
    );
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_eq!(1, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());
    let infos = f.alternative_service_infos(&spdy_server_mail, &nak());
    assert_eq!(1, infos.len());
}

/// `ConfirmBrokenUntilDefaultNetworkChanges`.
#[test]
fn confirm_broken_until_default_network_changes() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let spdy_server_mail = origin("http", "mail.google.com", 80);
    assert!(!f.has_alternative_service(&spdy_server_mail, &nak()));
    let alternative_service = alt(NextProto::ProtoHTTP2, "mail.google.com", 443);

    let expiration = f.one_day_from_now;
    f.set_http2(
        &spdy_server_mail,
        &nak(),
        alternative_service.clone(),
        expiration,
    );
    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(!f.was_recently_broken(&alternative_service, &nak()));

    assert_eq!(1, f.pending_task_count());

    f.mark_broken_until_default_network_changes(&alternative_service, &nak());
    assert!(f.is_broken(&alternative_service, &nak()));
    assert!(f.was_recently_broken(&alternative_service, &nak()));

    // In addition to the pref update task, there's now a task to mark the
    // alternative service as no longer broken.
    assert_eq!(2, f.pending_task_count());

    f.confirm(&alternative_service, &nak());
    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(!f.was_recently_broken(&alternative_service, &nak()));

    assert_eq!(2, f.pending_task_count());

    // Run the task.
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(!f.was_recently_broken(&alternative_service, &nak()));
}

/// `OnDefaultNetworkChangedWithBrokenUntilDefaultNetworkChanges`.
#[test]
fn on_default_network_changed_with_broken_until_default_network_changes() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let spdy_server_mail = origin("http", "mail.google.com", 80);
    assert!(!f.has_alternative_service(&spdy_server_mail, &nak()));
    let alternative_service = alt(NextProto::ProtoHTTP2, "mail.google.com", 443);

    let expiration = f.one_day_from_now;
    f.set_http2(
        &spdy_server_mail,
        &nak(),
        alternative_service.clone(),
        expiration,
    );
    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(!f.was_recently_broken(&alternative_service, &nak()));

    assert_eq!(1, f.pending_task_count());

    f.mark_broken_until_default_network_changes(&alternative_service, &nak());
    assert!(f.is_broken(&alternative_service, &nak()));
    assert!(f.was_recently_broken(&alternative_service, &nak()));

    // In addition to the pref update task, there's now a task to mark the
    // alternative service as no longer broken.
    assert_eq!(2, f.pending_task_count());

    let features = f.features.clone();
    let now_ticks = f.now_ticks();
    f.props.on_default_network_changed(&features, now_ticks);
    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(!f.was_recently_broken(&alternative_service, &nak()));

    assert_eq!(2, f.pending_task_count());

    // Run the task.
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(!f.was_recently_broken(&alternative_service, &nak()));
}

/// `OnDefaultNetworkChangedWithBrokenOnly`: a service that is broken only for
/// a while stays recently broken when the default network changes.
#[test]
fn on_default_network_changed_with_broken_only() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let spdy_server_mail = origin("http", "mail.google.com", 80);
    assert!(!f.has_alternative_service(&spdy_server_mail, &nak()));
    let alternative_service = alt(NextProto::ProtoHTTP2, "mail.google.com", 443);

    let expiration = f.one_day_from_now;
    f.set_http2(
        &spdy_server_mail,
        &nak(),
        alternative_service.clone(),
        expiration,
    );
    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(!f.was_recently_broken(&alternative_service, &nak()));

    assert_eq!(1, f.pending_task_count());

    f.mark_broken(&alternative_service, &nak());
    assert!(f.is_broken(&alternative_service, &nak()));
    assert!(f.was_recently_broken(&alternative_service, &nak()));

    // In addition to the pref update task, there's now a task to mark the
    // alternative service as no longer broken.
    assert_eq!(2, f.pending_task_count());

    let features = f.features.clone();
    let now_ticks = f.now_ticks();
    f.props.on_default_network_changed(&features, now_ticks);
    assert!(f.is_broken(&alternative_service, &nak()));
    assert!(f.was_recently_broken(&alternative_service, &nak()));

    assert_eq!(2, f.pending_task_count());

    // Run the task.
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    assert!(!f.is_broken(&alternative_service, &nak()));
    assert!(f.was_recently_broken(&alternative_service, &nak()));
}

/// `LastLocalAddressWhenQuicWorked`.
#[test]
fn last_local_address_when_quic_worked() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let actual_address = IPAddress::new(&[127, 0, 0, 1]);
    assert!(!f.props.has_last_local_address_when_quic_worked());
    assert!(!f
        .props
        .was_last_local_address_when_quic_worked(&actual_address));
    let now_ticks = f.now_ticks();
    f.props
        .set_last_local_address_when_quic_worked(now_ticks, actual_address);
    // Another task should not be scheduled.
    f.props
        .set_last_local_address_when_quic_worked(now_ticks, actual_address);

    // Run the task.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    assert!(f
        .props
        .was_last_local_address_when_quic_worked(&actual_address));

    // Another task should not be scheduled.
    let now_ticks = f.now_ticks();
    f.props
        .set_last_local_address_when_quic_worked(now_ticks, actual_address);
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_eq!(0, f.pending_task_count());
}

/// `ServerNetworkStats`.
#[test]
fn server_network_stats() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let mail_server = origin("http", "mail.google.com", 80);
    assert!(f
        .props
        .get_server_network_stats(&mail_server, &nak())
        .is_none());
    let mut stats1 = ServerNetworkStats::new();
    stats1.srtt = TimeDelta::from_micros(10);
    let now_ticks = f.now_ticks();
    f.props
        .set_server_network_stats(now_ticks, &mail_server, &nak(), stats1.clone());
    // Another task should not be scheduled.
    let now_ticks = f.now_ticks();
    f.props
        .set_server_network_stats(now_ticks, &mail_server, &nak(), stats1.clone());

    // Run the task.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    // Another task should not be scheduled.
    let now_ticks = f.now_ticks();
    f.props
        .set_server_network_stats(now_ticks, &mail_server, &nak(), stats1.clone());
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_eq!(0, f.pending_task_count());

    let stats2 = f
        .props
        .get_server_network_stats(&mail_server, &nak())
        .expect("the stats are set");
    assert_eq!(10, stats2.srtt.in_micros());

    let now_ticks = f.now_ticks();
    f.props
        .clear_server_network_stats(now_ticks, &mail_server, &nak());

    // Run the task.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    assert!(f
        .props
        .get_server_network_stats(&mail_server, &nak())
        .is_none());
}

/// `base::test::ParseJsonDict`.
fn parse_json_dict(text: &str) -> Dict {
    match Value::from_json(text) {
        Some(Value::Dict(dict)) => dict,
        other => panic!("not a dictionary: {other:?}"),
    }
}

/// `base::Time::FromUTCString("YYYY-MM-DD hh:mm:ss")`, for the dates of the
/// tests.
fn utc_time(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> Time {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Time::from_time_t(days * 86_400 + hour * 3600 + minute * 60 + second)
}

/// `QuicServerId(host, port)`.
fn quic_server_id(host: &str, port: u16) -> QuicServerId {
    QuicServerId::new(host, port)
}

impl Fixture {
    /// `HttpServerPropertiesManager::ParseAlternativeServiceInfo`, with the
    /// idna, features and clock of this fixture.
    fn parse_alternative_service_info(
        &self,
        server: &SchemeHostPort,
        server_pref_dict: &Dict,
    ) -> (bool, ServerInfo) {
        let mut server_info = ServerInfo::default();
        let ok = parse_alternative_service_info(
            Box::new(AsciiIdna),
            self.features.clone(),
            Histograms::default(),
            Rc::new(self.clock.clone()),
            server,
            server_pref_dict,
            &mut server_info,
        );
        (ok, server_info)
    }
}

/// `QuicServerInfo`: quic server info is written once, and read back.
#[test]
fn quic_server_info() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let mail_quic_server_id = quic_server_id("mail.google.com", 80);
    assert!(f
        .props
        .get_quic_server_info(&mail_quic_server_id, PrivacyMode::Disabled, &nak())
        .is_none());
    let quic_server_info1 = "quic_server_info1".to_owned();
    let now_ticks = f.now_ticks();
    f.props.set_quic_server_info(
        now_ticks,
        &mail_quic_server_id,
        PrivacyMode::Disabled,
        &nak(),
        &quic_server_info1,
    );
    // Another task should not be scheduled.
    let now_ticks = f.now_ticks();
    f.props.set_quic_server_info(
        now_ticks,
        &mail_quic_server_id,
        PrivacyMode::Disabled,
        &nak(),
        &quic_server_info1,
    );

    // Run the task.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    assert_eq!(
        Some(&quic_server_info1),
        f.props
            .get_quic_server_info(&mail_quic_server_id, PrivacyMode::Disabled, &nak())
    );

    // Another task should not be scheduled.
    let now_ticks = f.now_ticks();
    f.props.set_quic_server_info(
        now_ticks,
        &mail_quic_server_id,
        PrivacyMode::Disabled,
        &nak(),
        &quic_server_info1,
    );
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_eq!(0, f.pending_task_count());
}

/// `Clear`: everything is forgotten, and the prefs are written at once.
#[test]
fn clear() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let spdy_server = origin("https", "mail.google.com", 443);
    let actual_address = IPAddress::new(&[127, 0, 0, 1]);
    let mail_quic_server_id = quic_server_id("mail.google.com", 80);
    let quic_server_info1 = "quic_server_info1".to_owned();
    let alternative_service = alt(NextProto::ProtoHTTP2, "mail.google.com", 1234);
    let broken_alternative_service = alt(NextProto::ProtoHTTP2, "broken.google.com", 1234);

    let expiration = f.one_day_from_now;
    let alt_svc_info_vector: AlternativeServiceInfoVector = vec![
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alternative_service.clone(),
            expiration,
        ),
        AlternativeServiceInfo::create_http2_alternative_service_info(
            broken_alternative_service.clone(),
            expiration,
        ),
    ];
    f.set_alternative_services(&spdy_server, &nak(), &alt_svc_info_vector);

    f.mark_broken(&broken_alternative_service, &nak());
    f.set_supports_spdy(&spdy_server, &nak(), true);
    let now_ticks = f.now_ticks();
    f.props
        .set_last_local_address_when_quic_worked(now_ticks, actual_address);
    let stats = ServerNetworkStats {
        srtt: TimeDelta::from_micros(10),
        ..ServerNetworkStats::new()
    };
    let now_ticks = f.now_ticks();
    f.props
        .set_server_network_stats(now_ticks, &spdy_server, &nak(), stats);

    let now_ticks = f.now_ticks();
    f.props.set_quic_server_info(
        now_ticks,
        &mail_quic_server_id,
        PrivacyMode::Disabled,
        &nak(),
        &quic_server_info1,
    );

    // Advance time by just enough so that the prefs update task is executed but
    // not the task to expire the brokenness of |broken_alternative_service|.
    f.fast_forward_by(HttpServerProperties::get_update_prefs_delay_for_testing());
    assert_ne!(0, f.pending_task_count());
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    assert!(f.is_broken(&broken_alternative_service, &nak()));
    assert!(f.supports_request_priority(&spdy_server, &nak()));
    assert!(f.has_alternative_service(&spdy_server, &nak()));
    assert!(f
        .props
        .was_last_local_address_when_quic_worked(&actual_address));
    let stats1 = f
        .props
        .get_server_network_stats(&spdy_server, &nak())
        .expect("the stats are set");
    assert_eq!(10, stats1.srtt.in_micros());
    assert_eq!(
        Some(&quic_server_info1),
        f.props
            .get_quic_server_info(&mail_quic_server_id, PrivacyMode::Disabled, &nak())
    );

    // Clear http server data, which should instantly update prefs.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    let callback_invoked = Rc::new(Cell::new(false));
    let flag = Rc::clone(&callback_invoked);
    f.clear(Some(Box::new(move || {
        assert!(!flag.get());
        flag.set(true);
    })));
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());
    assert!(!callback_invoked.get());
    let callback = f
        .state
        .take_set_properties_callback()
        .expect("the write has a callback");
    callback();
    assert!(callback_invoked.get());

    assert!(!f.is_broken(&broken_alternative_service, &nak()));
    assert!(!f.supports_request_priority(&spdy_server, &nak()));
    assert!(!f.has_alternative_service(&spdy_server, &nak()));
    assert!(!f.props.has_last_local_address_when_quic_worked());
    assert!(f
        .props
        .get_server_network_stats(&spdy_server, &nak())
        .is_none());
    assert!(f
        .props
        .get_quic_server_info(&mail_quic_server_id, PrivacyMode::Disabled, &nak())
        .is_none());
}

/// Regression test for https://crbug.com/444956: 200 alternative services,
/// followed by supports_quic. The supports_quic entry must still be read.
#[test]
fn bad_last_local_address_when_quic_worked() {
    let mut servers_list = Vec::new();

    // Use a range of ports that doesn't include any restricted ports, which
    // would be ignored.
    for i in 1001..=1200 {
        // Set up alternative_service for www.google.com:i.
        let mut alternative_service_dict = Dict::new();
        set(&mut alternative_service_dict, "protocol_str", "quic");
        set(&mut alternative_service_dict, "port", i);
        let mut server_dict = Dict::new();
        set(
            &mut server_dict,
            "alternative_service",
            dict_list(vec![alternative_service_dict]),
        );
        set(
            &mut server_dict,
            "server",
            format!("https://www.google.com:{i}"),
        );
        set(&mut server_dict, "anonymization", Value::List(Vec::new()));
        servers_list.push(server_dict);
    }

    // Set the server preference for http://mail.google.com server.
    let mut server_dict2 = Dict::new();
    set(&mut server_dict2, "server", "https://mail.google.com");
    set(&mut server_dict2, "anonymization", Value::List(Vec::new()));
    servers_list.push(server_dict2);

    let mut http_server_properties_dict = dict_with_version();
    set(
        &mut http_server_properties_dict,
        "servers",
        dict_list(servers_list),
    );

    // Set up SupportsQuic for 127.0.0.1
    let mut supports_quic = Dict::new();
    set(&mut supports_quic, "used_quic", true);
    set(&mut supports_quic, "address", "127.0.0.1");
    set(
        &mut http_server_properties_dict,
        "supports_quic",
        Value::Dict(supports_quic),
    );

    // Set up the pref.
    let mut f = Fixture::new();
    f.initialize_prefs(http_server_properties_dict, false);

    // Verify alternative service.
    for i in 1001..=1200u16 {
        let server = SchemeHostPort::from_gurl(
            &Url::default(),
            &gurl(&format!("https://www.google.com:{i}")),
        );
        let infos = f.alternative_service_infos(&server, &nak());
        assert_eq!(1, infos.len());
        assert_eq!(
            NextProto::ProtoQUIC,
            infos[0].alternative_service().protocol
        );
        assert_eq!(i, infos[0].alternative_service().port);
    }

    // Verify WasLastLocalAddressWhenQuicWorked.
    assert!(f
        .props
        .was_last_local_address_when_quic_worked(&IPAddress::ipv4_localhost()));
}

/// `UpdatePrefsWithCache`: the prefs hold every kind of entry, in JSON form.
#[test]
fn update_prefs_with_cache() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let server_www = origin("https", "www.google.com", 80);
    let server_mail = origin("https", "mail.google.com", 80);

    // #1 & #2: Set alternate protocol.
    let mut alternative_service_info_vector: AlternativeServiceInfoVector = Vec::new();
    let www_alternative_service1 = alt(NextProto::ProtoHTTP2, "", 443);
    let expiration1 = utc_time(2036, 12, 1, 10, 0, 0);
    alternative_service_info_vector.push(
        AlternativeServiceInfo::create_http2_alternative_service_info(
            www_alternative_service1,
            expiration1,
        ),
    );

    let www_alternative_service2 = alt(NextProto::ProtoHTTP2, "www.google.com", 1234);
    let expiration2 = utc_time(2036, 12, 31, 10, 0, 0);
    alternative_service_info_vector.push(
        AlternativeServiceInfo::create_http2_alternative_service_info(
            www_alternative_service2.clone(),
            expiration2,
        ),
    );
    f.set_alternative_services(&server_www, &nak(), &alternative_service_info_vector);

    let mail_alternative_service = alt(NextProto::ProtoHTTP2, "foo.google.com", 444);
    let expiration3 = Time::MAX;
    f.set_http2(
        &server_mail,
        &nak(),
        mail_alternative_service.clone(),
        expiration3,
    );

    f.mark_broken(&www_alternative_service2, &nak());
    let now_ticks = f.now_ticks();
    f.props
        .mark_alternative_service_recently_broken(now_ticks, &mail_alternative_service, &nak());

    // #3: Set SPDY server map
    f.set_supports_spdy(&server_www, &nak(), false);
    f.set_supports_spdy(&server_mail, &nak(), true);
    f.set_supports_spdy(&origin("http", "not_persisted.com", 80), &nak(), false);

    // #4: Set ServerNetworkStats.
    let stats = ServerNetworkStats {
        srtt: TimeDelta::from_micros(42),
        ..ServerNetworkStats::new()
    };
    let now_ticks = f.now_ticks();
    f.props
        .set_server_network_stats(now_ticks, &server_mail, &nak(), stats);

    // #5: Set quic_server_info string.
    let mail_quic_server_id = quic_server_id("mail.google.com", 80);
    let quic_server_info1 = "quic_server_info1".to_owned();
    let now_ticks = f.now_ticks();
    f.props.set_quic_server_info(
        now_ticks,
        &mail_quic_server_id,
        PrivacyMode::Disabled,
        &nak(),
        &quic_server_info1,
    );

    // #6: Set SupportsQuic.
    let actual_address = IPAddress::new(&[127, 0, 0, 1]);
    let now_ticks = f.now_ticks();
    f.props
        .set_last_local_address_when_quic_worked(now_ticks, actual_address);

    let time_before_prefs_update = f.now();

    // Update Prefs.
    // The task runner has a remaining pending task to expire
    // |www_alternative_service2| in 5 minutes. Fast forward enough such
    // that the prefs update task is executed but not the task to expire
    // |broken_alternative_service|.
    assert_eq!(2, f.pending_task_count());
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    f.fast_forward_by(HttpServerProperties::get_update_prefs_delay_for_testing());
    assert_eq!(1, f.pending_task_count());
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    let time_after_prefs_update = f.now();

    // Verify the server dict that was written. The broken alternative
    // service's "broken_until" field is removed and verified separately.
    let mut server_dict = f.state.prefs.borrow().clone();

    // Extract and remove the "broken_until" string for "www.google.com:1234".
    let Some(Value::List(broken_alt_svc_list)) = server_dict.get_mut("broken_alternative_services")
    else {
        panic!("no broken alternative services");
    };
    assert_eq!(2, broken_alt_svc_list.len());
    let Value::Dict(entry) = &mut broken_alt_svc_list[0] else {
        panic!("the entry is not a dictionary");
    };
    let Some(Value::String(expiration_string)) = entry.remove("broken_until") else {
        panic!("no broken_until");
    };

    // Expiration time of "www.google.com:1234" should be 5 minutes minus the
    // update-prefs-delay from when the prefs were written.
    let expiration_int64: i64 = expiration_string.parse().expect("an integer");
    let expiration_delta =
        TimeDelta::from_minutes(5) - HttpServerProperties::get_update_prefs_delay_for_testing();
    let time_t_of_prefs_update = expiration_int64;
    assert!((time_before_prefs_update + expiration_delta).to_time_t() <= time_t_of_prefs_update);
    assert!((time_after_prefs_update + expiration_delta).to_time_t() >= time_t_of_prefs_update);

    // Verify all other preferences.
    let expected_json = concat!(
        "{",
        "\"broken_alternative_services\":",
        "[{\"anonymization\":[],\"broken_count\":1,\"host\":\"www.google.com\",",
        "\"port\":1234,\"protocol_str\":\"h2\"},",
        "{\"anonymization\":[],\"broken_count\":1,\"host\":\"foo.google.com\",",
        "\"port\":444,\"protocol_str\":\"h2\"}],",
        "\"quic_servers\":",
        "[{\"anonymization\":[],",
        "\"server_id\":\"https://mail.google.com:80\",",
        "\"server_info\":\"quic_server_info1\"}],",
        "\"servers\":[",
        "{\"alternative_service\":[{\"advertised_alpns\":[],",
        "\"expiration\":\"13756212000000000\",\"port\":443,",
        "\"protocol_str\":\"h2\"},",
        "{\"advertised_alpns\":[],\"expiration\":\"13758804000000000\",",
        "\"host\":\"www.google.com\",\"port\":1234,\"protocol_str\":\"h2\"}],",
        "\"anonymization\":[],",
        "\"server\":\"https://www.google.com:80\"},",
        "{\"alternative_service\":[{\"advertised_alpns\":[],",
        "\"expiration\":\"9223372036854775807\",\"host\":\"foo.google.com\",",
        "\"port\":444,\"protocol_str\":\"h2\"}],",
        "\"anonymization\":[],",
        "\"network_stats\":{\"srtt\":42},",
        "\"server\":\"https://mail.google.com:80\",",
        "\"supports_spdy\":true}],",
        "\"supports_quic\":{\"address\":\"127.0.0.1\",\"used_quic\":true},",
        "\"version\":5}"
    );

    assert_eq!(expected_json, Value::Dict(server_dict).to_json());
}

/// `ParseAlternativeServiceInfo`: the defaults, the expiration and the
/// `Time::Max()` marker.
#[test]
fn parse_alternative_service_info_test() {
    let f = Fixture::new();

    let server_dict = parse_json_dict(
        "{\"alternative_service\":[{\"port\":443,\"protocol_str\":\"h2\"},\
         {\"port\":124,\"protocol_str\":\"quic\",\
         \"expiration\":\"9223372036854775807\"},{\"host\":\"example.org\",\
         \"port\":1234,\"protocol_str\":\"h2\",\
         \"expiration\":\"13758804000000000\"}]}",
    );

    let server = origin("https", "example.com", 443);
    let (ok, mut server_info) = f.parse_alternative_service_info(&server, &server_dict);
    assert!(ok);

    let alternative_service_info_vector = server_info
        .alternative_services
        .clone()
        .expect("the alternative services are set");
    assert_eq!(3, alternative_service_info_vector.len());

    assert_eq!(
        NextProto::ProtoHTTP2,
        alternative_service_info_vector[0]
            .alternative_service()
            .protocol
    );
    assert_eq!(
        "",
        alternative_service_info_vector[0]
            .alternative_service()
            .host
    );
    assert_eq!(
        443,
        alternative_service_info_vector[0]
            .alternative_service()
            .port
    );
    // Expiration defaults to one day from now, testing with tolerance.
    let now = f.now();
    let expiration = alternative_service_info_vector[0].expiration();
    assert!(now + TimeDelta::from_hours(23) <= expiration);
    assert!(now + TimeDelta::from_days(1) >= expiration);

    assert_eq!(
        NextProto::ProtoQUIC,
        alternative_service_info_vector[1]
            .alternative_service()
            .protocol
    );
    assert_eq!(
        "",
        alternative_service_info_vector[1]
            .alternative_service()
            .host
    );
    assert_eq!(
        124,
        alternative_service_info_vector[1]
            .alternative_service()
            .port
    );
    // numeric_limits<int64_t>::max() represents base::Time::Max().
    assert_eq!(Time::MAX, alternative_service_info_vector[1].expiration());

    assert_eq!(
        NextProto::ProtoHTTP2,
        alternative_service_info_vector[2]
            .alternative_service()
            .protocol
    );
    assert_eq!(
        "example.org",
        alternative_service_info_vector[2]
            .alternative_service()
            .host
    );
    assert_eq!(
        1234,
        alternative_service_info_vector[2]
            .alternative_service()
            .port
    );
    let expected_expiration = utc_time(2036, 12, 31, 10, 0, 0);
    assert_eq!(
        expected_expiration,
        alternative_service_info_vector[2].expiration()
    );

    // No other fields should have been populated.
    server_info.alternative_services = None;
    assert!(server_info.empty());
}

/// Regression test for https://crbug.com/615497: no alternative service is
/// loaded for an insecure origin.
#[test]
fn do_not_load_alt_svc_for_insecure_origins() {
    let f = Fixture::new();

    let server_dict = parse_json_dict(
        "{\"alternative_service\":[{\"port\":443,\"protocol_str\":\"h2\",\
         \"expiration\":\"9223372036854775807\"}]}",
    );

    let server = origin("http", "example.com", 80);
    let (ok, server_info) = f.parse_alternative_service_info(&server, &server_dict);
    assert!(!ok);
    assert!(server_info.empty());
}

/// Alternative services are not loaded for origins with hostnames that are
/// not valid DNS names, or with restricted ports.
#[test]
fn do_not_load_alt_svc_for_invalid_origins() {
    let f = Fixture::new();

    let server_dict = parse_json_dict(
        r#"{"alternative_service": [{"host": "example.org", "port": 443,
                                  "protocol_str": "quic",
                                  "expiration": "9223372036854775807"}]}"#,
    );

    let invalid_origins = [
        // Hostname that SchemeHostPort accepts, but isn't a valid DNS name.
        origin("https", "a!b.test", 443),
        // Restricted port.
        origin("https", "example.com", 25),
    ];
    for server in &invalid_origins {
        assert!(server.is_valid());
        let (ok, server_info) = f.parse_alternative_service_info(server, &server_dict);
        assert!(!ok);
        assert!(server_info.empty());
    }
}

/// Alternative services with hostnames that are not valid DNS names or IP
/// literals, or with restricted ports, are dropped when loaded.
#[test]
fn do_not_load_invalid_alt_svc_destinations() {
    let f = Fixture::new();

    // Only the 2nd and 4th alternative services are valid. The others should be
    // silently dropped.
    let server_dict = parse_json_dict(
        r#"{"alternative_service": [
          {"host": "a!b.test", "port": 443, "protocol_str": "quic",
           "expiration": "9223372036854775807"},
          {"host": "example.org", "port": 443, "protocol_str": "quic",
           "expiration": "9223372036854775807"},
          {"host": "example.org", "port": 25, "protocol_str": "quic",
           "expiration": "9223372036854775807"},
          {"host": "[2001:db8::1]", "port": 444, "protocol_str": "quic",
           "expiration": "9223372036854775807"}]}"#,
    );

    let server = origin("https", "example.com", 443);
    let (ok, server_info) = f.parse_alternative_service_info(&server, &server_dict);
    assert!(ok);

    let alternative_service_info_vector = server_info
        .alternative_services
        .clone()
        .expect("the alternative services are set");
    assert_eq!(2, alternative_service_info_vector.len());
    assert_eq!(
        alt(NextProto::ProtoQUIC, "example.org", 443),
        *alternative_service_info_vector[0].alternative_service()
    );
    assert_eq!(
        alt(NextProto::ProtoQUIC, "[2001:db8::1]", 444),
        *alternative_service_info_vector[1].alternative_service()
    );

    // If all alternative services are invalid, nothing should be loaded.
    let server_dict = parse_json_dict(
        r#"{"alternative_service": [
          {"host": "a!b.test", "port": 443, "protocol_str": "quic",
           "expiration": "9223372036854775807"},
          {"host": "example.org", "port": 25, "protocol_str": "quic",
           "expiration": "9223372036854775807"}]}"#,
    );
    let (ok, server_info2) = f.parse_alternative_service_info(&server, &server_dict);
    assert!(!ok);
    assert!(server_info2.empty());
}

/// Expired alternative service entries are not persisted to disk.
#[test]
fn do_not_persist_expired_alternative_service() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let mut alternative_service_info_vector: AlternativeServiceInfoVector = Vec::new();

    let broken_alternative_service = alt(NextProto::ProtoHTTP2, "broken.example.com", 443);
    let time_one_day_later = f.now() + TimeDelta::from_days(1);
    alternative_service_info_vector.push(
        AlternativeServiceInfo::create_http2_alternative_service_info(
            broken_alternative_service.clone(),
            time_one_day_later,
        ),
    );
    // #1: MarkAlternativeServiceBroken().
    f.mark_broken(&broken_alternative_service, &nak());

    let expired_alternative_service = alt(NextProto::ProtoHTTP2, "expired.example.com", 443);
    let time_one_day_ago = f.now() - TimeDelta::from_days(1);
    alternative_service_info_vector.push(
        AlternativeServiceInfo::create_http2_alternative_service_info(
            expired_alternative_service,
            time_one_day_ago,
        ),
    );

    let valid_alternative_service = alt(NextProto::ProtoHTTP2, "valid.example.com", 443);
    alternative_service_info_vector.push(
        AlternativeServiceInfo::create_http2_alternative_service_info(
            valid_alternative_service,
            time_one_day_later,
        ),
    );

    let server = origin("https", "www.example.com", 443);
    // #2: SetAlternativeServices().
    f.set_alternative_services(&server, &nak(), &alternative_service_info_vector);

    // The task runner has a remaining pending task to expire
    // |broken_alternative_service| at |time_one_day_later|. Fast forward enough
    // such that the prefs update task is executed but not the task to expire
    // |broken_alternative_service|.
    assert_eq!(2, f.pending_task_count());
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    f.fast_forward_by(HttpServerProperties::get_update_prefs_delay_for_testing());
    assert_eq!(1, f.pending_task_count());
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    let pref_dict = f.state.prefs.borrow().clone();

    let Some(Value::List(servers_list)) = pref_dict.get("servers") else {
        panic!("no servers");
    };
    let Value::Dict(server_pref_dict) = &servers_list[0] else {
        panic!("the server is not a dictionary");
    };
    assert_eq!(
        Some(&Value::String("https://www.example.com".to_owned())),
        server_pref_dict.get("server")
    );
    assert_eq!(
        Some(&Value::List(Vec::new())),
        server_pref_dict.get("anonymization")
    );

    let Some(Value::List(altsvc_list)) = server_pref_dict.get("alternative_service") else {
        panic!("no alternative services");
    };
    assert_eq!(2, altsvc_list.len());

    let Value::Dict(altsvc_entry) = &altsvc_list[0] else {
        panic!("the entry is not a dictionary");
    };
    assert_eq!(
        Some(&Value::String("broken.example.com".to_owned())),
        altsvc_entry.get("host")
    );

    let Value::Dict(altsvc_entry2) = &altsvc_list[1] else {
        panic!("the entry is not a dictionary");
    };
    assert_eq!(
        Some(&Value::String("valid.example.com".to_owned())),
        altsvc_entry2.get("host")
    );
}

/// `Time::ToInternalValue()` as a string, as the C++ tests compare it.
fn internal_value(time: Time) -> String {
    time.since_origin().in_micros().to_string()
}

/// `UpdatePrefsOnShutdown`: the prefs are written when the properties go away.
#[test]
fn update_prefs_on_shutdown() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let updates = Rc::new(Cell::new(0));
    let counter = Rc::clone(&updates);
    *f.state.extra_prefs_changed_callback.borrow_mut() =
        Some(Box::new(move || counter.set(counter.get() + 1)));
    let Fixture { props, .. } = f;
    drop(props);
    assert_eq!(1, updates.get());
}

/// `PersistAdvertisedVersionsToPref`: the advertised versions are written.
#[test]
fn persist_advertised_versions_to_pref() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let server_www = origin("https", "www.google.com", 80);
    let server_mail = origin("https", "mail.google.com", 80);

    // #1 & #2: Set alternate protocol.
    // Quic alternative service set with two advertised QUIC versions.
    let quic_alternative_service1 = alt(NextProto::ProtoQUIC, "", 443);
    let expiration1 = utc_time(2036, 12, 1, 10, 0, 0);
    let advertised_versions = vec![ParsedQuicVersion::q046()];
    let alternative_service_info_vector: AlternativeServiceInfoVector = vec![
        AlternativeServiceInfo::create_quic_alternative_service_info(
            quic_alternative_service1,
            expiration1,
            &advertised_versions,
        ),
        // HTTP/2 alternative service should not set any advertised version.
        AlternativeServiceInfo::create_http2_alternative_service_info(
            alt(NextProto::ProtoHTTP2, "www.google.com", 1234),
            utc_time(2036, 12, 31, 10, 0, 0),
        ),
    ];
    f.set_alternative_services(&server_www, &nak(), &alternative_service_info_vector);

    // Set another QUIC alternative service with a single advertised QUIC version.
    let mail_alternative_service = alt(NextProto::ProtoQUIC, "foo.google.com", 444);
    let expiration3 = Time::MAX;
    let advertised = f.advertised_versions.clone();
    let now = f.now();
    let now_ticks = f.now_ticks();
    f.props.set_quic_alternative_service(
        now_ticks,
        now,
        &server_mail,
        &nak(),
        mail_alternative_service,
        expiration3,
        &advertised,
    );
    // #3: Set ServerNetworkStats.
    let stats = ServerNetworkStats {
        srtt: TimeDelta::from_micros(42),
        ..ServerNetworkStats::new()
    };
    let now_ticks = f.now_ticks();
    f.props
        .set_server_network_stats(now_ticks, &server_mail, &nak(), stats);

    // #4: Set quic_server_info string.
    let mail_quic_server_id = quic_server_id("mail.google.com", 80);
    let quic_server_info1 = "quic_server_info1".to_owned();
    let now_ticks = f.now_ticks();
    f.props.set_quic_server_info(
        now_ticks,
        &mail_quic_server_id,
        PrivacyMode::Disabled,
        &nak(),
        &quic_server_info1,
    );

    // #5: Set SupportsQuic.
    let actual_address = IPAddress::new(&[127, 0, 0, 1]);
    let now_ticks = f.now_ticks();
    f.props
        .set_last_local_address_when_quic_worked(now_ticks, actual_address);

    // Update Prefs.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    // Verify preferences with correct advertised version field.
    let expected_json = concat!(
        "{\"quic_servers\":[",
        "{\"anonymization\":[],",
        "\"server_id\":\"https://mail.google.com:80\",",
        "\"server_info\":\"quic_server_info1\"}],",
        "\"servers\":[",
        "{\"alternative_service\":[{",
        "\"advertised_alpns\":[\"h3-Q046\"],\"expiration\":",
        "\"13756212000000000\",",
        "\"port\":443,\"protocol_str\":\"quic\"},{\"advertised_alpns\":[],",
        "\"expiration\":\"13758804000000000\",\"host\":\"www.google.com\",",
        "\"port\":1234,\"protocol_str\":\"h2\"}],",
        "\"anonymization\":[],",
        "\"server\":\"https://www.google.com:80\"},",
        "{\"alternative_service\":[{",
        "\"advertised_alpns\":[\"h3\"],",
        "\"expiration\":\"9223372036854775807\",",
        "\"host\":\"foo.google.com\",\"port\":444,\"protocol_str\":\"quic\"}],",
        "\"anonymization\":[],",
        "\"network_stats\":{\"srtt\":42},",
        "\"server\":\"https://mail.google.com:80\"}],",
        "\"supports_quic\":{",
        "\"address\":\"127.0.0.1\",\"used_quic\":true},\"version\":5}"
    );
    assert_eq!(
        expected_json,
        Value::Dict(f.state.prefs.borrow().clone()).to_json()
    );
}

/// `ReadAdvertisedVersionsFromPref`: advertised versions are read, and the
/// versions that are not supported are ignored.
#[test]
fn read_advertised_versions_from_pref() {
    let f = Fixture::new();

    let server_dict = parse_json_dict(
        "{\"alternative_service\":[\
         {\"port\":443,\"protocol_str\":\"quic\"},\
         {\"port\":124,\"protocol_str\":\"quic\",\
         \"expiration\":\"9223372036854775807\",\
         \"advertised_alpns\":[\"h3-Q033\",\"h3-Q050\",\"h3-Q046\"]}]}",
    );

    let server = origin("https", "example.com", 443);
    let (ok, mut server_info) = f.parse_alternative_service_info(&server, &server_dict);
    assert!(ok);

    let alternative_service_info_vector = server_info
        .alternative_services
        .clone()
        .expect("the alternative services are set");
    assert_eq!(2, alternative_service_info_vector.len());

    // Verify the first alternative service with no advertised version listed.
    assert_eq!(
        NextProto::ProtoQUIC,
        alternative_service_info_vector[0]
            .alternative_service()
            .protocol
    );
    assert_eq!(
        "",
        alternative_service_info_vector[0]
            .alternative_service()
            .host
    );
    assert_eq!(
        443,
        alternative_service_info_vector[0]
            .alternative_service()
            .port
    );
    // Expiration defaults to one day from now, testing with tolerance.
    let now = f.now();
    let expiration = alternative_service_info_vector[0].expiration();
    assert!(now + TimeDelta::from_hours(23) <= expiration);
    assert!(now + TimeDelta::from_days(1) >= expiration);
    assert!(alternative_service_info_vector[0]
        .advertised_versions()
        .is_empty());

    // Verify the second alterntaive service with two advertised versions.
    assert_eq!(
        NextProto::ProtoQUIC,
        alternative_service_info_vector[1]
            .alternative_service()
            .protocol
    );
    assert_eq!(
        "",
        alternative_service_info_vector[1]
            .alternative_service()
            .host
    );
    assert_eq!(
        124,
        alternative_service_info_vector[1]
            .alternative_service()
            .port
    );
    assert_eq!(Time::MAX, alternative_service_info_vector[1].expiration());
    // Verify advertised versions.
    let loaded_advertised_versions = alternative_service_info_vector[1].advertised_versions();
    assert_eq!(1, loaded_advertised_versions.len());
    assert_eq!(ParsedQuicVersion::q046(), loaded_advertised_versions[0]);

    // No other fields should have been populated.
    server_info.alternative_services = None;
    assert!(server_info.empty());
}

/// `UpdatePrefWhenAdvertisedVersionsChange`: a change of the advertised
/// versions, or of their order, updates the prefs.
#[test]
fn update_pref_when_advertised_versions_change() {
    let mut f = Fixture::new();
    f.initialize_prefs_default();

    let server_www = origin("https", "www.google.com", 80);

    // #1: Set alternate protocol.
    // Quic alternative service set with a single QUIC version: Q046.
    let quic_alternative_service1 = alt(NextProto::ProtoQUIC, "", 443);
    let expiration1 = utc_time(2036, 12, 1, 10, 0, 0);
    let advertised_versions = f.advertised_versions.clone();
    let alternative_service_info_vector: AlternativeServiceInfoVector = vec![
        AlternativeServiceInfo::create_quic_alternative_service_info(
            quic_alternative_service1.clone(),
            expiration1,
            &advertised_versions,
        ),
    ];
    f.set_alternative_services(&server_www, &nak(), &alternative_service_info_vector);

    // Set quic_server_info string.
    let mail_quic_server_id = quic_server_id("mail.google.com", 80);
    let quic_server_info1 = "quic_server_info1".to_owned();
    let now_ticks = f.now_ticks();
    f.props.set_quic_server_info(
        now_ticks,
        &mail_quic_server_id,
        PrivacyMode::Disabled,
        &nak(),
        &quic_server_info1,
    );

    // Set SupportsQuic.
    let actual_address = IPAddress::new(&[127, 0, 0, 1]);
    let now_ticks = f.now_ticks();
    f.props
        .set_last_local_address_when_quic_worked(now_ticks, actual_address);

    // Update Prefs.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    // Verify preferences with correct advertised version field.
    let expected_json = concat!(
        "{\"quic_servers\":",
        "[{\"anonymization\":[],",
        "\"server_id\":\"https://mail.google.com:80\",",
        "\"server_info\":\"quic_server_info1\"}],",
        "\"servers\":[",
        "{\"alternative_service\":[{",
        "\"advertised_alpns\":[\"h3\"],",
        "\"expiration\":\"13756212000000000\",\"port\":443,",
        "\"protocol_str\":\"quic\"}],",
        "\"anonymization\":[],",
        "\"server\":\"https://www.google.com:80\"}],",
        "\"supports_quic\":",
        "{\"address\":\"127.0.0.1\",\"used_quic\":true},\"version\":5}"
    );
    assert_eq!(
        expected_json,
        Value::Dict(f.state.prefs.borrow().clone()).to_json()
    );

    // #2: Set AlternativeService with different advertised_versions for the same
    // AlternativeService.
    // Quic alternative service set with two advertised QUIC versions.
    let advertised_versions2 = vec![ParsedQuicVersion::q046(), ParsedQuicVersion::draft29()];
    let alternative_service_info_vector_2: AlternativeServiceInfoVector = vec![
        AlternativeServiceInfo::create_quic_alternative_service_info(
            quic_alternative_service1.clone(),
            expiration1,
            &advertised_versions2,
        ),
    ];
    f.set_alternative_services(&server_www, &nak(), &alternative_service_info_vector_2);

    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    // Verify preferences updated with new advertised versions.
    let expected_json_updated = concat!(
        "{\"quic_servers\":",
        "[{\"anonymization\":[],",
        "\"server_id\":\"https://mail.google.com:80\",",
        "\"server_info\":\"quic_server_info1\"}],",
        "\"servers\":[",
        "{\"alternative_service\":",
        "[{\"advertised_alpns\":[\"h3-Q046\",\"h3-29\"],",
        "\"expiration\":\"13756212000000000\",\"port\":443,",
        "\"protocol_str\":\"quic\"}],",
        "\"anonymization\":[],",
        "\"server\":\"https://www.google.com:80\"}],",
        "\"supports_quic\":",
        "{\"address\":\"127.0.0.1\",\"used_quic\":true},\"version\":5}"
    );
    assert_eq!(
        expected_json_updated,
        Value::Dict(f.state.prefs.borrow().clone()).to_json()
    );

    // #3: Set AlternativeService with same advertised_versions.
    // A same set of QUIC versions but listed in a different order.
    let advertised_versions3 = vec![ParsedQuicVersion::draft29(), ParsedQuicVersion::q046()];
    let alternative_service_info_vector_3: AlternativeServiceInfoVector = vec![
        AlternativeServiceInfo::create_quic_alternative_service_info(
            quic_alternative_service1,
            expiration1,
            &advertised_versions3,
        ),
    ];
    f.set_alternative_services(&server_www, &nak(), &alternative_service_info_vector_3);

    // Change in version ordering causes prefs update.
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_until_no_tasks_remain();
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());

    // Verify preferences updated with new advertised versions.
    let expected_json_updated2 = concat!(
        "{\"quic_servers\":",
        "[{\"anonymization\":[],",
        "\"server_id\":\"https://mail.google.com:80\",",
        "\"server_info\":\"quic_server_info1\"}],",
        "\"servers\":[",
        "{\"alternative_service\":",
        "[{\"advertised_alpns\":[\"h3-29\",\"h3-Q046\"],",
        "\"expiration\":\"13756212000000000\",\"port\":443,",
        "\"protocol_str\":\"quic\"}],",
        "\"anonymization\":[],",
        "\"server\":\"https://www.google.com:80\"}],",
        "\"supports_quic\":",
        "{\"address\":\"127.0.0.1\",\"used_quic\":true},\"version\":5}"
    );
    assert_eq!(
        expected_json_updated2,
        Value::Dict(f.state.prefs.borrow().clone()).to_json()
    );
}

/// `DoNotLoadExpiredAlternativeService`: expired entries on disk are ignored.
#[test]
fn do_not_load_expired_alternative_service() {
    let f = Fixture::new();

    let time_one_day_ago = f.now() - TimeDelta::from_days(1);
    let mut expired_dict = Dict::new();
    set(&mut expired_dict, "protocol_str", "h2");
    set(&mut expired_dict, "host", "expired.example.com");
    set(&mut expired_dict, "port", 443);
    set(
        &mut expired_dict,
        "expiration",
        internal_value(time_one_day_ago),
    );

    let mut valid_dict = Dict::new();
    set(&mut valid_dict, "protocol_str", "h2");
    set(&mut valid_dict, "host", "valid.example.com");
    set(&mut valid_dict, "port", 443);
    set(
        &mut valid_dict,
        "expiration",
        internal_value(f.one_day_from_now),
    );

    let mut server_pref_dict = Dict::new();
    set(
        &mut server_pref_dict,
        "alternative_service",
        dict_list(vec![expired_dict, valid_dict]),
    );

    let server = origin("https", "example.com", 443);
    let (ok, mut server_info) = f.parse_alternative_service_info(&server, &server_pref_dict);
    assert!(ok);

    let alternative_service_info_vector = server_info
        .alternative_services
        .clone()
        .expect("the alternative services are set");
    assert_eq!(1, alternative_service_info_vector.len());

    assert_eq!(
        NextProto::ProtoHTTP2,
        alternative_service_info_vector[0]
            .alternative_service()
            .protocol
    );
    assert_eq!(
        "valid.example.com",
        alternative_service_info_vector[0]
            .alternative_service()
            .host
    );
    assert_eq!(
        443,
        alternative_service_info_vector[0]
            .alternative_service()
            .port
    );
    assert_eq!(
        f.one_day_from_now,
        alternative_service_info_vector[0].expiration()
    );

    // No other fields should have been populated.
    server_info.alternative_services = None;
    assert!(server_info.empty());
}

/// `UpdateCacheWithPrefs`: the prefs fill the caches of the properties. The
/// brokenness of each entry expires at its own time.
#[test]
fn update_cache_with_prefs() {
    let mut f = Fixture::new();

    let cached_broken_service = alt(NextProto::ProtoQUIC, "cached_broken", 443);
    let cached_broken_service2 = alt(NextProto::ProtoQUIC, "cached_broken2", 443);
    let cached_recently_broken_service = alt(NextProto::ProtoQUIC, "cached_rbroken", 443);

    f.mark_broken(&cached_broken_service, &nak());
    f.mark_broken(&cached_broken_service2, &nak());
    let now_ticks = f.now_ticks();
    f.props.mark_alternative_service_recently_broken(
        now_ticks,
        &cached_recently_broken_service,
        &nak(),
    );

    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    // There should be a task to remove remove alt services from the cache of
    // broken alt services. There should be no task to update the prefs, since the
    // prefs file hasn't been loaded yet.
    assert_ne!(0, f.pending_task_count());

    // Load the prefs with some JSON to verify updating the cache from prefs. For
    // the broken alternative services "www.google.com:1234" and
    // "cached_broken", the expiration time will be one day from now.
    let expiration_str = f.one_day_from_now.to_time_t().to_string();

    let server_dict = parse_json_dict(&format!(
        concat!(
            "{{",
            "\"broken_alternative_services\":[",
            "{{\"broken_until\":\"{exp}\",",
            "\"host\":\"www.google.com\",\"anonymization\":[],",
            "\"port\":1234,\"protocol_str\":\"h2\"}},",
            "{{\"broken_count\":2,\"broken_until\":\"{exp}\",",
            "\"host\":\"cached_broken\",\"anonymization\":[],",
            "\"port\":443,\"protocol_str\":\"quic\"}},",
            "{{\"broken_count\":3,",
            "\"host\":\"cached_rbroken\",\"anonymization\":[],",
            "\"port\":443,\"protocol_str\":\"quic\"}}],",
            "\"quic_servers\":[",
            "{{\"anonymization\":[],",
            "\"server_id\":\"https://mail.google.com:80\",",
            "\"server_info\":\"quic_server_info1\"}}",
            "],",
            "\"servers\":[",
            "{{\"server\":\"https://www.google.com:80\",",
            "\"anonymization\":[],",
            "\"alternative_service\":[",
            "{{\"expiration\":\"13756212000000000\",\"port\":443,",
            "\"protocol_str\":\"h2\"}},",
            "{{\"expiration\":\"13758804000000000\",\"host\":\"www.google.com\",",
            "\"port\":1234,\"protocol_str\":\"h2\"}}",
            "]",
            "}},",
            "{{\"server\":\"https://mail.google.com:80\",",
            "\"anonymization\":[],",
            "\"alternative_service\":[",
            "{{\"expiration\":\"9223372036854775807\",\"host\":\"foo.google.com\",",
            "\"port\":444,\"protocol_str\":\"h2\"}}",
            "],",
            "\"network_stats\":{{\"srtt\":42}}",
            "}}",
            "],",
            "\"supports_quic\":",
            "{{\"address\":\"127.0.0.1\",\"used_quic\":true}},",
            "\"version\":5",
            "}}"
        ),
        exp = expiration_str
    ));

    // Do not use the initialize_prefs() helper, since there are pending tasks.
    // Initializing prefs should queue a pref update task, since prefs have been
    // modified.
    f.load_prefs(server_dict);
    assert!(f.props.is_initialized());
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());

    // Run until prefs are updated.
    f.fast_forward_by(HttpServerProperties::get_update_prefs_delay_for_testing());
    assert_eq!(1, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());

    // Verify alternative service info for https://www.google.com
    let infos = f.alternative_service_infos(&origin("https", "www.google.com", 80), &nak());
    assert_eq!(2, infos.len());

    assert_eq!(
        NextProto::ProtoHTTP2,
        infos[0].alternative_service().protocol
    );
    assert_eq!("www.google.com", infos[0].alternative_service().host);
    assert_eq!(443, infos[0].alternative_service().port);
    assert_eq!("13756212000000000", internal_value(infos[0].expiration()));

    assert_eq!(
        NextProto::ProtoHTTP2,
        infos[1].alternative_service().protocol
    );
    assert_eq!("www.google.com", infos[1].alternative_service().host);
    assert_eq!(1234, infos[1].alternative_service().port);
    assert_eq!("13758804000000000", internal_value(infos[1].expiration()));

    // Verify alternative service info for https://mail.google.com
    let infos = f.alternative_service_infos(&origin("https", "mail.google.com", 80), &nak());
    assert_eq!(1, infos.len());

    assert_eq!(
        NextProto::ProtoHTTP2,
        infos[0].alternative_service().protocol
    );
    assert_eq!("foo.google.com", infos[0].alternative_service().host);
    assert_eq!(444, infos[0].alternative_service().port);
    assert_eq!("9223372036854775807", internal_value(infos[0].expiration()));

    // Verify broken alternative services.
    let prefs_broken_service = alt(NextProto::ProtoHTTP2, "www.google.com", 1234);
    assert!(f.is_broken(&cached_broken_service, &nak()));
    assert!(f.is_broken(&cached_broken_service2, &nak()));
    assert!(f.is_broken(&prefs_broken_service, &nak()));

    // Verify brokenness expiration times.
    // |cached_broken_service|'s expiration time should've been overwritten by the
    // prefs to be approximately 1 day from now. |cached_broken_service2|'s
    // expiration time should still be 5 minutes due to being marked broken.
    // |prefs_broken_service|'s expiration time should be approximately 1 day from
    // now which comes from the prefs.
    f.fast_forward_by(
        TimeDelta::from_minutes(5) - HttpServerProperties::get_update_prefs_delay_for_testing(),
    );
    assert!(f.is_broken(&cached_broken_service, &nak()));
    assert!(!f.is_broken(&cached_broken_service2, &nak()));
    assert!(f.is_broken(&prefs_broken_service, &nak()));
    f.fast_forward_by(TimeDelta::from_days(1));
    assert!(!f.is_broken(&cached_broken_service, &nak()));
    assert!(!f.is_broken(&cached_broken_service2, &nak()));
    assert!(!f.is_broken(&prefs_broken_service, &nak()));

    // Now that |prefs_broken_service|'s brokenness has expired, it should've
    // been removed from the alternative services info vectors of all servers.
    let infos = f.alternative_service_infos(&origin("https", "www.google.com", 80), &nak());
    assert_eq!(1, infos.len());

    // Verify recently broken alternative services.
    //
    // If an entry is already in cache, the broken count in the prefs should
    // overwrite the one in the cache.
    // |prefs_broken_service| should have broken-count 1 from prefs.
    // |cached_recently_broken_service| should have broken-count 3 from prefs.
    // |cached_broken_service| should have broken-count 2 from prefs.
    // |cached_broken_service2| should have broken-count 1 from being marked
    // broken.
    assert!(f.was_recently_broken(&prefs_broken_service, &nak()));
    assert!(f.was_recently_broken(&cached_recently_broken_service, &nak()));
    assert!(f.was_recently_broken(&cached_broken_service, &nak()));
    assert!(f.was_recently_broken(&cached_broken_service2, &nak()));

    // Make sure |prefs_broken_service| has the right expiration delay when marked
    // broken. Since |prefs_broken_service| had no broken_count specified in the
    // prefs, a broken_count value of 1 should have been assumed by
    // |http_server_props_|.
    f.mark_broken(&prefs_broken_service, &nak());
    assert_eq!(0, f.state.get_and_clear_num_pref_updates());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_by(TimeDelta::from_minutes(10) - TimeDelta::from_micros(1));
    assert!(f.is_broken(&prefs_broken_service, &nak()));
    f.fast_forward_by(TimeDelta::from_micros(1));
    assert!(!f.is_broken(&prefs_broken_service, &nak()));

    // Make sure |cached_recently_broken_service| has the right expiration delay
    // when marked broken.
    f.mark_broken(&cached_recently_broken_service, &nak());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_by(TimeDelta::from_minutes(40) - TimeDelta::from_micros(1));
    assert!(f.is_broken(&cached_recently_broken_service, &nak()));
    f.fast_forward_by(TimeDelta::from_micros(1));
    assert!(!f.is_broken(&cached_recently_broken_service, &nak()));

    // Make sure |cached_broken_service| has the right expiration delay when
    // marked broken.
    f.mark_broken(&cached_broken_service, &nak());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_by(TimeDelta::from_minutes(20) - TimeDelta::from_micros(1));
    assert!(f.is_broken(&cached_broken_service, &nak()));
    f.fast_forward_by(TimeDelta::from_micros(1));
    assert!(!f.is_broken(&cached_broken_service, &nak()));

    // Make sure |cached_broken_service2| has the right expiration delay when
    // marked broken.
    f.mark_broken(&cached_broken_service2, &nak());
    assert_ne!(0, f.pending_task_count());
    f.fast_forward_by(TimeDelta::from_minutes(10) - TimeDelta::from_micros(1));
    assert!(f.is_broken(&cached_broken_service2, &nak()));
    f.fast_forward_by(TimeDelta::from_micros(1));
    assert!(!f.is_broken(&cached_broken_service2, &nak()));

    // Verify ServerNetworkStats.
    let stats = f
        .props
        .get_server_network_stats(&origin("https", "mail.google.com", 80), &nak())
        .expect("the stats are loaded");
    assert_eq!(TimeDelta::from_micros(42), stats.srtt);

    // Verify QUIC server info.
    assert_eq!(
        Some(&"quic_server_info1".to_owned()),
        f.props.get_quic_server_info(
            &quic_server_id("mail.google.com", 80),
            PrivacyMode::Disabled,
            &nak()
        )
    );

    // Verify supports QUIC.
    let actual_address = IPAddress::new(&[127, 0, 0, 1]);
    assert!(f
        .props
        .was_last_local_address_when_quic_worked(&actual_address));
    assert_eq!(4, f.state.get_and_clear_num_pref_updates());
}

/// The canonical suffixes of `HttpServerProperties::GetCanonicalSuffix`.
fn canonical_suffix(host: &str) -> Option<String> {
    const SUFFIXES: [&str; 5] = [
        ".ggpht.com",
        ".c.youtube.com",
        ".googlevideo.com",
        ".googleusercontent.com",
        ".gvt1.com",
    ];
    let host = host.to_ascii_lowercase();
    SUFFIXES
        .iter()
        .find(|suffix| host.ends_with(*suffix))
        .map(|suffix| suffix.to_string())
}

/// `ServerInfoMapToDict`: writes `map` through a manager that never loads.
fn server_info_map_to_dict(features: &FeatureList, map: &ServerInfoMap) -> Dict {
    let clock = TestClock::default();
    let state = PrefState::new();
    let loaded = Rc::new(RefCell::new(None));
    let mut manager = build_manager(features, &clock, &state, &loaded);
    ManagerTrait::write_to_prefs(
        &mut manager,
        map,
        &canonical_suffix,
        &IPAddress::default(),
        &QuicServerInfoMap::new(Some(10)),
        &Vec::new(),
        &RecentlyBrokenAlternativeServices::new(10),
        None,
    );
    let dict = state.prefs.borrow().clone();
    dict
}

/// `DictToServerInfoMap`: loads `dict` and returns the server info map.
fn dict_to_server_info_map(features: &FeatureList, dict: Dict) -> Option<ServerInfoMap> {
    let clock = TestClock::default();
    let state = PrefState::new();
    let loaded = Rc::new(RefCell::new(None));
    let _manager = build_manager(features, &clock, &state, &loaded);
    state.set_prefs(dict);
    state.run_prefs_changed_callback();
    let server_info_map = loaded.borrow_mut().take()?.server_info_map;
    server_info_map
}

/// `features::kPartitionConnectionsByNetworkIsolationKey` set to `enabled`,
/// as `SetNetworkAnonymizationKeyMode`.
fn nak_features(enabled: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, enabled);
    features
}

/// `SchemefulSite(GURL(url))`.
fn site(url: &str) -> SchemefulSite {
    let graph = RuleList::new(&["test"], &[]);
    SchemefulSite::from_url(&Url::default(), &graph, &gurl(url))
}

/// `NetworkAnonymizationKey::CreateSameSite(SchemefulSite(GURL(url)))`.
fn same_site_key(url: &str) -> NetworkAnonymizationKey {
    NetworkAnonymizationKey::create_same_site(site(url))
}

/// `NetworkAnonymizationKey::CreateCrossSite(SchemefulSite(GURL(url)))`.
fn cross_site_key(url: &str) -> NetworkAnonymizationKey {
    NetworkAnonymizationKey::create_cross_site(site(url))
}

/// The `NetworkAnonymizationKeyMode` values of the tests, in order.
const NAK_MODES: [bool; 2] = [false, true];

impl Fixture {
    /// `SetQuicServerInfo(id, privacy_mode, nak, info)`.
    fn set_quic(
        &mut self,
        server_id: &QuicServerId,
        privacy_mode: PrivacyMode,
        network_anonymization_key: &NetworkAnonymizationKey,
        info: &str,
    ) {
        let now_ticks = self.now_ticks();
        self.props.set_quic_server_info(
            now_ticks,
            server_id,
            privacy_mode,
            network_anonymization_key,
            info,
        );
    }

    /// `GetQuicServerInfo(id, privacy_mode, nak)`, copied.
    fn get_quic(
        &mut self,
        server_id: &QuicServerId,
        privacy_mode: PrivacyMode,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> Option<String> {
        self.props
            .get_quic_server_info(server_id, privacy_mode, network_anonymization_key)
            .cloned()
    }

    /// `GetSupportsSpdy(server, nak)`.
    fn get_supports_spdy(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        self.props
            .get_supports_spdy(server, network_anonymization_key)
    }

    /// `RequiresHTTP11(server, nak)`.
    fn requires_http11(
        &mut self,
        server: &SchemeHostPort,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> bool {
        self.props
            .requires_http11(server, network_anonymization_key)
    }

    /// `MarkAlternativeServiceRecentlyBroken(alt, nak)`.
    fn mark_recently_broken(
        &mut self,
        alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let now_ticks = self.now_ticks();
        self.props.mark_alternative_service_recently_broken(
            now_ticks,
            alternative_service,
            network_anonymization_key,
        );
    }

    /// `FastForwardBy(GetUpdatePrefsDelayForTesting())`, then a copy of the
    /// prefs.
    fn saved_prefs(&mut self) -> Dict {
        self.fast_forward_by(HttpServerProperties::get_update_prefs_delay_for_testing());
        self.state.prefs.borrow().clone()
    }
}

/// `ForceHTTP11`: ForceHTTP11 is not saved, and it neither overwrites nor is
/// overwritten by the loaded data.
#[test]
fn force_http11() {
    let server1 = origin("https", "foo.test", 443);
    let server2 = origin("https", "bar.test", 443);
    let server3 = origin("https", "baz.test", 443);

    // Create and initialize an HttpServerProperties with no state.
    let mut f = Fixture::with_features(FeatureList::default());
    f.initialize_prefs_default();

    // Set server1 to support H2, but require HTTP/1.1. Set server2 to only
    // require HTTP/1.1.
    assert!(!f.get_supports_spdy(&server1, &nak()));
    assert!(!f.requires_http11(&server1, &nak()));
    assert!(!f.get_supports_spdy(&server2, &nak()));
    assert!(!f.requires_http11(&server2, &nak()));
    f.set_supports_spdy(&server1, &nak(), true);
    f.props.set_http11_required(&server1, &nak());
    f.props.set_http11_required(&server2, &nak());
    assert!(f.get_supports_spdy(&server1, &nak()));
    assert!(f.requires_http11(&server1, &nak()));
    assert!(!f.get_supports_spdy(&server2, &nak()));
    assert!(f.requires_http11(&server2, &nak()));

    // Wait until the data's been written to prefs, and then tear down the
    // HttpServerProperties.
    let saved_value = f.saved_prefs();
    drop(f);

    // Only information on server1 should have been saved to prefs.
    assert_eq!(
        r#"{"servers":[{"anonymization":[],"server":"https://foo.test","supports_spdy":true}],"version":5}"#,
        Value::Dict(saved_value.clone()).to_json()
    );

    // Create a new HttpServerProperties using the value saved to prefs above.
    let mut f = Fixture::with_features(FeatureList::default());

    // Before the data has loaded, set server1 and server3 as requiring HTTP/1.1.
    assert!(!f.get_supports_spdy(&server1, &nak()));
    assert!(!f.requires_http11(&server1, &nak()));
    f.props.set_http11_required(&server1, &nak());
    f.props.set_http11_required(&server3, &nak());
    assert!(!f.get_supports_spdy(&server1, &nak()));
    assert!(f.requires_http11(&server1, &nak()));
    assert!(!f.get_supports_spdy(&server2, &nak()));
    assert!(!f.requires_http11(&server2, &nak()));
    assert!(!f.get_supports_spdy(&server3, &nak()));
    assert!(f.requires_http11(&server3, &nak()));

    // The data loads.
    f.load_prefs(saved_value);

    // The properties should contain a combination of the old and new data.
    assert!(f.get_supports_spdy(&server1, &nak()));
    assert!(f.requires_http11(&server1, &nak()));
    assert!(!f.get_supports_spdy(&server2, &nak()));
    assert!(!f.requires_http11(&server2, &nak()));
    assert!(!f.get_supports_spdy(&server3, &nak()));
    assert!(f.requires_http11(&server3, &nak()));
}

/// `NetworkAnonymizationKeyServerInfo`: the server info is saved with the
/// network anonymization key, if the feature was on, and it is loaded only
/// with a matching mode.
#[test]
fn network_anonymization_key_server_info() {
    let site1 = "https://foo.test/";
    let opaque_site = "data:text/plain,Hello World";
    let server = origin("https", "baz.test", 443);
    let server2 = origin("https", "zab.test", 443);

    let server_info = ServerInfo {
        supports_spdy: Some(true),
        ..ServerInfo::default()
    };

    for save_enabled in NAK_MODES {
        // Save prefs using `save_enabled`.
        let saved_value = {
            let features = nak_features(save_enabled);

            // This parameter is normally calculated by HttpServerProperties, but
            // this test doesn't use that class.
            let use_network_anonymization_key = save_enabled;

            let mut server_info_map = ServerInfoMap::new();

            // Add server info entry using two origins with value of |server_info|.
            let key = ServerInfoMapKey::new(
                server.clone(),
                &cross_site_key(site1),
                use_network_anonymization_key,
            );
            *server_info_map.get_or_put(key).expect("the entry fits") = server_info.clone();

            // Also add an entry with an opaque origin, if
            // |use_network_anonymization_key| is true. This value should not be saved
            // to disk, since opaque origins are only meaningful within a browsing
            // session.
            if use_network_anonymization_key {
                let key2 = ServerInfoMapKey::new(
                    server2.clone(),
                    &same_site_key(opaque_site),
                    use_network_anonymization_key,
                );
                *server_info_map.get_or_put(key2).expect("the entry fits") = server_info.clone();
            }

            server_info_map_to_dict(&features, &server_info_map)
        };

        for load_enabled in NAK_MODES {
            let features = nak_features(load_enabled);
            let server_info_map2 =
                dict_to_server_info_map(&features, saved_value.clone()).expect("the prefs load");
            if !save_enabled {
                // If NetworkAnonymizationKey was disabled when saving, it was saved
                // with an empty NetworkAnonymizationKey, which should always be loaded
                // successfully.
                assert_eq!(1, server_info_map2.len());
                let (key2, server_info2) = server_info_map2.iter().next().expect("one entry");
                assert_eq!(server, key2.server);
                assert_eq!(nak(), key2.network_anonymization_key);
                assert_eq!(server_info, *server_info2);
            } else if save_enabled == load_enabled {
                // If the save and load modes are the same, the load should succeed, and
                // the network anonymization keys should match.
                assert_eq!(1, server_info_map2.len());
                let (key2, server_info2) = server_info_map2.iter().next().expect("one entry");
                assert_eq!(server, key2.server);
                assert_eq!(cross_site_key(site1), key2.network_anonymization_key);
                assert_eq!(server_info, *server_info2);
            } else {
                // Otherwise, the NetworkAnonymizationKey doesn't make sense with the
                // current feature values, so the ServerInfo should be discarded.
                assert_eq!(0, server_info_map2.len());
            }
        }
    }
}

/// `NetworkAnonymizationKeyIntegration`: a full round trip with a network
/// anonymization key, through the properties.
#[test]
fn network_anonymization_key_integration() {
    let nak_same = same_site_key("https://foo.test/");
    let server = origin("https", "baz.test", 443);
    let opaque_nak = same_site_key("data:text/plain,Hello World");
    let server2 = origin("https", "zab.test", 443);

    let features = nak_features(true);

    // Create and initialize an HttpServerProperties with no state.
    let mut f = Fixture::with_features(features.clone());
    f.initialize_prefs_default();

    // Set a values using kNetworkAnonymizationKey.
    f.set_supports_spdy(&server, &nak_same, true);
    assert!(f.get_supports_spdy(&server, &nak_same));
    assert!(!f.get_supports_spdy(&server, &opaque_nak));
    assert!(!f.get_supports_spdy(&server, &nak()));

    // Opaque origins should work with HttpServerProperties, but not be persisted
    // to disk.
    f.set_supports_spdy(&server2, &opaque_nak, true);
    assert!(!f.get_supports_spdy(&server2, &nak_same));
    assert!(f.get_supports_spdy(&server2, &opaque_nak));
    assert!(!f.get_supports_spdy(&server2, &nak()));

    // Wait until the data's been written to prefs, and then create a copy of
    // the prefs data.
    let saved_value = f.saved_prefs();
    drop(f);

    // Create a new HttpServerProperties using the value saved to prefs above.
    let mut f = Fixture::with_features(features);
    f.load_prefs(saved_value);

    // The information set using kNetworkAnonymizationKey on the original
    // HttpServerProperties should also be set on the restored
    // HttpServerProperties.
    assert!(f.get_supports_spdy(&server, &nak_same));
    assert!(!f.get_supports_spdy(&server, &opaque_nak));
    assert!(!f.get_supports_spdy(&server, &nak()));

    // The information set using kOpaqueSiteNetworkAnonymizationKey should not
    // have been restored.
    assert!(!f.get_supports_spdy(&server2, &nak_same));
    assert!(!f.get_supports_spdy(&server2, &opaque_nak));
    assert!(!f.get_supports_spdy(&server2, &nak()));
}

/// `CanonicalSuffixRoundTripWithNetworkAnonymizationKey`: a round trip in the
/// canonical suffix case, with network anonymization keys.
#[test]
fn canonical_suffix_round_trip_with_network_anonymization_key() {
    let nak1 = same_site_key("https://foo.test/");
    let nak2 = same_site_key("https://bar.test/");
    // Three servers with the same canonical suffix (".c.youtube.com").
    let server1 = origin("https", "foo.c.youtube.com", 443);
    let server2 = origin("https", "bar.c.youtube.com", 443);
    let server3 = origin("https", "baz.c.youtube.com", 443);

    let mut f = Fixture::with_features(nak_features(true));
    f.initialize_prefs_default();

    // Create three alt service vectors of different lengths.
    let expiration = f.now() + TimeDelta::from_days(1);
    let alt_service1 = AlternativeServiceInfo::create_quic_alternative_service_info(
        alt(NextProto::ProtoQUIC, "foopy.c.youtube.com", 1234),
        expiration,
        &f.advertised_versions,
    );
    let alt_service2 = AlternativeServiceInfo::create_http2_alternative_service_info(
        alt(NextProto::ProtoHTTP2, "foopy.c.youtube.com", 443),
        expiration,
    );
    let alt_service3 = AlternativeServiceInfo::create_http2_alternative_service_info(
        alt(NextProto::ProtoHTTP2, "foopy2.c.youtube.com", 443),
        expiration,
    );
    let alt_service_vector1 = vec![alt_service1.clone()];
    let alt_service_vector2 = vec![alt_service1.clone(), alt_service2.clone()];
    let alt_service_vector3 = vec![alt_service1, alt_service2, alt_service3];

    // Set alternative services for server1 using nak1. That information should
    // be retrieved when fetching information for any server with the same
    // canonical suffix, when using nak1.
    f.set_alternative_services(&server1, &nak1, &alt_service_vector1);
    assert_eq!(1, f.alternative_service_infos(&server1, &nak1).len());
    assert_eq!(1, f.alternative_service_infos(&server2, &nak1).len());
    assert_eq!(1, f.alternative_service_infos(&server3, &nak1).len());
    assert_eq!(0, f.alternative_service_infos(&server1, &nak2).len());

    // Set different alternative services for server2 using nak1. It should not
    // affect information retrieved for server1, but should for server2 and
    // server3.
    f.set_alternative_services(&server2, &nak1, &alt_service_vector2);
    assert_eq!(1, f.alternative_service_infos(&server1, &nak1).len());
    assert_eq!(2, f.alternative_service_infos(&server2, &nak1).len());
    assert_eq!(2, f.alternative_service_infos(&server3, &nak1).len());
    assert_eq!(0, f.alternative_service_infos(&server1, &nak2).len());

    // Set different information for server1 using nak2. It should not affect
    // information stored for nak1.
    f.set_alternative_services(&server1, &nak2, &alt_service_vector3);
    assert_eq!(1, f.alternative_service_infos(&server1, &nak1).len());
    assert_eq!(2, f.alternative_service_infos(&server2, &nak1).len());
    assert_eq!(2, f.alternative_service_infos(&server3, &nak1).len());
    assert_eq!(3, f.alternative_service_infos(&server1, &nak2).len());
    assert_eq!(3, f.alternative_service_infos(&server2, &nak2).len());
    assert_eq!(3, f.alternative_service_infos(&server3, &nak2).len());

    // Wait until the data's been written to prefs, and then tear down the
    // HttpServerProperties.
    let saved_value = f.saved_prefs();
    drop(f);

    // Create a new HttpServerProperties using the value saved to prefs above.
    let mut f = Fixture::with_features(nak_features(true));
    f.load_prefs(saved_value);

    // Only the last of the values learned for nak1 should have been saved, and
    // the value for nak2 as well. The canonical suffix logic should still be
    // respected.
    assert_eq!(2, f.alternative_service_infos(&server1, &nak1).len());
    assert_eq!(2, f.alternative_service_infos(&server2, &nak1).len());
    assert_eq!(2, f.alternative_service_infos(&server3, &nak1).len());
    assert_eq!(3, f.alternative_service_infos(&server1, &nak2).len());
    assert_eq!(3, f.alternative_service_infos(&server2, &nak2).len());
    assert_eq!(3, f.alternative_service_infos(&server3, &nak2).len());
}

/// `NetworkAnonymizationKeyBrokenAltServiceRoundTrip`: broken and recently
/// broken services are saved with their network anonymization keys.
#[test]
fn network_anonymization_key_broken_alt_service_round_trip() {
    let nak1 = same_site_key("https://foo1.test/");
    let nak2 = same_site_key("https://foo2.test/");

    let alt1 = alt(NextProto::ProtoHTTP2, "alt.service1.test", 443);
    let alt2 = alt(NextProto::ProtoHTTP2, "alt.service2.test", 443);

    for save_enabled in NAK_MODES {
        // Save prefs using `save_enabled`.
        let saved_value = {
            // Create and initialize an HttpServerProperties, must be done after
            // setting the feature.
            let mut f = Fixture::with_features(nak_features(save_enabled));
            f.initialize_prefs_default();

            // Set alt1 as broken in the context of nak1, and alt2 as broken in the
            // context of the empty nak2, and recently broken in the context of the
            // empty nak.
            f.mark_broken(&alt1, &nak1);
            f.mark_recently_broken(&alt2, &nak());
            f.mark_broken(&alt2, &nak2);

            // Verify values were set.
            assert!(f.is_broken(&alt1, &nak1));
            assert!(f.was_recently_broken(&alt1, &nak1));
            // When NetworkAnonymizationKeys are disabled, alt2 is marked as broken
            // regardless of the values passed to NetworkAnonymizationKey's constructor.
            assert_eq!(!save_enabled, f.is_broken(&alt2, &nak()));
            assert!(f.was_recently_broken(&alt2, &nak()));
            assert!(f.is_broken(&alt2, &nak2));
            assert!(f.was_recently_broken(&alt2, &nak2));

            // If NetworkAnonymizationKeys are enabled, there should be no
            // cross-contamination of the NetworkAnonymizationKeys.
            if save_enabled {
                assert!(!f.is_broken(&alt2, &nak1));
                assert!(!f.was_recently_broken(&alt2, &nak1));
                assert!(!f.is_broken(&alt1, &nak()));
                assert!(!f.was_recently_broken(&alt1, &nak()));
                assert!(!f.is_broken(&alt1, &nak2));
                assert!(!f.was_recently_broken(&alt1, &nak2));
            }

            // Wait until the data's been written to prefs, and then create a copy of
            // the prefs data.
            f.saved_prefs()
        };

        // Now try and load the data in each of the feature modes.
        for load_enabled in NAK_MODES {
            // Create a new HttpServerProperties, loading the data from before.
            let mut f = Fixture::with_features(nak_features(load_enabled));
            f.load_prefs(saved_value.clone());

            if !save_enabled {
                // If NetworkAnonymizationKey was disabled when saving, it was saved
                // with an empty NetworkAnonymizationKey, which should always be loaded
                // successfully.
                assert!(f.is_broken(&alt1, &nak()));
                assert!(f.was_recently_broken(&alt1, &nak()));
                assert!(f.is_broken(&alt2, &nak()));
                assert!(f.was_recently_broken(&alt2, &nak()));
            } else if save_enabled == load_enabled {
                // If the save and load modes are the same, the load should succeed, and
                // the network anonymization keys should match.
                assert!(f.is_broken(&alt1, &nak1));
                assert!(f.was_recently_broken(&alt1, &nak1));
                // When NetworkAnonymizationKeys are disabled, alt2 is marked as broken
                // regardless of the values passed to NetworkAnonymizationKey's constructor.
                assert_eq!(!save_enabled, f.is_broken(&alt2, &nak()));
                assert!(f.was_recently_broken(&alt2, &nak()));
                assert!(f.is_broken(&alt2, &nak2));
                assert!(f.was_recently_broken(&alt2, &nak2));

                // If NetworkAnonymizationKeys are enabled, there should be no
                // cross-contamination of the NetworkAnonymizationKeys.
                assert!(!f.is_broken(&alt2, &nak1));
                assert!(!f.was_recently_broken(&alt2, &nak1));
                assert!(!f.is_broken(&alt1, &nak()));
                assert!(!f.was_recently_broken(&alt1, &nak()));
                assert!(!f.is_broken(&alt1, &nak2));
                assert!(!f.was_recently_broken(&alt1, &nak2));
            } else {
                // Otherwise, only the values set with an empty NetworkAnonymizationKey
                // should have been loaded successfully.
                assert!(!f.is_broken(&alt1, &nak1));
                assert!(!f.was_recently_broken(&alt1, &nak1));
                assert!(!f.is_broken(&alt2, &nak()));
                assert!(f.was_recently_broken(&alt2, &nak()));
                assert!(!f.is_broken(&alt2, &nak2));
                // If the load mode is disabled, nak2 is the empty key.
                assert_eq!(!load_enabled, f.was_recently_broken(&alt2, &nak2));

                // There should be no cross-contamination of NetworkAnonymizationKeys,
                // if NetworkAnonymizationKeys are enabled.
                if load_enabled {
                    assert!(!f.is_broken(&alt2, &nak1));
                    assert!(!f.was_recently_broken(&alt2, &nak1));
                    assert!(!f.is_broken(&alt1, &nak()));
                    assert!(!f.was_recently_broken(&alt1, &nak()));
                    assert!(!f.is_broken(&alt1, &nak2));
                    assert!(!f.was_recently_broken(&alt1, &nak2));
                }
            }
        }
    }
}

/// `NetworkAnonymizationKeyBrokenAltServiceOpaqueOrigin`: broken alternative
/// services with opaque origins are not saved.
#[test]
fn network_anonymization_key_broken_alt_service_opaque_origin() {
    let nak = same_site_key("data:text/plain,Hello World");
    let alternative_service = alt(NextProto::ProtoHTTP2, "alt.service1.test", 443);

    let mut f = Fixture::with_features(nak_features(true));
    f.initialize_prefs_default();

    f.mark_broken(&alternative_service, &nak);

    // Verify values were set.
    assert!(f.is_broken(&alternative_service, &nak));
    assert!(f.was_recently_broken(&alternative_service, &nak));

    // Wait until the data's been written to prefs, and then create a copy of
    // the prefs data.
    f.fast_forward_by(HttpServerProperties::get_update_prefs_delay_for_testing());

    // No information should have been saved to prefs.
    assert_eq!(
        r#"{"servers":[],"version":5}"#,
        Value::Dict(f.state.prefs.borrow().clone()).to_json()
    );
}

/// `NetworkAnonymizationKeyQuicServerInfoRoundTrip`: QUIC server info is saved
/// with its network anonymization key.
#[test]
fn network_anonymization_key_quic_server_info_round_trip() {
    let nak1 = same_site_key("https://foo1.test/");
    let nak2 = same_site_key("https://foo2.test/");

    let server1 = quic_server_id("foo", 443);
    let server2 = quic_server_id("foo", 443);

    let info1 = "info1";
    let info2 = "info2";
    let info3 = "info3";

    for save_enabled in NAK_MODES {
        // Save prefs using `save_enabled`.
        let saved_value = {
            // Create and initialize an HttpServerProperties, must be done after
            // setting the feature.
            let mut f = Fixture::with_features(nak_features(save_enabled));
            f.initialize_prefs_default();

            // Set server1 to info1 in the context of nak1, Set server2 to info2 in
            // the context of nak2, and server1 to info3 in the context of the empty
            // key.
            f.set_quic(&server1, PrivacyMode::Disabled, &nak1, info1);
            f.set_quic(&server2, PrivacyMode::Enabled, &nak2, info2);
            f.set_quic(&server1, PrivacyMode::Disabled, &nak(), info3);

            // Verify values were set.
            if save_enabled {
                assert_eq!(
                    Some(info1.to_owned()),
                    f.get_quic(&server1, PrivacyMode::Disabled, &nak1)
                );
                assert_eq!(None, f.get_quic(&server1, PrivacyMode::Disabled, &nak2));
                assert_eq!(
                    Some(info3.to_owned()),
                    f.get_quic(&server1, PrivacyMode::Disabled, &nak())
                );

                assert_eq!(None, f.get_quic(&server2, PrivacyMode::Enabled, &nak1));
                assert_eq!(
                    Some(info2.to_owned()),
                    f.get_quic(&server2, PrivacyMode::Enabled, &nak2)
                );
                assert_eq!(None, f.get_quic(&server2, PrivacyMode::Enabled, &nak()));
            } else {
                assert_eq!(
                    Some(info3.to_owned()),
                    f.get_quic(&server1, PrivacyMode::Disabled, &nak())
                );
                assert_eq!(
                    Some(info2.to_owned()),
                    f.get_quic(&server2, PrivacyMode::Enabled, &nak())
                );
            }

            // Wait until the data's been written to prefs, and then create a copy of
            // the prefs data.
            f.saved_prefs()
        };

        // Now try and load the data in each of the feature modes.
        for load_enabled in NAK_MODES {
            let mut f = Fixture::with_features(nak_features(load_enabled));
            f.load_prefs(saved_value.clone());

            if !save_enabled {
                // If NetworkAnonymizationKey was disabled when saving, entries were
                // saved with an empty NetworkAnonymizationKey, which should always be
                // loaded successfully. This is needed to continue to support consumers
                // that don't use NetworkAnonymizationKeys.
                assert_eq!(
                    Some(info3.to_owned()),
                    f.get_quic(&server1, PrivacyMode::Disabled, &nak())
                );
                assert_eq!(
                    Some(info2.to_owned()),
                    f.get_quic(&server2, PrivacyMode::Enabled, &nak())
                );
                if load_enabled {
                    assert_eq!(None, f.get_quic(&server1, PrivacyMode::Disabled, &nak1));
                    assert_eq!(None, f.get_quic(&server1, PrivacyMode::Disabled, &nak2));
                    assert_eq!(None, f.get_quic(&server2, PrivacyMode::Enabled, &nak1));
                    assert_eq!(None, f.get_quic(&server2, PrivacyMode::Enabled, &nak2));
                }
            } else if save_enabled == load_enabled {
                // If the save and load modes are the same, the load should succeed, and
                // the network anonymization keys should match.
                assert_eq!(
                    Some(info1.to_owned()),
                    f.get_quic(&server1, PrivacyMode::Disabled, &nak1)
                );
                assert_eq!(None, f.get_quic(&server1, PrivacyMode::Disabled, &nak2));
                assert_eq!(
                    Some(info3.to_owned()),
                    f.get_quic(&server1, PrivacyMode::Disabled, &nak())
                );

                assert_eq!(None, f.get_quic(&server2, PrivacyMode::Enabled, &nak1));
                assert_eq!(
                    Some(info2.to_owned()),
                    f.get_quic(&server2, PrivacyMode::Enabled, &nak2)
                );
                assert_eq!(None, f.get_quic(&server2, PrivacyMode::Enabled, &nak()));
            } else {
                // Otherwise, only the value set with an empty NetworkAnonymizationKey
                // should have been loaded successfully.
                assert_eq!(
                    Some(info3.to_owned()),
                    f.get_quic(&server1, PrivacyMode::Disabled, &nak())
                );

                assert_eq!(None, f.get_quic(&server2, PrivacyMode::Enabled, &nak1));
                assert_eq!(None, f.get_quic(&server2, PrivacyMode::Enabled, &nak2));
                assert_eq!(None, f.get_quic(&server2, PrivacyMode::Enabled, &nak()));

                // There should be no cross-contamination of network anonymization
                // keys, if they are enabled.
                if load_enabled {
                    assert_eq!(None, f.get_quic(&server1, PrivacyMode::Disabled, &nak1));
                    assert_eq!(None, f.get_quic(&server1, PrivacyMode::Disabled, &nak2));
                }
            }
        }
    }
}

/// `NetworkAnonymizationKeyQuicServerInfoCanonicalSuffixRoundTrip`: QUIC
/// server info is found by the canonical suffix, and saved with its key.
#[test]
fn network_anonymization_key_quic_server_info_canonical_suffix_round_trip() {
    let nak1 = same_site_key("https://foo.test/");
    let nak2 = same_site_key("https://bar.test/");

    // Three servers with the same canonical suffix (".c.youtube.com").
    let server1 = quic_server_id("foo.c.youtube.com", 443);
    let server2 = quic_server_id("bar.c.youtube.com", 443);
    let server3 = quic_server_id("baz.c.youtube.com", 443);

    let info1 = "info1";
    let info2 = "info2";
    let info3 = "info3";

    let mut f = Fixture::with_features(nak_features(true));
    f.initialize_prefs_default();

    // Set info1 for server1 using nak1. That information should be retrieved
    // when fetching information for any server with the same canonical suffix,
    // when using nak1.
    f.set_quic(&server1, PrivacyMode::Disabled, &nak1, info1);
    assert_eq!(
        Some(info1.to_owned()),
        f.get_quic(&server1, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(
        Some(info1.to_owned()),
        f.get_quic(&server2, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(
        Some(info1.to_owned()),
        f.get_quic(&server3, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(None, f.get_quic(&server1, PrivacyMode::Disabled, &nak2));

    // Set info2 for server2 using nak1. It should not affect information
    // retrieved for server1, but should for server2 and server3.
    f.set_quic(&server2, PrivacyMode::Disabled, &nak1, info2);
    assert_eq!(
        Some(info1.to_owned()),
        f.get_quic(&server1, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(
        Some(info2.to_owned()),
        f.get_quic(&server2, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(
        Some(info2.to_owned()),
        f.get_quic(&server3, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(None, f.get_quic(&server1, PrivacyMode::Disabled, &nak2));

    // Set info3 for server1 using nak2. It should not affect information stored
    // for nak1.
    f.set_quic(&server1, PrivacyMode::Disabled, &nak2, info3);
    assert_eq!(
        Some(info1.to_owned()),
        f.get_quic(&server1, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(
        Some(info2.to_owned()),
        f.get_quic(&server2, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(
        Some(info2.to_owned()),
        f.get_quic(&server3, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(
        Some(info3.to_owned()),
        f.get_quic(&server1, PrivacyMode::Disabled, &nak2)
    );
    assert_eq!(
        Some(info3.to_owned()),
        f.get_quic(&server2, PrivacyMode::Disabled, &nak2)
    );
    assert_eq!(
        Some(info3.to_owned()),
        f.get_quic(&server3, PrivacyMode::Disabled, &nak2)
    );

    // Wait until the data's been written to prefs, and then tear down the
    // HttpServerProperties.
    let saved_value = f.saved_prefs();
    drop(f);

    // Create a new HttpServerProperties using the value saved to prefs above.
    let mut f = Fixture::with_features(nak_features(true));
    f.load_prefs(saved_value);

    // All values should have been saved and be retrievable by suffix-matching
    // servers.
    assert_eq!(
        Some(info1.to_owned()),
        f.get_quic(&server1, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(
        Some(info2.to_owned()),
        f.get_quic(&server2, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(
        Some(info2.to_owned()),
        f.get_quic(&server3, PrivacyMode::Disabled, &nak1)
    );
    assert_eq!(
        Some(info3.to_owned()),
        f.get_quic(&server1, PrivacyMode::Disabled, &nak2)
    );
    assert_eq!(
        Some(info3.to_owned()),
        f.get_quic(&server2, PrivacyMode::Disabled, &nak2)
    );
    assert_eq!(
        Some(info3.to_owned()),
        f.get_quic(&server3, PrivacyMode::Disabled, &nak2)
    );
}

/// `NetworkAnonymizationKeyQuicServerInfoOpaqueOrigin`: QUIC server info with
/// an opaque origin is not saved.
#[test]
fn network_anonymization_key_quic_server_info_opaque_origin() {
    let nak = same_site_key("data:text/plain,Hello World");
    let server = quic_server_id("foo", 443);

    let mut f = Fixture::with_features(nak_features(true));
    f.initialize_prefs_default();

    f.set_quic(&server, PrivacyMode::Disabled, &nak, "QuicServerInfo");
    assert!(f.get_quic(&server, PrivacyMode::Disabled, &nak).is_some());

    // Wait until the data's been written to prefs, and then create a copy of
    // the prefs data.
    f.fast_forward_by(HttpServerProperties::get_update_prefs_delay_for_testing());

    // No information should have been saved to prefs.
    assert_eq!(
        r#"{"quic_servers":[],"servers":[],"version":5}"#,
        Value::Dict(f.state.prefs.borrow().clone()).to_json()
    );
}

/// `AdvertisedVersionsRoundTrip`: every version that has Alt-Svc support is
/// written and read back.
#[test]
fn advertised_versions_round_trip() {
    for version in all_supported_versions() {
        if version.alpn_defer_to_rfc_v1() {
            // These versions currently do not support Alt-Svc.
            continue;
        }
        // Reset test infrastructure.
        let mut f = Fixture::new();
        f.initialize_prefs_default();
        // Create alternate version information.
        let server = origin("https", "quic.example.org", 443);
        let quic_alternative_service = alt(NextProto::ProtoQUIC, "", 443);
        let expiration = utc_time(2036, 12, 1, 10, 0, 0);
        let advertised_versions = vec![version];
        let alternative_service_info_vector_in: AlternativeServiceInfoVector = vec![
            AlternativeServiceInfo::create_quic_alternative_service_info(
                quic_alternative_service,
                expiration,
                &advertised_versions,
            ),
        ];
        f.set_alternative_services(&server, &nak(), &alternative_service_info_vector_in);
        // Save to JSON.
        assert_eq!(0, f.state.get_and_clear_num_pref_updates());
        assert_ne!(0, f.pending_task_count());
        f.fast_forward_until_no_tasks_remain();
        assert_eq!(1, f.state.get_and_clear_num_pref_updates());
        let preferences_json = Value::Dict(f.state.prefs.borrow().clone()).to_json();
        // Reset test infrastructure.
        let mut f = Fixture::new();
        f.initialize_prefs_default();
        // Read from JSON.
        let preferences_dict = parse_json_dict(&preferences_json);
        assert!(!preferences_dict.is_empty());
        let Some(Value::List(servers_list)) = preferences_dict.get("servers") else {
            panic!("no servers");
        };
        assert_eq!(1, servers_list.len());
        let Value::Dict(server_dict) = &servers_list[0] else {
            panic!("the server is not a dictionary");
        };
        let (ok, server_info) = f.parse_alternative_service_info(&server, server_dict);
        assert!(ok);
        let alternative_service_info_vector_out = server_info
            .alternative_services
            .expect("the alternative services are set");
        assert_eq!(1, alternative_service_info_vector_out.len());
        assert_eq!(
            NextProto::ProtoQUIC,
            alternative_service_info_vector_out[0]
                .alternative_service()
                .protocol
        );
        // Ensure we correctly parsed the version.
        assert_eq!(
            advertised_versions,
            *alternative_service_info_vector_out[0].advertised_versions()
        );
    }
}

/// `SameOrderAfterReload`: the lists keep their order through a save and a
/// load. The most recent entry comes first in the maps.
#[test]
fn same_order_after_reload() {
    let nak1 = same_site_key("https://foo.test/");
    let nak2 = same_site_key("https://bar.test/");

    let mut f = Fixture::with_features(nak_features(true));
    f.initialize_prefs_default();

    // Set alternative_service info.
    let expiration = f.now() + TimeDelta::from_days(1);
    let alt_service1 = AlternativeServiceInfo::create_quic_alternative_service_info(
        alt(NextProto::ProtoQUIC, "1.example", 1234),
        expiration,
        &f.advertised_versions,
    );
    let alt_service2 = AlternativeServiceInfo::create_http2_alternative_service_info(
        alt(NextProto::ProtoHTTP2, "2.example", 443),
        expiration,
    );
    let alt_service3 = AlternativeServiceInfo::create_http2_alternative_service_info(
        alt(NextProto::ProtoHTTP2, "3.example", 443),
        expiration,
    );
    let server1 = origin("https", "1.example", 443);
    let server2 = origin("https", "2.example", 443);
    let server3 = origin("https", "3.example", 443);
    f.set_alternative_services(&server1, &nak1, &vec![alt_service1]);
    f.set_alternative_services(&server2, &nak1, &vec![alt_service2]);
    f.set_alternative_services(&server3, &nak2, &vec![alt_service3]);

    // Set quic_server_info.
    let quic_server_id1 = quic_server_id("quic1.example", 80);
    let quic_server_id2 = quic_server_id("quic2.example", 80);
    let quic_server_id3 = quic_server_id("quic3.example", 80);
    f.set_quic(
        &quic_server_id1,
        PrivacyMode::Disabled,
        &nak1,
        "quic_server_info1",
    );
    f.set_quic(
        &quic_server_id2,
        PrivacyMode::Disabled,
        &nak1,
        "quic_server_info2",
    );
    f.set_quic(
        &quic_server_id3,
        PrivacyMode::Disabled,
        &nak2,
        "quic_server_info3",
    );

    // Set broken_alternative_service info.
    let broken_service1 = alt(NextProto::ProtoQUIC, "broken1.example", 443);
    let broken_service2 = alt(NextProto::ProtoQUIC, "broken2.example", 443);
    let broken_service3 = alt(NextProto::ProtoQUIC, "broken3.example", 443);
    f.mark_broken(&broken_service1, &nak1);
    f.fast_forward_by(TimeDelta::from_millis(1));
    f.mark_broken(&broken_service2, &nak1);
    f.fast_forward_by(TimeDelta::from_millis(1));
    f.mark_broken(&broken_service3, &nak2);

    // The first item of `server_info_map` must be the latest item.
    assert_eq!(3, f.props.server_info_map_for_testing().len());
    assert_eq!(
        "3.example".as_bytes(),
        f.props
            .server_info_map_for_testing()
            .iter()
            .next()
            .expect("an entry")
            .0
            .server
            .host()
    );

    // The first item of `recently_broken_alternative_services` must be the latest
    // item.
    let broken = f.props.broken_alternative_services_for_testing();
    assert_eq!(3, broken.recently_broken_alternative_services().len());
    assert_eq!(
        "broken3.example",
        broken
            .recently_broken_alternative_services()
            .iter()
            .next()
            .expect("an entry")
            .0
            .alternative_service
            .host
    );

    // The first item of `quic_server_info_map` must be the latest item.
    assert_eq!(3, f.props.quic_server_info_map_for_testing().len());
    assert_eq!(
        "quic3.example",
        f.props
            .quic_server_info_map_for_testing()
            .iter()
            .next()
            .expect("an entry")
            .0
            .server_id
            .host()
    );

    // The first item of `broken_alternative_service_list` must be the oldest
    // item.
    assert_eq!(3, broken.broken_alternative_service_list().len());
    assert_eq!(
        "broken1.example",
        broken.broken_alternative_service_list()[0]
            .0
            .alternative_service
            .host
    );

    // Wait until the data's been written to prefs, and then tear down the
    // HttpServerProperties.
    let saved_value = f.saved_prefs();
    drop(f);

    // Create a new HttpServerProperties using the value saved to prefs above.
    let mut f = Fixture::with_features(nak_features(true));
    f.load_prefs(saved_value);

    // The first item of `server_info_map` must be the latest item.
    assert_eq!(3, f.props.server_info_map_for_testing().len());
    assert_eq!(
        "3.example".as_bytes(),
        f.props
            .server_info_map_for_testing()
            .iter()
            .next()
            .expect("an entry")
            .0
            .server
            .host()
    );

    // The first item of `recently_broken_alternative_services` must be the latest
    // item.
    let broken = f.props.broken_alternative_services_for_testing();
    assert_eq!(3, broken.recently_broken_alternative_services().len());
    assert_eq!(
        "broken3.example",
        broken
            .recently_broken_alternative_services()
            .iter()
            .next()
            .expect("an entry")
            .0
            .alternative_service
            .host
    );

    // The first item of `quic_server_info_map` must be the latest item.
    assert_eq!(3, f.props.quic_server_info_map_for_testing().len());
    assert_eq!(
        "quic3.example",
        f.props
            .quic_server_info_map_for_testing()
            .iter()
            .next()
            .expect("an entry")
            .0
            .server_id
            .host()
    );

    // The first item of `broken_alternative_service_list` must be the oldest
    // item.
    assert_eq!(3, broken.broken_alternative_service_list().len());
    assert_eq!(
        "broken1.example",
        broken.broken_alternative_service_list()[0]
            .0
            .alternative_service
            .host
    );
}

/// `PrivacyMode`: different privacy modes have different QUIC server info.
#[test]
fn privacy_mode() {
    let quic_server_id = quic_server_id("quic.example", 443);
    let info = "info";

    let mut f = Fixture::with_features(nak_features(true));
    f.initialize_prefs_default();

    f.set_quic(&quic_server_id, PrivacyMode::Disabled, &nak(), info);
    f.set_quic(&quic_server_id, PrivacyMode::Enabled, &nak(), info);
    f.set_quic(
        &quic_server_id,
        PrivacyMode::EnabledWithoutClientCerts,
        &nak(),
        info,
    );
    f.set_quic(
        &quic_server_id,
        PrivacyMode::EnabledPartitionedStateAllowed,
        &nak(),
        info,
    );
    assert_eq!(4, f.props.quic_server_info_map_for_testing().len());

    // Wait until the data's been written to prefs, and then tear down the
    // HttpServerProperties.
    let saved_value = f.saved_prefs();
    drop(f);

    // Create a new HttpServerProperties using the value saved to prefs above.
    let mut f = Fixture::with_features(nak_features(true));
    f.load_prefs(saved_value);

    // All values should have been saved and be retrievable.
    assert_eq!(
        Some(info.to_owned()),
        f.get_quic(&quic_server_id, PrivacyMode::Disabled, &nak())
    );
    assert_eq!(
        Some(info.to_owned()),
        f.get_quic(&quic_server_id, PrivacyMode::Enabled, &nak())
    );
    assert_eq!(
        Some(info.to_owned()),
        f.get_quic(
            &quic_server_id,
            PrivacyMode::EnabledWithoutClientCerts,
            &nak()
        )
    );
    assert_eq!(
        Some(info.to_owned()),
        f.get_quic(
            &quic_server_id,
            PrivacyMode::EnabledPartitionedStateAllowed,
            &nak()
        )
    );
}

/// `PersistBrokenAlternativeServicesDisabled`: with the feature off, broken
/// alternative services are not written to the prefs.
#[test]
fn persist_broken_alternative_services_disabled() {
    let mut features = FeatureList::default();
    features.set_enabled(&PERSIST_BROKEN_ALTERNATIVE_SERVICES, false);
    let mut f = Fixture::with_features(features);
    f.initialize_prefs_default();

    let broken_alternative_service = alt(NextProto::ProtoHTTP2, "broken.com", 443);

    f.mark_broken(&broken_alternative_service, &nak());

    assert!(f.is_broken(&broken_alternative_service, &nak()));

    // Advance time so prefs are written.
    f.fast_forward_by(HttpServerProperties::get_update_prefs_delay_for_testing());

    assert!(!f
        .state
        .prefs
        .borrow()
        .contains_key("broken_alternative_services"));
}
