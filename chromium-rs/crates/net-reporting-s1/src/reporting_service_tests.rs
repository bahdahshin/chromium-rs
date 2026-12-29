// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the reporting service with fakes for the code outside this crate.
//!
//! They follow `reporting_service_unittest.cc`. The C++ tests use the real
//! cache, header parser and delivery agent; here the fakes write down what the
//! service calls, in order.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeTicks};
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_base::value::{Dict, Value};
use net_base_s3::features::PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY;
use net_base_s4::isolation_info::IsolationInfo;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::reporting_cache::{PersistentReportingStore, ReportingCache};
use crate::reporting_cache_observer::ReportingCacheObserver;
use crate::reporting_context::{
    ReportingBrowsingDataRemover, ReportingContext, ReportingDeliveryAgent,
};
use crate::reporting_endpoint::{
    CachedReportingEndpointGroup, OriginSubdomains, ReportingEndpoint, ReportingEndpointGroup,
    ReportingEndpointGroupKey,
};
use crate::reporting_header_parser::ReportingHeaderParser;
use crate::reporting_report::{ReportingReport, ReportingReportStatus};
use crate::reporting_service::{create_for_testing, ReportingService};
use crate::reporting_target_type::ReportingTargetType;

type Log = Rc<RefCell<Vec<String>>>;
type LoadedCallback = Box<dyn FnOnce(Vec<ReportingEndpoint>, Vec<CachedReportingEndpointGroup>)>;

struct FakeCache {
    log: Log,
    reports: Vec<ReportingReport>,
}

impl FakeCache {
    fn log(&self, line: String) {
        self.log.borrow_mut().push(line);
    }
}

impl ReportingCache for FakeCache {
    #[allow(clippy::too_many_arguments)]
    fn add_report(
        &mut self,
        reporting_source: Option<UnguessableToken>,
        network_anonymization_key: &NetworkAnonymizationKey,
        url: &GURL,
        user_agent: &str,
        group_name: &str,
        report_type: &str,
        body: Dict,
        depth: i32,
        queued: TimeTicks,
        target_type: ReportingTargetType,
    ) {
        self.log(format!(
            "add {} {} {}",
            String::from_utf8_lossy(url.spec()),
            group_name,
            network_anonymization_key.is_empty()
        ));
        self.reports.push(ReportingReport::new(
            reporting_source,
            network_anonymization_key.clone(),
            url,
            user_agent,
            group_name,
            report_type,
            body,
            depth,
            queued,
            target_type,
        ));
    }

    fn get_reports(&self) -> Vec<&ReportingReport> {
        self.reports.iter().collect()
    }

    fn get_reports_as_value(&self) -> Value {
        Value::from("reports")
    }

    fn get_reports_to_deliver(&mut self) -> Vec<UnguessableToken> {
        unreachable!("not used by the service")
    }

    fn get_reports_to_deliver_for_source(
        &mut self,
        _reporting_source: &UnguessableToken,
    ) -> Vec<UnguessableToken> {
        unreachable!("not used by the service")
    }

    fn clear_reports_pending(&mut self, _reports: &[UnguessableToken]) {
        unreachable!("not used by the service")
    }

    fn increment_reports_attempts(&mut self, _reports: &[UnguessableToken]) {
        unreachable!("not used by the service")
    }

    fn increment_endpoint_deliveries(
        &mut self,
        _group_key: &ReportingEndpointGroupKey,
        _url: &GURL,
        _reports_delivered: i32,
        _successful: bool,
    ) {
        unreachable!("not used by the service")
    }

    fn set_expired_source(&mut self, reporting_source: &UnguessableToken) {
        let _ = reporting_source;
        self.log("expire".to_owned());
    }

    fn get_expired_sources(&self) -> &BTreeSet<UnguessableToken> {
        unreachable!("not used by the service")
    }

    fn remove_reports(&mut self, _reports: &[UnguessableToken]) {
        unreachable!("not used by the service")
    }

    fn remove_reports_with_delivery_success(
        &mut self,
        _reports: &[UnguessableToken],
        _delivery_success: bool,
    ) {
        unreachable!("not used by the service")
    }

    fn remove_all_reports(&mut self) {
        unreachable!("not used by the service")
    }

    fn get_full_report_count_for_testing(&self) -> usize {
        unreachable!("not used by the service")
    }

    fn get_report_count_with_status_for_testing(&self, _status: ReportingReportStatus) -> usize {
        unreachable!("not used by the service")
    }

    fn is_report_pending_for_testing(&self, _report: &UnguessableToken) -> bool {
        unreachable!("not used by the service")
    }

    fn is_report_doomed_for_testing(&self, _report: &UnguessableToken) -> bool {
        unreachable!("not used by the service")
    }

    fn on_parsed_header(
        &mut self,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _origin: &Origin,
        _parsed_header: Vec<ReportingEndpointGroup>,
    ) {
        unreachable!("not used by the service")
    }

    fn on_parsed_reporting_endpoints_header(
        &mut self,
        _reporting_source: &UnguessableToken,
        _isolation_info: &IsolationInfo,
        _parsed_header: Vec<ReportingEndpoint>,
    ) {
        unreachable!("not used by the service")
    }

    #[allow(clippy::mutable_key_type)]
    fn get_all_origins(&self) -> BTreeSet<Origin> {
        unreachable!("not used by the service")
    }

    fn remove_client(
        &mut self,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _origin: &Origin,
    ) {
        unreachable!("not used by the service")
    }

    fn remove_clients_for_origin(&mut self, _origin: &Origin) {
        unreachable!("not used by the service")
    }

    fn remove_all_clients(&mut self) {
        unreachable!("not used by the service")
    }

    fn remove_endpoint_group(&mut self, _group_key: &ReportingEndpointGroupKey) {
        unreachable!("not used by the service")
    }

    fn remove_endpoints_for_url(&mut self, _url: &GURL) {
        unreachable!("not used by the service")
    }

    fn remove_source_and_endpoints(&mut self, _reporting_source: &UnguessableToken) {
        unreachable!("not used by the service")
    }

    fn add_clients_loaded_from_store(
        &mut self,
        loaded_endpoints: Vec<ReportingEndpoint>,
        loaded_endpoint_groups: Vec<CachedReportingEndpointGroup>,
    ) {
        let _ = (loaded_endpoints, loaded_endpoint_groups);
        self.log("loaded".to_owned());
    }

    fn get_candidate_endpoints_for_delivery(
        &mut self,
        _group_key: &ReportingEndpointGroupKey,
    ) -> Vec<ReportingEndpoint> {
        unreachable!("not used by the service")
    }

    fn get_clients_as_value(&self) -> Value {
        Value::from("clients")
    }

    fn get_endpoint_count(&self) -> usize {
        unreachable!("not used by the service")
    }

    fn flush(&mut self) {
        self.log("flush".to_owned());
    }

    #[allow(clippy::mutable_key_type)]
    fn get_v1_reporting_endpoints_by_origin(&self) -> BTreeMap<Origin, Vec<ReportingEndpoint>> {
        unreachable!("not used by the service")
    }

    fn get_v1_endpoint_for_testing(
        &self,
        _reporting_source: &UnguessableToken,
        _endpoint_name: &str,
    ) -> ReportingEndpoint {
        unreachable!("not used by the service")
    }

    fn get_endpoint_for_testing(
        &self,
        _group_key: &ReportingEndpointGroupKey,
        _url: &GURL,
    ) -> ReportingEndpoint {
        unreachable!("not used by the service")
    }

    fn endpoint_group_exists_for_testing(
        &self,
        _group_key: &ReportingEndpointGroupKey,
        _include_subdomains: OriginSubdomains,
        _expires: Time,
    ) -> bool {
        unreachable!("not used by the service")
    }

    fn client_exists_for_testing(
        &self,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _origin: &Origin,
    ) -> bool {
        unreachable!("not used by the service")
    }

    fn get_endpoint_group_count_for_testing(&self) -> usize {
        unreachable!("not used by the service")
    }

    fn get_client_count_for_testing(&self) -> usize {
        unreachable!("not used by the service")
    }

    fn get_reporting_source_count_for_testing(&self) -> usize {
        unreachable!("not used by the service")
    }

    #[allow(clippy::too_many_arguments)]
    fn set_endpoint_for_testing(
        &mut self,
        _group_key: &ReportingEndpointGroupKey,
        _url: &GURL,
        _include_subdomains: OriginSubdomains,
        _expires: Time,
        _priority: i32,
        _weight: i32,
    ) {
        unreachable!("not used by the service")
    }

    fn set_v1_endpoint_for_testing(
        &mut self,
        _group_key: &ReportingEndpointGroupKey,
        _reporting_source: &UnguessableToken,
        _isolation_info: &IsolationInfo,
        _url: &GURL,
    ) {
        unreachable!("not used by the service")
    }

    fn set_enterprise_endpoint_for_testing(
        &mut self,
        _group_key: &ReportingEndpointGroupKey,
        _url: &GURL,
    ) {
        unreachable!("not used by the service")
    }

    fn get_isolation_info_for_endpoint(&self, _endpoint: &ReportingEndpoint) -> IsolationInfo {
        unreachable!("not used by the service")
    }
}

struct FakeStore {
    log: Log,
    answer_at_once: bool,
    callback: Rc<RefCell<Option<LoadedCallback>>>,
}

impl PersistentReportingStore for FakeStore {
    fn load_reporting_clients(
        &mut self,
        loaded_callback: Box<dyn FnOnce(Vec<ReportingEndpoint>, Vec<CachedReportingEndpointGroup>)>,
    ) {
        self.log.borrow_mut().push("load".to_owned());
        if self.answer_at_once {
            loaded_callback(Vec::new(), Vec::new());
        } else {
            *self.callback.borrow_mut() = Some(loaded_callback);
        }
    }
    fn add_reporting_endpoint(&mut self, _endpoint: &ReportingEndpoint) {
        unreachable!("not used by the service")
    }
    fn add_reporting_endpoint_group(&mut self, _group: &CachedReportingEndpointGroup) {
        unreachable!("not used by the service")
    }
    fn update_reporting_endpoint_group_access_time(
        &mut self,
        _group: &CachedReportingEndpointGroup,
    ) {
        unreachable!("not used by the service")
    }
    fn update_reporting_endpoint_details(&mut self, _endpoint: &ReportingEndpoint) {
        unreachable!("not used by the service")
    }
    fn update_reporting_endpoint_group_details(&mut self, _group: &CachedReportingEndpointGroup) {
        unreachable!("not used by the service")
    }
    fn delete_reporting_endpoint(&mut self, _endpoint: &ReportingEndpoint) {
        unreachable!("not used by the service")
    }
    fn delete_reporting_endpoint_group(&mut self, _group: &CachedReportingEndpointGroup) {
        unreachable!("not used by the service")
    }
    fn flush(&mut self) {
        unreachable!("not used by the service")
    }
}

struct FakeAgent(Log);

impl ReportingDeliveryAgent for FakeAgent {
    fn send_reports_for_source(&mut self, _reporting_source: &UnguessableToken) {
        self.0.borrow_mut().push("send".to_owned());
    }
}

struct FakeContext {
    cache: FakeCache,
    agent: FakeAgent,
    store: Option<FakeStore>,
}

impl ReportingContext for FakeContext {
    type Policy = u32;

    fn policy(&self) -> &u32 {
        &7
    }

    fn cache(&self) -> &dyn ReportingCache {
        &self.cache
    }

    fn cache_mut(&mut self) -> &mut dyn ReportingCache {
        &mut self.cache
    }

    fn delivery_agent(&mut self) -> &mut dyn ReportingDeliveryAgent {
        &mut self.agent
    }

    fn can_queue_report(&self, origin: &Origin) -> bool {
        origin.host() != b"forbidden"
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }

    fn is_client_data_persisted(&self) -> bool {
        self.store.is_some()
    }

    fn store(&mut self) -> Option<&mut dyn PersistentReportingStore> {
        self.store
            .as_mut()
            .map(|store| store as &mut dyn PersistentReportingStore)
    }

    fn on_shutdown(&mut self) {
        self.agent.0.borrow_mut().push("shutdown".to_owned());
    }

    fn add_cache_observer(&mut self, _observer: Rc<dyn ReportingCacheObserver>) {
        self.agent.0.borrow_mut().push("add observer".to_owned());
    }

    fn remove_cache_observer(&mut self, _observer: &Rc<dyn ReportingCacheObserver>) {
        self.agent.0.borrow_mut().push("remove observer".to_owned());
    }
}

struct FakeParser;

impl ReportingHeaderParser for FakeParser {
    fn parse_reporting_endpoints(_header: &str) -> BTreeMap<String, String> {
        unreachable!("the service takes a parsed header")
    }

    fn parse_report_to_header<C: ReportingContext>(
        context: &mut C,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _origin: &Origin,
        list: &[Value],
    ) {
        // The cache writes the call down as an expired source, which keeps the
        // order visible without a second log.
        assert_eq!(list.len(), 1);
        context
            .cache_mut()
            .set_expired_source(&UnguessableToken::create(&SystemRandom));
    }

    fn process_parsed_reporting_endpoints_header<C: ReportingContext>(
        context: &mut C,
        reporting_source: &UnguessableToken,
        _isolation_info: &IsolationInfo,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _origin: &Origin,
        _parsed_header: BTreeMap<String, String>,
    ) {
        context
            .delivery_agent()
            .send_reports_for_source(reporting_source);
    }
}

struct FakeRemover;

impl ReportingBrowsingDataRemover for FakeRemover {
    fn remove_browsing_data(
        cache: &mut dyn ReportingCache,
        data_type_mask: u64,
        origin_filter: &dyn Fn(&Origin) -> bool,
    ) {
        assert_eq!(data_type_mask, 2);
        assert!(origin_filter(&origin()));
        cache.flush();
    }

    fn remove_all_browsing_data(cache: &mut dyn ReportingCache, data_type_mask: u64) {
        assert_eq!(data_type_mask, 3);
        cache.flush();
    }
}

fn gurl(spec: &str) -> GURL {
    GURL::from_bytes(&Url::default(), spec.as_bytes())
}

fn origin() -> Origin {
    Origin::create(&Url::default(), &gurl("https://origin/path"))
}

#[derive(Clone, Copy, PartialEq)]
enum Store {
    None,
    AnswersLate,
    AnswersAtOnce,
}

struct Fixture {
    log: Log,
    callback: Rc<RefCell<Option<LoadedCallback>>>,
    service: Box<dyn ReportingService<Policy = u32, Context = FakeContext>>,
    source: UnguessableToken,
}

impl Fixture {
    fn new(store: Store) -> Self {
        Self::with_partitioning(store, true)
    }

    fn with_partitioning(store: Store, partitioning: bool) -> Self {
        let log = Log::default();
        let callback = Rc::new(RefCell::new(None));
        let mut features = FeatureList::default();
        features.set_enabled(
            &PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY,
            partitioning,
        );
        let context = FakeContext {
            cache: FakeCache {
                log: Rc::clone(&log),
                reports: Vec::new(),
            },
            agent: FakeAgent(Rc::clone(&log)),
            store: (store != Store::None).then(|| FakeStore {
                log: Rc::clone(&log),
                answer_at_once: store == Store::AnswersAtOnce,
                callback: Rc::clone(&callback),
            }),
        };
        Self {
            log,
            callback,
            service: create_for_testing::<_, FakeParser, FakeRemover>(context, &features),
            source: UnguessableToken::create(&SystemRandom),
        }
    }

    fn queue(&mut self, url: &str) {
        let key = NetworkAnonymizationKey::create_transient();
        self.service.queue_report(
            &gurl(url),
            Some(self.source),
            &key,
            "Mozilla/1.0",
            "group",
            "default",
            Dict::new(),
            0,
            ReportingTargetType::Developer,
        );
    }

    fn header(&mut self, value: &str) {
        self.service.process_report_to_header(
            &origin(),
            &NetworkAnonymizationKey::default(),
            value,
        );
    }

    fn finish_loading(&self) {
        let callback = self.callback.borrow_mut().take();
        callback.expect("a load is running")(Vec::new(), Vec::new());
    }

    fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut *self.log.borrow_mut())
    }
}

const ADDED: &str = "add https://origin/path group false";

#[test]
fn queue_report() {
    let mut test = Fixture::new(Store::None);
    test.queue("https://origin/path");
    assert_eq!(test.take_log(), [ADDED]);
    let reports = test.service.get_reports();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].user_agent, "Mozilla/1.0");
    assert_eq!(reports[0].report_type, "default");
    assert_eq!(reports[0].target_type, ReportingTargetType::Developer);
}

#[test]
fn queue_report_sanitize_url() {
    let mut test = Fixture::new(Store::None);
    test.queue("https://username:password@origin/path#fragment");
    assert_eq!(test.take_log(), [ADDED]);
}

#[test]
fn dont_queue_report_invalid_url() {
    // A rejected URL does not start a load.
    let mut test = Fixture::new(Store::AnswersLate);
    test.queue("https://");
    test.queue("https://forbidden/path");
    assert!(test.take_log().is_empty());
}

#[test]
fn queue_report_network_isolation_key_disabled() {
    let mut test = Fixture::with_partitioning(Store::None, false);
    test.queue("https://origin/path");
    assert_eq!(test.take_log(), ["add https://origin/path group true"]);
}

#[test]
fn backlog_runs_in_order_when_the_store_answers() {
    // ProcessReportsBeforeSourceExpirationWhenUninitialized.
    let mut test = Fixture::new(Store::AnswersLate);
    test.queue("https://origin/path");
    let source = test.source;
    test.service.send_reports_and_remove_source(&source);
    assert_eq!(test.take_log(), ["load"]);
    // No further call to the service is needed.
    test.finish_loading();
    assert_eq!(test.take_log(), ["loaded", ADDED, "send", "expire"]);
    // From now on tasks run at once, and the store is not asked again.
    test.service.send_reports_for_source(&source);
    assert_eq!(test.take_log(), ["send"]);
}

#[test]
fn a_store_may_answer_during_the_call() {
    let mut test = Fixture::new(Store::AnswersAtOnce);
    test.queue("https://origin/path");
    assert_eq!(test.take_log(), ["load", "loaded", ADDED]);
}

#[test]
fn set_document_reporting_endpoints_reaches_the_parser() {
    let mut test = Fixture::new(Store::AnswersLate);
    let source = test.source;
    test.service.set_document_reporting_endpoints(
        &source,
        &origin(),
        &IsolationInfo::new_empty(),
        BTreeMap::new(),
    );
    test.finish_loading();
    assert_eq!(test.take_log(), ["load", "loaded", "send"]);
}

#[test]
fn process_report_to_header() {
    let mut test = Fixture::new(Store::None);
    test.header(r#"{"endpoints":[{"url":"https://endpoint/"}],"group":"group","max_age":86400}"#);
    assert_eq!(test.take_log(), ["expire"]);
}

#[test]
fn process_report_to_header_damaged() {
    let mut test = Fixture::new(Store::AnswersLate);
    test.header("{");
    // ProcessReportToHeader_TooLong and _TooDeep.
    test.header(&format!(r#"{{"junk":"{}"}}"#, "a".repeat(32 * 1024)));
    test.header(r#"{"junk":[[[[[[[[[[]]]]]]]]]]}"#);
    assert!(test.take_log().is_empty());
}

#[test]
fn process_report_to_header_limits() {
    let mut test = Fixture::new(Store::None);
    // Four containers with the one that the service adds. JSONReader rejects the
    // fifth at max_depth 5 (MaxNesting in json_reader_unittest.cc).
    test.header("[[[1]]]");
    assert_eq!(test.take_log(), ["expire"]);
    test.header("[[[[]]]]");
    assert!(test.take_log().is_empty());
    // Exactly 16 KiB is accepted.
    test.header(&format!("\"{}\"", "a".repeat(16 * 1024 - 2)));
    assert_eq!(test.take_log(), ["expire"]);
    test.header(&format!("\"{}\"", "a".repeat(16 * 1024 - 1)));
    assert!(test.take_log().is_empty());
}

#[test]
fn remove_browsing_data() {
    let mut test = Fixture::new(Store::AnswersLate);
    test.service
        .remove_browsing_data(2, Rc::new(|origin| origin.host() == b"origin"));
    test.service.remove_all_browsing_data(3);
    test.finish_loading();
    assert_eq!(test.take_log(), ["load", "loaded", "flush", "flush"]);
}

#[test]
fn shutdown_drops_the_backlog_and_later_work() {
    let mut test = Fixture::new(Store::AnswersLate);
    test.queue("https://origin/path");
    test.service.on_shutdown();
    test.queue("https://origin/path");
    test.finish_loading();
    assert_eq!(test.take_log(), ["load", "shutdown", "loaded"]);
}

#[test]
fn destruction() {
    // The cache is flushed only once it is loaded.
    let test = Fixture::new(Store::None);
    drop(test.service);
    assert_eq!(*test.log.borrow(), ["flush"]);

    // A store that answers after the service is gone does nothing.
    let mut test = Fixture::new(Store::AnswersLate);
    test.queue("https://origin/path");
    drop(test.service);
    let callback = test.callback.borrow_mut().take();
    callback.expect("a load is running")(Vec::new(), Vec::new());
    assert_eq!(*test.log.borrow(), ["load"]);
}

#[test]
fn status_and_policy() {
    let test = Fixture::new(Store::None);
    let mut expected = Dict::new();
    expected.insert("reportingEnabled".to_owned(), Value::Bool(true));
    expected.insert("clients".to_owned(), Value::from("clients"));
    expected.insert("reports".to_owned(), Value::from("reports"));
    assert_eq!(test.service.status_as_value(), Value::Dict(expected));
    assert_eq!(*test.service.get_policy(), 7);
    assert!(!test
        .service
        .get_context_for_testing()
        .is_client_data_persisted());
}
