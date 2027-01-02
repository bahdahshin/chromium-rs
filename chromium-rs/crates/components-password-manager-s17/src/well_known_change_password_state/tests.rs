// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `well_known_change_password_state_unittest.cc`.
//!
//! The C++ fixture runs on mock time. Here `Scheduler` plays that part: the
//! delayed tasks run in order of their due time when the test fast-forwards.
//! `FakeUrlLoader` holds the one pending request, and `FakeAffiliationService`
//! holds the callback of its fetch.
//!
//! Two C++ tests need `AffiliationServiceImpl` with a fetcher factory. That
//! class is in no slice, so they are not ported. See `lib.rs`.

use super::{
    NonExistingResourceRequest, OneShotTimer, WellKnownChangePasswordState,
    WellKnownChangePasswordStateDelegate, WellKnownUrlLoader, FETCH_TIMEOUT,
};
use chromium_base::time::Time;
use components_affiliations_s1::affiliation_service::{
    AffiliationService, ChangePasswordUrlCallback, ChangePasswordUrlMatch, GroupsCallback,
    ResultCallback,
};
use components_affiliations_s1::affiliation_source::AffiliationSource;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_regional_capabilities_s1::affiliation_utils::FacetUri;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
use net_base_s4::isolation_info::{IsolationInfo, RequestType};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_http_s1::http_response_headers::{Builder, HttpResponseHeaders};
use net_http_s1::http_version::HttpVersion;
use services_network_s6::resource_request::TrustedParams;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

const ORIGIN: &str = "https://foo.bar";

/// One delay pair: `change_password_delay` and `not_exist_delay`, in
/// milliseconds. The C++ `ResponseDelayParams`.
#[derive(Clone, Copy)]
struct ResponseDelayParams {
    change_password_delay: u64,
    not_exist_delay: u64,
}

/// `kDelayParams`.
const DELAY_PARAMS: [ResponseDelayParams; 2] = [
    ResponseDelayParams {
        change_password_delay: 0,
        not_exist_delay: 1,
    },
    ResponseDelayParams {
        change_password_delay: 1,
        not_exist_delay: 0,
    },
];

/// Runs `body` once for each entry of `DELAY_PARAMS`, with a new fixture each
/// time, as the `WithParamInterface` test does.
fn for_each_params(body: impl Fn(ResponseDelayParams)) {
    for params in DELAY_PARAMS {
        body(params);
    }
}

type Task = Box<dyn FnOnce()>;

/// The headers that the loader reports, as the state's callback takes them.
type HeadersCallback = Box<dyn FnOnce(Option<Arc<HttpResponseHeaders>>)>;

/// The requests that the loader holds, with their callbacks.
type PendingRequests = Rc<RefCell<VecDeque<(NonExistingResourceRequest, HeadersCallback)>>>;

#[derive(Default)]
struct SchedulerState {
    now_ms: u64,
    next_seq: u64,
    /// (due time, sequence number, task), kept unordered until they run.
    tasks: Vec<(u64, u64, Task)>,
}

/// Mock time: delayed tasks run in order of their due time.
#[derive(Clone, Default)]
struct Scheduler {
    state: Rc<RefCell<SchedulerState>>,
}

impl Scheduler {
    /// `PostDelayedTask()`.
    fn post_delayed(&self, delay_ms: u64, task: Task) {
        let mut state = self.state.borrow_mut();
        let due = state.now_ms + delay_ms;
        let seq = state.next_seq;
        state.next_seq += 1;
        state.tasks.push((due, seq, task));
    }

    /// Removes and returns the earliest task due at or before `limit_ms`.
    fn take_next(&self, limit_ms: Option<u64>) -> Option<(u64, Task)> {
        let mut state = self.state.borrow_mut();
        let index = state
            .tasks
            .iter()
            .enumerate()
            .min_by_key(|(_, (due, seq, _))| (*due, *seq))
            .map(|(index, _)| index)?;
        let due = state.tasks[index].0;
        if limit_ms.is_some_and(|limit| due > limit) {
            return None;
        }
        let (due, _, task) = state.tasks.remove(index);
        Some((due, task))
    }

    /// `FastForwardBy(delta)`: runs the tasks due within `delta_ms`, then moves
    /// the clock forward by `delta_ms`.
    fn fast_forward_by(&self, delta_ms: u64) {
        let target = self.state.borrow().now_ms + delta_ms;
        while let Some((due, task)) = self.take_next(Some(target)) {
            self.state.borrow_mut().now_ms = due;
            task();
        }
        self.state.borrow_mut().now_ms = target;
    }

    /// `FastForwardUntilNoTasksRemain()`.
    fn fast_forward_until_no_tasks_remain(&self) {
        while let Some((due, task)) = self.take_next(None) {
            self.state.borrow_mut().now_ms = due;
            task();
        }
    }
}

/// `base::OneShotTimer` on the mock scheduler.
struct FakeTimer {
    scheduler: Scheduler,
    generation: Rc<Cell<u64>>,
    running: Rc<Cell<bool>>,
}

impl OneShotTimer for FakeTimer {
    fn start(&mut self, delay: Duration, callback: Box<dyn FnOnce()>) {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        self.running.set(true);
        let current_generation = Rc::clone(&self.generation);
        let running = Rc::clone(&self.running);
        let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        self.scheduler.post_delayed(
            delay_ms,
            Box::new(move || {
                // A restarted or stopped timer does not call its callback.
                if running.get() && current_generation.get() == generation {
                    running.set(false);
                    callback();
                }
            }),
        );
    }

    fn stop(&mut self) {
        self.running.set(false);
    }

    fn is_running(&self) -> bool {
        self.running.get()
    }
}

/// The delegate: records each call. `StrictMock` in C++, so the test checks
/// the calls it expects.
#[derive(Default)]
struct FakeDelegate {
    calls: Vec<bool>,
}

impl WellKnownChangePasswordStateDelegate for FakeDelegate {
    fn on_processing_finished(&mut self, is_supported: bool) {
        self.calls.push(is_supported);
    }
}

/// The URL loader: holds the pending request and its callback.
#[derive(Default)]
struct FakeUrlLoader {
    pending: PendingRequests,
}

impl WellKnownUrlLoader for FakeUrlLoader {
    fn download_headers_only(
        &mut self,
        request: NonExistingResourceRequest,
        callback: HeadersCallback,
    ) {
        self.pending.borrow_mut().push_back((request, callback));
    }
}

/// The affiliation service: holds the callback of the change password fetch.
#[derive(Default)]
struct FakeAffiliationService {
    fetch_calls: usize,
    /// The URL of the last fetch.
    fetch_url: Option<GURL>,
    fetch_callback: Option<ChangePasswordUrlCallback>,
}

impl KeyedService for FakeAffiliationService {}

impl AffiliationService for FakeAffiliationService {
    fn fetch_change_password_url(&mut self, url: &GURL, callback: ChangePasswordUrlCallback) {
        self.fetch_calls += 1;
        self.fetch_url = Some(url.clone());
        self.fetch_callback = Some(callback);
    }

    fn get_affiliations_and_branding(
        &mut self,
        _facet_uri: &FacetUri,
        _result_callback: ResultCallback,
    ) {
        unreachable!("GetAffiliationsAndBranding is not used by the state");
    }

    fn prefetch(&mut self, _facet_uri: &FacetUri, _keep_fresh_until: Time) {
        unreachable!("Prefetch is not used by the state");
    }

    fn cancel_prefetch(&mut self, _facet_uri: &FacetUri, _keep_fresh_until: Time) {
        unreachable!("CancelPrefetch is not used by the state");
    }

    fn keep_prefetch_for_facets(&mut self, _facet_uris: Vec<FacetUri>) {
        unreachable!("KeepPrefetchForFacets is not used by the state");
    }

    fn trim_unused_cache(&mut self, _facet_uris: Vec<FacetUri>) {
        unreachable!("TrimUnusedCache is not used by the state");
    }

    fn get_grouping_info(&mut self, _facet_uris: Vec<FacetUri>, _callback: GroupsCallback) {
        unreachable!("GetGroupingInfo is not used by the state");
    }

    fn get_psl_extensions(&mut self, _callback: Box<dyn FnOnce(Vec<String>)>) {
        unreachable!("GetPSLExtensions is not used by the state");
    }

    fn update_affiliations_and_branding(
        &mut self,
        _facets: &[FacetUri],
        _callback: Box<dyn FnOnce()>,
    ) {
        unreachable!("UpdateAffiliationsAndBranding is not used by the state");
    }

    fn register_source(&mut self, _source: Box<dyn AffiliationSource>) {
        unreachable!("RegisterSource is not used by the state");
    }
}

/// The fixture: the state, sending its request to a loader that the test
/// controls, on the mock clock.
struct Fixture {
    scheduler: Scheduler,
    pending: PendingRequests,
    delegate: Rc<RefCell<FakeDelegate>>,
    state: Rc<WellKnownChangePasswordState>,
    /// The trusted params that the state's request carries.
    trusted_params: TrustedParams,
}

impl Fixture {
    fn new() -> Self {
        let scheduler = Scheduler::default();
        let delegate = Rc::new(RefCell::new(FakeDelegate::default()));
        let timer = FakeTimer {
            scheduler: scheduler.clone(),
            generation: Rc::new(Cell::new(0)),
            running: Rc::new(Cell::new(false)),
        };
        let state = Rc::new(WellKnownChangePasswordState::new(
            delegate.clone(),
            Box::new(timer),
        ));
        // The C++ fixture: `IsolationInfo::Create(kOther, site_origin,
        // site_origin, SiteForCookies())`, where `site_origin` is the origin of
        // `SchemefulSite(origin)`.
        let deps = Url::default();
        let graph = RuleList::new(&[], &[]);
        let origin = Origin::create(&deps, &gurl(ORIGIN));
        let site_origin = Origin::create(
            &deps,
            &SchemefulSite::from_origin(&deps, &graph, &origin).get_url(&deps),
        );
        let make_trusted_params = || TrustedParams {
            isolation_info: IsolationInfo::create(
                &deps,
                &graph,
                RequestType::Other,
                site_origin.clone(),
                site_origin.clone(),
                SiteForCookies::default(),
                None,
                NetworkIsolationPartition::General,
                None,
            ),
            ..TrustedParams::default()
        };
        let trusted_params = make_trusted_params();
        let loader = FakeUrlLoader::default();
        let pending = Rc::clone(&loader.pending);
        let mut loader = loader;
        state.fetch_non_existing_resource(
            &mut loader,
            &gurl(ORIGIN),
            Some(origin),
            Some(make_trusted_params()),
        );
        Self {
            scheduler,
            pending,
            delegate,
            state,
            trusted_params,
        }
    }

    fn calls(&self) -> Vec<bool> {
        self.delegate.borrow().calls.clone()
    }

    /// `RespondeToNonExistingRequest()`: after `delay` ms, the pending request
    /// answers with `status`.
    fn respond_to_non_existing_request(&self, status: u16, delay: u64) {
        let pending = Rc::clone(&self.pending);
        assert_eq!(pending.borrow().len(), 1);
        {
            let pending = pending.borrow();
            let (request, _) = &pending[0];
            assert_eq!(
                request.url,
                components_password_manager_s10::well_known_change_password_util::create_well_known_non_existing_resource_url(&gurl(ORIGIN))
            );
            assert_eq!(
                request.credentials_mode,
                chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode::kOmit
            );
            assert_eq!(
                request.load_flags,
                net_base_s2::load_flags::LOAD_DISABLE_CACHE
            );
            assert_eq!(
                request.request_initiator,
                Some(Origin::create(&url_parse_s1::Url::default(), &gurl(ORIGIN)))
            );
            let trusted = request
                .trusted_params
                .as_ref()
                .expect("trusted params are passed");
            assert!(trusted.equals_for_testing(&self.trusted_params));
        }
        self.scheduler.post_delayed(
            delay,
            Box::new(move || {
                let Some((_, callback)) = pending.borrow_mut().pop_front() else {
                    unreachable!("the request is still pending when it is answered");
                };
                callback(Some(response_headers(status)));
            }),
        );
    }

    /// `RespondeToChangePasswordRequest()`: after `delay` ms, the state gets
    /// the status of `.well-known/change-password`.
    fn respond_to_change_password_request(&self, status: u16, delay: u64) {
        let state = Rc::clone(&self.state);
        self.scheduler.post_delayed(
            delay,
            Box::new(move || state.set_change_password_response_code(i32::from(status))),
        );
    }
}

/// The headers of a response with the status line for `status`.
fn response_headers(status: u16) -> Arc<HttpResponseHeaders> {
    Builder::new(
        HttpVersion::new(1, 1),
        format!("{status} Status").as_bytes(),
    )
    .build()
}

/// The `ChangePasswordUrlMatch` with only the URL, as the C++ one-argument
/// constructor makes it.
fn match_with_url(url: GURL) -> ChangePasswordUrlMatch {
    ChangePasswordUrlMatch::new(url, Vec::new(), BTreeSet::new())
}

/// `HTTP_OK`, `HTTP_PARTIAL_CONTENT`, and the other codes of the tests.
const HTTP_OK: u16 = 200;
const HTTP_PARTIAL_CONTENT: u16 = 206;
const HTTP_NOT_FOUND: u16 = 404;
const HTTP_PERMANENT_REDIRECT: u16 = 308;

/// `ms_to_forward`: the larger delay plus one millisecond.
fn ms_to_forward(params: ResponseDelayParams) -> u64 {
    params.change_password_delay.max(params.not_exist_delay) + 1
}

#[test]
fn support_ok() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        fixture.respond_to_change_password_request(HTTP_OK, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.calls(), vec![true]);
    });
}

#[test]
fn support_partial_content() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        fixture
            .respond_to_change_password_request(HTTP_PARTIAL_CONTENT, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.calls(), vec![true]);
    });
}

#[test]
fn no_support_not_found() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        fixture.respond_to_change_password_request(HTTP_NOT_FOUND, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.calls(), vec![false]);
    });
}

#[test]
fn no_support_ok() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        fixture.respond_to_change_password_request(HTTP_OK, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_OK, params.not_exist_delay);
        fixture.scheduler.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.calls(), vec![false]);
    });
}

// Expect no support because the State should not handle redirects.
#[test]
fn no_support_redirect() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        fixture.respond_to_change_password_request(
            HTTP_PERMANENT_REDIRECT,
            params.change_password_delay,
        );
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.calls(), vec![false]);
    });
}

#[test]
fn no_await_for_prefetch_result_if_well_known_change_password_supported() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        let mut affiliation = FakeAffiliationService::default();
        fixture
            .state
            .fetch_change_password_url(Some(&mut affiliation), &gurl("https://example.com"));
        assert_eq!(affiliation.fetch_calls, 1);
        fixture.respond_to_change_password_request(HTTP_OK, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        // FastForwardBy makes sure the prefetch timeout is not reached.
        fixture.scheduler.fast_forward_by(ms_to_forward(params));
        assert_eq!(fixture.calls(), vec![true]);
    });
}

#[test]
fn timeout_triggers_on_processing_finished() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        let mut affiliation = FakeAffiliationService::default();
        fixture
            .state
            .fetch_change_password_url(Some(&mut affiliation), &gurl("https://example.com"));
        assert_eq!(affiliation.fetch_calls, 1);
        fixture.respond_to_change_password_request(HTTP_NOT_FOUND, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_by(ms_to_forward(params));
        assert_eq!(fixture.calls(), Vec::<bool>::new());
        fixture
            .scheduler
            .fast_forward_by(FETCH_TIMEOUT.as_millis() as u64);
        assert_eq!(fixture.calls(), vec![false]);
        assert!(fixture.state.change_password_url_override().is_empty());
    });
}

#[test]
fn no_double_notify_if_well_known_change_password_supported() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        let mut affiliation = FakeAffiliationService::default();
        fixture
            .state
            .fetch_change_password_url(Some(&mut affiliation), &gurl("https://example.com"));
        assert_eq!(affiliation.fetch_calls, 1);
        fixture.respond_to_change_password_request(HTTP_OK, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        // Forward everything. If it is called twice, the delegate records two calls.
        fixture.scheduler.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.calls(), vec![true]);
    });
}

#[test]
fn prefetch_callback_first_then_http_responses_no_support() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        let mut affiliation = FakeAffiliationService::default();
        fixture
            .state
            .fetch_change_password_url(Some(&mut affiliation), &gurl("https://example.com"));
        // 1. Prefetch callback runs first. OnProcessingFinished is not called yet.
        let prefetch_callback = affiliation
            .fetch_callback
            .take()
            .expect("the fetch was made");
        prefetch_callback(Some(match_with_url(gurl(
            "https://example.com/change-password",
        ))));
        fixture.scheduler.fast_forward_by(0);
        assert_eq!(fixture.calls(), Vec::<bool>::new());
        // 2. Now HTTP requests finish (not supported).
        fixture.respond_to_change_password_request(HTTP_NOT_FOUND, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.calls(), vec![false]);
        assert_eq!(
            fixture.state.change_password_url_override(),
            gurl("https://example.com/change-password")
        );
    });
}

#[test]
fn timeout_first_then_http_responses_no_support() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        let mut affiliation = FakeAffiliationService::default();
        fixture
            .state
            .fetch_change_password_url(Some(&mut affiliation), &gurl("https://example.com"));
        // 1. Timeout happens first. OnProcessingFinished is not called yet.
        fixture
            .scheduler
            .fast_forward_by(FETCH_TIMEOUT.as_millis() as u64);
        assert_eq!(fixture.calls(), Vec::<bool>::new());
        // 2. Now HTTP requests finish (not supported).
        fixture.respond_to_change_password_request(HTTP_NOT_FOUND, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.calls(), vec![false]);
    });
}

#[test]
fn prefetch_callback_arrives_late_after_well_known_supported() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        let mut affiliation = FakeAffiliationService::default();
        fixture
            .state
            .fetch_change_password_url(Some(&mut affiliation), &gurl("https://example.com"));
        // 1. HTTP requests finish first and indicate support.
        fixture.respond_to_change_password_request(HTTP_OK, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.calls(), vec![true]);
        // 2. Late prefetch callback arrives. OnProcessingFinished is not called again.
        let prefetch_callback = affiliation
            .fetch_callback
            .take()
            .expect("the fetch was made");
        prefetch_callback(Some(match_with_url(gurl(
            "https://example.com/change-password",
        ))));
        fixture.scheduler.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.calls(), vec![true]);
        assert!(fixture.state.change_password_url_override().is_empty());
    });
}

#[test]
fn fetch_callback_with_empty_url_stops_timer_and_finishes() {
    for_each_params(|params| {
        let fixture = Fixture::new();
        let mut affiliation = FakeAffiliationService::default();
        fixture
            .state
            .fetch_change_password_url(Some(&mut affiliation), &gurl("https://example.com"));
        fixture.respond_to_change_password_request(HTTP_NOT_FOUND, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_by(ms_to_forward(params));
        assert_eq!(fixture.calls(), Vec::<bool>::new());
        // The fetch returns an empty URL, with an affiliated facet and its PSL extension.
        let prefetch_callback = affiliation
            .fetch_callback
            .take()
            .expect("the fetch was made");
        prefetch_callback(Some(ChangePasswordUrlMatch::new(
            GURL::default(),
            vec![FacetUri::from_canonical_spec(b"https://example.com")],
            BTreeSet::from(["example.com".to_string()]),
        )));
        assert_eq!(fixture.calls(), vec![false]);
        assert!(fixture.state.change_password_url_override().is_empty());
        // Advancing past the fetch timeout must not trigger a duplicate callback.
        fixture
            .scheduler
            .fast_forward_by(FETCH_TIMEOUT.as_millis() as u64);
        assert_eq!(fixture.calls(), vec![false]);
    });
}

#[test]
fn prefetch_callback_triggers_on_processing_finished() {
    // The fetch of the affiliation service completes without a change password
    // URL. The service itself is in no slice: this fake gives the answer that
    // its fetcher produces for an empty response.
    for_each_params(|params| {
        let fixture = Fixture::new();
        let mut affiliation = FakeAffiliationService::default();
        fixture
            .state
            .fetch_change_password_url(Some(&mut affiliation), &gurl("https://example.com"));
        fixture.respond_to_change_password_request(HTTP_NOT_FOUND, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_by(ms_to_forward(params));
        // Both requests are done, but the fetch has not answered yet.
        assert_eq!(fixture.calls(), Vec::<bool>::new());
        let prefetch_callback = affiliation
            .fetch_callback
            .take()
            .expect("the fetch was made");
        prefetch_callback(None);
        fixture.scheduler.fast_forward_by(0);
        assert_eq!(fixture.calls(), vec![false]);
        assert!(fixture.state.change_password_url_override().is_empty());
    });
}

#[test]
fn fetch_callback_stores_patterned_change_password_url_override() {
    // The URL matching of the patterns of a facet is done by the affiliation
    // service, which is in no slice. This fake gives the URL that the pattern
    // gives, and the state must store it.
    for_each_params(|params| {
        let fixture = Fixture::new();
        let mut affiliation = FakeAffiliationService::default();
        let requested = gurl("https://example.com/.well-known/change-password");
        fixture
            .state
            .fetch_change_password_url(Some(&mut affiliation), &requested);
        assert_eq!(affiliation.fetch_url, Some(requested));
        fixture.respond_to_change_password_request(HTTP_NOT_FOUND, params.change_password_delay);
        fixture.respond_to_non_existing_request(HTTP_NOT_FOUND, params.not_exist_delay);
        fixture.scheduler.fast_forward_by(ms_to_forward(params));
        assert_eq!(fixture.calls(), Vec::<bool>::new());
        let fetch_callback = affiliation
            .fetch_callback
            .take()
            .expect("the fetch was made");
        fetch_callback(Some(match_with_url(gurl(
            "https://example.com/settings/password",
        ))));
        assert_eq!(fixture.calls(), vec![false]);
        assert_eq!(
            fixture.state.change_password_url_override(),
            gurl("https://example.com/settings/password")
        );
    });
}
