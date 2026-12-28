// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the one-day-active use case object, ported from
//! `one_day_impl_unittest.cc`. The C++ fixture runs the object with a
//! `network::TestURLLoaderFactory` and a `StubPsmClientManagerDelegate`. Here the
//! requests are recorded by a stub sender, which the test answers with
//! [`OneDayImpl::complete_request`], and the PSM delegate is a stub.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s21::network_utils::{
    get_import_request_url, get_oprf_request_url, get_query_request_url,
};
use chromeos_ash_s22::twenty_eight_day_impl::Services;
use chromeos_ash_s5::report::device_metrics::use_case::psm_client_manager::PsmClientManager;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Value;
use components_history_s1::fresnel_pref_names::DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use crypto_s1::reference::ReferencePrimitives;

use super::*;
use crate::object_test_support::{
    fresnel_oprf_response, fresnel_query_response, make_local_state, make_params, make_psm,
    respond, NetStub, StubApiKeys, StubSender, StubStatistics, StubVersion,
};

/// `ReportController::RegisterPrefs`, for the pref of this use case.
fn register_prefs(registry: &PrefRegistry) {
    registry.register_preference(
        DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP,
        Value::String(Time::UNIX_EPOCH.since_origin().in_micros().to_string()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Time,
    );
}

/// `kFakeTimeNowString`, "2023-01-01 00:00:00 GMT".
fn fake_time_now() -> Time {
    crate::object_test_support::fake_time_now()
}

/// The stubs of the use case, which the object borrows.
struct Parts {
    psm: PsmClientManager<crate::object_test_support::FakeLibrary>,
    net: Rc<RefCell<NetStub>>,
    sender: StubSender,
    primitives: ReferencePrimitives,
    features: FeatureList,
    histograms: Histograms,
    version: StubVersion,
    statistics: StubStatistics,
    api_keys: StubApiKeys,
}

impl Parts {
    /// `is_member` is the membership that the PSM query returns.
    fn new(is_member: bool) -> Self {
        let net = Rc::new(RefCell::new(NetStub::default()));
        Self {
            psm: make_psm(is_member),
            sender: StubSender(net.clone()),
            net,
            primitives: ReferencePrimitives,
            features: FeatureList::default(),
            histograms: Histograms::default(),
            version: StubVersion,
            statistics: StubStatistics,
            api_keys: StubApiKeys,
        }
    }
}

/// The use case, with the stubs of `parts`.
fn make_object<'a>(
    params: &'a UseCaseParameters<'a, crate::object_test_support::FakeLibrary>,
    parts: &'a mut Parts,
) -> OneDayImpl<'a, crate::object_test_support::FakeLibrary> {
    OneDayImpl::new(
        params,
        Services {
            psm_client: &mut parts.psm,
            requests: &mut parts.sender,
            primitives: &parts.primitives,
            features: &parts.features,
            histograms: &parts.histograms,
            version: &parts.version,
            statistics: &parts.statistics,
            api_keys: &parts.api_keys,
        },
    )
}

fn oprf_url() -> String {
    String::from_utf8_lossy(get_oprf_request_url().spec()).into_owned()
}

fn query_url() -> String {
    String::from_utf8_lossy(get_query_request_url().spec()).into_owned()
}

fn import_url() -> String {
    String::from_utf8_lossy(get_import_request_url().spec()).into_owned()
}

/// Answers the pending OPRF request with a well formed response.
fn answer_oprf_ok(
    obj: &mut OneDayImpl<'_, crate::object_test_support::FakeLibrary>,
    net: &Rc<RefCell<NetStub>>,
) {
    let body = respond(net, &oprf_url(), &fresnel_oprf_response(), 200);
    obj.complete_request(body);
}

/// Answers the pending query request with a well formed response.
fn answer_query_ok(
    obj: &mut OneDayImpl<'_, crate::object_test_support::FakeLibrary>,
    net: &Rc<RefCell<NetStub>>,
) {
    let body = respond(net, &query_url(), &fresnel_query_response(), 200);
    obj.complete_request(body);
}

/// `OneDayImplWithPsmQueryPositive::ValidateBrandNewDeviceFlow`.
#[test]
fn positive_validate_brand_new_device_flow() {
    let local_state = make_local_state(register_prefs);
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new(true);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);

    obj.run(Box::new(|| {}));
    answer_oprf_ok(&mut obj, &net);
    answer_query_ok(&mut obj, &net);

    assert_eq!(obj.get_last_ping_timestamp(), fake_time_now());
}

/// `OneDayImplWithPsmQueryPositive::ValidateLastPingedPreviousDate`.
#[test]
fn positive_validate_last_pinged_previous_date() {
    let local_state = make_local_state(register_prefs);
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new(true);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    obj.set_last_ping_timestamp(fake_time_now() - TimeDelta::from_days(1));

    obj.run(Box::new(|| {}));
    // The device has not pinged today, so it imports the new day.
    let body = respond(&net, &import_url(), &[], 200);
    obj.complete_request(body);

    assert_eq!(obj.get_last_ping_timestamp(), fake_time_now());
}

/// `OneDayImplWithPsmQueryPositive::ValidateLastPingedFutureDate`.
#[test]
fn positive_validate_last_pinged_future_date() {
    let local_state = make_local_state(register_prefs);
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new(true);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    let future = fake_time_now() + TimeDelta::from_days(1);
    obj.set_last_ping_timestamp(future);

    obj.run(Box::new(|| {}));

    // The last ping is in the future, so no request is sent, and nothing is pending.
    assert_eq!(net.borrow().requests, 0);
    assert_eq!(obj.get_last_ping_timestamp(), future);
}

/// `OneDayImplWithPsmQueryPositive::GracefullyHandleOprfResponseFailure`.
#[test]
fn positive_gracefully_handle_oprf_response_failure() {
    let local_state = make_local_state(register_prefs);
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new(true);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);

    obj.run(Box::new(|| {}));
    // An invalid response body.
    let body = respond(&net, &oprf_url(), &[], 408);
    obj.complete_request(body);

    // Not updated since the PSM flow failed.
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);
}

/// `OneDayImplWithPsmQueryPositive::GracefullyHandleQueryResponseFailure`.
#[test]
fn positive_gracefully_handle_query_response_failure() {
    let local_state = make_local_state(register_prefs);
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new(true);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);

    obj.run(Box::new(|| {}));
    answer_oprf_ok(&mut obj, &net);
    // An invalid query response body.
    let body = respond(&net, &query_url(), &[], 408);
    obj.complete_request(body);

    // Not updated since the PSM flow failed.
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);
}

/// `OneDayImplWithPsmQueryPositive::GracefullyHandleImportResponseFailure`.
#[test]
fn positive_gracefully_handle_import_response_failure() {
    let local_state = make_local_state(register_prefs);
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new(true);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    let previous = fake_time_now() - TimeDelta::from_days(1);
    obj.set_last_ping_timestamp(previous);

    obj.run(Box::new(|| {}));
    let body = respond(&net, &import_url(), &[], 408);
    obj.complete_request(body);

    // Not updated since the PSM flow failed.
    assert_eq!(obj.get_last_ping_timestamp(), previous);
}

/// `OneDayImplWithPsmQueryNegative::ValidateBrandNewDeviceFlow`.
#[test]
fn negative_validate_brand_new_device_flow() {
    let local_state = make_local_state(register_prefs);
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new(false);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);

    obj.run(Box::new(|| {}));
    answer_oprf_ok(&mut obj, &net);
    answer_query_ok(&mut obj, &net);
    // Not a member, so the device checks in.
    let body = respond(&net, &import_url(), &[], 200);
    obj.complete_request(body);

    assert_eq!(obj.get_last_ping_timestamp(), fake_time_now());
}

/// `OneDayImplWithPsmQueryNegative::GracefullyHandleImportResponseFailure`.
#[test]
fn negative_gracefully_handle_import_response_failure() {
    let local_state = make_local_state(register_prefs);
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new(false);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);

    obj.run(Box::new(|| {}));
    answer_oprf_ok(&mut obj, &net);
    answer_query_ok(&mut obj, &net);
    let body = respond(&net, &import_url(), &[], 408);
    obj.complete_request(body);

    // Not updated since the PSM flow failed.
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);
}
