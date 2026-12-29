// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/network_error_logging/network_error_logging_service_unittest.cc`,
//! with the test doubles `MockPersistentNelStore` (from
//! `mock_persistent_nel_store.{h,cc}`) and `TestReportingService` (from
//! `net/reporting/reporting_test_util.{h,cc}`).
//!
//! Each test runs twice, once without a store and once with a
//! `MockPersistentNelStore`, as the C++ test is parametrized on that.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_base::token::UnguessableToken;
use chromium_base::value::{Dict, Value};
use net_base_s1::ip_address::IPAddress;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s2::net_error_list::{
    Error, ERR_CERT_NON_UNIQUE_NAME, ERR_CONNECTION_REFUSED, ERR_CONTENT_DECODING_FAILED,
    ERR_FILE_NO_SPACE, ERR_INVALID_HTTP_RESPONSE, ERR_NAME_NOT_RESOLVED,
    ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER, ERR_ZSTD_WINDOW_SIZE_TOO_BIG, OK,
};
use net_base_s3::features::PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_log_s1::net_log::NetLog;
use net_reporting_s1::reporting_service::ReportingService;
use net_reporting_s1::reporting_target_type::ReportingTargetType;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::network_error_logging_service::{
    create, NelPolicy, NelPolicyKey, NetworkErrorLoggingService, PersistentNelStore,
    RequestDetails, SignedExchangeReportDetails, CERT_URL_KEY, ELAPSED_TIME_KEY, INNER_URL_KEY,
    MAX_NESTED_REPORT_DEPTH, MAX_POLICIES, METHOD_KEY, OUTER_URL_KEY, PHASE_KEY, PROTOCOL_KEY,
    REFERRER_KEY, REPORT_TYPE, SAMPLING_FRACTION_KEY, SERVER_IP_KEY, SIGNED_EXCHANGE_BODY_KEY,
    SIGNED_EXCHANGE_PHASE_VALUE, STATUS_CODE_KEY, TYPE_KEY,
};

// ----------------------------------------------------------------------------
// Test doubles.
// ----------------------------------------------------------------------------

/// `MockPersistentNelStore::Command::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommandType {
    LoadNelPolicies,
    AddNelPolicy,
    UpdateNelPolicy,
    DeleteNelPolicy,
    #[default]
    Flush,
}

/// `MockPersistentNelStore::Command`. The callback of a load is kept by the
/// store, so that a command can be copied and compared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Command {
    pub ty: CommandType,
    /// The key of the policy, for the commands that have one. Opaque origins
    /// get a fresh nonce, so a default key would never compare equal.
    pub key: Option<NelPolicyKey>,
}

impl Command {
    /// `Command(Type)`, for a load or a flush.
    pub fn of(ty: CommandType) -> Self {
        Self { ty, key: None }
    }

    /// `Command(Type, policy)`, for an add, an update or a delete.
    pub fn with_policy(ty: CommandType, policy: &NelPolicy) -> Self {
        Self {
            ty,
            key: Some(policy.key.clone()),
        }
    }
}

#[derive(Default)]
struct MockState {
    command_list: Vec<Command>,
    prestored_policies: Vec<NelPolicy>,
    load_started: bool,
    policy_count: i32,
    queued_policy_count_delta: i32,
    load_callback: Option<Box<dyn FnOnce(Vec<NelPolicy>)>>,
}

/// `MockPersistentNelStore`. The store keeps its state in a `RefCell`, so that
/// it can be used while the service calls it.
#[derive(Default)]
pub struct MockPersistentNelStore {
    state: RefCell<MockState>,
}

impl MockPersistentNelStore {
    /// `SetPrestoredPolicies`.
    pub fn set_prestored_policies(&self, policies: Vec<NelPolicy>) {
        let mut state = self.state.borrow_mut();
        assert!(!state.load_started);
        assert_eq!(0, state.policy_count);
        state.policy_count += policies.len() as i32;
        state.prestored_policies = policies;
    }

    /// `FinishLoading`. Runs the load callback, with the prestored policies if
    /// the load succeeds, and with none if it fails. The callback runs with no
    /// borrow of the store held.
    pub fn finish_loading(&self, load_success: bool) {
        assert!(self.state.borrow().load_started);
        let mut index = 0;
        loop {
            let ty = {
                let state = self.state.borrow();
                match state.command_list.get(index) {
                    Some(command) => command.ty,
                    None => break,
                }
            };
            if ty == CommandType::LoadNelPolicies {
                // If LOAD_NEL_POLICIES has been initiated, it should be the first
                // operation.
                assert_eq!(0, index);
                let (callback, policies) = {
                    let mut state = self.state.borrow_mut();
                    let callback = state.load_callback.take();
                    let policies = if load_success {
                        std::mem::take(&mut state.prestored_policies)
                    } else {
                        Vec::new()
                    };
                    (callback, policies)
                };
                let callback = callback.expect("load callback is set");
                callback(policies);
            } else {
                // LOAD_NEL_POLICIES should not have been called twice.
                assert!(index == 0 || ty != CommandType::LoadNelPolicies);
            }
            index += 1;
        }
    }

    /// `VerifyCommands`.
    pub fn verify_commands(&self, expected_commands: &[Command]) -> bool {
        self.state.borrow().command_list == expected_commands
    }

    /// `GetAllCommands`.
    pub fn get_all_commands(&self) -> Vec<Command> {
        self.state.borrow().command_list.clone()
    }

    /// `StoredPoliciesCount`.
    pub fn stored_policies_count(&self) -> i32 {
        self.state.borrow().policy_count
    }
}

impl PersistentNelStore for MockPersistentNelStore {
    fn load_nel_policies(&self, loaded_callback: Box<dyn FnOnce(Vec<NelPolicy>)>) {
        let mut state = self.state.borrow_mut();
        assert!(!state.load_started);
        state
            .command_list
            .push(Command::of(CommandType::LoadNelPolicies));
        state.load_callback = Some(loaded_callback);
        state.load_started = true;
    }

    fn add_nel_policy(&self, policy: &NelPolicy) {
        let mut state = self.state.borrow_mut();
        assert!(state.load_started);
        state
            .command_list
            .push(Command::with_policy(CommandType::AddNelPolicy, policy));
        state.queued_policy_count_delta += 1;
    }

    fn update_nel_policy_access_time(&self, policy: &NelPolicy) {
        let mut state = self.state.borrow_mut();
        assert!(state.load_started);
        state
            .command_list
            .push(Command::with_policy(CommandType::UpdateNelPolicy, policy));
    }

    fn delete_nel_policy(&self, policy: &NelPolicy) {
        let mut state = self.state.borrow_mut();
        assert!(state.load_started);
        state
            .command_list
            .push(Command::with_policy(CommandType::DeleteNelPolicy, policy));
        state.queued_policy_count_delta -= 1;
    }

    fn flush(&self) {
        // Can be called before the load has started, if the service is destroyed
        // before getting a chance to load.
        let mut state = self.state.borrow_mut();
        state.command_list.push(Command::of(CommandType::Flush));
        let delta = state.queued_policy_count_delta;
        state.policy_count += delta;
        state.queued_policy_count_delta = 0;
    }
}

/// `TestReportingService::Report`.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub url: GURL,
    pub network_anonymization_key: NetworkAnonymizationKey,
    pub user_agent: String,
    pub group: String,
    pub r#type: String,
    pub body: Dict,
    pub depth: i32,
}

/// `TestReportingService`. The methods that the C++ double does not implement
/// are not reached by these tests, and they panic here as `NOTREACHED()` does.
#[derive(Default)]
pub struct TestReportingService {
    reports: Vec<Report>,
}

impl TestReportingService {
    /// `reports()`.
    pub fn reports(&self) -> &[Report] {
        &self.reports
    }
}

impl ReportingService for TestReportingService {
    type Policy = ();
    type Context = ();

    fn queue_report(
        &mut self,
        url: &GURL,
        _reporting_source: Option<UnguessableToken>,
        network_anonymization_key: &NetworkAnonymizationKey,
        user_agent: &str,
        group: &str,
        report_type: &str,
        body: Dict,
        depth: i32,
        _target_type: ReportingTargetType,
    ) {
        self.reports.push(Report {
            url: url.clone(),
            network_anonymization_key: network_anonymization_key.clone(),
            user_agent: user_agent.to_owned(),
            group: group.to_owned(),
            r#type: report_type.to_owned(),
            body,
            depth,
        });
    }

    fn process_report_to_header(
        &mut self,
        _origin: &Origin,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _header_value: &str,
    ) {
        unreachable!("NOTREACHED in the C++ test double");
    }

    fn set_document_reporting_endpoints(
        &mut self,
        _reporting_source: &UnguessableToken,
        _origin: &Origin,
        _isolation_info: &net_base_s4::isolation_info::IsolationInfo,
        _endpoints: std::collections::BTreeMap<String, String>,
    ) {
    }

    fn send_reports_and_remove_source(&mut self, _reporting_source: &UnguessableToken) {}

    fn send_reports_for_source(&mut self, _reporting_source: &UnguessableToken) {}

    fn remove_browsing_data(
        &mut self,
        _data_type_mask: u64,
        _origin_filter: Rc<dyn Fn(&Origin) -> bool>,
    ) {
        unreachable!("NOTREACHED in the C++ test double");
    }

    fn remove_all_browsing_data(&mut self, _data_type_mask: u64) {
        unreachable!("NOTREACHED in the C++ test double");
    }

    fn on_shutdown(&mut self) {}

    fn get_policy(&self) -> std::cell::Ref<'_, Self::Policy> {
        unreachable!("NOTREACHED in the C++ test double");
    }

    fn get_reports(&self) -> Vec<net_reporting_s1::reporting_report::ReportingReport> {
        unreachable!("NOTREACHED in the C++ test double");
    }

    fn get_v1_reporting_endpoints_by_origin(
        &self,
    ) -> std::collections::BTreeMap<
        Origin,
        Vec<net_reporting_s1::reporting_endpoint::ReportingEndpoint>,
    > {
        unreachable!("NOTREACHED in the C++ test double");
    }

    fn add_reporting_cache_observer(
        &mut self,
        _observer: Rc<dyn net_reporting_s1::reporting_cache_observer::ReportingCacheObserver>,
    ) {
        unreachable!("NOTREACHED in the C++ test double");
    }

    fn remove_reporting_cache_observer(
        &mut self,
        _observer: &Rc<dyn net_reporting_s1::reporting_cache_observer::ReportingCacheObserver>,
    ) {
        unreachable!("NOTREACHED in the C++ test double");
    }

    fn get_context_for_testing(&self) -> std::cell::Ref<'_, Self::Context> {
        unreachable!("NOTREACHED in the C++ test double");
    }
}

// ----------------------------------------------------------------------------
// Fixture.
// ----------------------------------------------------------------------------

/// `NetworkErrorLoggingServiceTest`. The fields are the `k...` constants of the
/// C++ fixture.
pub struct Fixture {
    pub feature_list: FeatureList,
    /// `store_`. Null when the test runs without a store.
    pub store: Option<Rc<MockPersistentNelStore>>,
    /// `reporting_service_`.
    pub reporting_service: Rc<RefCell<TestReportingService>>,
    /// `service_`.
    pub service: Box<dyn NetworkErrorLoggingService<Reporting = TestReportingService>>,
    pub histograms: Histograms,
    pub url: GURL,
    pub url_different_port: GURL,
    pub url_subdomain: GURL,
    pub url_different_host: GURL,
    pub url_etld: GURL,
    pub inner_url: GURL,
    pub cert_url: GURL,
    pub server_ip: IPAddress,
    pub other_server_ip: IPAddress,
    pub origin: Origin,
    pub origin_subdomain: Origin,
    pub origin_different_host: Origin,
    pub origin_etld: Origin,
    pub nak: NetworkAnonymizationKey,
    pub other_nak: NetworkAnonymizationKey,
    pub header: String,
    pub header_success_fraction0: String,
    pub header_success_fraction1: String,
    pub header_include_subdomains: String,
    pub header_include_subdomains_and_success: String,
    pub header_max_age0: String,
    pub header_too_long: String,
    pub header_too_deep: String,
    pub user_agent: String,
    pub group: String,
    pub r#type: String,
    pub referrer: GURL,
}

/// The origin of a URL, with the default URL functions.
pub fn origin_of(url: &GURL) -> Origin {
    Origin::create(&Url::default(), url)
}

/// The public suffixes of the tests. The C++ uses the global list.
const TEST_RULES: &[&str] = &["com", "uk", "co.uk", "net", "org"];

/// `NetworkAnonymizationKey::CreateSameSite(SchemefulSite(origin))`.
fn same_site_nak(origin: &Origin) -> NetworkAnonymizationKey {
    let site = SchemefulSite::from_origin(&Url::default(), &RuleList::new(TEST_RULES, &[]), origin);
    NetworkAnonymizationKey::create_same_site(site)
}

impl Fixture {
    /// The constructor. The store is used when `use_store` is true.
    pub fn new(use_store: bool) -> Self {
        let mut feature_list = FeatureList::default();
        feature_list.set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, true);

        let url = gurl("https://example.com/path");
        let origin = origin_of(&url);
        let url_different_host = gurl("https://somewhere-else.com/path");
        let origin_different_host = origin_of(&url_different_host);
        let nak = same_site_nak(&origin);
        let other_nak = same_site_nak(&origin_different_host);
        let url_etld = gurl("https://co.uk/foo.html");

        let store = use_store.then(|| Rc::new(MockPersistentNelStore::default()));
        let histograms = Histograms::default();
        let mut fixture = Self {
            feature_list,
            store,
            reporting_service: Rc::new(RefCell::new(TestReportingService::default())),
            service: Box::new(NoService),
            histograms,
            url: url.clone(),
            url_different_port: gurl("https://example.com:4433/path"),
            url_subdomain: gurl("https://subdomain.example.com/path"),
            url_different_host,
            url_etld: url_etld.clone(),
            inner_url: gurl("https://example.net/path"),
            cert_url: gurl("https://example.com/cert_path"),
            server_ip: IPAddress::from_ipv4(192, 168, 0, 1),
            other_server_ip: IPAddress::from_ipv4(192, 168, 0, 2),
            origin: origin.clone(),
            origin_subdomain: origin_of(&gurl("https://subdomain.example.com/path")),
            origin_different_host,
            origin_etld: origin_of(&url_etld),
            nak,
            other_nak,
            header: r#"{"report_to":"group","max_age":86400}"#.to_owned(),
            header_success_fraction0:
                r#"{"report_to":"group","max_age":86400,"success_fraction":0.0}"#.to_owned(),
            header_success_fraction1:
                r#"{"report_to":"group","max_age":86400,"success_fraction":1.0}"#.to_owned(),
            header_include_subdomains:
                r#"{"report_to":"group","max_age":86400,"include_subdomains":true}"#.to_owned(),
            header_include_subdomains_and_success:
                r#"{"report_to":"group","max_age":86400,"include_subdomains":true,"success_fraction":1.0}"#
                    .to_owned(),
            header_max_age0: r#"{"max_age":0}"#.to_owned(),
            header_too_long: format!(
                "{}{}{}",
                r#"{"report_to":"group","max_age":86400,"junk":""#,
                "a".repeat(32 * 1024),
                r#""}"#
            ),
            header_too_deep:
                r#"{"report_to":"group","max_age":86400,"junk":[[[[[[[[[[]]]]]]]]]]}"#.to_owned(),
            user_agent: "Mozilla/1.0".to_owned(),
            group: "group".to_owned(),
            r#type: REPORT_TYPE.to_owned(),
            referrer: gurl("https://referrer.com/"),
        };
        fixture.service = fixture.new_service();
        fixture.create_reporting_service();
        fixture
    }

    /// `Create(store_.get())`, with the same histograms and features.
    pub fn new_service(
        &self,
    ) -> Box<dyn NetworkErrorLoggingService<Reporting = TestReportingService>> {
        let store: Option<Rc<dyn PersistentNelStore>> = self
            .store
            .clone()
            .map(|store| store as Rc<dyn PersistentNelStore>);
        create::<TestReportingService>(
            store,
            Rc::new(RuleList::new(TEST_RULES, &[])),
            &self.feature_list,
            self.histograms.clone(),
        )
    }

    /// `CreateReportingService`.
    pub fn create_reporting_service(&mut self) {
        self.reporting_service = Rc::new(RefCell::new(TestReportingService::default()));
        self.service
            .set_reporting_service(self.reporting_service.clone());
    }

    /// `MakeRequestDetails` with the defaults of the C++ (method GET, status 0,
    /// and the server IP of the fixture).
    pub fn make_request_details(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
        url: &GURL,
        error_type: Error,
    ) -> RequestDetails {
        self.make_request_details_full(network_anonymization_key, url, error_type, "GET", 0, None)
    }

    /// `MakeRequestDetails` with every argument. A `None` server IP is the
    /// fixture's server IP.
    pub fn make_request_details_full(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
        url: &GURL,
        error_type: Error,
        method: &str,
        status_code: i32,
        server_ip: Option<IPAddress>,
    ) -> RequestDetails {
        let server_ip = server_ip.unwrap_or(self.server_ip);
        RequestDetails {
            network_anonymization_key: network_anonymization_key.clone(),
            uri: url.clone(),
            referrer: self.referrer.clone(),
            user_agent: self.user_agent.clone(),
            server_ip,
            other_server_ips: Vec::new(),
            protocol: String::new(),
            method: method.to_owned(),
            status_code,
            elapsed_time: TimeDelta::from_secs(1),
            r#type: error_type,
            reporting_upload_depth: 0,
        }
    }

    /// `MakeSignedExchangeReportDetails`.
    #[allow(clippy::too_many_arguments)]
    pub fn make_signed_exchange_report_details(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
        success: bool,
        report_type: &str,
        outer_url: &GURL,
        inner_url: &GURL,
        cert_url: &GURL,
        server_ip_address: &IPAddress,
    ) -> SignedExchangeReportDetails {
        SignedExchangeReportDetails {
            network_anonymization_key: network_anonymization_key.clone(),
            success,
            r#type: report_type.to_owned(),
            outer_url: outer_url.clone(),
            inner_url: inner_url.clone(),
            cert_url: cert_url.clone(),
            referrer: spec(&self.referrer),
            server_ip_address: *server_ip_address,
            protocol: "http/1.1".to_owned(),
            method: "GET".to_owned(),
            status_code: 200,
            elapsed_time: TimeDelta::from_millis(1234),
            user_agent: self.user_agent.clone(),
        }
    }

    /// `MakePolicy`. The fields that are not given are the defaults.
    pub fn make_policy(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
        origin: &Origin,
        expires: Time,
        last_used: Time,
    ) -> NelPolicy {
        NelPolicy {
            key: NelPolicyKey::new(network_anonymization_key.clone(), origin.clone()),
            expires,
            last_used,
            ..NelPolicy::default()
        }
    }

    /// `HasPolicy`: true if there is a policy for the key, even if it is expired.
    pub fn has_policy(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
        origin: &Origin,
    ) -> bool {
        self.service
            .get_policy_keys_for_testing()
            .contains(&NelPolicyKey::new(
                network_anonymization_key.clone(),
                origin.clone(),
            ))
    }

    /// `PolicyCount`.
    pub fn policy_count(&self) -> usize {
        self.service.get_policy_keys_for_testing().len()
    }

    /// `FinishLoading`: makes the rest of the test run synchronously.
    pub fn finish_loading(&self, load_success: bool) {
        if let Some(store) = &self.store {
            store.finish_loading(load_success);
        }
    }

    /// `reports()`, copied, so that no borrow of the reporting service is kept.
    pub fn reports(&self) -> Vec<Report> {
        self.reporting_service.borrow().reports().to_vec()
    }
}

/// A service that does nothing. It only stands in for `service_` before the
/// fixture has made the real one.
struct NoService;

impl NetworkErrorLoggingService for NoService {
    type Reporting = TestReportingService;

    fn on_header(
        &self,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _origin: &Origin,
        _received_ip_address: &IPAddress,
        _value: &str,
    ) {
    }

    fn on_request(&self, _details: RequestDetails) {}

    fn queue_signed_exchange_report(&self, _details: SignedExchangeReportDetails) {}

    fn remove_browsing_data(&self, _origin_filter: Rc<dyn Fn(&Origin) -> bool>) {}

    fn remove_all_browsing_data(&self) {}

    fn set_reporting_service(&self, _reporting_service: Rc<RefCell<TestReportingService>>) {}

    fn on_shutdown(&self) {}

    fn set_clock_for_testing(&self, _clock: Rc<dyn Clock>) {}
}

/// Runs `test` once without a store and once with a store, as the C++ test
/// parametrization does.
pub fn both(test: impl Fn(&mut Fixture)) {
    for use_store in [false, true] {
        let mut fixture = Fixture::new(use_store);
        test(&mut fixture);
    }
}

/// `EXPECT_THAT(body, IsSupersetOfValue(...))`: every expected key has the
/// expected value. Other keys are not checked.
pub fn expect_body_contains(body: &Dict, expected: &[(&str, Value)]) {
    for (key, value) in expected {
        assert_eq!(body.get(*key), Some(value), "body key {key}");
    }
}

/// The C++ `kReferrerKey` etc. have the same values as the names here.
pub fn spec(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

// ----------------------------------------------------------------------------
// Tests.
// ----------------------------------------------------------------------------

#[test]
fn create_service() {
    both(|f| {
        // Service is created by default in the test fixture.
        let _ = &f.service;
    });
}

#[test]
fn no_reporting_service() {
    both(|f| {
        f.service = f.new_service();
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // Should not crash.
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
    });
}

#[test]
fn no_policy() {
    both(|f| {
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        assert!(f.reports().is_empty());
    });
}

#[test]
fn policy_key_matches_nak_and_origin() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);

        // Wrong NAK and origin.
        f.service.on_request(f.make_request_details(
            &f.other_nak,
            &f.url_different_host,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());

        // Wrong NAK.
        f.service
            .on_request(f.make_request_details(&f.other_nak, &f.url, ERR_CONNECTION_REFUSED));
        assert!(f.reports().is_empty());

        // Wrong origin.
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_different_host,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());

        // Correct key.
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.user_agent, reports[0].user_agent);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
    });
}

#[test]
fn policy_key_matches_nak_and_origin_include_subdomains() {
    both(|f| {
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            &f.header_include_subdomains,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);

        // Wrong NAK and origin.
        f.service.on_request(f.make_request_details(
            &f.other_nak,
            &f.url_different_host,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());

        // Wrong NAK (same origin).
        f.service
            .on_request(f.make_request_details(&f.other_nak, &f.url, ERR_CONNECTION_REFUSED));
        assert!(f.reports().is_empty());

        // Wrong NAK (subdomain).
        f.service.on_request(f.make_request_details(
            &f.other_nak,
            &f.url_subdomain,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());

        // Wrong origin.
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_different_host,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());

        // Correct key, successful request (same origin).
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, OK));
        assert!(f.reports().is_empty());

        // Correct key, non-DNS error (same origin).
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.user_agent, reports[0].user_agent);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);

        // Correct key, successful request (subdomain).
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url_subdomain, OK));
        assert_eq!(1, f.reports().len());

        // Correct key, non-DNS error (subdomain).
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_subdomain,
            ERR_CONNECTION_REFUSED,
        ));
        assert_eq!(1, f.reports().len());

        // Correct key, DNS error (subdomain).
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_subdomain,
            ERR_NAME_NOT_RESOLVED,
        ));
        let reports = f.reports();
        assert_eq!(2, reports.len());
        assert_eq!(f.url_subdomain.get_with_empty_path(), reports[1].url);
        assert_eq!(f.nak, reports[1].network_anonymization_key);
        assert_eq!(f.user_agent, reports[1].user_agent);
        assert_eq!(f.group, reports[1].group);
        assert_eq!(f.r#type, reports[1].r#type);
    });
}

#[test]
fn policy_key_matches_nak_and_origin_include_subdomains_and_success() {
    both(|f| {
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            &f.header_include_subdomains_and_success,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);

        // Wrong NAK and origin.
        f.service.on_request(f.make_request_details(
            &f.other_nak,
            &f.url_different_host,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());

        // Wrong NAK (same origin).
        f.service
            .on_request(f.make_request_details(&f.other_nak, &f.url, ERR_CONNECTION_REFUSED));
        assert!(f.reports().is_empty());

        // Wrong NAK (subdomain).
        f.service.on_request(f.make_request_details(
            &f.other_nak,
            &f.url_subdomain,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());

        // Wrong origin.
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_different_host,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());

        // Correct key, successful request (same origin).
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, OK));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.user_agent, reports[0].user_agent);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);

        // Correct key, non-DNS error (same origin).
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        let reports = f.reports();
        assert_eq!(2, reports.len());
        assert_eq!(f.url, reports[1].url);
        assert_eq!(f.nak, reports[1].network_anonymization_key);
        assert_eq!(f.user_agent, reports[1].user_agent);
        assert_eq!(f.group, reports[1].group);
        assert_eq!(f.r#type, reports[1].r#type);

        // Correct key (subdomain).
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_subdomain,
            ERR_NAME_NOT_RESOLVED,
        ));
        let reports = f.reports();
        assert_eq!(3, reports.len());
        assert_eq!(f.url_subdomain.get_with_empty_path(), reports[2].url);
        assert_eq!(f.nak, reports[2].network_anonymization_key);
        assert_eq!(f.user_agent, reports[2].user_agent);
        assert_eq!(f.group, reports[2].group);
        assert_eq!(f.r#type, reports[2].r#type);

        // Correct key, successful request (subdomain).
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url_subdomain, OK));
        assert_eq!(3, f.reports().len());

        // Correct key, successful request on mismatched IP (subdomain).
        f.service.on_request(f.make_request_details_full(
            &f.nak,
            &f.url_subdomain,
            OK,
            "GET",
            200,
            Some(f.other_server_ip),
        ));
        assert_eq!(3, f.reports().len());
    });
}

#[test]
fn network_anonymization_key_disabled() {
    both(|f| {
        f.feature_list
            .set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, false);
        // Need to re-create the service, since it caches the feature value on
        // creation.
        f.service = f.new_service();
        f.create_reporting_service();

        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);

        // Wrong NAK, but a report should be generated anyways.
        f.service
            .on_request(f.make_request_details(&f.other_nak, &f.url, ERR_CONNECTION_REFUSED));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(
            NetworkAnonymizationKey::default(),
            reports[0].network_anonymization_key
        );
        assert_eq!(f.user_agent, reports[0].user_agent);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
    });
}

#[test]
fn json_too_long() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_too_long);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn json_too_deep() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_too_deep);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn include_subdomains_etld_rejected() {
    both(|f| {
        f.service.on_header(
            &f.nak,
            &f.origin_etld,
            &f.server_ip,
            &f.header_include_subdomains,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        assert_eq!(0, f.policy_count());
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url_etld, ERR_CONNECTION_REFUSED));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn non_include_subdomains_etld_accepted() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin_etld, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        assert_eq!(1, f.policy_count());
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url_etld, ERR_CONNECTION_REFUSED));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url_etld, reports[0].url);
    });
}

#[test]
fn success_report_queued() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, OK));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.user_agent, reports[0].user_agent);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("")),
                (METHOD_KEY, Value::from("GET")),
                (STATUS_CODE_KEY, Value::from(0)),
                (ELAPSED_TIME_KEY, Value::from(1000)),
                (PHASE_KEY, Value::from("application")),
                (TYPE_KEY, Value::from("ok")),
            ],
        );
    });
}

#[test]
fn failure_report_queued() {
    both(|f| {
        let header_failure_fraction1 =
            r#"{"report_to":"group","max_age":86400,"failure_fraction":1.0}"#;
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, header_failure_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.user_agent, reports[0].user_agent);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("")),
                (METHOD_KEY, Value::from("GET")),
                (STATUS_CODE_KEY, Value::from(0)),
                (ELAPSED_TIME_KEY, Value::from(1000)),
                (PHASE_KEY, Value::from("connection")),
                (TYPE_KEY, Value::from("tcp.refused")),
            ],
        );
    });
}

#[test]
fn content_encoding_failure_report_queued() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        f.finish_loading(true);
        for error_type in [
            ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER,
            ERR_CONTENT_DECODING_FAILED,
            ERR_ZSTD_WINDOW_SIZE_TOO_BIG,
        ] {
            let report_index = f.reports().len();
            f.service.on_request(
                f.make_request_details_full(&f.nak, &f.url, error_type, "GET", 200, None),
            );
            let reports = f.reports();
            assert_eq!(report_index + 1, reports.len(), "error {error_type}");
            expect_body_contains(
                &reports[report_index].body,
                &[
                    (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                    (STATUS_CODE_KEY, Value::from(200)),
                    (PHASE_KEY, Value::from("application")),
                    (
                        TYPE_KEY,
                        Value::from("http.response.invalid.content_encoding"),
                    ),
                ],
            );
        }
    });
}

#[test]
fn unknown_failure_report_queued() {
    both(|f| {
        let header_failure_fraction1 =
            r#"{"report_to":"group","max_age":86400,"failure_fraction":1.0}"#;
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, header_failure_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // This error code happens to not be mapped to a NEL report `type` field
        // value.
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_FILE_NO_SPACE));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        expect_body_contains(
            &reports[0].body,
            &[
                (PHASE_KEY, Value::from("application")),
                (TYPE_KEY, Value::from("unknown")),
            ],
        );
    });
}

#[test]
fn unknown_cert_failure_report_queued() {
    both(|f| {
        let header_failure_fraction1 =
            r#"{"report_to":"group","max_age":86400,"failure_fraction":1.0}"#;
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, header_failure_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // This error code happens to not be mapped to a NEL report `type` field
        // value. Because it's a certificate error, we'll set the `phase` to be
        // `connection`.
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CERT_NON_UNIQUE_NAME));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        expect_body_contains(
            &reports[0].body,
            &[
                (PHASE_KEY, Value::from("connection")),
                (TYPE_KEY, Value::from("unknown")),
            ],
        );
    });
}

#[test]
fn http_error_report_queued() {
    both(|f| {
        let header_failure_fraction1 =
            r#"{"report_to":"group","max_age":86400,"failure_fraction":1.0}"#;
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, header_failure_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_request(f.make_request_details_full(&f.nak, &f.url, OK, "GET", 504, None));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.user_agent, reports[0].user_agent);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("")),
                (METHOD_KEY, Value::from("GET")),
                (STATUS_CODE_KEY, Value::from(504)),
                (ELAPSED_TIME_KEY, Value::from(1000)),
                (PHASE_KEY, Value::from("application")),
                (TYPE_KEY, Value::from("http.error")),
            ],
        );
    });
}

#[test]
fn success_report_downgraded() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service.on_request(f.make_request_details_full(
            &f.nak,
            &f.url,
            OK,
            "GET",
            200,
            Some(f.other_server_ip),
        ));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.other_server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("")),
                (METHOD_KEY, Value::from("GET")),
                (STATUS_CODE_KEY, Value::from(0)),
                (ELAPSED_TIME_KEY, Value::from(0)),
                (PHASE_KEY, Value::from("dns")),
                (TYPE_KEY, Value::from("dns.address_changed")),
            ],
        );
    });
}

#[test]
fn failure_report_downgraded() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service.on_request(f.make_request_details_full(
            &f.nak,
            &f.url,
            ERR_CONNECTION_REFUSED,
            "GET",
            200,
            Some(f.other_server_ip),
        ));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.other_server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("")),
                (METHOD_KEY, Value::from("GET")),
                (STATUS_CODE_KEY, Value::from(0)),
                (ELAPSED_TIME_KEY, Value::from(0)),
                (PHASE_KEY, Value::from("dns")),
                (TYPE_KEY, Value::from("dns.address_changed")),
            ],
        );
    });
}

#[test]
fn failure_report_downgraded_other_server_ip() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // `server_ip` matches the policy's address, but the request also contacted
        // a different address. The report should still be downgraded.
        let mut details = f.make_request_details_full(
            &f.nak,
            &f.url,
            ERR_CONNECTION_REFUSED,
            "GET",
            0,
            Some(f.server_ip),
        );
        details.other_server_ips = vec![f.other_server_ip];
        f.service.on_request(details);
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("")),
                (METHOD_KEY, Value::from("GET")),
                (STATUS_CODE_KEY, Value::from(0)),
                (ELAPSED_TIME_KEY, Value::from(0)),
                (PHASE_KEY, Value::from("dns")),
                (TYPE_KEY, Value::from("dns.address_changed")),
            ],
        );
    });
}

#[test]
fn failure_report_not_downgraded_same_other_server_ip() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // `server_ip` matches the policy's address, and the only other contacted
        // address is the same. The report should not be downgraded.
        let mut details = f.make_request_details_full(
            &f.nak,
            &f.url,
            ERR_CONNECTION_REFUSED,
            "GET",
            0,
            Some(f.server_ip),
        );
        details.other_server_ips = vec![f.server_ip];
        f.service.on_request(details);
        let reports = f.reports();
        assert_eq!(1, reports.len());
        expect_body_contains(
            &reports[0].body,
            &[
                (STATUS_CODE_KEY, Value::from(0)),
                (ELAPSED_TIME_KEY, Value::from(1000)),
                (PHASE_KEY, Value::from("connection")),
                (TYPE_KEY, Value::from("tcp.refused")),
            ],
        );
    });
}

#[test]
fn http_error_report_downgraded() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service.on_request(f.make_request_details_full(
            &f.nak,
            &f.url,
            OK,
            "GET",
            504,
            Some(f.other_server_ip),
        ));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.other_server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("")),
                (METHOD_KEY, Value::from("GET")),
                (STATUS_CODE_KEY, Value::from(0)),
                (ELAPSED_TIME_KEY, Value::from(0)),
                (PHASE_KEY, Value::from("dns")),
                (TYPE_KEY, Value::from("dns.address_changed")),
            ],
        );
    });
}

#[test]
fn dns_failure_report_not_downgraded() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service.on_request(f.make_request_details_full(
            &f.nak,
            &f.url,
            ERR_NAME_NOT_RESOLVED,
            "GET",
            0,
            Some(f.other_server_ip),
        ));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.other_server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("")),
                (METHOD_KEY, Value::from("GET")),
                (STATUS_CODE_KEY, Value::from(0)),
                (ELAPSED_TIME_KEY, Value::from(1000)),
                (PHASE_KEY, Value::from("dns")),
                (TYPE_KEY, Value::from("dns.name_not_resolved")),
            ],
        );
    });
}

#[test]
fn success_post_report_queued() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_request(f.make_request_details_full(&f.nak, &f.url, OK, "POST", 0, None));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("")),
                (METHOD_KEY, Value::from("POST")),
                (PHASE_KEY, Value::from("application")),
                (TYPE_KEY, Value::from("ok")),
            ],
        );
    });
}

#[test]
fn max_age0() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        assert_eq!(1, f.policy_count());
        // Max_age of 0 removes the policy.
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_max_age0);
        assert_eq!(0, f.policy_count());
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn success_fraction0() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction0);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // Each network error has a 0% chance of being reported.  Fire off several and
        // verify that no reports are produced.
        const REPORT_COUNT: usize = 100;
        for _ in 0..REPORT_COUNT {
            f.service
                .on_request(f.make_request_details(&f.nak, &f.url, OK));
        }
        assert!(f.reports().is_empty());
    });
}

#[test]
fn success_fraction_half() {
    both(|f| {
        // Include a different value for failure_fraction to ensure that we copy the
        // right value into sampling_fraction.
        let header_success_fraction_half = r#"{"report_to":"group","max_age":86400,"success_fraction":0.5,"failure_fraction":0.25}"#;
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            header_success_fraction_half,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // Each network error has a 50% chance of being reported.  Fire off several
        // and verify that some requests were reported and some weren't.  (We can't
        // verify exact counts because each decision is made randomly.)
        const REPORT_COUNT: usize = 100;
        for _ in 0..REPORT_COUNT {
            f.service
                .on_request(f.make_request_details(&f.nak, &f.url, OK));
        }
        // If our random selection logic is correct, there is a 2^-100 chance that
        // every single report above was skipped.  If this check fails, it's much more
        // likely that our code is wrong.
        let reports = f.reports();
        assert!(!reports.is_empty());
        // There's also a 2^-100 chance that every single report was logged.  Same as
        // above, that's much more likely to be a code error.
        assert!(REPORT_COUNT > reports.len());
        for report in &reports {
            // Our header includes a different value for failure_fraction, so that this
            // check verifies that we copy the correct fraction into sampling_fraction.
            expect_body_contains(&report.body, &[(SAMPLING_FRACTION_KEY, Value::from(0.5))]);
        }
    });
}

#[test]
fn failure_fraction0() {
    both(|f| {
        let header_failure_fraction0 =
            r#"{"report_to":"group","max_age":86400,"failure_fraction":0.0}"#;
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, header_failure_fraction0);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // Each network error has a 0% chance of being reported.  Fire off several and
        // verify that no reports are produced.
        const REPORT_COUNT: usize = 100;
        for _ in 0..REPORT_COUNT {
            f.service
                .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        }
        assert!(f.reports().is_empty());
    });
}

#[test]
fn failure_fraction_half() {
    both(|f| {
        // Include a different value for success_fraction to ensure that we copy the
        // right value into sampling_fraction.
        let header_failure_fraction_half = r#"{"report_to":"group","max_age":86400,"failure_fraction":0.5,"success_fraction":0.25}"#;
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            header_failure_fraction_half,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // Each network error has a 50% chance of being reported.  Fire off several
        // and verify that some requests were reported and some weren't.  (We can't
        // verify exact counts because each decision is made randomly.)
        const REPORT_COUNT: usize = 100;
        for _ in 0..REPORT_COUNT {
            f.service
                .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        }
        // If our random selection logic is correct, there is a 2^-100 chance that
        // every single report above was skipped.  If this check fails, it's much more
        // likely that our code is wrong.
        let reports = f.reports();
        assert!(!reports.is_empty());
        // There's also a 2^-100 chance that every single report was logged.  Same as
        // above, that's much more likely to be a code error.
        assert!(REPORT_COUNT > reports.len());
        for report in &reports {
            expect_body_contains(&report.body, &[(SAMPLING_FRACTION_KEY, Value::from(0.5))]);
        }
    });
}

#[test]
fn exclude_subdomains_doesnt_match_different_port() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_different_port,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn exclude_subdomains_doesnt_match_subdomain() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_subdomain,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn include_subdomains_matches_different_port() {
    both(|f| {
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            &f.header_include_subdomains,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_different_port,
            ERR_NAME_NOT_RESOLVED,
        ));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url_different_port.get_with_empty_path(), reports[0].url);
    });
}

#[test]
fn include_subdomains_matches_subdomain() {
    both(|f| {
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            &f.header_include_subdomains,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        let url_subdomain_with_query = gurl("https://subdomain.example.com/path?query");
        f.service.on_request(f.make_request_details(
            &f.nak,
            &url_subdomain_with_query,
            ERR_NAME_NOT_RESOLVED,
        ));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(
            url_subdomain_with_query.get_with_empty_path(),
            reports[0].url
        );

        // Credentials and fragments are also stripped for mismatching subdomain
        // reports.
        let url_subdomain_with_credentials =
            gurl("https://user:pass@subdomain.example.com/path?query#ref");
        f.service.on_request(f.make_request_details(
            &f.nak,
            &url_subdomain_with_credentials,
            ERR_NAME_NOT_RESOLVED,
        ));
        let reports = f.reports();
        assert_eq!(2, reports.len());
        assert_eq!(gurl("https://subdomain.example.com/"), reports[1].url);

        // Same-origin DNS failure under an include_subdomains policy retains the
        // path and query.
        let url_same_origin_with_query = gurl("https://example.com/path?query");
        f.service.on_request(f.make_request_details(
            &f.nak,
            &url_same_origin_with_query,
            ERR_NAME_NOT_RESOLVED,
        ));
        let reports = f.reports();
        assert_eq!(3, reports.len());
        assert_eq!(url_same_origin_with_query, reports[2].url);
    });
}

#[test]
fn include_subdomains_doesnt_match_superdomain() {
    both(|f| {
        f.service.on_header(
            &f.nak,
            &f.origin_subdomain,
            &f.server_ip,
            &f.header_include_subdomains,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_NAME_NOT_RESOLVED));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn include_subdomains_doesnt_report_connection_error() {
    both(|f| {
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            &f.header_include_subdomains,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_subdomain,
            ERR_CONNECTION_REFUSED,
        ));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn include_subdomains_doesnt_report_application_error() {
    both(|f| {
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            &f.header_include_subdomains,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_subdomain,
            ERR_INVALID_HTTP_RESPONSE,
        ));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn include_subdomains_doesnt_report_success() {
    both(|f| {
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            &f.header_include_subdomains,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url_subdomain, OK));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn include_subdomains_reports_same_origin_success() {
    both(|f| {
        let header_include_subdomains_success1 = r#"{"report_to":"group","max_age":86400,"include_subdomains":true,"success_fraction":1.0}"#;
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            header_include_subdomains_success1,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, OK));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
    });
}

#[test]
fn remove_all_browsing_data() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        assert_eq!(1, f.policy_count());
        assert!(f.has_policy(&f.nak, &f.origin));
        f.service.remove_all_browsing_data();
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        assert_eq!(0, f.policy_count());
        assert!(!f.has_policy(&f.nak, &f.origin));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn remove_some_browsing_data() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_header(&f.nak, &f.origin_different_host, &f.server_ip, &f.header);
        assert_eq!(2, f.policy_count());
        // Remove policy for kOrigin_ but not kOriginDifferentHost_
        f.service
            .remove_browsing_data(Rc::new(|origin: &Origin| origin.host() == b"example.com"));
        assert_eq!(1, f.policy_count());
        assert!(f.has_policy(&f.nak, &f.origin_different_host));
        assert!(!f.has_policy(&f.nak, &f.origin));
        f.service
            .on_request(f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED));
        assert!(f.reports().is_empty());
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.url_different_host,
            ERR_CONNECTION_REFUSED,
        ));
        assert_eq!(1, f.reports().len());
    });
}

#[test]
fn nested() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        let mut details = f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED);
        details.reporting_upload_depth = MAX_NESTED_REPORT_DEPTH;
        f.service.on_request(details);
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(MAX_NESTED_REPORT_DEPTH, reports[0].depth);
    });
}

#[test]
fn nested_too_deep() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        let mut details = f.make_request_details(&f.nak, &f.url, ERR_CONNECTION_REFUSED);
        details.reporting_upload_depth = MAX_NESTED_REPORT_DEPTH + 1;
        f.service.on_request(details);
        assert!(f.reports().is_empty());
    });
}

#[test]
fn status_as_value() {
    both(|f| {
        // The expiration times will be bogus, but we need a reproducible value for
        // this test. The C++ test mocks both clocks so that the serialized expiry is
        // the max_age in milliseconds. Here `NetLog::TimeToString` reads the real
        // clocks, so the expiry is compared within a tolerance.
        let clock = TestClock::default();
        clock.set_now(Time::default());
        f.service.set_clock_for_testing(Rc::new(clock.clone()));

        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .on_header(&f.nak, &f.origin_different_host, &f.server_ip, &f.header);
        f.service.on_header(
            &f.other_nak,
            &f.origin_subdomain,
            &f.server_ip,
            &f.header_include_subdomains,
        );
        let header_wrong_types = r#"{"report_to":"group","max_age":86400,"include_subdomains":"true","success_fraction": "1.0","failure_fraction": "0.0"}"#;
        f.service.on_header(
            &f.nak,
            &origin_of(&gurl("https://invalid-types.example.com")),
            &f.server_ip,
            header_wrong_types,
        );

        let actual = f.service.status_as_value();
        let expires_ms = NetLog::time_to_string(Time::default() + TimeDelta::from_secs(86400));
        let expires_ms: i64 = expires_ms.parse().expect("expiry is a number");

        let policy = |nak_debug: &str, origin: &str, include: bool, success: f64, failure: f64| {
            let mut dict = Dict::new();
            dict.insert("NetworkAnonymizationKey".to_owned(), Value::from(nak_debug));
            dict.insert("origin".to_owned(), Value::from(origin));
            dict.insert("includeSubdomains".to_owned(), Value::from(include));
            dict.insert("reportTo".to_owned(), Value::from("group"));
            dict.insert("successFraction".to_owned(), Value::from(success));
            dict.insert("failureFraction".to_owned(), Value::from(failure));
            dict
        };
        let expected = [
            policy(
                "https://example.com same_site",
                "https://example.com",
                false,
                1.0,
                1.0,
            ),
            policy(
                "https://example.com same_site",
                "https://invalid-types.example.com",
                false,
                0.0,
                1.0,
            ),
            policy(
                "https://example.com same_site",
                "https://somewhere-else.com",
                false,
                0.0,
                1.0,
            ),
            policy(
                "https://somewhere-else.com same_site",
                "https://subdomain.example.com",
                true,
                0.0,
                1.0,
            ),
        ];

        let Value::Dict(top) = &actual else {
            panic!("status is not a dictionary: {actual:?}");
        };
        assert_eq!(1, top.len());
        let Some(Value::List(list)) = top.get("originPolicies") else {
            panic!("no originPolicies list: {actual:?}");
        };
        assert_eq!(expected.len(), list.len());
        for (value, mut expected_dict) in list.iter().zip(expected) {
            let Value::Dict(actual_dict) = value else {
                panic!("policy is not a dictionary: {value:?}");
            };
            let mut actual_dict = actual_dict.clone();
            let Some(Value::String(expires)) = actual_dict.remove("expires") else {
                panic!("policy has no expiry string: {value:?}");
            };
            let expires: i64 = expires.parse().expect("expiry is a number");
            assert!(
                (expires - expires_ms).abs() < 1000,
                "expiry {expires} vs {expires_ms}"
            );
            expected_dict.insert("expires".to_owned(), Value::Null);
            expected_dict.remove("expires");
            assert_eq!(expected_dict, actual_dict);
        }
    });
}

#[test]
fn invalid_header_data() {
    both(|f| {
        f.service.on_header(&f.nak, &f.origin, &f.server_ip, "0");
    });
}

#[test]
fn no_reporting_service_signed_exchange() {
    both(|f| {
        f.service = f.new_service();
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // Should not crash.
        f.service
            .queue_signed_exchange_report(f.make_signed_exchange_report_details(
                &f.nak,
                false,
                "sxg.failed",
                &f.url,
                &f.inner_url,
                &f.cert_url,
                &f.server_ip,
            ));
    });
}

#[test]
fn no_policy_for_origin_signed_exchange() {
    both(|f| {
        f.service
            .queue_signed_exchange_report(f.make_signed_exchange_report_details(
                &f.nak,
                false,
                "sxg.failed",
                &f.url,
                &f.inner_url,
                &f.cert_url,
                &f.server_ip,
            ));
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        assert!(f.reports().is_empty());
    });
}

#[test]
fn success_fraction0_signed_exchange() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction0);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        // Each network error has a 0% chance of being reported.  Fire off several and
        // verify that no reports are produced.
        const REPORT_COUNT: usize = 100;
        for _ in 0..REPORT_COUNT {
            f.service
                .queue_signed_exchange_report(f.make_signed_exchange_report_details(
                    &f.nak,
                    true,
                    "ok",
                    &f.url,
                    &f.inner_url,
                    &f.cert_url,
                    &f.server_ip,
                ));
        }
        assert!(f.reports().is_empty());
    });
}

#[test]
fn success_report_queued_signed_exchange() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .queue_signed_exchange_report(f.make_signed_exchange_report_details(
                &f.nak,
                true,
                "ok",
                &f.url,
                &f.inner_url,
                &f.cert_url,
                &f.server_ip,
            ));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("http/1.1")),
                (METHOD_KEY, Value::from("GET")),
                (STATUS_CODE_KEY, Value::from(200)),
                (ELAPSED_TIME_KEY, Value::from(1234)),
                (PHASE_KEY, Value::from(SIGNED_EXCHANGE_PHASE_VALUE)),
                (TYPE_KEY, Value::from("ok")),
                (
                    SIGNED_EXCHANGE_BODY_KEY,
                    Value::from(sxg_body(
                        &spec(&f.url),
                        Some(spec(&f.inner_url)),
                        Some(spec(&f.cert_url)),
                    )),
                ),
            ],
        );
    });
}

/// The `sxg` dictionary that the report body holds: the outer URL, the inner
/// URL when it is valid, and the list with the certificate URL when it is valid.
fn sxg_body(outer: &str, inner: Option<String>, cert: Option<String>) -> Dict {
    let mut dict = Dict::new();
    dict.insert(OUTER_URL_KEY.to_owned(), Value::from(outer));
    if let Some(inner) = inner {
        dict.insert(INNER_URL_KEY.to_owned(), Value::from(inner));
    }
    let cert_list: Vec<Value> = cert.into_iter().map(Value::from).collect();
    dict.insert(CERT_URL_KEY.to_owned(), Value::from(cert_list));
    dict
}

#[test]
fn failure_report_queued_signed_exchange() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .queue_signed_exchange_report(f.make_signed_exchange_report_details(
                &f.nak,
                false,
                "sxg.failed",
                &f.url,
                &f.inner_url,
                &f.cert_url,
                &f.server_ip,
            ));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(f.nak, reports[0].network_anonymization_key);
        assert_eq!(0, reports[0].depth);
        expect_body_contains(
            &reports[0].body,
            &[
                (REFERRER_KEY, Value::from(spec(&f.referrer))),
                (SAMPLING_FRACTION_KEY, Value::from(1.0)),
                (SERVER_IP_KEY, Value::from(f.server_ip.to_string())),
                (PROTOCOL_KEY, Value::from("http/1.1")),
                (METHOD_KEY, Value::from("GET")),
                (STATUS_CODE_KEY, Value::from(200)),
                (ELAPSED_TIME_KEY, Value::from(1234)),
                (PHASE_KEY, Value::from(SIGNED_EXCHANGE_PHASE_VALUE)),
                (TYPE_KEY, Value::from("sxg.failed")),
                (
                    SIGNED_EXCHANGE_BODY_KEY,
                    Value::from(sxg_body(
                        &spec(&f.url),
                        Some(spec(&f.inner_url)),
                        Some(spec(&f.cert_url)),
                    )),
                ),
            ],
        );
    });
}

#[test]
fn signed_exchange_fragment_and_credentials_stripped_from_report_body() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        let outer_url = gurl("https://example.com/path#fragment");
        let inner_url = gurl("https://user:pass@example.net/path#fragment");
        let cert_url = gurl("https://example.com/cert_path#fragment");
        f.service
            .queue_signed_exchange_report(f.make_signed_exchange_report_details(
                &f.nak,
                false,
                "sxg.failed",
                &outer_url,
                &inner_url,
                &cert_url,
                &f.server_ip,
            ));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        expect_body_contains(
            &reports[0].body,
            &[(
                SIGNED_EXCHANGE_BODY_KEY,
                Value::from(sxg_body(
                    &spec(&f.url),
                    Some(spec(&f.inner_url)),
                    Some(spec(&f.cert_url)),
                )),
            )],
        );
    });
}

#[test]
fn signed_exchange_network_anonymization_key_disabled() {
    both(|f| {
        f.feature_list
            .set_enabled(&PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY, false);
        // Need to re-create the service, since it caches the feature value on
        // creation.
        f.service = f.new_service();
        f.create_reporting_service();

        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header_success_fraction1);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);

        // Wrong NAK, but a report should be generated anyways.
        f.service
            .queue_signed_exchange_report(f.make_signed_exchange_report_details(
                &f.other_nak,
                true,
                "ok",
                &f.url,
                &f.inner_url,
                &f.cert_url,
                &f.server_ip,
            ));
        let reports = f.reports();
        assert_eq!(1, reports.len());
        assert_eq!(f.url, reports[0].url);
        assert_eq!(
            NetworkAnonymizationKey::default(),
            reports[0].network_anonymization_key
        );
        assert_eq!(f.user_agent, reports[0].user_agent);
        assert_eq!(f.group, reports[0].group);
        assert_eq!(f.r#type, reports[0].r#type);
        assert_eq!(0, reports[0].depth);
    });
}

#[test]
fn mismatching_subdomain_signed_exchange() {
    both(|f| {
        f.service.on_header(
            &f.nak,
            &f.origin,
            &f.server_ip,
            &f.header_include_subdomains,
        );
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .queue_signed_exchange_report(f.make_signed_exchange_report_details(
                &f.nak,
                false,
                "sxg.failed",
                &f.url_subdomain,
                &f.inner_url,
                &f.cert_url,
                &f.server_ip,
            ));
        assert!(f.reports().is_empty());
    });
}

#[test]
fn mismatching_ip_address_signed_exchange() {
    both(|f| {
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        f.service
            .queue_signed_exchange_report(f.make_signed_exchange_report_details(
                &f.nak,
                false,
                "sxg.failed",
                &f.url,
                &f.inner_url,
                &f.cert_url,
                &f.other_server_ip,
            ));
        assert!(f.reports().is_empty());
    });
}

/// `MakeOrigin(index)`: `https://example<index / 2>.com/`.
fn make_origin(index: usize) -> Origin {
    origin_of(&gurl(&format!("https://example{}.com/", index / 2)))
}

/// `MakeNetworkAnonymizationKey(index)`: the same-site key of
/// `https://example<(index + 1) / 2>.com/`.
fn make_network_anonymization_key(index: usize) -> NetworkAnonymizationKey {
    same_site_nak(&origin_of(&gurl(&format!(
        "https://example{}.com/",
        index.div_ceil(2)
    ))))
}

/// The policy key of the store commands, which compare by key only.
fn policy_of(f: &Fixture, nak: &NetworkAnonymizationKey, origin: &Origin) -> NelPolicy {
    f.make_policy(nak, origin, Time::default(), Time::default())
}

#[test]
#[allow(clippy::mutable_key_type)]
fn evict_all_expired_policies_first() {
    both(|f| {
        let clock = TestClock::default();
        f.service.set_clock_for_testing(Rc::new(clock.clone()));
        // Add 100 policies then make them expired.
        for i in 0..100 {
            f.service.on_header(
                &make_network_anonymization_key(i),
                &make_origin(i),
                &f.server_ip,
                &f.header,
            );
        }
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        assert_eq!(100, f.policy_count());
        clock.advance(TimeDelta::from_secs(86401)); // max_age is 86400 sec

        // Expired policies are allowed to linger before hitting the policy limit.
        assert_eq!(100, f.policy_count());

        // Reach the max policy limit.
        for i in 100..MAX_POLICIES {
            f.service.on_header(
                &make_network_anonymization_key(i),
                &make_origin(i),
                &f.server_ip,
                &f.header,
            );
        }
        assert_eq!(MAX_POLICIES, f.policy_count());

        // Add one more policy to trigger eviction of only the expired policies.
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        assert_eq!(MAX_POLICIES - 100 + 1, f.policy_count());
    });
}

#[test]
#[allow(clippy::mutable_key_type)]
fn evict_least_recently_used_policy() {
    both(|f| {
        let clock = TestClock::default();
        f.service.set_clock_for_testing(Rc::new(clock.clone()));
        // A policy's last_used is updated when it is added.
        for i in 0..MAX_POLICIES {
            f.service.on_header(
                &make_network_anonymization_key(i),
                &make_origin(i),
                &f.server_ip,
                &f.header,
            );
            clock.advance(TimeDelta::from_secs(1));
        }
        // Make the rest of the test run synchronously.
        f.finish_loading(true);
        assert_eq!(MAX_POLICIES, f.policy_count());

        // Set another policy which triggers eviction. None of the policies have
        // expired, so the least recently used (i.e. least recently added) policy
        // should be evicted.
        f.service
            .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
        clock.advance(TimeDelta::from_secs(1));
        assert_eq!(MAX_POLICIES, f.policy_count());
        assert!(!f.has_policy(&make_network_anonymization_key(0), &make_origin(0))); // evicted

        let all_policy_keys = f.service.get_policy_keys_for_testing();
        for i in 1..MAX_POLICIES {
            // Avoid n calls to has_policy(), which would be O(n^2).
            let key = NelPolicyKey::new(make_network_anonymization_key(i), make_origin(i));
            assert!(all_policy_keys.contains(&key));
        }
        assert!(f.has_policy(&f.nak, &f.origin));

        // Now use the policies in reverse order starting with kOrigin_, then add
        // another policy to trigger eviction, to check that the stalest policy is
        // identified correctly.
        f.service.on_request(f.make_request_details(
            &f.nak,
            &f.origin.get_url(&Url::default()),
            ERR_CONNECTION_REFUSED,
        ));
        clock.advance(TimeDelta::from_secs(1));
        for i in (1..MAX_POLICIES).rev() {
            f.service.on_request(f.make_request_details(
                &make_network_anonymization_key(i),
                &make_origin(i).get_url(&Url::default()),
                ERR_CONNECTION_REFUSED,
            ));
            clock.advance(TimeDelta::from_secs(1));
        }
        f.service
            .on_header(&f.nak, &f.origin_subdomain, &f.server_ip, &f.header);
        assert_eq!(MAX_POLICIES, f.policy_count());
        assert!(!f.has_policy(&f.nak, &f.origin)); // evicted

        let all_policy_keys = f.service.get_policy_keys_for_testing();
        for i in (1..MAX_POLICIES).rev() {
            let key = NelPolicyKey::new(make_network_anonymization_key(i), make_origin(i));
            assert!(all_policy_keys.contains(&key));
        }
        assert!(f.has_policy(&f.nak, &f.origin_subdomain)); // most recently added

        // Note: This test advances the clock by ~2000 seconds, which is below the
        // specified max_age of 86400 seconds, so none of the policies expire during
        // this test.
    });
}

#[test]
fn sends_commands_to_store_synchronous() {
    let f = &mut Fixture::new(true);
    let store = f.store.clone().expect("store");
    let mut expected_commands = Vec::new();
    let policy1 = policy_of(f, &f.nak, &f.origin);
    let policy2 = policy_of(f, &f.nak, &f.origin_different_host);
    store.set_prestored_policies(vec![policy1.clone(), policy2.clone()]);

    // The first call to any of the public methods triggers a load.
    f.service
        .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
    expected_commands.push(Command::of(CommandType::LoadNelPolicies));
    assert!(store.verify_commands(&expected_commands));

    // Make the rest of the test run synchronously.
    f.finish_loading(true);

    // on_header() should now execute.
    expected_commands.push(Command::with_policy(CommandType::DeleteNelPolicy, &policy1));
    expected_commands.push(Command::with_policy(CommandType::AddNelPolicy, &policy1));
    assert!(store.verify_commands(&expected_commands));

    f.service.on_request(f.make_request_details(
        &f.nak,
        &f.origin.get_url(&Url::default()),
        ERR_CONNECTION_REFUSED,
    ));
    expected_commands.push(Command::with_policy(CommandType::UpdateNelPolicy, &policy1));
    assert!(store.verify_commands(&expected_commands));

    f.service
        .queue_signed_exchange_report(f.make_signed_exchange_report_details(
            &f.nak,
            false,
            "sxg.failed",
            &f.url,
            &f.inner_url,
            &f.cert_url,
            &f.server_ip,
        ));
    expected_commands.push(Command::with_policy(CommandType::UpdateNelPolicy, &policy1));
    assert!(store.verify_commands(&expected_commands));

    // Removes policy1 but not policy2.
    assert_eq!(2, store.stored_policies_count());
    f.service
        .remove_browsing_data(Rc::new(|origin: &Origin| origin.host() == b"example.com"));
    expected_commands.push(Command::with_policy(CommandType::DeleteNelPolicy, &policy1));
    expected_commands.push(Command::of(CommandType::Flush));
    assert_eq!(1, store.stored_policies_count());
    assert!(store.verify_commands(&expected_commands));

    f.service.remove_all_browsing_data();
    expected_commands.push(Command::with_policy(CommandType::DeleteNelPolicy, &policy2));
    expected_commands.push(Command::of(CommandType::Flush));
    assert_eq!(0, store.stored_policies_count());
    assert!(store.verify_commands(&expected_commands));
}

#[test]
fn duplicate_entries_in_store() {
    let f = &mut Fixture::new(true);
    let store = f.store.clone().expect("store");
    let policy1 = policy_of(f, &f.nak, &f.origin);
    let policy2 = policy1.clone();
    store.set_prestored_policies(vec![policy1, policy2]);

    // The first call to any of the public methods triggers a load.
    f.service
        .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
    assert!(store.verify_commands(&[Command::of(CommandType::LoadNelPolicies)]));

    f.finish_loading(true);
    assert_eq!(1, f.service.get_policy_keys_for_testing().len());
}

// Same as the above test, except that all the tasks are queued until loading
// is complete.
#[test]
fn sends_commands_to_store_deferred() {
    let f = &mut Fixture::new(true);
    let store = f.store.clone().expect("store");
    let mut expected_commands = Vec::new();
    let policy1 = policy_of(f, &f.nak, &f.origin);
    let policy2 = policy_of(f, &f.nak, &f.origin_different_host);
    store.set_prestored_policies(vec![policy1.clone(), policy2.clone()]);

    // The first call to any of the public methods triggers a load.
    f.service
        .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
    expected_commands.push(Command::of(CommandType::LoadNelPolicies));
    assert!(store.verify_commands(&expected_commands));

    f.service.on_request(f.make_request_details(
        &f.nak,
        &f.origin.get_url(&Url::default()),
        ERR_CONNECTION_REFUSED,
    ));
    assert!(store.verify_commands(&expected_commands));

    f.service
        .queue_signed_exchange_report(f.make_signed_exchange_report_details(
            &f.nak,
            false,
            "sxg.failed",
            &f.url,
            &f.inner_url,
            &f.cert_url,
            &f.server_ip,
        ));
    assert!(store.verify_commands(&expected_commands));

    // Removes policy1 but not policy2.
    f.service
        .remove_browsing_data(Rc::new(|origin: &Origin| origin.host() == b"example.com"));
    assert!(store.verify_commands(&expected_commands));

    f.service.remove_all_browsing_data();
    assert!(store.verify_commands(&expected_commands));

    // The store has not yet been told to remove the policies because the tasks
    // to remove browsing data were queued pending initialization.
    assert_eq!(2, store.stored_policies_count());

    f.finish_loading(true);

    // on_header()
    expected_commands.push(Command::with_policy(CommandType::DeleteNelPolicy, &policy1));
    expected_commands.push(Command::with_policy(CommandType::AddNelPolicy, &policy1));
    // on_request()
    expected_commands.push(Command::with_policy(CommandType::UpdateNelPolicy, &policy1));
    // queue_signed_exchange_report()
    expected_commands.push(Command::with_policy(CommandType::UpdateNelPolicy, &policy1));
    // remove_browsing_data()
    expected_commands.push(Command::with_policy(CommandType::DeleteNelPolicy, &policy1));
    expected_commands.push(Command::of(CommandType::Flush));
    // remove_all_browsing_data()
    expected_commands.push(Command::with_policy(CommandType::DeleteNelPolicy, &policy2));
    expected_commands.push(Command::of(CommandType::Flush));
    assert!(store.verify_commands(&expected_commands));
}

// These two tests check that if loading fails, the commands should still
// be sent to the store; the actual store impl will just ignore them.
#[test]
fn sends_commands_to_store_synchronous_load_failed() {
    let f = &mut Fixture::new(true);
    let store = f.store.clone().expect("store");
    let mut expected_commands = Vec::new();
    let policy1 = policy_of(f, &f.nak, &f.origin);
    let policy2 = policy_of(f, &f.nak, &f.origin_different_host);
    store.set_prestored_policies(vec![policy1.clone(), policy2]);

    // The first call to any of the public methods triggers a load.
    f.service
        .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
    expected_commands.push(Command::of(CommandType::LoadNelPolicies));
    assert!(store.verify_commands(&expected_commands));

    // Make the rest of the test run synchronously.
    f.finish_loading(false);

    // on_header() should now execute. Because the load failed, there will be no
    // policies in memory, so the store is not told to delete anything.
    expected_commands.push(Command::with_policy(CommandType::AddNelPolicy, &policy1));
    assert!(store.verify_commands(&expected_commands));

    f.service.on_request(f.make_request_details(
        &f.nak,
        &f.origin.get_url(&Url::default()),
        ERR_CONNECTION_REFUSED,
    ));
    expected_commands.push(Command::with_policy(CommandType::UpdateNelPolicy, &policy1));
    assert!(store.verify_commands(&expected_commands));

    f.service
        .queue_signed_exchange_report(f.make_signed_exchange_report_details(
            &f.nak,
            false,
            "sxg.failed",
            &f.url,
            &f.inner_url,
            &f.cert_url,
            &f.server_ip,
        ));
    expected_commands.push(Command::with_policy(CommandType::UpdateNelPolicy, &policy1));
    assert!(store.verify_commands(&expected_commands));

    // Removes policy1 but not policy2.
    f.service
        .remove_browsing_data(Rc::new(|origin: &Origin| origin.host() == b"example.com"));
    expected_commands.push(Command::with_policy(CommandType::DeleteNelPolicy, &policy1));
    expected_commands.push(Command::of(CommandType::Flush));
    assert!(store.verify_commands(&expected_commands));

    f.service.remove_all_browsing_data();
    // We failed to load policy2 from the store, so there is nothing to remove
    // here.
    expected_commands.push(Command::of(CommandType::Flush));
    assert!(store.verify_commands(&expected_commands));
}

#[test]
fn sends_commands_to_store_deferred_load_failed() {
    let f = &mut Fixture::new(true);
    let store = f.store.clone().expect("store");
    let mut expected_commands = Vec::new();
    let policy1 = policy_of(f, &f.nak, &f.origin);
    let policy2 = policy_of(f, &f.nak, &f.origin_different_host);
    store.set_prestored_policies(vec![policy1.clone(), policy2]);

    // The first call to any of the public methods triggers a load.
    f.service
        .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
    expected_commands.push(Command::of(CommandType::LoadNelPolicies));
    assert!(store.verify_commands(&expected_commands));

    f.service.on_request(f.make_request_details(
        &f.nak,
        &f.origin.get_url(&Url::default()),
        ERR_CONNECTION_REFUSED,
    ));
    assert!(store.verify_commands(&expected_commands));

    f.service
        .queue_signed_exchange_report(f.make_signed_exchange_report_details(
            &f.nak,
            false,
            "sxg.failed",
            &f.url,
            &f.inner_url,
            &f.cert_url,
            &f.server_ip,
        ));
    assert!(store.verify_commands(&expected_commands));

    // Removes policy1 but not policy2.
    f.service
        .remove_browsing_data(Rc::new(|origin: &Origin| origin.host() == b"example.com"));
    assert!(store.verify_commands(&expected_commands));

    f.service.remove_all_browsing_data();
    assert!(store.verify_commands(&expected_commands));

    f.finish_loading(false);

    // on_header(). Because the load failed, there will be no policies in memory,
    // so the store is not told to delete anything.
    expected_commands.push(Command::with_policy(CommandType::AddNelPolicy, &policy1));
    // on_request()
    expected_commands.push(Command::with_policy(CommandType::UpdateNelPolicy, &policy1));
    // queue_signed_exchange_report()
    expected_commands.push(Command::with_policy(CommandType::UpdateNelPolicy, &policy1));
    // remove_browsing_data()
    expected_commands.push(Command::with_policy(CommandType::DeleteNelPolicy, &policy1));
    expected_commands.push(Command::of(CommandType::Flush));
    // remove_all_browsing_data(). We failed to load policy2 from the store, so
    // there is nothing to remove here.
    expected_commands.push(Command::of(CommandType::Flush));
    assert!(store.verify_commands(&expected_commands));
}

#[test]
fn flushes_store_on_destruction() {
    let f = &mut Fixture::new(true);
    let store = f.store.clone().expect("store");
    let mut expected_commands = Vec::new();
    f.service
        .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
    expected_commands.push(Command::of(CommandType::LoadNelPolicies));
    assert!(store.verify_commands(&expected_commands));

    store.finish_loading(false);
    expected_commands.push(Command::with_policy(
        CommandType::AddNelPolicy,
        &policy_of(f, &f.nak, &f.origin),
    ));
    assert!(store.verify_commands(&expected_commands));

    // Store should be flushed on destruction of service.
    let service = std::mem::replace(&mut f.service, Box::new(NoService));
    drop(service);
    expected_commands.push(Command::of(CommandType::Flush));
    assert!(store.verify_commands(&expected_commands));
}

#[test]
fn doesnt_flush_store_on_destruction_before_load() {
    let f = &mut Fixture::new(true);
    let store = f.store.clone().expect("store");
    let service = std::mem::replace(&mut f.service, Box::new(NoService));
    drop(service);
    assert!(store.get_all_commands().is_empty());
}

#[test]
fn do_nothing_if_shut_down() {
    let f = &mut Fixture::new(true);
    let store = f.store.clone().expect("store");
    let mut expected_commands = Vec::new();

    // The first call to any of the public methods triggers a load.
    f.service
        .on_header(&f.nak, &f.origin, &f.server_ip, &f.header);
    expected_commands.push(Command::of(CommandType::LoadNelPolicies));
    assert!(store.verify_commands(&expected_commands));

    f.service.on_request(f.make_request_details(
        &f.nak,
        &f.origin.get_url(&Url::default()),
        ERR_CONNECTION_REFUSED,
    ));
    f.service
        .queue_signed_exchange_report(f.make_signed_exchange_report_details(
            &f.nak,
            false,
            "sxg.failed",
            &f.url,
            &f.inner_url,
            &f.cert_url,
            &f.server_ip,
        ));
    f.service
        .remove_browsing_data(Rc::new(|origin: &Origin| origin.host() == b"example.com"));
    f.service.remove_all_browsing_data();

    // Finish loading after the service has been shut down.
    f.service.on_shutdown();
    f.finish_loading(true);

    // Only the LOAD command should have been sent to the store.
    assert_eq!(1, store.get_all_commands().len());
    assert_eq!(0, f.policy_count());
    assert!(f.reports().is_empty());
}
