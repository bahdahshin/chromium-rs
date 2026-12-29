// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `v4_update_protocol_manager`, ported from
//! `v4_update_protocol_manager_unittest.cc`, with the same inputs and expected
//! values.
//!
//! The C++ tests run the timers of a task runner. Here, `run_pending_tasks`
//! runs the timers that are pending when it is called, each at its deadline,
//! on a [`TestClock`]. The network requests are a fake factory that records
//! the request and never completes it, so the tests give the responses with
//! `on_url_loader_complete_internal`, as the C++ tests do.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TestClock, TimeTicks};
use chromium_base::token::Random;
use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::FetchThreatListUpdatesResponse_ListUpdateResponse_ResponseType as ResponseType;
use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    FetchThreatListUpdatesResponse, FetchThreatListUpdatesResponse_ListUpdateResponse,
    PlatformType, ThreatEntryType, ThreatType,
};
use chromium_proto::wire::Message;
use components_safe_browsing_s1::sb_protocol_config::SbProtocolConfig;
use components_safe_browsing_s3::safe_browsing_prefs::ExtendedReportingLevel;
use components_safe_browsing_s4::sb_protocol_manager_util::{ListIdentifier, StoreStateMap};

use super::*;

/// The random numbers of the tests: the minimum of each range, as the first
/// interval and the backoff then are the least.
struct MinRandom;

impl Random for MinRandom {
    fn next_u64(&self) -> u64 {
        0
    }

    fn int_in(&self, min: i32, _max: i32) -> i32 {
        min
    }
}

/// A request that never completes, as the C++ tests leave the loader alone.
struct FakeRequest;

impl UpdateRequest for FakeRequest {
    fn net_error(&self) -> i32 {
        NET_OK
    }

    fn response_code(&self) -> i32 {
        0
    }
}

/// Records each request that the manager starts.
struct RecordingFactory {
    specs: Rc<RefCell<Vec<UpdateRequestSpec>>>,
}

impl UpdateRequestFactory for RecordingFactory {
    fn start(&mut self, spec: UpdateRequestSpec) -> Box<dyn UpdateRequest> {
        self.specs.borrow_mut().push(spec);
        Box::new(FakeRequest)
    }
}

/// The fixture of `V4UpdateProtocolManagerTest`.
struct Fixture {
    pm: V4UpdateProtocolManager,
    clock: TestClock,
    /// The responses that the update callback received.
    callbacks: Rc<RefCell<Vec<ParsedServerResponse>>>,
    /// The requests that the manager started.
    requests: Rc<RefCell<Vec<UpdateRequestSpec>>>,
}

fn test_config(disable_auto_update: bool) -> SbProtocolConfig {
    SbProtocolConfig {
        client_name: "unittest".to_owned(),
        disable_auto_update,
        key_param: String::new(),
        version: "1.0".to_owned(),
    }
}

/// `CreateProtocolManager`.
fn create_protocol_manager(disable_auto_update: bool, erl: ExtendedReportingLevel) -> Fixture {
    let clock = TestClock::default();
    let callbacks = Rc::new(RefCell::new(Vec::new()));
    let requests = Rc::new(RefCell::new(Vec::new()));
    let callback_sink = callbacks.clone();
    let pm = V4UpdateProtocolManager::new(
        test_config(disable_auto_update),
        Box::new(move |response| callback_sink.borrow_mut().push(response)),
        Some(Box::new(move || erl)),
        None,
        V4UpdateDeps {
            url_loader_factory: None,
            random: Rc::new(MinRandom),
            clock: Rc::new(clock.clone()),
            request_factory: Box::new(RecordingFactory {
                specs: requests.clone(),
            }),
            histograms: chromium_base::metrics::Histograms::default(),
        },
    );
    Fixture {
        pm,
        clock,
        callbacks,
        requests,
    }
}

/// `SetupStoreStates`.
fn setup_store_states() -> StoreStateMap {
    let features = FeatureList::default();
    let mut map = StoreStateMap::new();
    map.insert(
        ListIdentifier::new_v4(
            &features,
            PlatformType::WINDOWS_PLATFORM,
            ThreatEntryType::URL,
            ThreatType::MALWARE_THREAT,
        ),
        b"initial_state_1".to_vec(),
    );
    map.insert(
        ListIdentifier::new_v4(
            &features,
            PlatformType::WINDOWS_PLATFORM,
            ThreatEntryType::URL,
            ThreatType::UNWANTED_SOFTWARE,
        ),
        b"initial_state_2".to_vec(),
    );
    map.insert(
        ListIdentifier::new_v4(
            &features,
            PlatformType::WINDOWS_PLATFORM,
            ThreatEntryType::EXECUTABLE,
            ThreatType::UNWANTED_SOFTWARE,
        ),
        b"initial_state_3".to_vec(),
    );
    map
}

/// `SetupExpectedListUpdateResponse`.
fn setup_expected_list_update_response() -> Vec<FetchThreatListUpdatesResponse_ListUpdateResponse> {
    let lur = |response_type: ResponseType,
               threat_entry_type: ThreatEntryType,
               threat_type: ThreatType,
               state: &str| FetchThreatListUpdatesResponse_ListUpdateResponse {
        platform_type: Some(PlatformType::WINDOWS_PLATFORM),
        response_type: Some(response_type),
        threat_entry_type: Some(threat_entry_type),
        threat_type: Some(threat_type),
        new_client_state: Some(state.as_bytes().to_vec()),
        ..Default::default()
    };
    vec![
        lur(
            ResponseType::PARTIAL_UPDATE,
            ThreatEntryType::URL,
            ThreatType::MALWARE_THREAT,
            "new_state_1",
        ),
        lur(
            ResponseType::PARTIAL_UPDATE,
            ThreatEntryType::URL,
            ThreatType::UNWANTED_SOFTWARE,
            "new_state_2",
        ),
        lur(
            ResponseType::FULL_UPDATE,
            ThreatEntryType::EXECUTABLE,
            ThreatType::MALWARE_THREAT,
            "new_state_3",
        ),
    ]
}

/// `GetExpectedV4UpdateResponse`: the serialized response with these entries.
fn get_expected_v4_update_response(
    expected_lurs: &[FetchThreatListUpdatesResponse_ListUpdateResponse],
) -> Vec<u8> {
    FetchThreatListUpdatesResponse {
        list_update_responses: expected_lurs.to_vec(),
        ..Default::default()
    }
    .encode()
}

/// `ValidateGetUpdatesResults`: checks the response that the callback
/// received, field by field, as the C++ does.
fn validate_get_updates_results(
    f: &Fixture,
    expected_lurs: &[FetchThreatListUpdatesResponse_ListUpdateResponse],
) {
    let callbacks = f.callbacks.borrow();
    assert_eq!(1, callbacks.len(), "the callback should be called once");
    let parsed = &callbacks[0];
    assert_eq!(expected_lurs.len(), parsed.len());
    for (expected, actual) in expected_lurs.iter().zip(parsed.iter()) {
        assert_eq!(expected.platform_type, actual.platform_type);
        assert_eq!(expected.response_type, actual.response_type);
        assert_eq!(expected.threat_entry_type, actual.threat_entry_type);
        assert_eq!(expected.threat_type, actual.threat_type);
        assert_eq!(expected.new_client_state, actual.new_client_state);
    }
}

/// Advances the clock to `deadline`, when it is later than now.
fn advance_to(clock: &TestClock, deadline: TimeTicks) {
    let now = clock.now_ticks();
    if deadline > now {
        clock.advance(deadline - now);
    }
}

/// `RunPendingTasks`: runs the timers that are pending at the call, the
/// timeout first and then the update timer, each at its deadline. A timer that
/// a timer starts runs at the next call, as in the C++ task runner.
fn run_pending_tasks(f: &mut Fixture) {
    let timeout = f.pm.timeout_deadline();
    let update = f.pm.update_timer_deadline();
    if let Some(deadline) = timeout {
        advance_to(&f.clock, deadline);
        f.pm.run_timeout_if_due();
    }
    if let Some(deadline) = update {
        advance_to(&f.clock, deadline);
        f.pm.run_update_timer_if_due();
    }
}

#[test]
fn test_get_updates_error_handling_network() {
    let mut f = create_protocol_manager(false, ExtendedReportingLevel::SberLevelOff);
    // Initial state. No errors.
    assert_eq!(0, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    f.pm.store_state_map = Some(Box::new(setup_store_states()));
    f.pm.issue_update_request();
    assert!(!f.pm.base.is_update_scheduled());

    // Failed request status should result in error.
    f.pm.on_url_loader_complete_internal(
        TimeTicks::default(),
        net_base_s2::net_error_list::ERR_CONNECTION_RESET,
        0,
        &[],
    );
    // Should have recorded one error, but back off multiplier is unchanged.
    assert_eq!(1, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    assert!(f.pm.base.is_update_scheduled());
    // The callback is not called when the request fails.
    assert!(f.callbacks.borrow().is_empty());
}

#[test]
fn test_get_updates_error_handling_response_code() {
    let mut f = create_protocol_manager(false, ExtendedReportingLevel::SberLevelOff);
    // Initial state. No errors.
    assert_eq!(0, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    f.pm.store_state_map = Some(Box::new(setup_store_states()));
    f.pm.issue_update_request();
    assert!(!f.pm.base.is_update_scheduled());

    // HTTP_NO_CONTENT: the response code of anything other than 200 is an error.
    f.pm.on_url_loader_complete_internal(TimeTicks::default(), NET_OK, 204, &[]);
    // Should have recorded one error, but back off multiplier is unchanged.
    assert_eq!(1, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    assert!(f.pm.base.is_update_scheduled());
    assert!(f.callbacks.borrow().is_empty());
}

#[test]
fn test_get_updates_no_error() {
    let mut f = create_protocol_manager(false, ExtendedReportingLevel::SberLevelOff);
    let expected_lurs = setup_expected_list_update_response();
    // Initial state. No errors.
    assert_eq!(0, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    f.pm.store_state_map = Some(Box::new(setup_store_states()));
    f.pm.issue_update_request();
    assert!(!f.pm.base.is_update_scheduled());

    f.pm.on_url_loader_complete_internal(
        TimeTicks::default(),
        NET_OK,
        HTTP_OK,
        &get_expected_v4_update_response(&expected_lurs),
    );
    // No error, back off multiplier is unchanged.
    assert_eq!(0, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    assert!(!f.pm.base.is_update_scheduled());
    validate_get_updates_results(&f, &expected_lurs);
}

#[test]
fn test_get_updates_with_one_backoff() {
    let mut f = create_protocol_manager(false, ExtendedReportingLevel::SberLevelOff);
    let expected_lurs = setup_expected_list_update_response();
    // Initial state. No errors.
    assert_eq!(0, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    f.pm.store_state_map = Some(Box::new(setup_store_states()));
    f.pm.issue_update_request();
    assert!(!f.pm.base.is_update_scheduled());

    // Response code of anything other than 200 should result in error.
    f.pm.on_url_loader_complete_internal(TimeTicks::default(), NET_OK, 204, &[]);
    // Should have recorded one error, but back off multiplier is unchanged.
    assert_eq!(1, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    assert!(f.pm.base.is_update_scheduled());

    // Retry, now no backoff. Run the pending tasks to ensure that the request
    // is sent after backoff.
    run_pending_tasks(&mut f);
    assert_eq!(2, f.requests.borrow().len());
    f.pm.on_url_loader_complete_internal(
        TimeTicks::default(),
        NET_OK,
        HTTP_OK,
        &get_expected_v4_update_response(&expected_lurs),
    );
    // No error, back off multiplier is unchanged.
    assert_eq!(0, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    assert!(!f.pm.base.is_update_scheduled());
    validate_get_updates_results(&f, &expected_lurs);
}

#[test]
fn test_base64_encoding_uses_url_encoding() {
    // The state was picked because its base64url encoding has a '-' in it.
    let features = FeatureList::default();
    let mut map = StoreStateMap::new();
    map.insert(
        ListIdentifier::new_v4(
            &features,
            PlatformType::LINUX_PLATFORM,
            ThreatEntryType::URL,
            ThreatType::MALWARE_THREAT,
        ),
        b"h8xfYqY>:R".to_vec(),
    );
    let mut f = create_protocol_manager(false, ExtendedReportingLevel::SberLevelOff);
    f.pm.store_state_map = Some(Box::new(map));

    let encoded_request_with_minus = f.pm.get_base64_serialized_update_request_proto();
    let expected = "Cg8KCHVuaXR0ZXN0EgMxLjAaGAgBEAIaCmg4eGZZcVk-OlIiBCABIAIoASICCAE=";
    assert_eq!(expected, encoded_request_with_minus);
}

#[test]
fn test_disable_auto_updates() {
    let mut f = create_protocol_manager(true, ExtendedReportingLevel::SberLevelOff);
    // Initial state. No errors.
    f.pm.schedule_next_update(Box::new(setup_store_states()));
    assert!(!f.pm.base.is_update_scheduled());

    run_pending_tasks(&mut f);
    assert!(!f.pm.base.is_update_scheduled());
    assert!(f.pm.pending.is_none());
    assert!(f.requests.borrow().is_empty());
}

#[test]
fn test_get_updates_has_timeout() {
    let mut f = create_protocol_manager(false, ExtendedReportingLevel::SberLevelOff);
    let expected_lurs = setup_expected_list_update_response();
    // Initial state. No errors.
    assert_eq!(0, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    f.pm.store_state_map = Some(Box::new(setup_store_states()));
    f.pm.issue_update_request();

    // Don't set anything on the loader. Let it time out.
    run_pending_tasks(&mut f);
    // Now wait for the next request to be scheduled.
    run_pending_tasks(&mut f);
    // Should have recorded one error, but back off multiplier is unchanged.
    assert_eq!(1, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    // There should be another fetcher now.
    assert_eq!(2, f.requests.borrow().len());

    f.pm.on_url_loader_complete_internal(
        TimeTicks::default(),
        NET_OK,
        HTTP_OK,
        &get_expected_v4_update_response(&expected_lurs),
    );
    // No error, back off multiplier is unchanged.
    assert_eq!(0, f.pm.errors.count);
    assert_eq!(1, f.pm.errors.back_off_mult);
    validate_get_updates_results(&f, &expected_lurs);
}

#[test]
fn test_extended_reporting_level_included() {
    let features = FeatureList::default();
    let linux_state = || {
        let mut map = StoreStateMap::new();
        map.insert(
            ListIdentifier::new_v4(
                &features,
                PlatformType::LINUX_PLATFORM,
                ThreatEntryType::URL,
                ThreatType::MALWARE_THREAT,
            ),
            b"state".to_vec(),
        );
        map
    };
    let base = "Cg8KCHVuaXR0ZXN0EgMxLjAaEwgBEAIaBXN0YXRlIgQgASACKAEiAgg";

    let mut pm_with_off = create_protocol_manager(false, ExtendedReportingLevel::SberLevelOff);
    pm_with_off.pm.store_state_map = Some(Box::new(linux_state()));
    assert_eq!(
        format!("{base}B"),
        pm_with_off.pm.get_base64_serialized_update_request_proto()
    );

    let mut pm_with_legacy =
        create_protocol_manager(false, ExtendedReportingLevel::SberLevelLegacy);
    pm_with_legacy.pm.store_state_map = Some(Box::new(linux_state()));
    assert_eq!(
        format!("{base}C"),
        pm_with_legacy
            .pm
            .get_base64_serialized_update_request_proto()
    );

    let mut pm_with_scout = create_protocol_manager(false, ExtendedReportingLevel::SberLevelScout);
    pm_with_scout.pm.store_state_map = Some(Box::new(linux_state()));
    assert_eq!(
        format!("{base}D"),
        pm_with_scout
            .pm
            .get_base64_serialized_update_request_proto()
    );
}
