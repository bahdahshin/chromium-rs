// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `v5_update_protocol_manager`, ported from
//! `v5_update_protocol_manager_unittest.cc`, with the same inputs and expected
//! values, in the same order.
//!
//! The C++ fixture runs the timers of a mock-time task environment and answers
//! requests with `network::TestURLLoaderFactory`. Here, [`fast_forward_by`] runs
//! the timers that are due within the time, each at its deadline, on a
//! [`TestClock`]. The requests come from a fake factory, and the tests answer
//! them with [`simulate_response`], as the C++ tests do with
//! `SimulateResponseForPendingRequest`.
//!
//! The histograms are the process-wide sink. Each test reads only the samples
//! recorded after it started, with [`Tester`], as `HistogramTester` does.

use std::cell::RefCell;

use chromium_base::feature::FeatureList;
use chromium_base::strings::{base64url_decode, Base64UrlDecodePolicy};
use chromium_base::time::{Clock, TestClock};
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    BatchGetHashListsRequest, BatchGetHashListsResponse, Duration as ProtoDuration, HashList,
    RiceDeltaEncoded128Bit, RiceDeltaEncoded32Bit, RiceDeltaEncoded64Bit,
};
use components_safe_browsing_s2::features::LOCAL_LISTS_USE_S_BV5;
use components_safe_browsing_s4::sb_protocol_manager_util::SbThreatType;
use components_variations_s4::sb_update_protocol_manager::{
    TIMER_START_INTERVAL_SEC_MAX, TIMER_START_INTERVAL_SEC_MAX_FAST_UPDATE,
    TIMER_START_INTERVAL_SEC_MIN, TIMER_START_INTERVAL_SEC_MIN_FAST_UPDATE,
};
use net_base_s2::net_error_list::ERR_CONNECTION_RESET;

use super::*;

/// `net::HTTP_NO_CONTENT`.
const HTTP_NO_CONTENT: i32 = 204;

/// `ExpectedV5Update`: a list that the callback must receive, with its version
/// and whether the update is partial.
struct ExpectedV5Update {
    list_id: ListIdentifier,
    version: &'static str,
    partial_update: bool,
}

/// The random numbers of a test: always the lowest or always the highest value
/// of each range, so the intervals are known.
struct FixedRandom {
    max: bool,
}

impl Random for FixedRandom {
    fn next_u64(&self) -> u64 {
        0
    }

    fn int_in(&self, min: i32, max: i32) -> i32 {
        if self.max {
            max
        } else {
            min
        }
    }
}

/// The result of the request that is in flight, as its `SimpleURLLoader` gives
/// it. The test sets it when it answers the request.
#[derive(Default)]
struct RequestStatus {
    net_error: Cell<i32>,
    response_code: Cell<i32>,
}

/// A request that is in flight.
struct FakeRequest(Rc<RequestStatus>);

impl UpdateRequest for FakeRequest {
    fn net_error(&self) -> i32 {
        self.0.net_error.get()
    }

    fn response_code(&self) -> i32 {
        self.0.response_code.get()
    }
}

/// Starts the requests of a test. It keeps the request specs, and the status of
/// the last request, which stays pending until the test answers it.
struct RecordingFactory {
    specs: Rc<RefCell<Vec<UpdateRequestSpec>>>,
    last: Rc<RefCell<Option<Rc<RequestStatus>>>>,
}

impl UpdateRequestFactory for RecordingFactory {
    fn start(&mut self, spec: UpdateRequestSpec) -> Box<dyn UpdateRequest> {
        self.specs.borrow_mut().push(spec);
        let status = Rc::new(RequestStatus::default());
        *self.last.borrow_mut() = Some(status.clone());
        Box::new(FakeRequest(status))
    }
}

/// The fixture of `V5UpdateProtocolManagerTest`.
struct Fixture {
    pm: V5UpdateProtocolManager,
    clock: TestClock,
    features: Rc<FeatureList>,
    /// The hash lists that the update callback received, one map per update.
    updates: Rc<RefCell<Vec<HashMap<ListIdentifier, HashList>>>>,
    /// The request specs that the manager started.
    requests: Rc<RefCell<Vec<UpdateRequestSpec>>>,
    last_status: Rc<RefCell<Option<Rc<RequestStatus>>>>,
    /// `store_state_map_`: the version of each list of the client.
    store_state_map: StoreStateMap,
}

/// The features of the tests: `LOCAL_LISTS_USE_S_BV5` is on, as the C++ fixture
/// enables it.
fn enabled_features() -> Rc<FeatureList> {
    let mut features = FeatureList::default();
    features.set_enabled(&LOCAL_LISTS_USE_S_BV5, true);
    Rc::new(features)
}

/// `GetTestSBProtocolConfig`.
fn test_config(disable_auto_update: bool) -> SbProtocolConfig {
    SbProtocolConfig {
        client_name: "unittest".to_owned(),
        disable_auto_update,
        key_param: String::new(),
        version: "1.0".to_owned(),
    }
}

/// The store state map of `SetUp`: the malware and unwanted software lists.
fn initial_store_state_map(features: &FeatureList) -> StoreStateMap {
    let mut map = StoreStateMap::new();
    map.insert(
        ListIdentifier::new_v5(features, SbThreatType::UrlMalware),
        b"initial_state_1".to_vec(),
    );
    map.insert(
        ListIdentifier::new_v5(features, SbThreatType::UrlUnwanted),
        b"initial_state_2".to_vec(),
    );
    map
}

/// `CreateProtocolManager`, with the default command line and the lowest random
/// numbers.
fn create_protocol_manager(disable_auto_update: bool) -> Fixture {
    create_with(disable_auto_update, false, None)
}

/// `CreateProtocolManager` with the random numbers and the command line that
/// the test needs.
fn create_with(
    disable_auto_update: bool,
    random_max: bool,
    command_line: Option<&CommandLine>,
) -> Fixture {
    let clock = TestClock::default();
    let features = enabled_features();
    let updates = Rc::new(RefCell::new(Vec::new()));
    let requests = Rc::new(RefCell::new(Vec::new()));
    let last_status = Rc::new(RefCell::new(None));
    let update_sink = updates.clone();
    let pm = V5UpdateProtocolManager::new(
        test_config(disable_auto_update),
        Box::new(move |lists| update_sink.borrow_mut().push(lists)),
        command_line,
        V5UpdateDeps {
            url_loader_factory: None,
            random: Rc::new(FixedRandom { max: random_max }),
            clock: Rc::new(clock.clone()),
            request_factory: Box::new(RecordingFactory {
                specs: requests.clone(),
                last: last_status.clone(),
            }),
            features: features.clone(),
            api_key: String::new(),
        },
    );
    let store_state_map = initial_store_state_map(&features);
    Fixture {
        pm,
        clock,
        features,
        updates,
        requests,
        last_status,
        store_state_map,
    }
}

/// A duration of `n` minutes.
fn minutes(n: i64) -> TimeDelta {
    TimeDelta::from_secs(60 * n)
}

/// `GetExpectedV5UpdateResponse`: the serialized response for the lists of the
/// client. A list in `expected` gets its version, and the others get
/// `new_state`. `minimum_wait` is set on every list when it is given.
fn get_expected_v5_update_response(
    f: &Fixture,
    expected: &[ExpectedV5Update],
    minimum_wait: Option<TimeDelta>,
) -> Vec<u8> {
    let mut hash_lists = Vec::new();
    for list_id in f.store_state_map.keys() {
        let mut hash_list = HashList {
            name: get_v5_list_name(&f.features, list_id),
            ..HashList::default()
        };
        match expected.iter().find(|update| update.list_id == *list_id) {
            Some(update) => {
                hash_list.version = update.version.as_bytes().to_vec();
                hash_list.partial_update = update.partial_update;
            }
            None => {
                hash_list.version = b"new_state".to_vec();
                hash_list.partial_update = false;
            }
        }
        if let Some(wait) = minimum_wait {
            hash_list.minimum_wait_duration = Some(ProtoDuration {
                seconds: wait.in_millis() / 1000,
                nanos: 0,
                unknown_fields: Vec::new(),
            });
        }
        hash_lists.push(hash_list);
    }
    BatchGetHashListsResponse {
        hash_lists,
        ..BatchGetHashListsResponse::default()
    }
    .encode()
}

/// `ValidateV5UpdateResults` for one update: the lists are the expected ones,
/// with the expected versions and partial flags.
fn validate_update(response: &HashMap<ListIdentifier, HashList>, expected: &[ExpectedV5Update]) {
    assert_eq!(expected.len(), response.len());
    for update in expected {
        let list = response
            .get(&update.list_id)
            .expect("the list is in the callback");
        assert_eq!(update.version.as_bytes(), list.version.as_slice());
        assert_eq!(update.partial_update, list.partial_update);
    }
}

/// Advances the clock to `deadline`, when it is later than now.
fn advance_to(clock: &TestClock, deadline: TimeTicks) {
    let now = clock.now_ticks();
    if deadline > now {
        clock.advance(deadline - now);
    }
}

/// `FastForwardBy`: runs the timers that are due within `delta`, each at its
/// deadline and in deadline order, and then ends `delta` later. A timer that a
/// timer starts is run too, if it is due in time.
fn fast_forward_by(f: &mut Fixture, delta: TimeDelta) {
    let target = f.clock.now_ticks() + delta;
    loop {
        let due = [f.pm.update_deadline.get(), f.pm.timeout_deadline]
            .into_iter()
            .flatten()
            .filter(|deadline| *deadline <= target)
            .min();
        let Some(deadline) = due else {
            break;
        };
        advance_to(&f.clock, deadline);
        f.pm.run_timeout_if_due();
        f.pm.run_update_timer_if_due();
    }
    advance_to(&f.clock, target);
}

/// `SimulateResponseForPendingRequest`: answers the request in flight with the
/// given network error, response code and body.
fn simulate_response(f: &mut Fixture, net_error: i32, response_code: i32, body: Option<Vec<u8>>) {
    assert!(f.pm.pending.is_some(), "a request must be pending");
    let status = f
        .last_status
        .borrow()
        .clone()
        .expect("a request was started");
    status.net_error.set(net_error);
    status.response_code.set(response_code);
    f.pm.on_url_loader_complete(body);
}

/// Answers the request in flight with a 200 response that has `body`.
fn respond_ok(f: &mut Fixture, body: Vec<u8>) {
    simulate_response(f, NET_OK, HTTP_OK, Some(body));
}

/// `ScheduleNextUpdate` with a copy of the store state map of the fixture.
fn schedule(f: &mut Fixture) {
    let map = f.store_state_map.clone();
    f.pm.schedule_next_update(map);
}

/// The histograms that the tests check. Every name that a test reads is here,
/// so that [`Tester`] can record where each one stands at the start.
const TRACKED_HISTOGRAMS: &[&str] = &[
    "SafeBrowsing.V5Update.Result",
    "SafeBrowsing.SBUpdate.Result",
    "SafeBrowsing.V5Update.Network.Result",
    "SafeBrowsing.SBUpdate.Network.Result",
    "SafeBrowsing.V5Update.Network.Time",
    "SafeBrowsing.SBUpdate.Network.Time",
    "SafeBrowsing.V5Update.Network.TimedOut",
    "SafeBrowsing.SBUpdate.Network.TimedOut",
    "SafeBrowsing.V5Update.ResponseSizeKB",
    "SafeBrowsing.SBUpdate.ResponseSizeKB",
    "SafeBrowsing.V5Update.Parse.Result",
    "SafeBrowsing.V5Update.RiceInputValidationResult",
    "SafeBrowsing.V5Update.UnexpectedMinimumWaitDuration",
    "SafeBrowsing.SBUpdate.NextUpdateInterval",
    "SafeBrowsing.V5Update.NextUpdateInterval",
];

/// `base::HistogramTester`: the samples that a test sees are the ones recorded
/// after the tester was made.
struct Tester {
    start: Vec<usize>,
}

impl Tester {
    fn new() -> Self {
        Self {
            start: TRACKED_HISTOGRAMS
                .iter()
                .map(|name| histograms().total(name))
                .collect(),
        }
    }

    /// The samples of `name` that were recorded since the tester was made.
    fn samples(&self, name: &str) -> Vec<i64> {
        let index = TRACKED_HISTOGRAMS
            .iter()
            .position(|tracked| *tracked == name)
            .expect("the histogram is tracked");
        let all = histograms().samples(name);
        all.get(self.start[index]..)
            .map(<[i64]>::to_vec)
            .unwrap_or_default()
    }

    /// `ExpectUniqueSample(name, value, 1)`.
    fn expect_unique(&self, name: &str, value: i64) {
        assert_eq!(vec![value], self.samples(name), "{name}");
    }

    /// `ExpectTotalCount(name, count)`.
    fn expect_total(&self, name: &str, count: usize) {
        assert_eq!(count, self.samples(name).len(), "{name}");
    }

    /// `ExpectBucketCount(name, value, count)`.
    fn expect_bucket_count(&self, name: &str, value: i64, count: usize) {
        let found = self.samples(name).iter().filter(|s| **s == value).count();
        assert_eq!(count, found, "{name}");
    }
}

/// The serialized update request of the mapping, as `GetBase64SerializedUpdateRequestProto`.
fn request_for(features: &FeatureList, mapping: &[ListIdentifierAndVersion]) -> String {
    V5UpdateProtocolManager::get_base64_serialized_update_request_proto(features, mapping)
}

#[test]
fn test_disable_auto_updates() {
    let mut f = create_protocol_manager(true);

    schedule(&mut f);
    assert!(!f.pm.is_update_scheduled());
    assert!(f.pm.pending.is_none());
}

#[test]
fn test_enable_auto_updates() {
    let mut f = create_protocol_manager(false);

    schedule(&mut f);
    assert!(f.pm.is_update_scheduled());
    assert!(f.pm.pending.is_none());
}

#[test]
fn test_get_updates_error_handling_network() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    assert_eq!(0, f.pm.backoff_entry.failure_count());
    schedule(&mut f);
    fast_forward_by(&mut f, minutes(10));

    assert!(!f.pm.is_update_scheduled());

    // One request was started, without the cache and without credentials.
    {
        let requests = f.requests.borrow();
        assert_eq!(1, requests.len());
        assert!(requests[0].disable_cache);
        assert!(requests[0].omit_credentials);
    }

    simulate_response(&mut f, ERR_CONNECTION_RESET, 0, None);

    assert_eq!(1, f.pm.backoff_entry.failure_count());
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::NetworkError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::NetworkError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Network.Result",
        i64::from(ERR_CONNECTION_RESET),
    );
    tester.expect_unique(
        "SafeBrowsing.SBUpdate.Network.Result",
        i64::from(ERR_CONNECTION_RESET),
    );
    tester.expect_total("SafeBrowsing.V5Update.Network.Time", 1);
    tester.expect_unique("SafeBrowsing.V5Update.Network.TimedOut", 0);
    tester.expect_total("SafeBrowsing.SBUpdate.Network.Time", 1);
    tester.expect_unique("SafeBrowsing.SBUpdate.Network.TimedOut", 0);

    // The callback was not called.
    assert!(f.updates.borrow().is_empty());
}

#[test]
fn test_get_updates_error_handling_timeout() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    assert_eq!(0, f.pm.backoff_entry.failure_count());
    schedule(&mut f);
    assert!(f.pm.is_update_scheduled());

    // Update should start running within 5 minutes.
    let mut update_fired = false;
    for _ in 0..5 {
        fast_forward_by(&mut f, minutes(1));
        if !f.pm.is_update_scheduled() {
            update_fired = true;
            break;
        }
    }
    assert!(update_fired);
    assert!(!f.pm.is_update_scheduled());

    // Update should time out after 15 minutes.
    fast_forward_by(&mut f, minutes(15));
    assert!(f.pm.is_update_scheduled());
    assert_eq!(1, f.pm.backoff_entry.failure_count());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::NetworkError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::NetworkError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Network.Result",
        i64::from(ERR_TIMED_OUT),
    );
    tester.expect_total("SafeBrowsing.SBUpdate.Network.Result", 0);
    tester.expect_total("SafeBrowsing.V5Update.Network.Time", 1);
    tester.expect_unique("SafeBrowsing.V5Update.Network.TimedOut", 1);
    tester.expect_total("SafeBrowsing.SBUpdate.Network.Time", 1);
    tester.expect_unique("SafeBrowsing.SBUpdate.Network.TimedOut", 1);

    // The callback was not called.
    assert!(f.updates.borrow().is_empty());
}

#[test]
fn test_get_updates_error_handling_response_code() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    assert_eq!(0, f.pm.backoff_entry.failure_count());
    schedule(&mut f);
    fast_forward_by(&mut f, minutes(10));

    assert!(!f.pm.is_update_scheduled());

    simulate_response(&mut f, NET_OK, HTTP_NO_CONTENT, Some(Vec::new()));

    assert_eq!(1, f.pm.backoff_entry.failure_count());
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::HttpError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::HttpError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Network.Result",
        i64::from(HTTP_NO_CONTENT),
    );
    tester.expect_unique(
        "SafeBrowsing.SBUpdate.Network.Result",
        i64::from(HTTP_NO_CONTENT),
    );
}

#[test]
fn test_get_updates_with_one_backoff() {
    let features = enabled_features();
    let malware = ListIdentifier::new_v5(&features, SbThreatType::UrlMalware);
    let uws = ListIdentifier::new_v5(&features, SbThreatType::UrlUnwanted);
    let expected_updates = vec![
        ExpectedV5Update {
            list_id: malware,
            version: "new_state_1",
            partial_update: true,
        },
        ExpectedV5Update {
            list_id: uws,
            version: "new_state_2",
            partial_update: true,
        },
    ];

    let mut f = create_protocol_manager(false);

    assert_eq!(0, f.pm.backoff_entry.failure_count());
    schedule(&mut f);
    fast_forward_by(&mut f, minutes(10));

    assert!(!f.pm.is_update_scheduled());

    // Fail the first update.
    simulate_response(&mut f, NET_OK, HTTP_NO_CONTENT, Some(Vec::new()));

    // One error detected.
    assert_eq!(1, f.pm.backoff_entry.failure_count());
    // New update automatically scheduled.
    assert!(f.pm.is_update_scheduled());

    fast_forward_by(&mut f, minutes(14));
    // Backoff still going for at least the first 15 minutes.
    assert!(f.pm.is_update_scheduled());
    // Backoff completes after maximum 30 minutes.
    let mut update_fired = false;
    for _ in 0..16 {
        fast_forward_by(&mut f, minutes(1));
        if !f.pm.is_update_scheduled() {
            update_fired = true;
            break;
        }
    }
    assert!(update_fired);

    // Succeed on second update.
    let response_data = get_expected_v5_update_response(&f, &expected_updates, None);
    respond_ok(&mut f, response_data);

    // Error goes back to 0.
    assert_eq!(0, f.pm.backoff_entry.failure_count());
    // No new update automatically scheduled.
    assert!(!f.pm.is_update_scheduled());

    let updates = f.updates.borrow();
    assert_eq!(1, updates.len());
    validate_update(&updates[0], &expected_updates);
}

#[test]
fn test_get_base64_serialized_update_request_proto_platform_specific_lists() {
    let features = enabled_features();
    let mapping = vec![
        ListIdentifierAndVersion::new(
            ListIdentifier::new_v5(&features, SbThreatType::UrlMalware),
            b"version_1".to_vec(),
        ),
        ListIdentifierAndVersion::new(
            ListIdentifier::new_v5(&features, SbThreatType::UrlPhishing),
            b"version_2".to_vec(),
        ),
        ListIdentifierAndVersion::new(
            ListIdentifier::new_v5(&features, SbThreatType::UrlUnwanted),
            b"version_3".to_vec(),
        ),
    ];
    let encoded_request = request_for(&features, &mapping);
    let decoded_request = base64url_decode(&encoded_request, Base64UrlDecodePolicy::RequirePadding)
        .expect("the request is base64url with padding");

    let request = BatchGetHashListsRequest::decode(&decoded_request)
        .expect("the request is a BatchGetHashListsRequest");
    assert_eq!(3, request.names.len());
    assert_eq!(3, request.version.len());
    assert_eq!("mw-4b", request.names[0]);
    assert_eq!("se-4b", request.names[1]);
    assert_eq!("uws-4b", request.names[2]);
    assert_eq!(b"version_1".to_vec(), request.version[0]);
    assert_eq!(b"version_2".to_vec(), request.version[1]);
    assert_eq!(b"version_3".to_vec(), request.version[2]);

    assert!(request.size_constraints.is_none());
}

#[test]
fn test_base64_encoding_uses_url_encoding() {
    // Picked by generating random strings until one led to a '-' in the base64
    // url encoded request output.
    let features = enabled_features();
    let magic_string = "ANo>Qqel>C";
    let billing = ListIdentifier::new_v5(&features, SbThreatType::Billing);
    let mapping = vec![ListIdentifierAndVersion::new(
        billing,
        magic_string.as_bytes().to_vec(),
    )];
    let encoded_request_with_minus = request_for(&features, &mapping);
    let expected = "CgViaS00YhIKQU5vPlFxZWw-Qw==";
    assert!(encoded_request_with_minus.contains('-'));
    assert_eq!(expected, encoded_request_with_minus);
}

#[test]
fn test_get_updates_no_error() {
    let tester = Tester::new();
    let features = enabled_features();
    let malware = ListIdentifier::new_v5(&features, SbThreatType::UrlMalware);
    let mut f = create_protocol_manager(false);
    let mut map = StoreStateMap::new();
    map.insert(malware, b"initial_state_1".to_vec());
    f.store_state_map = map;
    let expected_updates = vec![ExpectedV5Update {
        list_id: malware,
        version: "new_state_1",
        partial_update: true,
    }];

    assert_eq!(0, f.pm.backoff_entry.failure_count());
    schedule(&mut f);
    assert!(f.pm.is_update_scheduled());
    fast_forward_by(&mut f, minutes(10));
    assert!(!f.pm.is_update_scheduled());

    let response_data = get_expected_v5_update_response(&f, &expected_updates, None);
    respond_ok(&mut f, response_data.clone());

    assert_eq!(0, f.pm.backoff_entry.failure_count());
    assert!(!f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::Success as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::Status200 as i64,
    );
    tester.expect_unique("SafeBrowsing.V5Update.Network.Result", i64::from(HTTP_OK));
    tester.expect_unique("SafeBrowsing.SBUpdate.Network.Result", i64::from(HTTP_OK));
    tester.expect_total("SafeBrowsing.V5Update.Network.Time", 1);
    tester.expect_unique("SafeBrowsing.V5Update.Network.TimedOut", 0);
    tester.expect_total("SafeBrowsing.SBUpdate.Network.Time", 1);
    tester.expect_unique("SafeBrowsing.SBUpdate.Network.TimedOut", 0);
    let size_kb = (response_data.len() / 1024) as i64;
    tester.expect_unique("SafeBrowsing.V5Update.ResponseSizeKB", size_kb);
    tester.expect_unique("SafeBrowsing.SBUpdate.ResponseSizeKB", size_kb);
    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::Success as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.RiceInputValidationResult",
        V5InputValidationResult::Success as i64,
    );

    let updates = f.updates.borrow();
    assert_eq!(1, updates.len());
    validate_update(&updates[0], &expected_updates);
}

#[test]
fn test_post_processing_time_adjustment() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    // Set initial conditions.
    f.pm.base.next_update_interval = TimeDelta::from_secs(60);
    f.pm.base.last_response_time = f.clock.now();

    // Simulate 10 seconds of post-processing time.
    fast_forward_by(&mut f, TimeDelta::from_secs(10));

    // Call GetNextUpdateInterval with no backoff.
    let interval = f.pm.get_next_update_interval(false);

    // Verify it is adjusted.
    assert_eq!(TimeDelta::from_secs(50), interval);

    // Verify histogram logging.
    tester.expect_unique("SafeBrowsing.SBUpdate.NextUpdateInterval", 60_000);
    tester.expect_unique("SafeBrowsing.V5Update.NextUpdateInterval", 60_000);
}

#[test]
fn test_response_parsing_minimum_wait_duration() {
    let features = enabled_features();
    let malware = SbThreatType::UrlMalware;
    let uws = SbThreatType::UrlUnwanted;
    let phishing = SbThreatType::UrlPhishing;
    let seven_days_sec = TimeDelta::from_days(7).in_millis() / 1000;

    // The duration of each list is (seconds, nanos), or None when it is unset.
    struct TestCase {
        test_case_name: &'static str,
        lists_and_durations: Vec<(SbThreatType, Option<(i64, i32)>)>,
        expected_duration_or_error: Result<TimeDelta, V5ParseResult>,
        has_unexpected_wait_duration: Option<bool>,
    }

    let test_cases = vec![
        TestCase {
            test_case_name: "Valid wait duration",
            lists_and_durations: vec![(malware, Some((60, 0)))],
            expected_duration_or_error: Ok(TimeDelta::from_secs(60)),
            has_unexpected_wait_duration: Some(false),
        },
        TestCase {
            test_case_name: "Unset wait duration",
            lists_and_durations: vec![(malware, None)],
            expected_duration_or_error: Ok(TimeDelta::default()),
            has_unexpected_wait_duration: Some(true),
        },
        TestCase {
            test_case_name: "Zero wait duration",
            lists_and_durations: vec![(malware, Some((0, 0)))],
            expected_duration_or_error: Ok(TimeDelta::default()),
            has_unexpected_wait_duration: Some(true),
        },
        TestCase {
            test_case_name: "Negative wait duration",
            lists_and_durations: vec![(malware, Some((-60, 0)))],
            expected_duration_or_error: Err(V5ParseResult::NegativeDurationError),
            has_unexpected_wait_duration: None,
        },
        TestCase {
            test_case_name: "Int64Min wait duration",
            lists_and_durations: vec![(malware, Some((i64::MIN, 0)))],
            expected_duration_or_error: Err(V5ParseResult::NegativeDurationError),
            has_unexpected_wait_duration: None,
        },
        TestCase {
            test_case_name: "Negative sub-microsecond nanos",
            lists_and_durations: vec![(malware, Some((0, -500)))],
            expected_duration_or_error: Err(V5ParseResult::NegativeDurationError),
            has_unexpected_wait_duration: None,
        },
        TestCase {
            test_case_name: "Negative seconds with large positive nanos",
            lists_and_durations: vec![(malware, Some((-1, i32::MAX)))],
            expected_duration_or_error: Err(V5ParseResult::NegativeDurationError),
            has_unexpected_wait_duration: None,
        },
        TestCase {
            test_case_name: "7 days plus nanos capped",
            lists_and_durations: vec![(malware, Some((seven_days_sec, 500_000_000)))],
            expected_duration_or_error: Ok(TimeDelta::from_days(7)),
            has_unexpected_wait_duration: Some(false),
        },
        TestCase {
            test_case_name: "Int64Max wait duration capped",
            lists_and_durations: vec![(malware, Some((i64::MAX, 0)))],
            expected_duration_or_error: Ok(TimeDelta::from_days(7)),
            has_unexpected_wait_duration: Some(false),
        },
        TestCase {
            test_case_name: "Multiple wait durations",
            lists_and_durations: vec![
                (malware, Some((120, 0))),
                (uws, Some((60, 0))),
                (phishing, Some((180, 0))),
            ],
            expected_duration_or_error: Ok(TimeDelta::from_secs(60)),
            has_unexpected_wait_duration: Some(false),
        },
        TestCase {
            test_case_name: "Multiple wait durations with unset",
            lists_and_durations: vec![
                (malware, Some((120, 0))),
                (uws, None),
                (phishing, Some((180, 0))),
            ],
            expected_duration_or_error: Ok(TimeDelta::default()),
            has_unexpected_wait_duration: Some(true),
        },
        TestCase {
            test_case_name: "Multiple wait durations all exceeding cap",
            lists_and_durations: vec![
                (malware, Some((i64::MAX, 0))),
                (uws, Some((TimeDelta::from_days(10).in_millis() / 1000, 0))),
            ],
            expected_duration_or_error: Ok(TimeDelta::from_days(7)),
            has_unexpected_wait_duration: Some(false),
        },
    ];

    for test_case in test_cases {
        let tester = Tester::new();
        let f = create_protocol_manager(false);
        let mut response = BatchGetHashListsResponse::default();
        let mut lists = Vec::new();

        for (threat_type, duration_opt) in &test_case.lists_and_durations {
            let list_id = ListIdentifier::new_v5(&features, *threat_type);
            let mut hash_list = HashList {
                name: get_v5_list_name(&features, &list_id),
                ..HashList::default()
            };
            if let Some((seconds, nanos)) = *duration_opt {
                hash_list.minimum_wait_duration = Some(ProtoDuration {
                    seconds,
                    nanos,
                    unknown_fields: Vec::new(),
                });
            }
            response.hash_lists.push(hash_list);
            lists.push(ListIdentifierAndVersion::new(list_id, b"state".to_vec()));
        }

        let response_data = response.encode();
        let parsed =
            f.pm.parse_update_response(Some(&response_data), &lists)
                .map(|parsed| parsed.minimum_wait_duration);
        assert_eq!(
            test_case.expected_duration_or_error, parsed,
            "{}",
            test_case.test_case_name
        );

        match test_case.has_unexpected_wait_duration {
            Some(value) => tester.expect_unique(
                "SafeBrowsing.V5Update.UnexpectedMinimumWaitDuration",
                i64::from(value),
            ),
            None => tester.expect_total("SafeBrowsing.V5Update.UnexpectedMinimumWaitDuration", 0),
        }
    }
}

#[test]
fn test_back_to_back_get_updates_without_wait_duration() {
    let features = enabled_features();
    let malware = ListIdentifier::new_v5(&features, SbThreatType::UrlMalware);
    let mut f = create_protocol_manager(false);
    let mut map = StoreStateMap::new();
    map.insert(malware, b"initial_state_1".to_vec());
    f.store_state_map = map;
    let expected_updates = vec![ExpectedV5Update {
        list_id: malware,
        version: "new_state_1",
        partial_update: true,
    }];

    assert_eq!(0, f.pm.backoff_entry.failure_count());

    // Update #1
    schedule(&mut f);
    assert!(f.pm.is_update_scheduled());
    fast_forward_by(&mut f, minutes(10));
    assert!(!f.pm.is_update_scheduled());

    let response_data = get_expected_v5_update_response(&f, &expected_updates, None);
    respond_ok(&mut f, response_data.clone());

    assert_eq!(0, f.pm.backoff_entry.failure_count());
    assert!(!f.pm.is_update_scheduled());

    // Update #2
    schedule(&mut f);

    assert!(f.pm.is_update_scheduled());
    fast_forward_by(&mut f, TimeDelta::from_secs(1));
    assert!(!f.pm.is_update_scheduled());

    respond_ok(&mut f, response_data);

    assert_eq!(0, f.pm.backoff_entry.failure_count());
    assert!(!f.pm.is_update_scheduled());

    // The callback was called for both updates.
    let updates = f.updates.borrow();
    assert_eq!(2, updates.len());
    for update in updates.iter() {
        validate_update(update, &expected_updates);
    }
}

#[test]
fn test_back_to_back_get_updates_with_wait_duration() {
    let features = enabled_features();
    let malware = ListIdentifier::new_v5(&features, SbThreatType::UrlMalware);
    let mut f = create_protocol_manager(false);
    let mut map = StoreStateMap::new();
    map.insert(malware, b"initial_state_1".to_vec());
    f.store_state_map = map;
    let expected_updates = vec![ExpectedV5Update {
        list_id: malware,
        version: "new_state_1",
        partial_update: true,
    }];

    assert_eq!(0, f.pm.backoff_entry.failure_count());

    // Update #1
    schedule(&mut f);
    assert!(f.pm.is_update_scheduled());
    fast_forward_by(&mut f, minutes(10));
    assert!(!f.pm.is_update_scheduled());

    let response_data = get_expected_v5_update_response(&f, &expected_updates, Some(minutes(10)));
    respond_ok(&mut f, response_data.clone());

    assert_eq!(0, f.pm.backoff_entry.failure_count());
    assert!(!f.pm.is_update_scheduled());

    // Update #2
    schedule(&mut f);

    assert!(f.pm.is_update_scheduled());
    fast_forward_by(&mut f, minutes(9));
    assert!(f.pm.is_update_scheduled());
    fast_forward_by(&mut f, minutes(2));
    assert!(!f.pm.is_update_scheduled());

    respond_ok(&mut f, response_data);

    assert_eq!(0, f.pm.backoff_entry.failure_count());
    assert!(!f.pm.is_update_scheduled());

    // The callback was called for both updates.
    let updates = f.updates.borrow();
    assert_eq!(2, updates.len());
    for update in updates.iter() {
        validate_update(update, &expected_updates);
    }
}

#[test]
fn test_response_parsing_invalid_proto() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    schedule(&mut f);
    fast_forward_by(&mut f, minutes(10));

    assert!(!f.pm.is_update_scheduled());
    respond_ok(&mut f, b"invalid_proto_data".to_vec());
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::ParseFromStringError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::Status200 as i64,
        1,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::ParseError as i64,
        1,
    );

    // The callback was not called.
    assert!(f.updates.borrow().is_empty());
}

#[test]
fn test_response_parsing_mismatched_size() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    // Request has 1 list.
    let malware = ListIdentifier::new_v5(&f.features, SbThreatType::UrlMalware);
    let mut small_store_state_map = StoreStateMap::new();
    small_store_state_map.insert(malware, b"initial_state_1".to_vec());

    // Response has 2 lists.
    let list1 = HashList {
        name: get_v5_list_name(&f.features, &malware),
        version: b"new_state_1".to_vec(),
        partial_update: false,
        ..HashList::default()
    };
    let uws = ListIdentifier::new_v5(&f.features, SbThreatType::UrlUnwanted);
    let list2 = HashList {
        name: get_v5_list_name(&f.features, &uws),
        version: b"new_state_2".to_vec(),
        partial_update: false,
        ..HashList::default()
    };
    let response_data = BatchGetHashListsResponse {
        hash_lists: vec![list1, list2],
        ..BatchGetHashListsResponse::default()
    }
    .encode();

    f.pm.schedule_next_update(small_store_state_map);
    fast_forward_by(&mut f, minutes(10));

    assert!(!f.pm.is_update_scheduled());
    respond_ok(&mut f, response_data);
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::MismatchedSizeError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::Status200 as i64,
        1,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::ParseError as i64,
        1,
    );

    // The callback was not called.
    assert!(f.updates.borrow().is_empty());
}

/// Schedules an update for `store` (a single list), runs it, and answers it with
/// `response`, as the parse tests below do.
fn run_single_list_response(
    f: &mut Fixture,
    store: StoreStateMap,
    response: BatchGetHashListsResponse,
) {
    f.pm.schedule_next_update(store);
    fast_forward_by(f, minutes(10));
    assert!(!f.pm.is_update_scheduled());
    respond_ok(f, response.encode());
}

#[test]
fn test_response_parsing_mismatched_name() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    let malware = ListIdentifier::new_v5(&f.features, SbThreatType::UrlMalware);
    let mut store = StoreStateMap::new();
    store.insert(malware, b"state".to_vec());

    let uws = ListIdentifier::new_v5(&f.features, SbThreatType::UrlUnwanted);
    let response = BatchGetHashListsResponse {
        hash_lists: vec![HashList {
            name: get_v5_list_name(&f.features, &uws),
            ..HashList::default()
        }],
        ..BatchGetHashListsResponse::default()
    };

    run_single_list_response(&mut f, store, response);
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::MismatchedNameError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::Status200 as i64,
        1,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::ParseError as i64,
        1,
    );

    // The callback was not called.
    assert!(f.updates.borrow().is_empty());
}

#[test]
fn test_response_parsing_empty_name() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    let malware = ListIdentifier::new_v5(&f.features, SbThreatType::UrlMalware);
    let mut store = StoreStateMap::new();
    store.insert(malware, b"state".to_vec());

    let response = BatchGetHashListsResponse {
        hash_lists: vec![HashList {
            name: String::new(),
            ..HashList::default()
        }],
        ..BatchGetHashListsResponse::default()
    };

    run_single_list_response(&mut f, store, response);
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::MismatchedNameError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::Status200 as i64,
        1,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::ParseError as i64,
        1,
    );

    // The callback was not called.
    assert!(f.updates.borrow().is_empty());
}

#[test]
fn test_response_parsing_mismatched_prefix_length() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    let malware = ListIdentifier::new_v5(&f.features, SbThreatType::UrlMalware);
    let mut store = StoreStateMap::new();
    store.insert(malware, b"state".to_vec());

    // Malware expects a 4 byte prefix. The response has 8 byte additions.
    let response = BatchGetHashListsResponse {
        hash_lists: vec![HashList {
            name: get_v5_list_name(&f.features, &malware),
            compressed_additions: Some(HashList_CompressedAdditionsOneof::AdditionsEightBytes(
                RiceDeltaEncoded64Bit::default(),
            )),
            ..HashList::default()
        }],
        ..BatchGetHashListsResponse::default()
    };

    run_single_list_response(&mut f, store, response);
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::MismatchedPrefixLengthError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::Status200 as i64,
        1,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::ParseError as i64,
        1,
    );

    // The callback was not called.
    assert!(f.updates.borrow().is_empty());
}

#[test]
fn test_response_parsing_mismatched_prefix_length_alternate() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    let csd = ListIdentifier::new_v5(&f.features, SbThreatType::CsdAllowlist);
    let mut store = StoreStateMap::new();
    store.insert(csd, b"state".to_vec());

    // CSD allowlist expects a 32 byte prefix length. Add 16 bytes additions.
    let response = BatchGetHashListsResponse {
        hash_lists: vec![HashList {
            name: get_v5_list_name(&f.features, &csd),
            compressed_additions: Some(HashList_CompressedAdditionsOneof::AdditionsSixteenBytes(
                RiceDeltaEncoded128Bit::default(),
            )),
            ..HashList::default()
        }],
        ..BatchGetHashListsResponse::default()
    };

    run_single_list_response(&mut f, store, response);
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::MismatchedPrefixLengthError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::Status200 as i64,
        1,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::ParseError as i64,
        1,
    );

    // The callback was not called.
    assert!(f.updates.borrow().is_empty());
}

#[test]
fn test_response_parsing_null_body() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    schedule(&mut f);
    fast_forward_by(&mut f, minutes(10));

    assert!(!f.pm.is_update_scheduled());
    respond_ok(&mut f, Vec::new());
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::ParseFromStringError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::Status200 as i64,
        1,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::ParseError as i64,
        1,
    );

    // The callback was not called.
    assert!(f.updates.borrow().is_empty());
}

#[test]
fn test_response_parsing_invalid_rice_field() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    let malware = ListIdentifier::new_v5(&f.features, SbThreatType::UrlMalware);
    let mut store = StoreStateMap::new();
    store.insert(malware, b"state".to_vec());

    // The additions are four bytes, as malware expects. The rice parameter 2 is
    // below the minimum for the type.
    let response = BatchGetHashListsResponse {
        hash_lists: vec![HashList {
            name: get_v5_list_name(&f.features, &malware),
            compressed_additions: Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(
                RiceDeltaEncoded32Bit {
                    rice_parameter: 2,
                    entries_count: 10,
                    ..RiceDeltaEncoded32Bit::default()
                },
            )),
            ..HashList::default()
        }],
        ..BatchGetHashListsResponse::default()
    };

    run_single_list_response(&mut f, store, response);
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::InvalidRiceFieldError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.RiceInputValidationResult",
        V5InputValidationResult::RiceParameterTooSmall as i64,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::Status200 as i64,
        1,
    );
    tester.expect_bucket_count(
        "SafeBrowsing.SBUpdate.Result",
        V4OperationResult::ParseError as i64,
        1,
    );
}

#[test]
fn test_response_parsing_missing_checksum_additions() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    let malware = ListIdentifier::new_v5(&f.features, SbThreatType::UrlMalware);
    let mut store = StoreStateMap::new();
    store.insert(malware, b"state".to_vec());

    // Add additions (changes) but NO checksum.
    let response = BatchGetHashListsResponse {
        hash_lists: vec![HashList {
            name: get_v5_list_name(&f.features, &malware),
            compressed_additions: Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(
                RiceDeltaEncoded32Bit::default(),
            )),
            ..HashList::default()
        }],
        ..BatchGetHashListsResponse::default()
    };

    run_single_list_response(&mut f, store, response);
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::ChecksumMissingError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
}

#[test]
fn test_response_parsing_missing_checksum_removals_only() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    let malware = ListIdentifier::new_v5(&f.features, SbThreatType::UrlMalware);
    let mut store = StoreStateMap::new();
    store.insert(malware, b"state".to_vec());

    // Add removals (changes) but NO checksum.
    let response = BatchGetHashListsResponse {
        hash_lists: vec![HashList {
            name: get_v5_list_name(&f.features, &malware),
            compressed_removals: Some(RiceDeltaEncoded32Bit::default()),
            ..HashList::default()
        }],
        ..BatchGetHashListsResponse::default()
    };

    run_single_list_response(&mut f, store, response);
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::ChecksumMissingError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
}

#[test]
fn test_response_parsing_invalid_checksum_size() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    let malware = ListIdentifier::new_v5(&f.features, SbThreatType::UrlMalware);
    let mut store = StoreStateMap::new();
    store.insert(malware, b"state".to_vec());

    // Add additions and invalid checksum size (10 bytes).
    let response = BatchGetHashListsResponse {
        hash_lists: vec![HashList {
            name: get_v5_list_name(&f.features, &malware),
            compressed_additions: Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(
                RiceDeltaEncoded32Bit::default(),
            )),
            sha256_checksum: b"0123456789".to_vec(),
            ..HashList::default()
        }],
        ..BatchGetHashListsResponse::default()
    };

    run_single_list_response(&mut f, store, response);
    assert!(f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::ChecksumSizeError as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::ParseError as i64,
    );
}

#[test]
fn test_response_parsing_valid_additions() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    let malware = ListIdentifier::new_v5(&f.features, SbThreatType::UrlMalware);
    let expected_updates = vec![ExpectedV5Update {
        list_id: malware,
        version: "new_state_1",
        partial_update: true,
    }];

    let mut store = StoreStateMap::new();
    store.insert(malware, b"state".to_vec());

    let response = BatchGetHashListsResponse {
        hash_lists: vec![HashList {
            name: get_v5_list_name(&f.features, &malware),
            version: b"new_state_1".to_vec(),
            partial_update: true,
            compressed_additions: Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(
                RiceDeltaEncoded32Bit::default(),
            )),
            sha256_checksum: vec![b'a'; 32],
            ..HashList::default()
        }],
        ..BatchGetHashListsResponse::default()
    };

    run_single_list_response(&mut f, store, response);
    assert!(!f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::Success as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::Success as i64,
    );

    let updates = f.updates.borrow();
    assert_eq!(1, updates.len());
    validate_update(&updates[0], &expected_updates);
}

#[test]
fn test_response_parsing_valid_removals_only() {
    let tester = Tester::new();
    let mut f = create_protocol_manager(false);

    let malware = ListIdentifier::new_v5(&f.features, SbThreatType::UrlMalware);
    let expected_updates = vec![ExpectedV5Update {
        list_id: malware,
        version: "new_state_1",
        partial_update: true,
    }];

    let mut store = StoreStateMap::new();
    store.insert(malware, b"state".to_vec());

    let response = BatchGetHashListsResponse {
        hash_lists: vec![HashList {
            name: get_v5_list_name(&f.features, &malware),
            version: b"new_state_1".to_vec(),
            partial_update: true,
            compressed_removals: Some(RiceDeltaEncoded32Bit::default()),
            sha256_checksum: vec![b'a'; 32],
            ..HashList::default()
        }],
        ..BatchGetHashListsResponse::default()
    };

    run_single_list_response(&mut f, store, response);
    assert!(!f.pm.is_update_scheduled());

    tester.expect_unique(
        "SafeBrowsing.V5Update.Parse.Result",
        V5ParseResult::Success as i64,
    );
    tester.expect_unique(
        "SafeBrowsing.V5Update.Result",
        V5OperationResult::Success as i64,
    );

    let updates = f.updates.borrow();
    assert_eq!(1, updates.len());
    validate_update(&updates[0], &expected_updates);
}

#[test]
fn test_fast_update_command_line_switch() {
    let fast_line = CommandLine::from_argv(["chrome", "--safebrowsing-fast-initial-lists-update"]);

    // Without the switch, the first interval is 60 to 300 seconds.
    let low = create_with(false, false, None);
    assert_eq!(
        TimeDelta::from_secs(i64::from(TIMER_START_INTERVAL_SEC_MIN)),
        low.pm.base.next_update_interval
    );
    let high = create_with(false, true, None);
    assert_eq!(
        TimeDelta::from_secs(i64::from(TIMER_START_INTERVAL_SEC_MAX)),
        high.pm.base.next_update_interval
    );

    // With the switch, the first interval is 10 to 20 seconds.
    let fast_low = create_with(false, false, Some(&fast_line));
    assert_eq!(
        TimeDelta::from_secs(i64::from(TIMER_START_INTERVAL_SEC_MIN_FAST_UPDATE)),
        fast_low.pm.base.next_update_interval
    );
    let fast_high = create_with(false, true, Some(&fast_line));
    assert_eq!(
        TimeDelta::from_secs(i64::from(TIMER_START_INTERVAL_SEC_MAX_FAST_UPDATE)),
        fast_high.pm.base.next_update_interval
    );
}
