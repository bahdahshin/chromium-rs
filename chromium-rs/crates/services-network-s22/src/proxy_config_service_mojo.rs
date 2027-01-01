// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/proxy_config_service_mojo.{h,cc}`.
//!
//! The service keeps the latest configuration. The mojo client receiver holds
//! only a `Weak` to the state, so the receiver and the state do not form a
//! cycle. The C++ `base::TimeTicks::Now()` is the `now_ticks` of a `Clock` that
//! the caller passes in.
//!
//! Differences from the C++:
//! - `net::ProxyConfigService` is not implemented, because its
//!   `GetLatestProxyConfig` copies the configuration, and `ProxyConfig` has no
//!   copy in `net-proxy-resolution-s1`. The methods of the interface are
//!   inherent methods here, and `latest_proxy_config` returns the shared
//!   configuration.
//! - The configuration is kept in an `Rc`, so observers get it without a copy.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::{Feature, FeatureList, ParamValue};
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::proxy_config_with_annotation::{
    ProxyConfigClient, ProxyConfigPollerClient, ProxyConfigWithAnnotation as WireProxyConfig,
};
use net_proxy_resolution_s1::proxy_config_service::{
    ConfigAvailability, ProxyConfigServiceObserver,
};
use net_proxy_resolution_s1::proxy_config_with_annotation::ProxyConfigWithAnnotation;
use services_network_s15::proxy_config_mojom_traits::ProxyMojomConverters;
use services_network_s15::proxy_config_with_annotation_mojom_traits::proxy_config_with_annotation_from_mojom;
use services_network_s6::features::{
    RATE_LIMIT_PROXY_CONFIG_POLLS, RATE_LIMIT_PROXY_CONFIG_POLLS_INTERVAL,
};

/// The feature lookups of the service. `FeatureList` implements it. In C++,
/// `base::FeatureList::IsEnabled` also activates the field trial of the
/// feature, so a lookup is the point where the trial becomes active.
pub trait FeatureStates {
    fn is_enabled(&self, feature: &Feature) -> bool;
    fn param(&self, feature: &Feature, name: &str) -> Option<&str>;
}

impl FeatureStates for FeatureList {
    fn is_enabled(&self, feature: &Feature) -> bool {
        FeatureList::is_enabled(self, feature)
    }
    fn param(&self, feature: &Feature, name: &str) -> Option<&str> {
        FeatureList::param(self, feature, name)
    }
}

/// `RATE_LIMIT_PROXY_CONFIG_POLLS_INTERVAL.Get()`: the default when the
/// feature is off, the parameter is not set, or its value does not parse.
fn poll_interval(features: &dyn FeatureStates) -> TimeDelta {
    let param = &RATE_LIMIT_PROXY_CONFIG_POLLS_INTERVAL;
    features
        .param(param.feature, param.name)
        .and_then(TimeDelta::parse_param)
        .unwrap_or(param.default)
}

/// The state that the service and its client receiver share.
struct State {
    /// `proxy_poller_client_`.
    proxy_poller_client: Option<Remote<dyn ProxyConfigPollerClient>>,
    /// `min_poll_interval_`: zero unless the rate limit is enabled.
    min_poll_interval: TimeDelta,
    /// `next_poll_time_`. Starts at the smallest time, so the first poll is sent.
    next_poll_time: TimeTicks,
    /// `config_`, shared with the observers that are called with it.
    config: Rc<ProxyConfigWithAnnotation>,
    /// `config_pending_`.
    config_pending: bool,
    /// `observers_`. Held weakly: the C++ holds raw pointers.
    observers: Vec<Weak<dyn ProxyConfigServiceObserver>>,
    /// The clock of `OnLazyPoll`.
    clock: Rc<dyn Clock>,
}

/// `OnProxyConfigUpdated`. Does nothing when the configuration is unchanged.
/// The observers are called after the borrow of the state has ended, so an
/// observer may call back into the service.
fn apply_proxy_config(state: &Rc<RefCell<State>>, proxy_config: ProxyConfigWithAnnotation) {
    let (observers, config) = {
        let mut state = state.borrow_mut();
        if !state.config_pending && state.config.value() == proxy_config.value() {
            return;
        }
        state.config_pending = false;
        state.config = Rc::new(proxy_config);
        let observers: Vec<Rc<dyn ProxyConfigServiceObserver>> =
            state.observers.iter().filter_map(Weak::upgrade).collect();
        (observers, Rc::clone(&state.config))
    };
    for observer in observers {
        observer.on_proxy_config_changed(&config, ConfigAvailability::Valid);
    }
}

/// The `mojom::ProxyConfigClient` that feeds the state.
struct ClientTarget {
    state: Weak<RefCell<State>>,
    converters: Rc<dyn ProxyMojomConverters>,
}

impl ProxyConfigClient for ClientTarget {
    /// `OnProxyConfigUpdated`. A configuration that does not convert is not
    /// stored.
    fn on_proxy_config_updated(&self, proxy_config: WireProxyConfig) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let Some(config) =
            proxy_config_with_annotation_from_mojom(proxy_config, self.converters.as_ref())
        else {
            return;
        };
        apply_proxy_config(&state, config);
    }

    /// `FlushProxyConfig`: runs the callback at once.
    fn flush_proxy_config(&self, callback: Box<dyn FnOnce()>) {
        callback();
    }
}

/// `network::ProxyConfigServiceMojo`.
pub struct ProxyConfigServiceMojo {
    state: Rc<RefCell<State>>,
    /// Keeps the receiver of the client open. `None` for `NullReceiver`.
    _receiver: Option<Receiver<dyn ProxyConfigClient>>,
}

impl ProxyConfigServiceMojo {
    /// `ProxyConfigServiceMojo(...)`. Either `receiver` or
    /// `initial_proxy_config` must be set. The poller client is used only when
    /// there is a receiver.
    pub fn new(
        receiver: Option<PendingReceiver<dyn ProxyConfigClient>>,
        initial_proxy_config: Option<ProxyConfigWithAnnotation>,
        proxy_poller_client: Option<PendingRemote<dyn ProxyConfigPollerClient>>,
        features: &dyn FeatureStates,
        clock: Rc<dyn Clock>,
        converters: Rc<dyn ProxyMojomConverters>,
    ) -> Self {
        debug_assert!(initial_proxy_config.is_some() || receiver.is_some());
        let state = Rc::new(RefCell::new(State {
            proxy_poller_client: None,
            min_poll_interval: TimeDelta::default(),
            next_poll_time: TimeTicks::from_origin(TimeDelta::from_micros(i64::MIN)),
            config: Rc::new(ProxyConfigWithAnnotation::default()),
            config_pending: true,
            observers: Vec::new(),
            clock,
        }));
        if let Some(initial) = initial_proxy_config {
            apply_proxy_config(&state, initial);
        }
        let mut receiver_handle = None;
        if let Some(receiver) = receiver {
            let target: Rc<dyn ProxyConfigClient> = Rc::new(ClientTarget {
                state: Rc::downgrade(&state),
                converters,
            });
            receiver_handle = Some(receiver.bind(target));
            // Only use the poller client if there is a client receiver.
            if let Some(poller) = proxy_poller_client {
                let mut state_mut = state.borrow_mut();
                state_mut.proxy_poller_client = Some(poller.bind());
                // Cache the feature state and the minimum interval once.
                if features.is_enabled(&RATE_LIMIT_PROXY_CONFIG_POLLS) {
                    state_mut.min_poll_interval = poll_interval(features);
                }
            }
        }
        Self {
            state,
            _receiver: receiver_handle,
        }
    }

    /// `AddObserver`.
    pub fn add_observer(&mut self, observer: Rc<dyn ProxyConfigServiceObserver>) {
        self.state
            .borrow_mut()
            .observers
            .push(Rc::downgrade(&observer));
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&mut self, observer: &Rc<dyn ProxyConfigServiceObserver>) {
        self.state.borrow_mut().observers.retain(|existing| {
            existing
                .upgrade()
                .is_some_and(|existing| !Rc::ptr_eq(&existing, observer))
        });
    }

    /// `GetLatestProxyConfig`: `None` while the configuration is pending, else
    /// the configuration. The C++ copies it into the caller's object. The copy
    /// is not available, so the shared configuration is returned.
    pub fn latest_proxy_config(&self) -> Option<Rc<ProxyConfigWithAnnotation>> {
        let state = self.state.borrow();
        if state.config_pending {
            return None;
        }
        Some(Rc::clone(&state.config))
    }

    /// `FlushPollerForTesting`: runs the messages that are queued for the
    /// poller, so that the polls that were sent can be counted. `queue` is the
    /// queue that the pipe of the poller delivers on.
    pub fn flush_poller_for_testing(&self, queue: &TaskQueue) {
        if self.state.borrow().proxy_poller_client.is_some() {
            queue.run_until_idle();
        }
    }

    /// `OnLazyPoll`: sends a poll at most once per minimum interval.
    pub fn on_lazy_poll(&mut self) {
        let mut state = self.state.borrow_mut();
        if state.proxy_poller_client.is_none() {
            return;
        }
        // The rate limit is off when the interval is zero.
        if state.min_poll_interval.in_micros() > 0 {
            let now = state.clock.now_ticks();
            if now < state.next_poll_time {
                return;
            }
            state.next_poll_time = now + state.min_poll_interval;
        }
        if let Some(poller) = state.proxy_poller_client.as_ref() {
            poller.call(|client| client.on_lazy_proxy_config_poll());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Clock, TestClock, TimeDelta};
    use chromium_mojom::bindings::{pipe, Receiver, Remote};
    use chromium_mojom::services::network::public::mojom::network_param::{
        HostPortPair as WireHostPort, ProxyChain as WireProxyChain, ProxyScheme,
        ProxyServer as WireProxyServer,
    };
    use chromium_mojom::url::mojom::scheme_host_port::SchemeHostPort as WireSchemeHostPort;
    use net_base_s2::host_port_pair::{Authority, HostPortPair, UrlAuthority};
    use net_base_s2::proxy_chain::ProxyChain;
    use net_base_s2::proxy_server::{ProxyDeps, ProxyServer, Scheme};
    use net_base_s4::scheme_host_port_matcher_rule::SchemeHostPortMatcherRule;
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
    };
    use net_proxy_resolution_s1::proxy_config::ProxyConfig;
    use net_proxy_resolution_s1::proxy_config_service::{
        ConfigAvailability, ProxyConfigServiceObserver,
    };
    use net_proxy_resolution_s1::proxy_config_with_annotation::ProxyConfigWithAnnotation;
    use services_network_s15::proxy_config_mojom_traits::ProxyMojomConverters;
    use services_network_s15::proxy_config_with_annotation_mojom_traits::{
        proxy_config_with_annotation_from_mojom, proxy_config_with_annotation_to_mojom,
    };
    use third_party_api::icu::Idna;
    use url_4::component::Component;
    use url_4::url_constants::MAX_URL_CHARS;
    use url_parse_s1::gurl;
    use url_parse_s1::url_parse::{parse_authority, ParserMode};
    use url_s3::scheme_host_port::SchemeHostPort;

    use super::*;

    /// The dependencies of the proxy code: the authority parser of the URL
    /// parser, and an IDNA that accepts no name outside ASCII.
    struct TestDeps;

    impl UrlAuthority for TestDeps {
        fn parse_authority(&self, spec: &str) -> Authority {
            let whole = Component {
                begin: 0,
                len: i32::try_from(spec.len()).unwrap_or(i32::MAX),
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

    fn annotation() -> NetworkTrafficAnnotationTag {
        define_network_traffic_annotation(
            StringLiteralToHash::new("test"),
            "Traffic annotation for unit, browser and other tests",
        )
    }

    fn scheme_to_wire(scheme: Scheme) -> ProxyScheme {
        match scheme {
            Scheme::Http => ProxyScheme::kHttp,
            Scheme::Socks4 => ProxyScheme::kSocks4,
            Scheme::Socks5 => ProxyScheme::kSocks5,
            Scheme::Https => ProxyScheme::kHttps,
            Scheme::Quic => ProxyScheme::kQuic,
            Scheme::Invalid => ProxyScheme::kInvalid,
        }
    }

    fn scheme_from_wire(scheme: ProxyScheme) -> Scheme {
        match scheme {
            ProxyScheme::kHttp => Scheme::Http,
            ProxyScheme::kSocks4 => Scheme::Socks4,
            ProxyScheme::kSocks5 => Scheme::Socks5,
            ProxyScheme::kHttps => Scheme::Https,
            ProxyScheme::kQuic => Scheme::Quic,
            ProxyScheme::kInvalid => Scheme::Invalid,
        }
    }

    /// The converters that the proxy configurations need. Bypass rules are
    /// not used by these tests, so no rule parser is given.
    struct TestConverters;

    fn no_bypass_rule(_: &str) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
        None
    }

    static NO_BYPASS_RULE: fn(&str) -> Option<Box<dyn SchemeHostPortMatcherRule>> = no_bypass_rule;

    impl ProxyMojomConverters for TestConverters {
        fn proxy_chain_to_mojom(&self, chain: &ProxyChain) -> Option<WireProxyChain> {
            let proxy_servers = chain.proxy_servers().map(|servers| {
                servers
                    .iter()
                    .map(|server| WireProxyServer {
                        scheme: scheme_to_wire(server.scheme()),
                        host_and_port: Some(WireHostPort {
                            host: server.host_port_pair().host().to_string(),
                            port: server.host_port_pair().port(),
                        }),
                    })
                    .collect()
            });
            Some(WireProxyChain { proxy_servers })
        }

        fn proxy_chain_from_mojom(&self, chain: WireProxyChain) -> Option<ProxyChain> {
            let Some(servers) = chain.proxy_servers else {
                return Some(ProxyChain::direct());
            };
            let mut converted = Vec::with_capacity(servers.len());
            for server in servers {
                let host_and_port = server.host_and_port?;
                converted.push(ProxyServer::new(
                    scheme_from_wire(server.scheme),
                    HostPortPair::new(host_and_port.host, host_and_port.port),
                ));
            }
            Some(ProxyChain::from_list(converted))
        }

        fn scheme_host_port_to_mojom(&self, host: &SchemeHostPort) -> Option<WireSchemeHostPort> {
            Some(WireSchemeHostPort {
                scheme: String::from_utf8(host.scheme().to_vec()).ok()?,
                host: String::from_utf8(host.host().to_vec()).ok()?,
                port: host.port(),
            })
        }

        fn scheme_host_port_from_mojom(&self, host: WireSchemeHostPort) -> Option<SchemeHostPort> {
            let all_empty = host.scheme.is_empty() && host.host.is_empty() && host.port == 0;
            let parsed = SchemeHostPort::new(
                &TestDeps,
                host.scheme.as_bytes(),
                host.host.as_bytes(),
                host.port,
            );
            (parsed.is_valid() || all_empty).then_some(parsed)
        }

        fn rule_parser(&self) -> &dyn Fn(&str) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
            &NO_BYPASS_RULE
        }
    }

    /// `TestProxyConfigServiceObserver`: counts the changes, and keeps the last
    /// configuration.
    /// The configuration is not `Clone`, so the observer keeps a copy made
    /// through the mojom form, as the C++ keeps a copy of the struct.
    struct ConfigObserver {
        converters: Rc<dyn ProxyMojomConverters>,
        changes: Cell<usize>,
        observed: RefCell<Option<ProxyConfigWithAnnotation>>,
        /// The state of the service under test, set when the service is made.
        service_state: RefCell<Option<Weak<RefCell<State>>>>,
    }

    impl ProxyConfigServiceObserver for ConfigObserver {
        fn on_proxy_config_changed(
            &self,
            config: &ProxyConfigWithAnnotation,
            availability: ConfigAvailability,
        ) {
            // The service only sends the availability of a valid configuration.
            assert_eq!(availability, ConfigAvailability::Valid);
            // The latest configuration of the service is the one passed in.
            // The service does not hold its state while it calls observers.
            let state = self
                .service_state
                .borrow()
                .as_ref()
                .and_then(Weak::upgrade)
                .expect("the service is alive");
            {
                let state = state.borrow();
                assert!(!state.config_pending);
                assert!(config.value().equals(state.config.value()));
            }
            let wire = proxy_config_with_annotation_to_mojom(config, self.converters.as_ref())
                .expect("the config is written");
            let copy = proxy_config_with_annotation_from_mojom(wire, self.converters.as_ref())
                .expect("the config is read");
            *self.observed.borrow_mut() = Some(copy);
            self.changes.set(self.changes.get() + 1);
        }
    }

    /// `TestProxyConfigPollerClient`: counts the `OnLazyProxyConfigPoll` calls.
    struct PollCounter {
        polls: Rc<Cell<usize>>,
    }

    impl ProxyConfigPollerClient for PollCounter {
        fn on_lazy_proxy_config_poll(&self) {
            self.polls.set(self.polls.get() + 1);
        }
    }

    /// `ProxyConfigServiceMojoTest`: the service, its client pipe, its poller
    /// pipe and its observer.
    struct Fixture {
        queue: TaskQueue,
        clock: TestClock,
        converters: Rc<dyn ProxyMojomConverters>,
        polls: Rc<Cell<usize>>,
        config_client: Option<Remote<dyn ProxyConfigClient>>,
        poller_receiver: Option<Receiver<dyn ProxyConfigPollerClient>>,
        service: Option<ProxyConfigServiceMojo>,
        observer: Rc<ConfigObserver>,
    }

    impl Fixture {
        fn new(features: &dyn FeatureStates) -> Self {
            let mut fixture = Self {
                queue: TaskQueue::default(),
                clock: TestClock::default(),
                converters: Rc::new(TestConverters),
                polls: Rc::new(Cell::new(0)),
                config_client: None,
                poller_receiver: None,
                service: None,
                observer: Rc::new(ConfigObserver {
                    converters: Rc::new(TestConverters),
                    changes: Cell::new(0),
                    observed: RefCell::new(None),
                    service_state: RefCell::new(None),
                }),
            };
            fixture.create_proxy_config_service(features, true);
            fixture
        }

        /// `CreateProxyConfigService(bind_poller_client)`: replaces the service
        /// and its pipes. Only a poller that is bound is used.
        fn create_proxy_config_service(&mut self, features: &dyn FeatureStates, bind_poller: bool) {
            let observer: Rc<dyn ProxyConfigServiceObserver> = self.observer.clone();
            if let Some(service) = self.service.as_mut() {
                service.remove_observer(&observer);
            }
            self.service = None;
            self.config_client = None;
            self.poller_receiver = None;

            let (config_remote, config_receiver) = pipe::<dyn ProxyConfigClient>(&self.queue);
            self.config_client = Some(config_remote.bind());
            let poller = if bind_poller {
                let (poller_remote, poller_receiver) =
                    pipe::<dyn ProxyConfigPollerClient>(&self.queue);
                let counter: Rc<dyn ProxyConfigPollerClient> = Rc::new(PollCounter {
                    polls: Rc::clone(&self.polls),
                });
                self.poller_receiver = Some(poller_receiver.bind(counter));
                Some(poller_remote)
            } else {
                None
            };
            let clock: Rc<dyn Clock> = Rc::new(self.clock.clone());
            let mut service = ProxyConfigServiceMojo::new(
                Some(config_receiver),
                None,
                poller,
                features,
                clock,
                Rc::clone(&self.converters),
            );
            *self.observer.service_state.borrow_mut() = Some(Rc::downgrade(&service.state));
            service.add_observer(observer);
            self.service = Some(service);
        }

        fn service(&mut self) -> &mut ProxyConfigServiceMojo {
            self.service.as_mut().expect("a service")
        }

        /// `config_client_->OnProxyConfigUpdated(...)`, then the flush of
        /// `WaitForConfig()`.
        fn send_config(&self, config: ProxyConfig) {
            let annotated = ProxyConfigWithAnnotation::new(config, annotation());
            let wire = proxy_config_with_annotation_to_mojom(&annotated, self.converters.as_ref())
                .expect("the config is written");
            if let Some(client) = self.config_client.as_ref() {
                client.call(move |client| client.on_proxy_config_updated(wire));
            }
            self.queue.run_until_idle();
        }

        /// `FlushPollerForTesting()`, then the count of polls since the last call.
        fn flush_and_count_polls(&mut self) -> usize {
            let queue = self.queue.clone();
            self.service().flush_poller_for_testing(&queue);
            self.polls.replace(0)
        }
    }

    /// Makes sure that a ProxyConfigService::Observer is correctly notified of
    /// changes when the ProxyConfig changes, and is not informed of them in the case
    /// of "changes" that result in the same ProxyConfig as before.
    #[test]
    fn observe_proxy_changes() {
        let mut fixture = Fixture::new(&FeatureList::default());
        // The service starts without a configuration.
        assert!(fixture.service().latest_proxy_config().is_none());

        for index in 0..3 {
            let expected = proxy_config(index);
            // Set the configuration to something that does not match the old one.
            fixture.send_config(proxy_config(index));
            assert_eq!(fixture.observer.changes.replace(0), 1);
            let observed = fixture
                .observer
                .observed
                .borrow_mut()
                .take()
                .expect("observed");
            assert!(expected.equals(observed.value()));
            let latest = fixture.service().latest_proxy_config().expect("valid");
            assert!(expected.equals(latest.value()));

            // Setting the same value again does not notify the observer.
            fixture.send_config(proxy_config(index));
            assert_eq!(fixture.observer.changes.replace(0), 0);
            assert!(fixture.observer.observed.borrow().is_none());
            let latest = fixture.service().latest_proxy_config().expect("valid");
            assert!(expected.equals(latest.value()));
        }
    }

    /// The configurations of `ObserveProxyChanges`, by index.
    fn proxy_config(index: usize) -> ProxyConfig {
        match index {
            0 | 1 => {
                let rules = if index == 0 {
                    "http=foopy:80"
                } else {
                    "http=foopy:80;ftp=foopy2"
                };
                let mut config = ProxyConfig::new();
                config
                    .proxy_rules_mut()
                    .parse_from_string(&TestDeps, rules, false, false);
                config
            }
            _ => ProxyConfig::create_direct(),
        }
    }

    /// Creates a URL that has length `url::kMaxURLChars + 1`.
    fn create_large_url() -> String {
        let mut spec = String::from("http://test.invalid/");
        let padding = MAX_URL_CHARS + 1 - spec.len();
        spec.extend(std::iter::repeat_n('x', padding));
        spec
    }

    /// A large PAC URL reaches the observer without being truncated.
    #[test]
    fn large_pac_url_not_truncated() {
        let fixture = Fixture::new(&FeatureList::default());

        let large_url = gurl(&create_large_url());
        assert!(large_url.is_valid());
        assert_eq!(large_url.possibly_invalid_spec().len(), MAX_URL_CHARS + 1);
        let mut orig_config = ProxyConfig::new();
        orig_config.set_pac_url(large_url.clone());

        fixture.send_config(orig_config);

        let observed = fixture
            .observer
            .observed
            .borrow_mut()
            .take()
            .expect("observed");
        let observed_url = observed.value().pac_url();
        assert_eq!(&large_url, observed_url);
        assert_eq!(
            observed_url.possibly_invalid_spec().len(),
            MAX_URL_CHARS + 1
        );
    }

    /// The feature lookups of a test. The lookups of the rate limit feature
    /// are counted: in C++ a lookup is what activates its field trial.
    struct CountingFeatures {
        features: FeatureList,
        rate_limit_lookups: Cell<usize>,
    }

    impl FeatureStates for CountingFeatures {
        fn is_enabled(&self, feature: &Feature) -> bool {
            if *feature == RATE_LIMIT_PROXY_CONFIG_POLLS {
                self.rate_limit_lookups
                    .set(self.rate_limit_lookups.get() + 1);
            }
            self.features.is_enabled(feature)
        }

        fn param(&self, feature: &Feature, name: &str) -> Option<&str> {
            self.features.param(feature, name)
        }
    }

    /// Feature list with the rate limit set as given.
    fn rate_limit_feature_list(enabled: bool, interval: Option<&str>) -> FeatureList {
        let mut feature_list = FeatureList::default();
        feature_list.set_enabled(&RATE_LIMIT_PROXY_CONFIG_POLLS, enabled);
        if let Some(interval) = interval {
            feature_list.set_param(
                RATE_LIMIT_PROXY_CONFIG_POLLS_INTERVAL.feature,
                RATE_LIMIT_PROXY_CONFIG_POLLS_INTERVAL.name,
                interval,
            );
        }
        feature_list
    }

    /// With the rate limit disabled (the control arm), every `OnLazyPoll()`
    /// forwards a poll.
    #[test]
    fn on_lazy_poll_unthrottled_when_feature_disabled() {
        let mut fixture = Fixture::new(&rate_limit_feature_list(false, None));
        for _ in 0..5 {
            fixture.service().on_lazy_poll();
        }
        assert_eq!(fixture.flush_and_count_polls(), 5);
    }

    /// With the rate limit enabled, the first poll is forwarded, the burst
    /// within the cooldown is suppressed, and polling resumes after the interval.
    #[test]
    fn on_lazy_poll_rate_limited_when_feature_enabled() {
        let default_interval = TimeDelta::from_secs(1);
        let delta = TimeDelta::from_millis(1);
        let feature_list = rate_limit_feature_list(true, None);
        let mut fixture = Fixture::new(&feature_list);

        for _ in 0..50 {
            fixture.service().on_lazy_poll();
        }
        assert_eq!(fixture.flush_and_count_polls(), 1);

        // Just short of the interval, the suppression is still active.
        fixture.clock.advance(default_interval - delta);
        for _ in 0..50 {
            fixture.service().on_lazy_poll();
        }
        assert_eq!(fixture.flush_and_count_polls(), 0);

        // At the interval, the next poll goes through.
        fixture.clock.advance(delta);
        for _ in 0..10 {
            fixture.service().on_lazy_poll();
        }
        assert_eq!(fixture.flush_and_count_polls(), 1);
    }

    /// The `RateLimitProxyConfigPollsInterval` parameter replaces the default
    /// cooldown.
    #[test]
    fn on_lazy_poll_custom_interval_param() {
        let custom_interval = TimeDelta::from_secs(5);
        let delta = TimeDelta::from_millis(1);
        let feature_list = rate_limit_feature_list(true, Some("5s"));
        let mut fixture = Fixture::new(&feature_list);

        fixture.service().on_lazy_poll();
        assert_eq!(fixture.flush_and_count_polls(), 1);

        fixture.clock.advance(custom_interval - delta);
        fixture.service().on_lazy_poll();
        assert_eq!(fixture.flush_and_count_polls(), 0);

        fixture.clock.advance(delta);
        fixture.service().on_lazy_poll();
        assert_eq!(fixture.flush_and_count_polls(), 1);
    }

    /// Without a poller client the service does not look up the rate limit
    /// feature, so its field trial stays inactive. With a poller client the
    /// constructor looks it up once.
    #[test]
    fn non_polling_platform_does_not_activate_field_trial() {
        // The fixture is made before the test starts, with the default state.
        let mut fixture = Fixture::new(&FeatureList::default());
        let mut overrides = FeatureList::default();
        overrides.set_enabled(&RATE_LIMIT_PROXY_CONFIG_POLLS, true);
        let features = CountingFeatures {
            features: overrides,
            rate_limit_lookups: Cell::new(0),
        };
        assert_eq!(features.rate_limit_lookups.get(), 0);

        // Constructing without a poller client does not activate the trial.
        fixture.create_proxy_config_service(&features, false);
        fixture.service().on_lazy_poll();
        assert_eq!(features.rate_limit_lookups.get(), 0);

        // Constructing with a poller client activates it.
        fixture.create_proxy_config_service(&features, true);
        assert_eq!(features.rate_limit_lookups.get(), 1);
    }
}
